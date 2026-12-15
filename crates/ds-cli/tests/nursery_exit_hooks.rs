//! A completed nursery child's exit-drop hooks: a container whose
//! object's death is the frame's scope end — an unused box over a
//! deinit payload, or a capturing closure whose captured value dies
//! with it — queues its hook after the body's last dispatch boundary,
//! so the death itself is the drain door. The pins drive each
//! container kind under a nursery in both executor modes, asserting
//! the hook's bytes land before the join reports and the child's store
//! drains whole — the hook body's interned literals included. The
//! root's store keeps what the run's answer legitimately delivers (a
//! host-delivered `Ref` count lives until the stores die), so the
//! drain assert reads the child's own store.

use ds_diag::{Files, human};
use ds_lower::lower;
use ds_meta::analyze_owned;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_stdlib::{AMBIENT_FILE, AMBIENT_SOURCE};
use ds_vm::{FiberId, FrameAnswer, ModuleRegistry, Platform, Vm, loader, native};

const RES: &str = concat!(
    "struct res: ~Copyable {\n",
    "  id: int\n",
    "  deinit { println(\"res ${self.id} gone\") }\n",
    "}\n",
    "\n",
    "fn boxit[t](move x: t) -> box[t] {\n",
    "  box[t](x)\n",
    "}\n",
    "\n",
);

/// The probe's body: a nursery whose one child ends with the unused
/// container bindings in its scope.
fn source(child_body: &str) -> String {
    format!(
        "{RES}fn main() -> int | net_err {{\n  const joined = nursery {{\n    spawn \
         {{\n{child_body}      0\n    }}\n  }}\n  println(\"joined ${{joined.len()}}\")\n  0\n}}\n"
    )
}

/// Runs one probe end to end: parse -> check -> lower -> round-trip ->
/// install -> run, with the multithread executor armed when asked.
fn run(name: &str, src: &str, multithread: bool) -> (Vm, Result<FrameAnswer, ds_vm::Trap>) {
    let mut files = Files::new();
    let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let id = files.add_source("probe.ds", src);
    let asts = vec![
        std::sync::Arc::new(parse(&files, ambient).expect("the ambient parses")),
        std::sync::Arc::new(parse(&files, id).expect("the probe parses")),
    ];
    let analyzed = analyze_owned(&files, asts, &[]);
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
        name,
        Hash128::compute(src.as_bytes()),
        &analyzed.asts[..],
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
    if multithread {
        vm.enable_multithread_executor();
    }
    let result = vm.run(name, "main", &[]);
    (vm, result)
}

/// One acceptance: the run answers clean, the hook's bytes land before
/// the join reports, and the child's store drains — the queued fire's
/// held counts released with the hook, whose interned literals died
/// with the store (the probe's one child is the first spawn slot).
fn acceptance(name: &str, child_body: &str, multithread: bool) {
    let src = source(child_body);
    let (vm, got) = run(name, &src, multithread);
    assert!(got.is_ok(), "the run result: {got:?}");
    assert_eq!(
        vm.captured_output(),
        b"res 1 gone\njoined 1\n",
        "the hook fires before the join reports"
    );
    let child = vm.objects_at(FiberId(1));
    assert!(
        child.is_empty(),
        "the child's store drains when the run ends ({} live)",
        child.len()
    );
}

const BOX_CHILD: &str = "      const b = boxit(res { id: 1 })\n";
const CLOSURE_CHILD: &str = "      const r = res { id: 1 }\n      const f = () => r.id\n";

#[test]
fn a_box_over_a_deinit_payload_fires_at_a_completed_childs_scope_end() {
    acceptance("nursery_exit_hooks_box", BOX_CHILD, false);
}

#[test]
fn a_capturing_closure_fires_its_captured_hook_at_a_completed_childs_scope_end() {
    acceptance("nursery_exit_hooks_closure", CLOSURE_CHILD, false);
}

#[test]
fn the_box_fires_the_same_under_the_multithread_executor() {
    acceptance("nursery_exit_hooks_box_mx", BOX_CHILD, true);
}

#[test]
fn the_closure_fires_the_same_under_the_multithread_executor() {
    acceptance("nursery_exit_hooks_closure_mx", CLOSURE_CHILD, true);
}
