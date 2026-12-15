//! End-to-end `ds doc` through the binary: the checked-in reference and
//! error table are the dumper's own bytes, and a fixture pins the dump's
//! shape — fixed family order, sorted entries, comments attached, private
//! declarations out.

use std::{fs, process::Command};

mod support;

/// Runs `ds doc` with the arguments and answers its stdout.
fn ds_doc(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("doc")
        .args(args)
        .output()
        .expect("the ds binary builds with the test");
    assert!(
        output.status.success(),
        "ds doc {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The checked-in reference is the bare dumper's own output: the drift
/// pin that keeps `docs/en/reference.md` regenerating with the surface.
#[test]
fn the_reference_is_the_dumpers_own_bytes() {
    let dumped = ds_doc(&[]);
    let checked = fs::read_to_string("../../docs/en/reference.md")
        .expect("docs/en/reference.md is checked in");
    assert_eq!(
        dumped, checked,
        "docs/en/reference.md drifted from `ds doc`; regenerate it"
    );
}

/// The charter pin: the bare dump renders the language and @std sections
/// alone, never a CLI verb section — the verbs' documentation is the
/// binary's own help output, generated from the same command definitions
/// the binary dispatches on. A future section lands only by re-deciding
/// the charter and re-pinning here.
#[test]
fn the_reference_renders_the_language_sections_alone() {
    let dumped = ds_doc(&[]);
    let sections: Vec<&str> = dumped
        .lines()
        .filter(|line| line.starts_with("## "))
        .collect();
    assert_eq!(
        sections,
        ["## Language (ambient)", "## @std"],
        "the reference's section set is the charter: {sections:?}"
    );
}

/// The checked-in error table is `ds doc --errors`'s own output: the
/// generation pin against the diagnostic registry, so a registry change
/// without a regenerated table fails here.
#[test]
fn the_error_table_is_the_registrys_own_bytes() {
    let dumped = ds_doc(&["--errors"]);
    let checked =
        fs::read_to_string("../../docs/en/errors.md").expect("docs/en/errors.md is checked in");
    assert_eq!(
        dumped, checked,
        "docs/en/errors.md drifted from the registry; regenerate with `ds doc --errors`"
    );
}

/// The dumper is deterministic: two runs answer byte-identical output.
#[test]
fn two_runs_answer_identical_bytes() {
    assert_eq!(ds_doc(&[]), ds_doc(&[]), "no clock, no map order");
    assert_eq!(
        ds_doc(&["--errors"]),
        ds_doc(&["--errors"]),
        "no clock, no map order"
    );
}

/// A target beside `--errors` is a usage mistake, never a silent drop:
/// the table renders only when no surface was asked for beside it.
#[test]
fn errors_beside_a_target_refuses_at_the_usage_gate() {
    let dir = support::guarded_dir("ds-cli-doc-conflict-");
    let path = dir.join("fixture.ds");
    fs::write(&path, "pub fn one() -> int\n").expect("the fixture writes");
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("doc")
        .arg("--errors")
        .arg(&path)
        .output()
        .expect("the ds binary builds with the test");
    assert_eq!(
        output.status.code(),
        Some(2),
        "a usage refusal, never a dump"
    );
    assert_eq!(output.stdout, [] as [u8; 0], "stdout stays empty");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cannot be used with") && stderr.contains("--errors"),
        "the refusal names both arguments: {stderr}"
    );
}

/// A fixture enum pins the case doc slots: a bare and a tuple case's
/// `///` run renders under the case name alone (the parse layer gives
/// case names no slot, so the dumper recovers the run itself), a
/// one-line payloaded case's run renders under its case — not under
/// its first payload field, where the parse layer's member rule parks
/// it — and a multi-line payload keeps the field grain for the runs
/// that sit on the fields' own lines.
#[test]
fn a_fixture_pins_the_case_doc_slots() {
    let dir = support::guarded_dir("ds-cli-doc-fixture-");
    let path = dir.join("fixture.ds");
    fs::write(
        &path,
        concat!(
            "pub enum shape {\n",
            "  /// The unit square.\n",
            "  square\n",
            "  /// A pair of shapes.\n",
            "  pair (shape, shape)\n",
            "  /// The circle.\n",
            "  circle { r: float }\n",
            "  /// The point, over lines.\n",
            "  point {\n",
            "    /// The x axis.\n",
            "    x: int,\n",
            "    y: int,\n",
            "  }\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds_doc(&[&path.to_string_lossy()]);
    // The bare and tuple cases: the run renders under the case name,
    // where it never rendered before the recovery.
    assert!(
        out.contains("- `square`: The unit square.\n"),
        "a bare case's doc run renders under its case: {out}"
    );
    assert!(
        out.contains("- `pair`: A pair of shapes.\n"),
        "a tuple case's doc run renders under its case: {out}"
    );
    // The one-line payloaded case: the run sits on the case's line
    // adjacency, so the parse layer's member rule parks it on every
    // payload field's slot; it renders once, at the case level.
    assert!(
        out.contains("- `circle`: The circle.\n"),
        "a payloaded case's run renders under its case: {out}"
    );
    assert!(
        !out.contains("circle.r"),
        "the case-level run leaves no first-payload-field entry: {out}"
    );
    // The multi-line payload: the case's own run renders at the case
    // level, the field's own run keeps the `case.field` spelling.
    assert!(
        out.contains("- `point`: The point, over lines.\n"),
        "a multi-line payloaded case's run renders under its case: {out}"
    );
    assert!(
        out.contains("- `point.x`: The x axis.\n"),
        "a payload field's own run keeps its `case.field` slot: {out}"
    );
    // A plain `//` run above a bare case never renders, maintainer notes
    // staying out of the dump.
    let plain = dir.join("plain.ds");
    fs::write(
        &plain,
        concat!(
            "pub enum mark {\n",
            "  // maintainer prose, never a doc\n",
            "  m_bare\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds_doc(&[&plain.to_string_lossy()]);
    assert!(
        !out.contains("- `m_bare`"),
        "a bare case with no doc run renders no member line: {out}"
    );
    assert!(
        !out.contains("maintainer prose"),
        "ordinary comments stay out of the dump: {out}"
    );
}

/// A fixture tag pins the payload field doc slots: the parse layer
/// attaches no slot under a tag's payload fields, so the dumper recovers
/// each run from the item's deep trivia by the enum case recovery's own
/// rule — one member line per documented field, under the field's name —
/// and a tag with none renders no member lines. The whole dump is pinned
/// byte-exact: the tags family alone, entries sorted by name, each doc
/// run above its fence, the folded payload spelling, and a plain `//`
/// run above a field staying out.
#[test]
fn a_fixture_pins_the_tag_payload_doc_slots() {
    let dir = support::guarded_dir("ds-cli-doc-fixture-");
    let path = dir.join("tag.ds");
    fs::write(
        &path,
        concat!(
            "/// The boxed tag.\n",
            "pub tag boxed {\n",
            "  // maintainer note\n",
            "  /// The payload error.\n",
            "  e: int,\n",
            "  // a plain run above msg\n",
            "  msg: string,\n",
            "}\n",
            "\n",
            "pub tag pair {\n",
            "  /// The left field.\n",
            "  left: int,\n",
            "  /// The right field.\n",
            "  right: string,\n",
            "}\n",
            "\n",
            "pub tag tuple_payload(int, string)\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds_doc(&[&path.to_string_lossy()]);
    assert_eq!(
        out,
        concat!(
            "## Surface\n",
            "\n",
            "### Tags\n",
            "\n",
            "#### `boxed`\n",
            "\n",
            "The boxed tag.\n",
            "\n",
            "```ds\n",
            "pub tag boxed { e: int, msg: string }\n",
            "```\n",
            "\n",
            "- `e`: The payload error.\n",
            "\n",
            "#### `pair`\n",
            "\n",
            "```ds\n",
            "pub tag pair { left: int, right: string }\n",
            "```\n",
            "\n",
            "- `left`: The left field.\n",
            "\n",
            "- `right`: The right field.\n",
            "\n",
            "#### `tuple_payload`\n",
            "\n",
            "```ds\n",
            "pub tag tuple_payload(int, string)\n",
            "```\n",
        ),
        "the tag payload slots render in field order under the field name"
    );
}

/// A fixture pins the trait and impl member doc slots: a trait member's
/// run renders under the member in the trait's dump, an impl member's
/// own run renders under the member in the impl's dump, and a member
/// carrying no run of its own renders nothing — an impl never re-serves
/// the trait's text. The whole dump is pinned byte-exact.
#[test]
fn a_fixture_pins_the_trait_and_impl_member_doc_slots() {
    let dir = support::guarded_dir("ds-cli-doc-fixture-");
    let path = dir.join("members.ds");
    fs::write(
        &path,
        concat!(
            "pub trait driver {\n",
            "  /// Encodes one bool.\n",
            "  fn enc_bool(self, value: bool) -> Self\n",
            "  /// Encodes one int\n",
            "  /// across two lines.\n",
            "  fn enc_int(self, value: int) -> Self\n",
            "  fn enc_none(self) -> Self\n",
            "}\n",
            "\n",
            "/// The int driver.\n",
            "impl driver for int {\n",
            "  fn enc_bool(self, value: bool) -> Self\n",
            "  /// Encodes one int here.\n",
            "  fn enc_int(self, value: int) -> Self\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds_doc(&[&path.to_string_lossy()]);
    assert_eq!(
        out,
        concat!(
            "## Surface\n",
            "\n",
            "### Traits\n",
            "\n",
            "#### `driver`\n",
            "\n",
            "```ds\n",
            "pub trait driver {\n",
            "  fn enc_bool(self, value: bool) -> Self\n",
            "  fn enc_int(self, value: int) -> Self\n",
            "  fn enc_none(self) -> Self\n",
            "}\n",
            "```\n",
            "\n",
            "- `enc_bool`: Encodes one bool.\n",
            "\n",
            "- `enc_int`: Encodes one int across two lines.\n",
            "\n",
            "### Impls\n",
            "\n",
            "The int driver.\n",
            "\n",
            "```ds\n",
            "impl driver for int { fn enc_bool(self, value: bool) -> Self, fn enc_int(self, \
             value: int) -> Self }\n",
            "```\n",
            "\n",
            "- `enc_int`: Encodes one int here.\n",
        ),
        "the trait and impl member runs render under their own members"
    );
}

/// A package root pins each entry's member file: the bundle-relative
/// `/`-separated spelling the walk records, so two files declaring the
/// same face render two distinguishable headings, and entries sharing a
/// label and a face sort by file. A file target stays unlabelled (one
/// member, no ambiguity) as the byte-exact fixture pins above.
#[test]
fn a_package_root_pins_each_entries_member_file() {
    let root = support::guarded_dir("ds-cli-doc-member-file-");
    let nested = root.join("nested");
    fs::create_dir_all(&nested).expect("the nested member dir creates");
    fs::write(root.join("b.ds"), "pub fn same() -> int\n").expect("the fixture writes");
    fs::write(root.join("a.ds"), "pub fn same() -> int\n").expect("the fixture writes");
    fs::write(nested.join("extra.ds"), "pub fn same() -> int\n").expect("the fixture writes");
    let out = ds_doc(&[&root.to_string_lossy()]);
    assert_eq!(
        out,
        concat!(
            "## Surface\n",
            "\n",
            "### Functions\n",
            "\n",
            "#### `same`\n",
            "\n",
            "Member file: `a.ds`.\n",
            "\n",
            "```ds\n",
            "pub fn same() -> int\n",
            "```\n",
            "\n",
            "#### `same`\n",
            "\n",
            "Member file: `b.ds`.\n",
            "\n",
            "```ds\n",
            "pub fn same() -> int\n",
            "```\n",
            "\n",
            "#### `same`\n",
            "\n",
            "Member file: `nested/extra.ds`.\n",
            "\n",
            "```ds\n",
            "pub fn same() -> int\n",
            "```\n",
        ),
        "each entry names its member file in walk order"
    );
}

/// A member run's paragraph break pins separately from the fold: an empty
/// `///` line splits the run into paragraphs, the first rendered on the
/// bullet line and later ones as an indented block, so the break stays a
/// blank line and never folds into a double space.
#[test]
fn a_fixture_preserves_a_member_runs_paragraph_break() {
    let dir = support::guarded_dir("ds-cli-doc-paragraph-");
    let path = dir.join("member.ds");
    fs::write(
        &path,
        concat!(
            "pub trait driver {\n",
            "  /// The first paragraph\n",
            "  /// over two lines.\n",
            "  ///\n",
            "  /// The second paragraph.\n",
            "  fn go(self) -> Self\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds_doc(&[&path.to_string_lossy()]);
    assert_eq!(
        out,
        concat!(
            "## Surface\n",
            "\n",
            "### Traits\n",
            "\n",
            "#### `driver`\n",
            "\n",
            "```ds\n",
            "pub trait driver { fn go(self) -> Self }\n",
            "```\n",
            "\n",
            "- `go`: The first paragraph over two lines.\n",
            "\n",
            "  The second paragraph.\n",
        ),
        "a member run's paragraph break renders as a blank line"
    );
}

/// The file target's contract is any .ds file: a script member with
/// top-level statements docs cleanly — the statements fold into the
/// synthesized `main`, the gate skips the fold by its empty-span
/// identity, and the dump renders the file's written declarations with
/// no synthesized entry surfacing.
#[test]
fn a_statement_file_docs_without_the_synthesized_main_surfacing() {
    let dir = support::guarded_dir("ds-cli-doc-script-");
    let path = dir.join("script.ds");
    fs::write(
        &path,
        concat!(
            "/// The greeter's own run.\n",
            "pub fn greet() -> string {\n  \"hi\"\n}\n",
            "\n",
            "const n = 2\n",
            "println(\"${n}\")\n",
        ),
    )
    .expect("the fixture writes");

    let dumped = ds_doc(&[path.to_str().expect("the path is UTF-8")]);
    assert!(
        dumped.contains("pub fn greet() -> string"),
        "the written declaration renders (stdout: {dumped})"
    );
    assert!(
        !dumped.contains("main"),
        "the synthesized fold stays out of the surface (stdout: {dumped})"
    );
    assert!(
        dumped.contains("The greeter's own run."),
        "the declaration's doc run renders (stdout: {dumped})"
    );

    // `ds info` stays unchanged: its `.dsi` gate keeps the library
    // grammar, so the statement file refuses there as ever
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("info")
        .arg(&path)
        .env("DS_CACHE", support::guarded_dir("ds-cli-doc-cache-"))
        .output()
        .expect("the ds binary builds with the test");
    assert!(
        !output.status.success(),
        "the info surface keeps its library gate"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("DS1014"),
        "the refusal is the library grammar's (stderr: {})",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A fixture file pins the dump's shape: the fixed family order over
/// source order, entries sorted inside a family, the `///` doc run
/// attached to the entry, and the private declarations out.
#[test]
fn a_fixture_pins_the_shape() {
    let dir = support::guarded_dir("ds-cli-doc-fixture-");
    let path = dir.join("fixture.ds");
    fs::write(
        &path,
        concat!(
            "// The pair struct, spelled first but sorted mid-list.\n",
            "/// Two int fields.\n",
            "pub struct alpha { x: int, y: int }\n",
            "\n",
            "tag hidden\n",
            "\n",
            "pub fn mid() -> int\n",
            "\n",
            "// The smaller fn, spelled after mid on purpose.\n",
            "/// Answers one.\n",
            "pub fn beta() -> int\n",
            "\n",
            "// A value: plain prose never renders.\n",
            "pub const omega = 1\n",
            "\n",
            "pub trait show {\n",
            "  fn show(self) -> string\n",
            "}\n",
            "\n",
            "impl show for int {\n",
            "  fn show(self) -> string\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let target = path.to_string_lossy().into_owned();
    let out = ds_doc(&[&target]);
    // Family sections in the reference's fixed order: the trait spelled
    // last in the source renders first, the impl last.
    let trait_at = out.find("### Traits").expect("the trait section renders");
    let struct_at = out.find("### Structs").expect("the struct section renders");
    let functions_at = out.find("### Functions").expect("the fn section renders");
    let values_at = out.find("### Values").expect("the value section renders");
    let impls_at = out.find("### Impls").expect("the impl section renders");
    assert!(
        trait_at < struct_at
            && struct_at < functions_at
            && functions_at < values_at
            && values_at < impls_at,
        "families render in the fixed order: {out}"
    );
    // Sorted entries inside a family: beta before mid despite the source
    // order.
    let beta_at = out.find("#### `beta`").expect("beta renders");
    let mid_at = out.find("#### `mid`").expect("mid renders");
    assert!(beta_at < mid_at, "functions sort by name: {out}");
    // The `///` doc run rides its declaration; the plain `//` prose above
    // the run stays out, maintainer notes never rendering.
    assert!(
        out.contains("#### `beta`\n\nAnswers one.\n\n"),
        "the doc run attaches: {out}"
    );
    assert!(
        out.contains("#### `alpha`\n\nTwo int fields.\n\n"),
        "the doc run attaches across an ordinary comment above it: {out}"
    );
    assert!(
        !out.contains("plain prose never renders"),
        "ordinary comments stay out of the dump: {out}"
    );
    // The private tag stays out; the impl face renders member signatures.
    assert!(
        !out.contains("hidden"),
        "non-pub declarations stay out: {out}"
    );
    assert!(
        out.contains("impl show for int { fn show(self) -> string }"),
        "the impl face renders member signatures: {out}"
    );
    assert_eq!(out, ds_doc(&[&target]), "deterministic");
}
