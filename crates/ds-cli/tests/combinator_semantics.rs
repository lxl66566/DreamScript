//! The lambda-taking combinators' semantics end to end through the
//! `ds` binary: the differential corpus runs the same bodies at
//! `xs.map(f)`/`xs.filter(f)` through both spellings — a literal lambda
//! and the identical body pre-bound to a named fn value passed
//! indirectly — requiring byte-identical stdout. The edge cases pin
//! real behavior: the empty list,
//! multi-word strides, moved-var captures, the trap door with frames
//! kept, the frozen count under body appends, and the iterated-binding
//! mut-window refusal standing unchanged. The deinit legs pin the
//! answer-claim boundary: a deinit-carrying combinator answer refuses
//! at the hosted call site under both spellings, the fold accumulator
//! refuses at its callable seam, and a direct call through a lambda
//! value keeps the exactly-once fire.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

/// The shared `~Copyable` witness behind the deinit legs: every probe
/// names its own copy, so each refusal and each golden stays
/// self-contained.
const MARKED_DECL: &str = r#"struct marked: ~Copyable {
  n: int
  deinit { println("deinit ${self.n}") }
}

"#;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", test_cache());
    command
}

/// A private per-thread script-cache root: spawned runs never read or
/// write a real user cache directory, and the thread's exit removes it.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-test-cache-")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(command: &mut Command) -> Output {
    command.output().expect("the binary runs")
}

/// A probe source with the shared `marked` witness prefixed, written
/// into the given directory.
fn write_probe(dir: &Path, name: &str, body: &str) -> PathBuf {
    let probe = dir.join(name);
    fs::write(&probe, format!("{MARKED_DECL}{body}")).expect("the probe writes");
    probe
}

/// The differential acceptance: the literal-lambda spelling and the
/// named-fn spelling of the same program answer byte-identical stdout —
/// element outputs, tail position, and chained sites included.
#[test]
fn literal_and_named_spellings_answer_identically() {
    let literal = run(ds()
        .arg("run")
        .arg(fixture("combinator_semantics_literal.ds")));
    let named = run(ds()
        .arg("run")
        .arg(fixture("combinator_semantics_named.ds")));
    assert!(
        literal.status.success() && named.status.success(),
        "both spellings run clean: {literal:?} {named:?}"
    );
    let literal_out = String::from_utf8_lossy(&literal.stdout);
    let named_out = String::from_utf8_lossy(&named.stdout);
    assert_eq!(literal_out, named_out, "the spellings agree byte for byte");
    assert_eq!(
        literal_out,
        concat!(
            "map 4 2 8\n",
            "fil 2 2 4\n",
            "empty 0\n",
            "emptyf 0\n",
            "pts 2 (2,1) (4,3)\n",
            "wide 1 (3,4)\n",
            "str 2 alpha! be!\n",
            "tail 20\n",
            "chain 4 6 15\n",
        ),
        "the golden stdout: both strides and the empty lists"
    );
}

/// The capturing spellings agree: a capturing literal lambda and the
/// same body pre-bound to a closure variable answer identical outputs
/// over scalar and Ref elements.
#[test]
fn capturing_spellings_answer_identically() {
    let out = run(ds()
        .arg("run")
        .arg(fixture("combinator_semantics_capture.ds")));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "lit 3 11 13\n",
            "litf 2 2\n",
            "lits 3 n1! n3!\n",
            "nat 3 11 13\n",
            "natf 2 2\n",
            "nats 3 n1! n3!\n",
        ),
        "the capture pair's golden stdout"
    );
}

/// The frozen iteration count: the lambda captures the receiver binding
/// itself (the receiver evaluates before the capture moves it) and
/// appends through the closure — the loop stays bounded by the entry
/// count, the appended elements never visited.
#[test]
fn the_frozen_count_keeps_body_appends_invisible() {
    let out = run(ds().arg("run").arg(fixture("combinator_frozen_count.ds")));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "kept 4\n",
        "four elements visited, the body's appends invisible"
    );
}

/// The trap propagates out of the combinator with the frames kept:
/// both spellings end through the ordinary trap door with the same exit
/// code and the same trap line (the backtraces legitimately name
/// different callee frames).
#[test]
fn a_trapping_body_propagates_through_both_spellings() {
    let literal = run(ds().arg("run").arg(fixture("combinator_trap_literal.ds")));
    let named = run(ds().arg("run").arg(fixture("combinator_trap_named.ds")));
    assert_eq!(literal.status.code(), Some(1), "the fused route traps");
    assert_eq!(named.status.code(), Some(1), "the hosted route traps");
    let literal_err = String::from_utf8_lossy(&literal.stderr);
    let named_err = String::from_utf8_lossy(&named.stderr);
    assert!(
        literal_err.starts_with("trap: integer overflow"),
        "the fused trap line: {literal_err}"
    );
    assert!(
        named_err.starts_with("trap: integer overflow"),
        "the hosted trap line: {named_err}"
    );
    assert!(
        literal_err.contains("main$"),
        "the literal backtrace keeps the lambda frame: {literal_err}"
    );
    assert!(
        named_err.contains("big"),
        "the named backtrace keeps the named frame: {named_err}"
    );
}

/// The iterated binding's mut-window refusal stands: a for body
/// mutating its own iterable keeps the DS3007 gate, whatever the
/// combinator lowering does beside it.
#[test]
fn the_iterated_binding_mut_window_refusal_stands() {
    let dir = env::temp_dir().join(format!("fused-ds3007-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("the temp dir creates");
    let probe = dir.join("frozen_iter.ds");
    fs::write(
        &probe,
        "fn main() -> int {\n  var xs = [1, 2, 3]\n  for x in xs {\n    xs.push(0)\n  }\n  0\n}\n",
    )
    .expect("the probe writes");
    let out = run(ds().arg("run").arg(&probe));
    let _ = fs::remove_file(&probe);
    let _ = fs::remove_dir(&dir);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.contains("froze at loop entry"),
        "the iterated binding refuses its mut window: {err}"
    );
}

/// The deinit-carrying combinator answer refuses at the call site: a
/// hosted generic call crosses the callable's answer per element with
/// no claim over the result collection's edge retention, so both
/// spellings — the literal lambda and the named fn value — refuse
/// (DS4009) instead of leaking the hook, over one element and many.
#[test]
fn deinit_carrying_combinator_answers_refuse_both_spellings() {
    let dir = env::temp_dir().join(format!("claim-combinator-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("the temp dir creates");
    let bodies = [
        (
            "map_lambda.ds",
            concat!(
                "fn main() -> int {\n",
                "  const xs = [1, 2]\n",
                "  const ys = xs.map((x: int) => marked { n: x })\n",
                "  println(\"mapped ${ys.len()}\")\n",
                "  0\n",
                "}\n",
            ),
        ),
        (
            "map_lambda_wide.ds",
            concat!(
                "fn main() -> int {\n",
                "  const xs = [1, 2, 3]\n",
                "  const ys = xs.map((x: int) => marked { n: x })\n",
                "  println(\"mapped ${ys.len()}\")\n",
                "  0\n",
                "}\n",
            ),
        ),
        (
            "map_named.ds",
            concat!(
                "fn mk(x: int) -> marked {\n",
                "  marked { n: x }\n",
                "}\n\n",
                "fn main() -> int {\n",
                "  const xs = [1, 2]\n",
                "  const ys = xs.map(mk)\n",
                "  println(\"mapped ${ys.len()}\")\n",
                "  0\n",
                "}\n",
            ),
        ),
        (
            "map_named_wide.ds",
            concat!(
                "fn mk(x: int) -> marked {\n",
                "  marked { n: x }\n",
                "}\n\n",
                "fn main() -> int {\n",
                "  const xs = [1, 2, 3]\n",
                "  const ys = xs.map(mk)\n",
                "  println(\"mapped ${ys.len()}\")\n",
                "  0\n",
                "}\n",
            ),
        ),
    ];
    for (name, body) in bodies {
        let probe = write_probe(&dir, name, body);
        let out = run(ds().arg("run").arg(&probe));
        let _ = fs::remove_file(&probe);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success()
                && err.contains("DS4009")
                && err.contains("deinit-carrying combinator answer"),
            "{name} refuses its deinit-carrying answer: {err}"
        );
        assert!(
            out.stdout.is_empty(),
            "{name} answers nothing before the refusal"
        );
    }
    let _ = fs::remove_dir(&dir);
}

/// A direct call through a lambda value keeps the ordinary claim
/// contract: the answer's binding registers the claim and the scope
/// end fires the deinit exactly once — the refusal above owns the
/// hosted combinator seam alone.
#[test]
fn a_direct_call_through_a_lambda_value_fires_its_deinit_once() {
    let dir = env::temp_dir().join(format!("claim-direct-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("the temp dir creates");
    let probe = write_probe(
        &dir,
        "direct_call.ds",
        concat!(
            "fn main() -> int {\n",
            "  const g = (x: int) => marked { n: x }\n",
            "  const v = g(5)\n",
            "  println(\"direct ${v.n}\")\n",
            "  0\n",
            "}\n",
        ),
    );
    let out = run(ds().arg("run").arg(&probe));
    let _ = fs::remove_file(&probe);
    let _ = fs::remove_dir(&dir);
    assert!(out.status.success(), "the direct call runs clean: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "direct 5\ndeinit 5\n",
        "the answer's deinit fires once at the scope end"
    );
}

/// A deinit-carrying accumulator cannot thread a callable seam either:
/// the fn type erases the parameter mode, so the fold's step callable
/// refuses the accumulator's claim before any loop could leak it —
/// the combinator answers and the accumulators refuse together.
#[test]
fn a_deinit_carrying_fold_accumulator_refuses() {
    let dir = env::temp_dir().join(format!("claim-fold-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("the temp dir creates");
    let probe = write_probe(
        &dir,
        "fold_acc.ds",
        concat!(
            "fn main() -> int {\n",
            "  const xs = [1, 2, 3]\n",
            "  const total = xs.fold(marked { n: 0 }, (a: marked, x: int) => marked { n: a.n + x \
             })\n",
            "  println(\"folded ${total.n}\")\n",
            "  0\n",
            "}\n",
        ),
    );
    let out = run(ds().arg("run").arg(&probe));
    let _ = fs::remove_file(&probe);
    let _ = fs::remove_dir(&dir);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.contains("DS4009") && err.contains("deinit-carrying"),
        "the deinit-carrying accumulator refuses at the callable seam: {err}"
    );
}
