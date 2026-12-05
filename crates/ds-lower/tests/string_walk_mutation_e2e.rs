//! The string walk's frozen byte-length contract end to end: the loop
//! reads the iterable's live word each step but bounds the walk by the
//! byte length frozen at loop entry, so a mid-loop reassignment of the
//! iterated `var` to a shorter text sends the walk's next step past
//! the new text — the step traps with its out-of-range refusal instead
//! of iterating the frozen count.

use ds_diag::{Files, human};
use ds_lower::lower;
use ds_meta::analyze;
use ds_mod::{Hash128, read_checked, write};
use ds_parse::parse;
use ds_stdlib::AMBIENT_SOURCE;
use ds_vm::{MissedRange, ModuleRegistry, Platform, Trap, Vm, loader, native};

/// Parses, checks, lowers, and installs one inline source over the
/// ambient package, asserting the check is clean, and returns the VM.
fn build_vm(body: &str) -> Vm {
    let mut files = Files::new();
    let ambient = files.add_source("ambient.ds", AMBIENT_SOURCE);
    let id = files.add_source("inline.ds", body);
    let asts = [
        parse(&files, ambient).expect("the ambient parses"),
        parse(&files, id).expect("the source parses"),
    ];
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
    let lowered = lower(
        "inline",
        Hash128::compute(body.as_bytes()),
        &analyzed.asts,
        &analyzed,
    )
    .expect("the source lowers");
    let bytes = write(lowered.module());
    let module = read_checked(&bytes, body.as_bytes()).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    Vm::new(registry)
}

/// The walk's second step reads the reassigned one-byte text at the
/// offset the two-byte original froze the bound for: the offset sits
/// past the replacement, so the step traps naming the text's byte
/// range rather than walking the frozen count.
#[test]
fn reassigning_the_walked_text_shorter_traps_the_step() {
    let mut vm =
        build_vm("fn main() -> () {\n  var s = \"ab\"\n  for c in s {\n    s = \"x\"\n  }\n}\n");
    assert_eq!(
        vm.run("inline", "main", &[]),
        Err(Trap::OutOfRange {
            slot: 1,
            given: 1,
            range: MissedRange::TextBytes { len: 1 },
        }),
        "the frozen two-byte bound walks the one-byte replacement past its end"
    );
}

/// The same walk over a text the body never reassigns completes, so the
/// trap above names the mutation edge alone.
#[test]
fn an_untouched_walked_text_completes() {
    let mut vm =
        build_vm("fn main() -> int {\n  var n = 0\n  for c in \"ab\" {\n    n += 1\n  }\n  n\n}\n");
    assert_eq!(
        vm.run("inline", "main", &[]),
        Ok(ds_vm::FrameAnswer::one(ds_vm::Value::I64(2))),
        "the walk steps once per byte pair of the two-character text"
    );
}
