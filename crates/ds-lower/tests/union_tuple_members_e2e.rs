//! The union-of-tuples surface end to end: a union whose side is a tuple
//! product lowers as one member beside the scalar members — the product's
//! whole span claims the region, so the written field type, the
//! parameter, the return, the `var` re-store, and the value equality all
//! cross it — and a tuple pattern names that member at the arm's token
//! position, binding the tuple's elements where the tuple is spelled.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// Builds the probe module once per test VM: parse -> check -> lower ->
/// write -> read back -> install, with both native tables in place before
/// the loader's install.
fn build_vm() -> Vm {
    let source = include_str!("fixtures/union_tuple_members_probe.ds");
    let mut files = Files::new();
    let id = files.add_source("union_tuple_members_probe.ds", source);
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
        "union_tuple_members_probe",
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
fn the_union_tuple_member_crosses_every_value_position() {
    let mut vm = build_vm();
    vm.capture_output();
    assert_eq!(
        vm.run("union_tuple_members_probe", "main", &[]),
        Ok(FrameAnswer::one(Value::Bool(true)))
    );
    assert_eq!(
        vm.captured_output(),
        b"pair 1,2\nflat\npair 1,2\npair 7,8\ntext x,true,6\npair 3,4\nscored 4,5\nmiss\npair 9,1\narm 1,2\nflat\narm x,true,6\narm 3,4\n15\n-1\ntrue\nfalse\ntrue\n"
            as &[u8]
    );
}

/// Lowers one inline source through the full pipeline (parse -> analyze
/// -> lower), asserting the check is clean so failures are the lowerer's.
fn lower_inline(source: &str) -> Result<(), ds_lower::LowerError> {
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

/// The tuple arm's own openings keep their refusals: a section binds the
/// member's elements alone, so a tested element would silently test
/// nothing, two members of one arity claim different region offsets, and
/// an or-alternative names member atoms alone.
#[test]
fn the_tuple_arm_openings_that_stay_closed_name_their_seam() {
    let cases = [
        (
            // a tested element: the dispatch tests the member's tag alone
            "fn pick() -> (int, int) | none { (1, 2) }\nfn main() -> int { match pick() { (a, 0) \
             => a, (a, b) => a + b, none => 0 } }",
            "a tested tuple element in a union arm",
        ),
        (
            // two tuple members of the arm's arity: one section cannot
            // bind each member's own region offsets
            "fn pick(b: bool) -> (int, int) | (string, string) { if b { (1, 2) } else { (\"a\", \
             \"b\") } }\nfn main() -> int { match pick(true) { (a, b) => 1 } }",
            "a tuple arm over two tuple members of one arity",
        ),
        (
            // the tuple pattern inside an or-alternative names no member
            "fn pick(b: bool) -> (int, int) | (string, string) { if b { (1, 2) } else { (\"a\", \
             \"b\") } }\nfn main() -> int { match pick(true) { (a, b) | (a, b) => 1 } }",
            "a tuple pattern inside an or-alternative",
        ),
    ];
    for (source, needle) in cases {
        let Err(error) = lower_inline(source) else {
            panic!("the tuple-arm opening does not reject: {source}");
        };
        assert!(
            error.to_string().contains(needle),
            "the rejection names its seam: {error}"
        );
    }
}
