//! The @std demo residue's reachability pin: `row`, `config`, `response`,
//! and the `urls` const live in the @std members' own file and every
//! entry session composes that file back into the merged ambient, so the
//! corpus's ambient vocabulary resolves bare there. The probe constructs
//! the config value with its optional field absent (the extraction example's
//! shape) and annotates a binding over the `row` alias; the names the
//! lowering contract cannot carry as values (`response`'s opaque type,
//! the `urls` const) pin their resolution at the check alone.

use ds_check::{Analyzed, analyze};
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::{Ast, parse};
use ds_stdlib::{AMBIENT_FILE, AMBIENT_SOURCE};
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// The probe over the names whose values run: the config value's optional
/// field is absent, so the fallback answers, and the alias annotates a
/// collection the member tier serves.
const RUNNING: &str = "fn main() -> int {\nconst cfg = config { host: \"localhost\", port: none, \
                       retries: 3 }\nvar r: row = map[string, string]()\nr.set(\"k\", \
                       cfg.host)\nprintln(\"${cfg.port.unwrap_or(0)} ${r.len()}\")\n0\n}\n";

/// The probe over the names the lowering contract refuses as values: the
/// opaque record annotates a return union and the const's name resolves
/// at a value position.
const CHECKED: &str = "fn borrow() -> response | none {\nnone\n}\n\nfn pages() -> list[string] \
                       {\nurls\n}\n\nfn main() -> int {\n0\n}\n";

/// Parse the merged ambient beside `probe` and check the pair.
fn checked(name: &str, probe: &str) -> (Files, Vec<Ast>, Analyzed) {
    let mut files = Files::new();
    let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let id = files.add_source(name, probe);
    let asts = vec![
        parse(&files, ambient).expect("the ambient parses"),
        parse(&files, id).expect("the probe parses"),
    ];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "{}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    (files, asts, analyzed)
}

#[test]
fn the_record_and_the_row_alias_run_over_the_merged_ambient() {
    let (_files, asts, analyzed) = checked("demo_running.ds", RUNNING);
    let lowered = lower(
        "demo_running",
        Hash128::compute(RUNNING.as_bytes()),
        &asts,
        &analyzed,
    )
    .unwrap_or_else(|err| panic!("the probe lowers: {err}"));
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    assert_eq!(
        vm.run("demo_running", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the unit entry result"
    );
    assert_eq!(
        String::from_utf8_lossy(vm.captured_output()).trim(),
        "0 1",
        "the absent optional falls back and the alias carries its one row"
    );
}

#[test]
fn the_opaque_record_and_the_urls_const_resolve_over_the_merged_ambient() {
    let (_files, _asts, _analyzed) = checked("demo_checked.ds", CHECKED);
}
