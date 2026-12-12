//! The const path's read substitution: inside the evaluation slice a read
//! of a const already answered embeds that value fact, exactly like the
//! literal a user would have written, while the runtime tier keeps its top
//! level value refusal — the fact is a compile-time substitution, never a
//! runtime read.

use std::rc::Rc;

use ds_check::{ConstFact, analyze};
use ds_diag::{Files, human};
use ds_lower::{LowerError, lower, lower_comptime_slice};
use ds_mod::Hash128;
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader};

const AMBIENT: &str = concat!(
    "tag int\n",
    "tag bool\n",
    "tag string\n",
    "struct list[t]\n",
    "extern fn println (msg: string) -> ()\n",
);

/// The probe: a plain-literal const beside the exported const that reads
/// it.
const SLICE_SOURCE: &str = concat!("pub const b = 1\n", "pub const a = b + 1\n",);

/// One checked probe over the ambient preamble. The runtime-tier probes
/// tolerate the checker's own DS2067 refusals: the value-use door refuses
/// a body-side read of a plain top-level value ahead of the lowerer's
/// backstop on every user path, so the backstop pin rides a probe whose
/// read the checker has already refused.
fn checked(name: &str, body: &str) -> (Vec<ds_parse::Ast>, ds_check::Analyzed, Hash128) {
    let source = format!("{AMBIENT}{body}");
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds"), &source);
    let asts = vec![parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    let backstop_probe = body.contains("fn main");
    assert!(
        analyzed
            .checked
            .diags
            .iter()
            .all(|diag| backstop_probe && diag.code.as_str() == "DS2067"),
        "the probe checks clean but the DS2067 door: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    (asts, analyzed, Hash128::compute(source.as_bytes()))
}

/// The slice's const read of a staged fact answers the value: the
/// initializer's body embeds the literal, so installing the slice and
/// running the exported const's body answers the sum.
#[test]
fn a_slice_const_read_substitutes_the_staged_fact() {
    let (asts, analyzed, hash) = checked("const_reads_slice", SLICE_SOURCE);
    let b = analyzed
        .package
        .lookup_value("b")
        .expect("the literal declares");
    let a = analyzed
        .package
        .lookup_value("a")
        .expect("the export declares");
    let mut facts = ds_check::IdTable::default();
    facts.insert(b, ConstFact::Int(1));
    let lowered =
        lower_comptime_slice("const_reads", hash, &asts, &analyzed, &[], &[a], &facts, &[
        ])
        .expect("the initializer reading a staged fact lowers");
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::new(ds_lower::platform_name(&asts), &[]));
    loader::install(&mut registry, lowered.module().clone()).expect("the slice installs");
    let mut vm = Vm::new(registry);
    assert_eq!(
        vm.run("const_reads", "a", &[]),
        Ok(FrameAnswer::one(Value::I64(2))),
        "the read embeds the staged literal"
    );
}

/// The runtime tier keeps its refusal as the unplanned backstop: a
/// top-level value read outside the evaluation slice has no compile-time
/// fact to substitute, so the lowering still refuses the read the
/// checker's DS2067 door has already refused on every user path.
#[test]
fn the_runtime_tier_refuses_a_top_level_value_read() {
    let (asts, mut analyzed, hash) = checked(
        "const_reads_runtime",
        concat!("const tucked = 6 * 7\n", "fn main () -> int { tucked }\n"),
    );
    // The checker's own door has already refused this read on every user
    // path; the backstop pin lowers past it, so the lower arm's honesty
    // is what the assertion alone carries.
    Rc::make_mut(&mut analyzed.checked).diags.clear();
    let Err(refusal) = lower("const_reads_runtime", hash, &asts, &analyzed) else {
        panic!("a runtime top-level value read refuses");
    };
    let LowerError::Unsupported { what, .. } = &refusal else {
        panic!("the refusal is the unsupported class: {refusal}");
    };
    assert_eq!(
        *what, "a top-level value",
        "the refusal keeps the top-level value line"
    );
}
