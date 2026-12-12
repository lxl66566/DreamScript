//! The trap report's frame bound end to end through the `ds` binary:
//! a deep-recursion trap renders the innermost and outermost frame
//! windows with one elision line naming the omitted count, so the
//! report stays bounded no matter how deep the stack grew, and a
//! shallow trap still names every frame with no marker.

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
/// write a real user cache directory.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-backtrace-cache-")
}

fn run(args: &[&str]) -> Output {
    ds().args(args).output().expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Writes one manifest-free script under a fresh temp dir and answers
/// the file's path.
fn script(tag: &str, source: &str) -> PathBuf {
    let dir = support::guarded_dir(&format!("ds-cli-backtrace-{tag}-"));
    let file = dir.join("app.ds");
    fs::write(&file, source).expect("the script writes");
    file
}

/// The frame lines a backtrace renders: one per kept frame, indented
/// two spaces; the elision marker line starts with the dots and is no
/// frame.
fn frame_lines(err: &str) -> usize {
    err.lines()
        .filter(|line| line.starts_with("  ") && !line.starts_with("  ..."))
        .count()
}

/// The stated elided count in the report, if any.
fn elided_count(err: &str) -> Option<u64> {
    let marker = err.find("(+")?;
    let rest = &err[marker + 2..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// A deep-recursion trap renders a bounded report: the two frame
/// windows plus one elision line whose stated count covers the rest,
/// however deep the stack grew.
#[test]
fn a_deep_overflow_renders_a_bounded_backtrace() {
    let file = script(
        "deep",
        "fn down(n: int) -> int {\n    if n == 0 { 0 } else { down(n - 1) + 1 }\n}\n\nfn main() \
         -> int {\n    down(1000000)\n}\n",
    );
    let output = run(&["run", file.to_str().expect("the path is UTF-8")]);
    let err = text(&output.stderr);
    assert!(!output.status.success(), "the overflow exits nonzero");
    assert!(err.contains("trap: stack overflow"), "stderr: {err}");
    assert!(
        err.contains("backtrace (innermost first):"),
        "the frames report: {err}"
    );
    let rendered = frame_lines(&err);
    assert_eq!(
        rendered, 24,
        "the innermost and outermost windows only: {err}"
    );
    let omitted = elided_count(&err).expect("the elision line states its count");
    assert!(
        omitted > 100_000,
        "the stated count covers the recursion's frames: {omitted} in {err}"
    );
    assert!(
        err.lines().count() < 100,
        "the whole report stays bounded: {} lines",
        err.lines().count()
    );
}

/// A shallow trap renders every frame with no elision line. The call
/// site adds a word so the frame chain is no tail chain: a tail call
/// would fold `main` into `inner` and report one frame with a tail
/// elision count.
#[test]
fn a_shallow_trap_names_every_frame() {
    let file = script(
        "shallow",
        "fn inner(x: int) -> int {\n    x + 1\n}\n\nfn main() -> int {\n    \
         inner(9223372036854775807) + 0\n}\n",
    );
    let output = run(&["run", file.to_str().expect("the path is UTF-8")]);
    let err = text(&output.stderr);
    assert!(!output.status.success(), "the overflow exits nonzero");
    assert!(err.contains("trap: integer overflow"), "stderr: {err}");
    assert!(err.contains("backtrace (innermost first):"), "{err}");
    assert_eq!(frame_lines(&err), 2, "every frame renders: {err}");
    assert!(
        !err.contains("frames elided"),
        "a short backtrace names no elision: {err}"
    );
}
