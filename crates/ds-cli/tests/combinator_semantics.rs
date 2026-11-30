//! The lambda-taking combinators' semantics end to end through the
//! `ds` binary: the differential corpus runs the same bodies at
//! `xs.map(f)`/`xs.filter(f)` through both spellings — a literal lambda
//! and the identical body pre-bound to a named fn value passed
//! indirectly — requiring byte-identical stdout. The edge cases pin
//! real behavior: the empty list,
//! multi-word strides, moved-var captures, the trap door with frames
//! kept, the frozen count under body appends, and the iterated-binding
//! mut-window refusal standing unchanged.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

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
