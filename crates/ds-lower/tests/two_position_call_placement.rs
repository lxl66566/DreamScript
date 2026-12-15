//! The two-position staging round: one call reading a loop-body const in
//! TWO argument positions — a plain string parameter and a struct-literal
//! element built at the call site — must hand one count per read. The
//! historical miscompile: the field store's copy hit the death test (the
//! checker ends the const at the statement), transferred the count to the
//! field word unmarked, and the later plain-parameter staging of the same
//! source fell through every staged front and aliased bare — one count,
//! two handed words, the callee's epilogue decs the same object twice
//! (`reference N names no heap object`, a subtract overflow, or the
//! collector's stored-reference panic by shape). The fix marks a spent
//! source forwarded at the copy front, so every later read dups. The
//! probes pin the honest double-read spelling across passes, the reverse
//! order, three positions, the loop-carried const, and the deinit-claim
//! face, and every shape drains the heap.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const PRELUDE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "extern fn println (msg: string) -> ()\n",
);

/// One source run end to end: parse -> check -> lower -> write -> read
/// back -> install -> run, asserting the check is clean so failures are
/// the lowerer's or the VM's.
fn run_source(name: &str, source: &str) -> (Vm, Result<FrameAnswer, ds_vm::Trap>) {
    let mut files = Files::new();
    let file_name = format!("{name}.ds");
    let id = files.add_source(&file_name, source);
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

/// One acceptance: the run answers, prints the golden bytes, and drains
/// the heap — a bare alias handed twice would trap mid-run, a missing
/// dup a leak would leave the count live.
fn acceptance(name: &str, source: &str, result: Value, stdout: &[u8]) {
    let (vm, got) = run_source(name, source);
    assert_eq!(got, Ok(FrameAnswer::one(result)), "the run result");
    assert_eq!(vm.captured_output(), stdout, "the golden stdout");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// The honest double-read spelling: the loop-body const rides one call as
/// the plain parameter AND the struct literal's field, every pass. The
/// field store may spend the const at its death, but the plain staging
/// hands its own count — the callee's epilogue decs both parameters
/// exactly once each.
const HONEST: &str = "
struct stat { service: string
  requests: int }

fn take(msg: string, st: stat) -> int {
  st.requests + 1
}

fn main() -> int {
  var i = 0
  var seen = 0
  while i < 3 {
    const s = \"api\"
    const r = take(s, stat { service: s, requests: i })
    seen += r
    i += 1
  }
  println(\"seen ${seen}\")
  seen
}
";

#[test]
fn honest_double_read_answers_every_pass_and_drains() {
    acceptance(
        "two_position_honest",
        &format!("{PRELUDE}{HONEST}"),
        Value::I64(6),
        b"seen 6\n",
    );
}

/// The reverse order: the struct literal is the FIRST argument position
/// and the plain parameter the second. The staging fronts hand one count
/// per read whichever position the field store sits in.
const REVERSE: &str = "
struct stat { service: string
  requests: int }

fn take(st: stat, msg: string) -> int {
  st.requests + 1
}

fn main() -> int {
  var i = 0
  var seen = 0
  while i < 3 {
    const s = \"api\"
    const r = take(stat { service: s, requests: i }, s)
    seen += r
    i += 1
  }
  println(\"seen ${seen}\")
  seen
}
";

#[test]
fn reverse_order_answers_every_pass_and_drains() {
    acceptance(
        "two_position_reverse",
        &format!("{PRELUDE}{REVERSE}"),
        Value::I64(6),
        b"seen 6\n",
    );
}

/// Three positions: the const rides one call twice as a plain parameter
/// and once as the field. Every extra read hands its own count.
const THREE: &str = "
struct stat { service: string
  requests: int }

fn take(msg: string, st: stat, tail: string) -> int {
  st.requests + 1
}

fn main() -> int {
  var i = 0
  var seen = 0
  while i < 3 {
    const s = \"api\"
    const r = take(s, stat { service: s, requests: i }, s)
    seen += r
    i += 1
  }
  println(\"seen ${seen}\")
  seen
}
";

#[test]
fn three_positions_answer_every_pass_and_drain() {
    acceptance(
        "two_position_three",
        &format!("{PRELUDE}{THREE}"),
        Value::I64(6),
        b"seen 6\n",
    );
}

/// The loop-carried const: bound OUTSIDE the loop, read two positions per
/// pass — the same object crosses every back edge and dies past the loop,
/// once.
const CARRIED: &str = "
struct stat { service: string
  requests: int }

fn take(msg: string, st: stat) -> int {
  st.requests + 1
}

fn main() -> int {
  const s = \"api\"
  var i = 0
  var seen = 0
  while i < 3 {
    const r = take(s, stat { service: s, requests: i })
    seen += r
    i += 1
  }
  println(\"kept ${seen} ${s}\")
  seen
}
";

#[test]
fn a_loop_carried_const_reads_two_positions_per_pass_and_drains() {
    acceptance(
        "two_position_carried",
        &format!("{PRELUDE}{CARRIED}"),
        Value::I64(6),
        b"kept 6 api\n",
    );
}

/// The deinit-claim face: the struct argument carries a deinit hook over
/// the shared word, the claim rides the staging (never the bare alias),
/// and the hook fires once per pass at the guard's own scope end.
const CLAIM: &str = "
struct guard: ~Copyable {
  word: string
  deinit { println(\"gone ${self.word}\") }
}

fn take(msg: string, g: guard) -> int {
  0
}

fn main() -> int {
  var i = 0
  var seen = 0
  while i < 2 {
    const s = \"api\"
    const g = guard { word: s }
    seen += take(s, g)
    i += 1
  }
  println(\"seen ${seen}\")
  seen
}
";

#[test]
fn a_deinit_claim_rides_the_struct_position_and_fires_once_per_pass() {
    acceptance(
        "two_position_claim",
        &format!("{PRELUDE}{CLAIM}"),
        Value::I64(0),
        b"gone api\ngone api\nseen 0\n",
    );
}
