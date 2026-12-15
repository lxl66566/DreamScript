//! The `--tier2` flag through the `ds` binary: the run surfaces' host
//! opt-in arms the tier-2 install ask. The rows are answer-shaped,
//! never timing-shaped — the compiled dispatch answers exactly the
//! tier-1 answer (the one-way tier pins beside ds-vm's tier suite own
//! that contract), so every row runs on every host: the verified
//! stencil target (x86-64 Linux) installs the kernel's compiled pages
//! for real, every other host exercises the accepted-and-inert face,
//! the writer's empty table compiling nothing. The default-off face is
//! the same row without the flag: byte-identical streams and status.

use std::{
    env, fs,
    io::Write as _,
    path::PathBuf,
    process::{Command, Stdio},
};

mod support;

use ds_corpus_path as corpus_path;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", support::guarded_dir("ds-cli-tier2-cache-"));
    command
}

/// The scalar kernel: the loops-arith shape at a suite-sized round
/// count — var mutation, wrapping mul/add/mod, a parity branch, a plain
/// back edge, one println. The covered subset the whole-module tier
/// door compiles; `ds run` on the armed VM installs its pages on the
/// verified stencil target.
fn kernel(tag: &str) -> PathBuf {
    let dir = support::guarded_dir(&format!("ds-cli-tier2-{tag}-"));
    let path = dir.join("kern.ds");
    let source = concat!(
        "fn main() -> () {\n",
        "  var x: int = 1\n",
        "  var acc: int = 0\n",
        "  var i: int = 0\n",
        "  while i < 100000 {\n",
        "    x = (x * 48271) % 2147483647\n",
        "    if x % 2 == 0 {\n",
        "      acc += x % 97\n",
        "    } else {\n",
        "      acc += x % 89\n",
        "    }\n",
        "    i += 1\n",
        "  }\n",
        "  println(\"result: ${acc}\")\n",
        "}\n",
    );
    fs::write(&path, source).expect("the kernel script writes");
    path
}

/// Runs one spawn to completion: (status, stdout, stderr).
fn out(command: &mut Command) -> (bool, String, String) {
    let produced = command.output().expect("the binary runs");
    (
        produced.status.success(),
        String::from_utf8_lossy(&produced.stdout).into_owned(),
        String::from_utf8_lossy(&produced.stderr).into_owned(),
    )
}

/// `ds run --tier2` answers the kernel through the armed run path.
#[test]
fn run_under_the_flag_answers_the_kernel() {
    let path = kernel("run");
    let (ok, stdout, stderr) = out(ds().arg("run").arg(&path).arg("--tier2").arg("--no-cache"));
    assert!(ok, "the armed run completes: {stderr}");
    assert_eq!(stdout, "result: 4589980\n");
}

/// The two switch states carry identical bytes: the flag changes
/// nothing the streams or the status answer (the switch-off identity,
/// and the accepted-and-inert face on a host without stencils).
#[test]
fn the_switch_states_answer_identically() {
    let path = kernel("ab");
    let off = out(ds().arg("run").arg(&path).arg("--no-cache"));
    let on = out(ds().arg("run").arg(&path).arg("--tier2").arg("--no-cache"));
    assert_eq!(off, on, "the flag changes no observable byte");
}

/// The test runner accepts the ask and forwards it to the per-test
/// re-entry: the re-entry parses its own command line, so a passing
/// suite proves the forwarded spelling the re-entry's surface accepts.
#[test]
fn the_test_runner_carries_the_ask() {
    let base = support::guarded_dir("ds-cli-tier2-pkg-");
    let root = base.join("app");
    fs::create_dir_all(root.join("tests")).expect("the package tree creates");
    fs::write(
        root.join("ds.pkg"),
        "name = \"tier2_app\"\nversion = \"0.1.0\"\n",
    )
    .expect("the manifest writes");
    fs::write(root.join("lib.ds"), "pub fn seven() -> int {\n  7\n}\n").expect("the member writes");
    fs::write(
        root.join("tests").join("pass.ds"),
        "fn main() -> () {\n  if seven() != 7 {\n    die(\"seven drifted\")\n  }\n}\n",
    )
    .expect("the test writes");
    let (ok, stdout, stderr) = out(ds().arg("test").arg(&root).arg("--tier2"));
    assert!(ok, "the armed suite passes: {stdout} {stderr}");
    assert!(
        stdout.contains("pass.ds"),
        "the suite names the test: {stdout}"
    );
}

/// The REPL accepts the ask: one piped session installs and answers
/// under the armed VM.
#[test]
fn repl_accepts_the_ask() {
    let mut child = ds()
        .arg("repl")
        .arg("--tier2")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary spawns");
    child
        .stdin
        .take()
        .expect("the session pipe opens")
        .write_all(b"1 + 2\n:quit\n")
        .expect("the session feeds");
    let produced = child.wait_with_output().expect("the session drains");
    assert!(produced.status.success(), "the armed session ends clean");
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(
        stdout.contains('3'),
        "the session answers the sum: {stdout}"
    );
}

/// `ds dev` accepts the ask: the one-shot drive (no `--hot`) runs the
/// entry once under the armed VM and exits with its answer echo. The
/// script stays loop-free: this row pins the ask's acceptance, not the
/// dev drive's shapes — the dev suites own those.
#[test]
fn dev_accepts_the_ask() {
    let dir = support::guarded_dir("ds-cli-tier2-dev-");
    let path = dir.join("flat.ds");
    let source = concat!(
        "fn main() -> () {\n",
        "  var s: int = 0\n",
        "  s += 6\n",
        "  s *= 7\n",
        "  println(\"seven: ${s}\")\n",
        "}\n",
    );
    fs::write(&path, source).expect("the flat script writes");
    let (ok, stdout, stderr) = out(ds().arg("dev").arg(&path).arg("--tier2"));
    assert!(ok, "the armed one-shot drive completes: {stderr}");
    assert_eq!(stdout, "seven: 42\n()\n");
}

/// The span-answer seam's differential rows: a compiled callee whose
/// answer is a whole union span crosses the plain-call seam, the words
/// decoding by the facts row's packed kinds. The shapes once panicked at
/// the seam's decode (the facts lying about the callee's overlay), so
/// both rows pin the tier-1 answer byte-identically under the flag.
///
/// The first row's union answer rides a callee whose own outgoing
/// staging is narrower than the span (the leaf stages no wide call), and
/// the second's callee stages callable words into the same overlay
/// positions the answer decodes at — the two faces of the old lie.
fn span_seam_row(tag: &str, source: &str) {
    let dir = support::guarded_dir(&format!("ds-cli-tier2-span-{tag}-"));
    let path = dir.join("span.ds");
    fs::write(&path, source).expect("the span script writes");
    let off = out(ds().arg("run").arg(&path).arg("--no-cache"));
    let on = out(ds().arg("run").arg(&path).arg("--tier2").arg("--no-cache"));
    assert_eq!(off, on, "the span seam changes no observable byte");
}

#[test]
fn the_wide_union_answer_crosses_the_span_seam() {
    span_seam_row(
        "wide",
        concat!(
            "fn wrapped(n: int) -> int | box_err {\n",
            "  if n >= 0 {\n",
            "    n\n",
            "  } else {\n",
            "    box_err.of(utf8_err, \"negative input\")\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const b = box[int](3)\n",
            "  const boxed = wrapped(-1)\n",
            "  if boxed is box_err {\n",
            "    println(\"boxed ${boxed.msg}\")\n",
            "  }\n",
            "  0\n",
            "}\n",
        ),
    );
}

#[test]
fn the_union_answer_over_callable_staging_crosses_the_span_seam() {
    span_seam_row(
        "callable",
        concat!(
            "fn inc(x: int) -> int {\n",
            "  x + 1\n",
            "}\n",
            "\n",
            "fn apply6(f: fn(int) -> int, a: int, b: int, c: int, d: int, e: int) -> int {\n",
            "  f(a + b + c + d + e)\n",
            "}\n",
            "\n",
            "fn pick(n: int) -> int | box_err {\n",
            "  const t = apply6(inc, n, 1, 2, 3, 4)\n",
            "  if t >= 0 {\n",
            "    t\n",
            "  } else {\n",
            "    box_err.of(utf8_err, \"negative input\")\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const b = box[int](3)\n",
            "  const got = pick(40)\n",
            "  if got is box_err {\n",
            "    println(\"err\")\n",
            "  }\n",
            "  println(\"done ${got} ${b.unbox()}\")\n",
            "  0\n",
            "}\n",
        ),
    );
}

/// The root boundary's span-answer face: a main whose answer is a span
/// (the tuple) whose page flips under the flag rode the page and then
/// fell through to the interpreted dispatch — the body executed twice.
/// The root door now reads the facts row's answer width before anything
/// stages or runs and answers the interpreted dispatch, so the side
/// effect fires once and both tiers answer tier 1's bytes.
#[test]
fn the_span_answer_main_runs_once_on_both_tiers() {
    let dir = support::guarded_dir("ds-cli-tier2-span-root-");
    let path = dir.join("span_main.ds");
    fs::write(
        &path,
        concat!(
            "fn main() -> (int, int) {\n",
            "  println(\"once\")\n",
            "  (7, 8)\n",
            "}\n",
        ),
    )
    .expect("the span main writes");
    let off = out(ds().arg("run").arg(&path).arg("--no-cache"));
    let on = out(ds().arg("run").arg(&path).arg("--tier2").arg("--no-cache"));
    assert_eq!(
        on, off,
        "the span-answer main answers tier 1's bytes on both tiers"
    );
    assert_eq!(
        off.1.matches("once").count(),
        1,
        "one execution: the side effect fired exactly once"
    );
}

/// The real-corpus legs: the corpus items the span seam's facts once
/// killed — the box surface (the error-union answer over a narrow
/// callee overlay) and the string view surface (the answer over raw
/// staging windows) — answer their tier-1 bytes under the flag. The
/// corpus gate owns the full pinning; these legs keep the seam honest
/// beside the tier suite.
#[test]
fn the_corpus_span_seam_items_answer_identically() {
    for name in ["box_surface.ds", "string_view_surface.ds"] {
        let path = corpus_path::file(name);
        let off = out(ds().arg("run").arg(&path).arg("--no-cache"));
        let on = out(ds().arg("run").arg(&path).arg("--tier2").arg("--no-cache"));
        assert_eq!(off, on, "{name}: the span seam changes no observable byte");
    }
}
