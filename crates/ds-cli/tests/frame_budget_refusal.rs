//! The 256-slot frame budget refuses as a spanned DS4032: a body whose
//! frame crosses the ceiling names the binding whose allocation crossed
//! it, the budget line decomposing the frame's body and staging areas,
//! while `ds check` stays clean (the ceiling is a lowering fact, the
//! checker's own passes accept the source). The from_json derive's
//! synthesized decode member rides the same seam: a seven-field record
//! whose decode walk crosses the ceiling refuses under the same code at
//! the crossing field's span.

use std::{
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env(
        "DS_CACHE",
        support::shared_dir("ds-cli-frame-budget-cache-"),
    );
    command
}

/// Writes one script under a guarded temp dir and answers its path.
fn script(tag: &str, text: &str) -> PathBuf {
    let dir = support::guarded_dir(&format!("ds-cli-frame-budget-{tag}-"));
    let file = dir.join("probe.ds");
    fs::write(&file, text).expect("the script writes");
    file
}

fn run(file: &Path) -> Output {
    ds().args(["run", file.to_str().expect("script path is UTF-8")])
        .output()
        .expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `fn wide() -> int` binding 258 int constants then answering the
/// first: each binding costs one frame slot, so the 258th binding's
/// allocation is the one that crosses the 256-slot ceiling.
fn wide_source() -> String {
    let mut src = String::from("fn wide() -> int {\n");
    for i in 0..258 {
        let _ = writeln!(src, "  const a{i:03} = {i}");
    }
    src.push_str("  a000\n}\nfn main() -> int { wide() }\n");
    src
}

#[test]
fn a_frame_past_the_ceiling_refuses_spanned_with_the_budget() {
    let file = script("wide", &wide_source());
    // The ceiling is a lowering fact: the checker's passes accept the
    // source whole.
    let check = ds()
        .args(["check", file.to_str().expect("script path is UTF-8")])
        .output()
        .expect("the binary runs");
    assert_eq!(
        check.status.code(),
        Some(0),
        "the wide probe checks clean: {}",
        text(&check.stderr)
    );
    let out = run(&file);
    assert_eq!(out.status.code(), Some(1), "the refusal exits 1");
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("error[DS4032]"),
        "the refusal carries its registered code:\n{stderr}"
    );
    assert!(
        stderr.contains(
            "the frame of `wide` needs 257 slots against the 256-slot cap (257 body + 0 staging)"
        ) && stderr.contains("split the body into helpers"),
        "the budget line reports the need, the ceiling and the areas:\n{stderr}"
    );
    assert!(
        stderr.contains("probe.ds:258:16") && stderr.contains("const a256 = 256"),
        "the span names the binding whose allocation crossed the cap:\n{stderr}"
    );
}

/// The derive path shares the seam: the synthesized `outer#from_json`
/// decode member's walk crosses the ceiling on the seventh field's
/// container readers and refuses under the same DS4032 at the crossing
/// field's own span.
#[test]
fn a_seven_field_from_json_derive_past_the_ceiling_refuses_the_same_way() {
    let source = concat!(
        "#[derive(from_json)]\n",
        "struct inner { a: int }\n",
        "#[derive(from_json)]\n",
        "struct outer {\n",
        "  i: inner,\n",
        "  kind: string,\n",
        "  port: int?,\n",
        "  xs: list[int],\n",
        "  grid: list[list[int]],\n",
        "  cols: list[list[int]],\n",
        "  rows: list[int]?,\n",
        "}\n",
        "fn main() -> int { 0 }\n",
    );
    let out = run(&script("derive", source));
    assert_eq!(out.status.code(), Some(1), "the derive refusal exits 1");
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("error[DS4032]"),
        "the derive refusal carries the same registered code:\n{stderr}"
    );
    assert!(
        stderr.contains("the frame of `outer#from_json` needs")
            && stderr.contains("against the 256-slot cap"),
        "the synthesized decode member's budget line:\n{stderr}"
    );
    assert!(
        stderr.contains("grid: list[list[int]]"),
        "the span names the crossing field:\n{stderr}"
    );
}
