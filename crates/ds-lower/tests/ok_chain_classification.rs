//! The `.ok` handler chain's borrow classification across its arms: the
//! flow arm copies the failure member's Ref words into the result span,
//! the handler arm zero-fills the same slots as interned constants, and
//! the join must keep the counted spelling — an arm that touched a slot
//! without classifying it disqualifies the borrow rewrite for that slot,
//! so the flow path's dec survives and the chain drains. A user tag with
//! a Ref-carrying failure side is the plain-language witness (no ambient
//! vocabulary involved); the io-shaped chain guards the same join from
//! the other side, its handler answer carrying a Ref word of its own.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Trap, Vm, Value, loader, native};

/// The episode's one-word bool answer.

/// One episode's declarations: the failure taxonomy tags the chains
/// compose over, a Ref-carrying user tag as the plain witness, and the
/// io enum for the handler-answer-carrying-a-Ref side.
const PRELUDE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "tag myerr { msg: string }\n",
    "enum io_err {\n",
    "  not_found { path: string }\n",
    "  permission_denied { path: string }\n",
    "  already_exists { path: string }\n",
    "  timed_out\n",
    "  unexpected_eof\n",
    "  io_other { msg: string }\n",
    "}\n",
    "extern fn read_file (path: string) -> string | io_err\n",
);

/// One episode end to end: parse, check, lower, round-trip through the
/// ds-mod writer, install, run. The frame must answer and drain every
/// heap word.
fn run_episode(name: &str, body: &str) -> Result<FrameAnswer, Trap> {
    let source = format!(
        "{PRELUDE}fn main() -> bool {{\n{body}\n}}\nfn fail() -> int | myerr {{\n  \
         myerr(msg: \"boom\")\n}}\n"
    );
    let mut files = Files::new();
    let file = format!("{name}.ds");
    let id = files.add_source(&file, &source);
    let asts = [parse(&files, id).expect("the episode parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the episode checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(name, Hash128::compute(source.as_bytes()), &asts, &analyzed)
        .expect("the episode lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    let answer = vm.run(name, "main", &[]);
    assert!(
        vm.objects().is_empty(),
        "the frame drains: {} live",
        vm.objects().len()
    );
    answer
}

#[test]
fn a_user_tag_ok_chain_in_statement_position_drains() {
    let answer = run_episode("ok_statement", "  fail().ok((n: int) => n)\n  true\n");
    let FrameAnswer::Words { head, n } = answer.expect("the episode answers") else {
        panic!("the episode answers a span");
    };
    assert_eq!(n, 1);
    assert_eq!(head[0], Value::Bool(true));
}

#[test]
fn a_user_tag_ok_chain_bound_and_matched_drains() {
    let answer = run_episode(
        "ok_matched",
        concat!(
            "  const n = fail().ok((n: int) => n)\n",
            "  match n {\n",
            "    myerr => (),\n",
            "    x => (),\n",
            "  }\n",
            "  true\n",
        ),
    );
    let FrameAnswer::Words { head, n } = answer.expect("the episode answers") else {
        panic!("the episode answers a span");
    };
    assert_eq!(n, 1);
    assert_eq!(head[0], Value::Bool(true));
}

#[test]
fn an_io_ok_chain_with_a_ref_handler_answer_drains() {
    let answer = run_episode(
        "io_ok_chain",
        concat!(
            "  const n = read_file(\"missing\").ok((s: string) => s)\n",
            "  n is io_err\n",
        ),
    );
    let FrameAnswer::Words { head, n } = answer.expect("the episode answers") else {
        panic!("the episode answers a span");
    };
    assert_eq!(n, 1);
    assert_eq!(head[0], Value::Bool(true));
}
