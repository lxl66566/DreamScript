//! The anonymous-tuple surface end to end: construction, destructuring
//! in bindings and match arms, tuple params, returns, and tail calls — every
//! tuple is consecutive frame words (one positional span per element:
//! strings and lists ride their Ref, `()` rides the I64 unit word), and
//! destructuring binds each element span in place. A destructuring `var`
//! binds each element its own re-storable slot span (a fresh span the
//! initializer copies into, so an assignment through an element re-stores
//! its slot alone while the const convention aliases the tuple's words). The multi-word
//! corners reject at the lowering boundary with their own notes: a union-typed
//! element distributes the product into several tuple atoms.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{LowerError, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// Builds the probe module once per test VM: parse -> check -> lower ->
/// write -> read back -> install, with both native tables in place before
/// the loader's install (pool FuncRefs validate against installed tables).
fn build_vm() -> Vm {
    let source = include_str!("fixtures/tuples_probe.ds");
    let mut files = Files::new();
    let id = files.add_source("tuples_probe.ds", source);
    let asts = [parse(&files, id).expect("the fixture parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the fixture checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        "tuples_probe",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the fixture lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    Vm::new(registry)
}

#[test]
fn tuples_construct_destructure_and_dispatch_on_the_frame() {
    // every leg of the fixture: the annotated and inferred constructions,
    // let and match-arm destructuring, the 1-tuple, the unit element, the
    // list element, structural ==, the tail call returning a pair, and
    // the per-element var slots, over scalars and over wide elements
    // (assignment through an element re-stores its slot while the const
    // aliases still read the source)
    let mut vm = build_vm();
    vm.capture_output();
    assert_eq!(
        vm.run("tuples_probe", "main", &[]),
        Ok(FrameAnswer::one(Value::Bool(true)))
    );
    assert_eq!(
        vm.captured_output(),
        b"host:8080\nsum 7\narm go\ntail z2\none 5\nunit 1\nlist 23\neq\nwide 45\nwide eq\nvar true\nvarwide true\nvarref true\nproj 5432\ndeep 4\narm onetwo2nine\n"
            as &[u8]
    );
}

/// Lowers one inline source through the full pipeline (parse -> analyze
/// -> lower), asserting the check is clean so failures are the lowerer's.
fn lower_inline(source: &str) -> Result<(), LowerError> {
    // in-process checking has no ambient: the primitives ride along
    const PRELUDE: &str = "tag int\ntag string\ntag bool\ntrait Copyable { }\n";
    let combined = format!("{PRELUDE}{source}");
    let mut files = Files::new();
    let id = files.add_source("inline.ds", &combined);
    let asts = [parse(&files, id).expect("the source parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the source checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    lower(
        "inline",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    )
    .map(|_| ())
}

/// Every multi-word corner names its own seam at the boundary.
#[test]
fn multi_word_tuple_corners_reject_at_the_lowering_boundary() {
    // the union-typed element refuses at the check's distribution gate
    // (the check/lower lift), the lowering door staying the backstop
    {
        // in-process checking has no ambient: the primitives ride along
        let combined = format!(
            "{}{}",
            "tag int\ntag string\ntag bool\ntrait Copyable { }\n",
            "fn pick() -> int | none { 1 }\nfn main() -> int { const t = (\"x\", pick())\n 0 }"
        );
        let mut files = Files::new();
        let id = files.add_source("tuple_probe.ds", &combined);
        let asts = [parse(&files, id).expect("the source parses")];
        let analyzed = analyze(&files, &asts);
        let rendered = analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>();
        assert!(
            rendered.contains("spans several members"),
            "the check refuses the union-typed element: {rendered}"
        );
    }
    let cases = [
        (
            // a var destructuring element binds: literals test at match
            // time and a declaration cannot fail a test
            "fn main() -> int { var (a, 0) = (1, 0)\n a }",
            "a var destructuring element pattern",
        ),
        (
            // the const convention is the same: a declaration never tests
            "fn main() -> int { const (a, 0) = (1, 0)\n a }",
            "a destructuring element pattern",
        ),
    ];
    for (source, needle) in cases {
        let Err(error) = lower_inline(source) else {
            panic!("the multi-word corner does not reject: {source}");
        };
        assert!(
            error.to_string().contains(needle),
            "the rejection names its seam: {error}"
        );
    }
}

/// A deinit-carrying element lowers: the element's own word anchors its
/// claim, so the tuple's death emits the hook (the runtime pin lives in
/// the deinit suite).
#[test]
fn a_deinit_carrying_tuple_element_lowers() {
    lower_inline(concat!(
        "extern fn println (s: string) -> ()\n",
        "struct session: ~Copyable { x: int\n",
        "  deinit { println(\"drop\") }\n",
        "}\n",
        "fn main() -> int { const t = (session { x: 1 }, 2)\n 0 }\n",
    ))
    .expect("the deinit-carrying tuple element lowers");
}

/// A claim-carrying element projected repeatedly keeps its claim armed
/// across both reads: the projection is a borrow-shaped addressing of
/// the element's own word (no claim spent at the read), so the hook
/// fires exactly once at the tuple's death and a consuming hand-off of
/// the element spends it there.
#[test]
fn a_claim_carrying_element_projected_repeatedly_fires_once_at_the_death() {
    let combined = concat!(
        "tag int\ntag string\n",
        "extern fn println (s: string) -> ()\n",
        "trait Copyable { }\n",
        "struct session: ~Copyable { x: int\n",
        "  deinit { println(\"drop ${self.x}\") }\n",
        "}\n",
        "fn key(r: session) -> int { r.x }\n",
        "fn rest(t: (session, int)) -> int { t.1 }\n",
        "fn main() -> int {\n",
        "  const t = (session { x: 9 }, 4)\n",
        "  println(\"x ${key(t.0)}\")\n",
        "  println(\"x ${key(t.0)}\")\n",
        "  rest(t) + 0\n",
        "}\n",
    );
    let mut files = Files::new();
    let id = files.add_source("claim_probe.ds", &combined);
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
        "claim_probe",
        Hash128::compute(combined.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the probe lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    assert_eq!(
        vm.run("claim_probe", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(4)))
    );
    assert_eq!(vm.captured_output(), b"x 9\nx 9\ndrop 9\n" as &[u8]);
}

/// The empty tuple `()` is the unit value — the frame's one canonical
/// word — never a field spelling: a `()`-typed field would span zero
/// words, so the declaration-side walk refuses it in every position (a
/// union member's payload shape and the plain struct's own layout
/// alike) instead of laying a phantom zero-width field, while the
/// value-side spellings — a unit binding, an `int | ()` member — keep
/// their word.
#[test]
fn empty_tuple_fields_refuse_at_the_declaration() {
    let cases = [
        // the union-member shape: the zero-width span used to reach the
        // region claim itself
        (
            "struct unit_box { u: () }\nfn id(x: unit_box | int) -> int { 0 }\nfn main() -> int { \
             id(1) }",
            "stays outside the inline-span vocabulary",
        ),
        // the plain struct's own layout, reached through the literal
        // that used to refuse at the construction's width mismatch
        (
            "struct unit_box { u: () }\nfn main() -> int { const v = unit_box { u: () }\n 0 }",
            "stays outside the inline-span vocabulary",
        ),
    ];
    for (source, needle) in cases {
        let Err(error) = lower_inline(source) else {
            panic!("the empty-tuple field does not reject: {source}");
        };
        assert!(
            error.to_string().contains(needle),
            "the rejection names its seam: {error}"
        );
    }
}

/// The unit value's own spellings stay in the vocabulary: a `()`-typed
/// parameter passes the canonical word, and an `int | ()` member rides
/// the union's tag word with no payload region of its own.
#[test]
fn the_unit_value_and_union_member_keep_lowering() {
    lower_inline(
        "fn sink(u: ()) -> int { 0 }\nfn pick() -> int | () { 1 }\nfn main() -> int {\n  match \
         pick() { v => sink(()) }\n }",
    )
    .expect("the unit value spellings lower");
}
