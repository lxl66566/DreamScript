//! The `@std` pooled pair's surface return through the `ds` binary:
//! `par_map`/`par_reduce` answer on the plain host (the sequential
//! interlock drive every CLI keeps by default), the `--par` flag pools
//! the map's children on the fork pool's workers (the overlap witness
//! at the CLI level), the observable bytes never move, and a capture
//! whose type crosses a fiber boundary refuses at check time naming
//! the surface spelling.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", test_cache());
    command.env_remove("DS_REGISTRY");
    command
}

/// A private per-thread script-cache root: spawned runs never read or
/// write a real user cache directory.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-par-surface-cache-")
}

/// Writes one script under a guarded temp dir and answers its path.
fn script(tag: &str, text: &str) -> PathBuf {
    let dir = support::guarded_dir(&format!("ds-cli-par-surface-{tag}-"));
    let file = dir.join("probe.ds");
    fs::write(&file, text).expect("the script writes");
    file
}

fn run(file: &Path, extra: &[&str]) -> Output {
    ds().arg("run")
        .arg(file.to_str().expect("script path is UTF-8"))
        .args(extra)
        .output()
        .expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The pair's surface answers: the map and the fold over the scalar and
/// string shapes, the empty-input edges answering their units, the
/// whole run replaying byte-identically across runs.
const PAIR_SOURCE: &str = concat!(
    "fn main() -> () {\n",
    "  const xs = [1, 2, 3, 4, 5, 6, 7, 8]\n",
    "  const doubled = xs.par_map((x: int) => x * 2)\n",
    "  println(\"${doubled.len()} ${xs.par_reduce(0, (a: int, b: int) => a + b)}\")\n",
    "  println(\"${doubled.fold(0, (acc: int, x: int) => acc + x)}\")\n",
    "  const empty = list[int]()\n",
    "  println(\"${empty.par_map((x: int) => x).len()} ",
    "${empty.par_reduce(9, (a: int, b: int) => a + b)}\")\n",
    "  const ss = [\"a\", \"b\", \"c\"]\n",
    "  println(\"${ss.par_reduce(\"\", (acc: string, s: string) => acc.concat(s))}\")\n",
    "  println(\"ok\")\n",
    "}\n",
);

/// `8 36`, `72`, `0 9`, `abc`, `ok`: the answers the drives agree on.
const PAIR_ANSWERS: &str = "8 36\n72\n0 9\nabc\nok\n";

#[test]
fn the_paired_surfaces_answer_the_sequential_drive() {
    let out = run(&script("pair", PAIR_SOURCE), &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), PAIR_ANSWERS);
    // the warm-cache replay answers byte-identically
    let again = run(&script("pair", PAIR_SOURCE), &[]);
    assert_eq!(text(&again.stdout), PAIR_ANSWERS);
}

#[test]
fn the_par_flag_answers_the_same_bytes() {
    // the pool changes scheduling, never the observable bytes: the
    // flagged run answers what the plain run answers
    let plain = run(&script("pair", PAIR_SOURCE), &[]);
    let flagged = run(&script("pair", PAIR_SOURCE), &["--par"]);
    assert_eq!(flagged.status.code(), Some(0), "{}", text(&flagged.stderr));
    assert_eq!(text(&plain.stdout), text(&flagged.stdout));
    assert_eq!(text(&flagged.stdout), PAIR_ANSWERS);
}

/// The spin bound: long enough that one element's wall separates an
/// overlapped map (about the single wall) from a sequential one (about
/// the double), well above scheduler noise, short enough that the
/// suite stays quick.
const SPIN_N: u64 = 3_000_000;

/// The `--par` ride's witness: one `par_map` child measured against the
/// monotonic clock, then two identical ones. stdout keeps the answers
/// (the deterministic bytes); stderr keeps the walls for the harness.
fn witness_source() -> String {
    format!(
        r#"fn spin(n: int) -> int {{
  var acc = 0
  var i = n
  while i > 0 {{
    acc = acc + i
    i = i - 1
  }}
  acc
}}

fn main() -> int {{
  const n = {SPIN_N}
  const t0 = mono()
  const one = [n].par_map((m: int) => spin(m))
  const t1 = mono()
  const two = [n, n].par_map((m: int) => spin(m))
  const t2 = mono()
  println("answers ${{one[0]}} ${{two[0]}} ${{two[1]}}")
  eprintln("single ${{t1 - t0}}")
  eprintln("batch ${{t2 - t1}}")
  0
}}
"#
    )
}

/// `single <nanos>` / `batch <nanos>` off the witness's stderr.
fn wall(stderr: &str, label: &str) -> u128 {
    for line in stderr.lines() {
        if let Some(rest) = line.strip_prefix(label) {
            return rest.trim().parse().expect("the wall parses");
        }
    }
    panic!("the {label} wall prints: {stderr}");
}

fn witness(flag: bool) -> (String, String) {
    let out = run(
        &script("witness", &witness_source()),
        if flag { &["--par"] } else { &[] },
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    (text(&out.stdout), text(&out.stderr))
}

#[test]
fn the_par_flag_rides_the_map_on_the_workers() {
    // The flag's ride is real: the two children's batch wall reads about
    // one element's wall, not the sequential double — the children ran
    // on the pool's workers. The plain run answers the sequential
    // shape: default off, the interlock drives both itself.
    let (plain_out, plain_err) = witness(false);
    let plain_single = wall(&plain_err, "single");
    let plain_batch = wall(&plain_err, "batch");
    assert!(
        plain_batch * 3 >= plain_single * 4,
        "the plain run drives the children sequentially: single {plain_single}, batch \
         {plain_batch}"
    );
    assert_eq!(
        plain_out,
        "answers 4500001500000 4500001500000 4500001500000\n"
    );

    let (flagged_out, flagged_err) = witness(true);
    let single = wall(&flagged_err, "single");
    let batch = wall(&flagged_err, "batch");
    assert!(
        batch * 3 < single * 5,
        "the batch overlaps on the pool's workers: single {single}, batch {batch}"
    );
    // the answers never move
    assert_eq!(flagged_out, plain_out);
}

/// The confined capture: a lambda capturing a shared cell feeds
/// `par_map`, and the checker refuses the site naming the surface
/// spelling — the capture block would stage the cell's word into every
/// child's frame, whatever drive runs it.
const CELL_CAPTURE_SOURCE: &str = concat!(
    "fn main() -> int {\n",
    "  const c = cell[int](5)\n",
    "  const xs = [1, 2]\n",
    "  const ys = xs.par_map((x: int) => x + c.get())\n",
    "  ys.len()\n",
    "}\n",
);

#[test]
fn a_confined_capture_refuses_at_the_surface() {
    // language legality: the refusal answers without the flag too
    let out = run(&script("capture", CELL_CAPTURE_SOURCE), &[]);
    assert_ne!(out.status.code(), Some(0), "the capture refuses");
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("DS2057"),
        "the refusal names DS2057:\n{stderr}"
    );
    assert!(
        stderr.contains("a capture of a `par_map` child carries a shared cell"),
        "the refusal names the capture seam on the surface spelling:\n{stderr}"
    );
    let flagged = run(&script("capture", CELL_CAPTURE_SOURCE), &["--par"]);
    assert_ne!(
        flagged.status.code(),
        Some(0),
        "the refusal never depended on the flag"
    );
}
