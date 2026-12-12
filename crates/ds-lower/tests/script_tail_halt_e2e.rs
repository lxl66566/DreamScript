//! The script boundary's bare failure tail end to end: the fold's synthesized
//! entry carries the failure taxonomy as its return union, so a top-level
//! statement answering a pure failure union halts the run through the same
//! gate a `?`-propagated member takes — the family's failure line prints and
//! the run answers its platform discriminant. The value reaches the tail as a
//! call's answer and as an expression: the two staging shapes the halt's
//! outgoing overlay word has to type (a call site records the answer's words,
//! an expression's frame has no other site to reserve the overlay). A success
//! tail keeps the ordinary return.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::parse_script;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Trap, Value, Vm, loader, native};

/// The script's declarations: the failure families the folded entry's
/// boundary return resolves, the halt gate's io enum, and the console native
/// the halt line prints through.
const PRELUDE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag net_err\n",
    "tag parse_err { pos: int, path: string }\n",
    "tag utf8_err\n",
    "enum io_err {\n",
    "  not_found { path: string }\n",
    "  permission_denied { path: string }\n",
    "  already_exists { path: string }\n",
    "  timed_out\n",
    "  unexpected_eof\n",
    "  io_other { msg: string }\n",
    "}\n",
    "extern fn println (s: string) -> ()\n",
    "fn cleanup() -> io_err {\n",
    "  io_err::not_found(path: \"probe.cfg\")\n",
    "}\n",
);

/// One script run end to end: parse as the entry, check, lower, round-trip
/// through the ds-mod writer, install, run.
fn run_script(name: &str, tail: &str) -> (Vm, Result<FrameAnswer, Trap>) {
    let source = format!("{PRELUDE}{tail}");
    let mut files = Files::new();
    let file = format!("{name}.ds");
    let id = files.add_source(&file, &source);
    let asts = [parse_script(&files, id).expect("the probe parses")];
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
    let lowered = lower(name, Hash128::compute(source.as_bytes()), &asts, &analyzed)
        .expect("the probe lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    let result = vm.run(name, "main", &[]);
    (vm, result)
}

/// The printed failure line, the halt's discriminant, and the drained heap.
fn assert_halts(name: &str, tail: &str, tag: u8, line: &str) {
    let (vm, got) = run_script(name, tail);
    assert_eq!(
        got,
        Ok(FrameAnswer::one(Value::Tag(tag))),
        "the halt answers the family's platform discriminant"
    );
    let out = String::from_utf8_lossy(vm.captured_output()).into_owned();
    assert_eq!(out, line, "the failure line renders once");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run halts ({} live)",
        vm.objects().len()
    );
}

#[test]
fn a_call_answer_at_the_tail_halts_on_its_family() {
    assert_halts(
        "tail_call",
        "cleanup()\n",
        native::PLATFORM_IO_NOT_FOUND,
        "io error: probe.cfg\n",
    );
}

#[test]
fn an_expression_at_the_tail_halts_on_its_family() {
    // the frame's only call is the halt's own print: no earlier site
    // reserved the outgoing overlay word, so the halt's site has to
    // record it or the emit addresses a slot past the frame
    assert_halts(
        "tail_expr",
        "if 1 > 0 { io_err::timed_out } else { io_err::timed_out }\n",
        native::PLATFORM_IO_TIMED_OUT,
        "io error: timed_out\n",
    );
}

#[test]
fn a_position_payload_renders_through_the_int_renderer() {
    assert_halts(
        "tail_position",
        "parse_err(pos: 7, path: \"\")\n",
        native::PLATFORM_PARSE_ERR,
        "parse error: at position 7\n",
    );
}

#[test]
fn a_success_tail_keeps_the_ordinary_return() {
    // the entry's declared return is the boundary union, so the unit tail
    // returns through it: the answer carries the success member's tag, never
    // a family discriminant
    let (vm, got) = run_script("clean_tail", "println(\"clean\")\n");
    let answer = got.expect("a clean run");
    assert!(
        matches!(
            answer.as_slice().first(),
            Some(Value::Tag(tag)) if !native::is_io_class(*tag) && !native::is_net_class(*tag)
        ),
        "the unit tail answers the success member, not a failure family: {answer:?}"
    );
    assert_eq!(vm.captured_output(), b"clean\n");
}
