//! The 256-slot frame budget refuses as a spanned DS4032: a body whose
//! frame crosses the ceiling names the binding whose allocation crossed
//! it, the budget line decomposing the frame's body and staging areas,
//! while `ds check` stays clean (the ceiling is a lowering fact, the
//! checker's own passes accept the source). A hand-written body still
//! crosses the ceiling the same way — the derive walks split before it
//! comes to that (the walk-split threshold probe replays the exact row
//! builder over a throwaway ledger), so the seven-field mixed record
//! that once refused now derives, decodes through its per-field
//! helpers, and round-trips; its positive pin rides the split-walk
//! fixture's suite (`derive_split_walk`).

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

/// The derive path shares the seam the hand-written body crosses — but
/// the codec walks split first: the seven-field mixed record whose
/// single decode body once needed 257 slots and refused now crosses
/// the walk-split threshold instead, so the same source runs and its
/// `ds check` still stays clean (the split decision reads the
/// expansion's own row probe, before any lowering fact exists).
#[test]
fn a_seven_field_from_json_derive_splits_instead_of_crossing_the_ceiling() {
    let source = concat!(
        "#[derive(from_json)]\n",
        "struct inner { a: int }\n",
        "#[derive(from_json)]\n",
        "struct outer {\n",
        "  i: inner,\n",
        "  kind: string,\n",
        "  port: int,\n",
        "  xs: list[int],\n",
        "  grid: list[list[int]],\n",
        "  cols: list[list[int]],\n",
        "  rows: list[int]?,\n",
        "}\n",
        "fn main() -> int { 0 }\n",
    );
    let file = script("derive", source);
    // The ceiling is a lowering fact: the checker's passes accept the
    // source whole either way.
    let check = ds()
        .args(["check", file.to_str().expect("script path is UTF-8")])
        .output()
        .expect("the binary runs");
    assert_eq!(
        check.status.code(),
        Some(0),
        "the seven-field derive checks clean: {}",
        text(&check.stderr)
    );
    let out = run(&file);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the split decode walk no longer refuses: {}",
        text(&out.stderr)
    );
}

/// The flat decode family the per-field entry once crossed (its entry
/// staged one union binder and one chain check per field, crossing
/// past thirty fields): the grouped entry hands each consecutive field
/// group to its own helper, and the same source runs over the real
/// ambient with `ds check` clean. The walk's member-path composition
/// prices about one priced row a field beside the entry's first-group
/// failure transfer, so the family re-seats from thirty-two to thirty
/// fields (the crossing moved from about thirty-eight to about
/// thirty-one).
#[test]
fn a_thirty_field_from_json_derive_groups_instead_of_crossing() {
    let fields = (0..30)
        .map(|i| format!("f{i}: int"))
        .collect::<Vec<_>>()
        .join(", ");
    let source =
        format!("#[derive(from_json)]\nstruct wide {{ {fields} }}\nfn main() -> int {{ 0 }}\n");
    let file = script("flat-derive", &source);
    let check = ds()
        .args(["check", file.to_str().expect("script path is UTF-8")])
        .output()
        .expect("the binary runs");
    assert_eq!(
        check.status.code(),
        Some(0),
        "the thirty-field derive checks clean: {}",
        text(&check.stderr)
    );
    let out = run(&file);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the grouped flat decode no longer crosses the ceiling: {}",
        text(&out.stderr)
    );
}

/// The optional-list decode family the per-field entry once crossed
/// (each typed `?` binder and its propagation exit costing about
/// thirty-four slots, crossing past eight): the grouped entry carries
/// each field as the presence flag beside its plain value in the
/// group's tuple, folding the pair back at the construction.
#[test]
fn an_eight_optional_list_field_from_json_derive_groups_instead_of_crossing() {
    let fields = (0..8)
        .map(|i| format!("r{i}: list[int]?"))
        .collect::<Vec<_>>()
        .join(", ");
    let source =
        format!("#[derive(from_json)]\nstruct wide {{ {fields} }}\nfn main() -> int {{ 0 }}\n");
    let file = script("soft-derive", &source);
    let check = ds()
        .args(["check", file.to_str().expect("script path is UTF-8")])
        .output()
        .expect("the binary runs");
    assert_eq!(
        check.status.code(),
        Some(0),
        "the eight-optional-list derive checks clean: {}",
        text(&check.stderr)
    );
    let out = run(&file);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the grouped optional-list decode no longer crosses the ceiling: {}",
        text(&out.stderr)
    );
}
