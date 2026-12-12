//! The one-byte width ceilings as typed refusals: a call staging more
//! than 255 words (the overlay addressing and every nargs conversion
//! are u8) refuses with the frame error instead of panicking the
//! compiler, on both the pool-call and callable-value paths, and a
//! module minting more tag ids than the space below the platform's
//! reserved top leaves refuses instead of wrapping into the reserved
//! range where TAG_TEST dispatch would alias a platform discriminant.
//! The frame cap's own edges sit beside them: u8 slot operands address
//! 256 slots (indices 0-255), so a frame needing the full 256 words
//! lowers, round-trips, installs, and runs, while a need of 257 refuses
//! with the frame-cap diagnostic naming the true count.

use std::fmt::Write;

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{LowerError, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// parse -> check -> lower, asserting the package checks clean; the
/// lowering outcome is the caller's to inspect.
fn lower_clean(name: &str, source: &str) -> Result<(), LowerError> {
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds").as_str(), source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the probe checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    lower(name, Hash128::compute(source.as_bytes()), &asts, &analyzed).map(|_| ())
}

/// A direct call staging 256 words from one binding: repeated
/// argument references stage without per-argument temps, so nothing
/// but the staging guard stands between the span and the u8
/// conversions.
fn wide_direct_source() -> String {
    let args = (0..256)
        .map(|_| "s".to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let params = (0..256)
        .map(|i| format!("a{i}: int"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "tag int\nfn caller(s: int) -> int {{ sink({args}) }}\nfn sink({params}) -> int {{ a0 \
         }}\nfn main() -> int {{ caller(1) }}\n"
    )
}

/// The same call through a lambda value: the CALLS staging path
/// builds the same 256-word span.
fn wide_callable_source() -> String {
    let args = (0..256)
        .map(|_| "s".to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let params = (0..256)
        .map(|i| format!("a{i}: int"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "tag int\nfn caller(s: int) -> int {{\n  const f = ({params}) => a0\n  f({args})\n}}\nfn \
         main() -> int {{ caller(1) }}\n"
    )
}

/// `count` unit tags whose one union return mints them all, in
/// declaration order. The union groups its members into parenthesized
/// segments of 100 so no single chain runs past the parser's 128-term
/// budget while the return still names every atom.
fn many_atoms_source(count: usize) -> String {
    let mut source = String::from("tag int\n");
    for i in 0..count {
        let _ = writeln!(source, "tag m{i}");
    }
    let groups: Vec<String> = (0..count)
        .collect::<Vec<_>>()
        .chunks(100)
        .map(|chunk| {
            chunk
                .iter()
                .map(|i| format!("m{i}"))
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .map(|group| format!("({group})"))
        .collect();
    let members = groups.join(" | ");
    let _ = writeln!(source, "fn u() -> {members} {{ m0 }}");
    let _ = writeln!(source, "fn main() -> int {{ 0 }}");
    source
}

/// A 256-word staged span is a typed FrameTooWide on the direct call
/// path, never a panic in the Mov or nargs conversion.
#[test]
fn a_direct_call_staging_past_255_words_refuses_with_the_frame_error() {
    let Err(err) = lower_clean("wide_direct", &wide_direct_source()) else {
        panic!("a 256-word staging must refuse")
    };
    assert!(
        matches!(err, LowerError::FrameTooWide { .. }),
        "the staged width is a frame fact, not a crash: {err}"
    );
}

/// The same refusal on the callable-value (CALLS) staging path.
#[test]
fn a_callable_value_call_staging_past_255_words_refuses_with_the_frame_error() {
    let Err(err) = lower_clean("wide_callable", &wide_callable_source()) else {
        panic!("a 256-word staging must refuse")
    };
    assert!(
        matches!(err, LowerError::FrameTooWide { .. }),
        "the staged width is a frame fact, not a crash: {err}"
    );
}

/// `fn wide() -> int` binding `n` int constants then answering the first:
/// each binding costs exactly one frame slot, so `wide`'s frame is `n`
/// slots wide — the calibration the frame-cap edge tests below pin.
fn bound_frame_source(n: usize) -> String {
    let mut src = String::from("tag int\nfn wide() -> int {\n");
    for i in 0..n {
        let _ = writeln!(src, "  const a{i} = {i}");
    }
    src.push_str("  a0\n}\nfn main() -> int { wide() }\n");
    src
}

/// The frame cap's passing edge: a frame needing the full 256 words
/// u8 slot operands address lowers with the 256th slot hosting a word,
/// then round-trips, installs, and runs — the cap is the frame width,
/// never a need of 256 refused under a 256-slot name.
#[test]
fn a_frame_needing_the_full_256_slots_lowers_and_runs() {
    let source = bound_frame_source(256);
    let mut files = Files::new();
    let id = files.add_source("frame_edge.ds", &source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the probe checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        "frame_edge",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("a 256-word frame lowers");
    assert_eq!(
        lowered
            .module()
            .functions()
            .iter()
            .map(|f| f.layout().slots().len())
            .max(),
        Some(256),
        "the probe's widest frame is the cap itself"
    );
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    assert_eq!(
        vm.run("frame_edge", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0)))
    );
}

/// The frame cap's refusing edge: one word past the cap keeps the typed
/// refusal under its own registered code (DS4032), the diagnostic
/// reports the true need instead of the count where the check first
/// fired, and the budget line decomposes the frame's two areas beside
/// the span of the expression whose allocation crossed the cap.
#[test]
fn a_frame_needing_257_words_refuses_with_the_true_need() {
    let Err(err) = lower_clean("frame_over", &bound_frame_source(257)) else {
        panic!("a 257-word frame must refuse")
    };
    let LowerError::FrameTooWide {
        span,
        ref name,
        need,
        body,
        staging,
    } = err
    else {
        panic!("the frame cap owns the refusal: {err}")
    };
    assert_eq!(name, "wide", "the refusing frame is the wide probe");
    assert_eq!(need, 257, "the diagnostic names the true need");
    assert_eq!(
        (body, staging),
        (257, 0),
        "the budget line decomposes the body and staging areas"
    );
    assert!(
        span.end > span.start,
        "the span covers the binding whose allocation crossed the cap"
    );
    assert_eq!(
        err.code(),
        Some(ds_diag::ErrorCode::FrameSlotsExhausted),
        "DS4032 owns the budget refusal"
    );
    assert_eq!(
        err.to_string(),
        "the frame of `wide` needs 257 slots against the 256-slot cap (257 body + 0 staging); \
         split the body into helpers"
    );
}

/// The tag mint ceiling: 243 distinct atoms fill the ids below the
/// reserved top (the platform discriminants, the nursery boundary pair,
/// the claim-band pair, the net failure classes, and the utf8 decode
/// failure above them) exactly
/// and lower; the 244th mint
/// refuses with a typed error naming the space, never a silent wrap
/// into the reserved range.
#[test]
fn the_tag_mint_ceiling_refuses_past_the_platforms_reserved_top() {
    lower_clean("tags_fit", &many_atoms_source(243))
        .expect("243 atoms exactly fill the space below the reserved top");
    let Err(err) = lower_clean("tags_overflow", &many_atoms_source(244)) else {
        panic!("the 244th tag mint must refuse")
    };
    assert!(
        matches!(err, LowerError::Unsupported { .. }),
        "the tag-id space is a typed refusal: {err}"
    );
    assert_eq!(
        err.to_string(),
        "a union member is outside the M3 runtime contract (the module's distinct tag atoms \
         exceed the tag-id space below the platform's reserved top); the checker accepted it, the \
         uop set does not cover it"
    );
}

/// The shape walk's field-graph depth budget as typed refusals: a
/// parameter whose inline span nests past the budget through tuples
/// refuses naming the budget (a cyclic field type has no finite span),
/// the same spelling a few levels deep lowers, and a chain threading
/// generic enum applications refuses the same way — the budget counts
/// across shape kinds instead of restarting per kind.
#[test]
fn a_span_nesting_past_the_budget_refuses_tuples_and_enum_applications() {
    lower_clean("tuple_shallow", &tuple_chain_source(3)).expect("the shallow chain lowers");
    let Err(err) = lower_clean("tuple_deep", &tuple_chain_source(36)) else {
        panic!("a span nesting past the depth budget must refuse")
    };
    assert!(
        matches!(err, LowerError::Unsupported { .. }),
        "the depth budget is a typed refusal: {err}"
    );
    assert!(
        err.to_string().contains("nests past the depth budget"),
        "the refusal names the depth budget: {err}"
    );
    let Err(err) = lower_clean("enum_deep", &enum_chain_source(36)) else {
        panic!("a chain threading enum applications past the budget must refuse")
    };
    assert!(
        err.to_string().contains("nests past the depth budget"),
        "the enum-application chain names the depth budget: {err}"
    );
}

/// One parameter type nesting `depth` two-element tuples around `int`.
fn tuple_chain_source(depth: usize) -> String {
    let mut ty = "int".to_string();
    for _ in 0..depth {
        ty = format!("({ty}, int)");
    }
    format!("tag int\nfn deep(v: {ty}) -> int {{ 0 }}\nfn main() -> int {{ 0 }}\n")
}

/// One parameter type nesting `depth` applications of a one-case generic
/// enum around `int`.
fn enum_chain_source(depth: usize) -> String {
    let mut ty = "int".to_string();
    for _ in 0..depth {
        ty = format!("nest[{ty}]");
    }
    format!(
        "tag int\nenum nest[t] {{\n  wrap(t)\n}}\nfn deep(v: {ty}) -> int {{ 0 }}\nfn main() -> \
         int {{ 0 }}\n"
    )
}
