//! The @std open error box end to end through the `ds` binary: the
//! explicit conversion entering from a concrete taxonomy member (the
//! path face's `io_err`, the json face's `parse_err`, the decode
//! bridge's `utf8_err`, the bounded race's `race_err`), `?`'s
//! containment routing the box member out to the boundary fn's return
//! union, and the payload and message extracting over the narrowed box.
//! The containment check itself stays unchanged: a `?` whose error side
//! the return union does not carry refuses — the no-implicit-widening
//! rule.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

/// The binary with a private working directory (the fixture writes its
/// probe file by a relative path) and a private script-cache root.
fn ds_in(dir: &PathBuf) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(dir);
    command.env("DS_CACHE", dir.join("cache"));
    command
}

/// A fresh empty working directory per call, below the OS temp root.
fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-error-box-{name}-"))
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Runs the command and flattens the outcome.
fn run(command: &mut Command) -> Output {
    command.output().expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The bounded race's failure enters the box: a past deadline answers
/// `race_err` at once, the conversion boxes it inside a `map_err`
/// handler, `?` routes the box out to the boundary's return union, and
/// the payload extracts through the field read and the member arms. The
/// alias's own membership admits the race's failure beside the classed
/// members.
const RACE_BOX_APP: &str = concat!(
    "fn bounded(deadline: int) -> string | box_err {\n",
    "  const thunks: list[fn() -> string] = [() => \"late\"]\n",
    "  thunks.select(deadline).map_err((e: race_err) => box_err.of(e, \"race expired\"))?\n",
    "}\n",
    "\n",
    "fn main() -> () {\n",
    "  const boxed = bounded(0)\n",
    "  if boxed is box_err {\n",
    "    println(\"boxed ${boxed.msg}\")\n",
    "    if boxed.payload is race_err {\n",
    "      println(\"field race_err\")\n",
    "    }\n",
    "    match boxed.payload {\n",
    "      race_err => println(\"arm race_err\"),\n",
    "      _ => println(\"arm other\"),\n",
    "    }\n",
    "  } else {\n",
    "    println(\"raced ${boxed}\")\n",
    "  }\n",
    "  const aliased: any_err = race_err\n",
    "  if aliased is race_err {\n",
    "    println(\"union member\")\n",
    "  }\n",
    "}\n",
);

/// The acceptance run: the conversion entering from the three concrete
/// members through `map_err` handlers, `?` routing the box member into
/// each boundary fn's own return union, the success side passing
/// through untouched, and the boundary rendering the class and the
/// message off the narrowed box — the program exits 0 with the box
/// handled, never halted.
#[test]
fn the_error_box_face_runs_through_the_ambient() {
    let dir = workdir("face");
    let out = run(ds_in(&dir).arg("run").arg(fixture("error_box_face.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        text(&out.stdout),
        concat!(
            "key=value\n",
            "missing (config unread)\n",
            "{\"a\":1}\n",
            "malformed at 2 (config malformed)\n",
            "ok\n",
            "bad bytes (name not utf-8)\n",
            "field config unread\n",
            "payload not_found\n",
            "",
        ),
        "the box face's golden stdout drifted"
    );
}

/// The bounded race's failure is boxable: `box_err.of` takes `race_err`,
/// and the boxed payload extracts through the field read and the member
/// arms while the alias's own membership admits it.
#[test]
fn the_box_takes_the_bounded_races_failure() {
    let dir = workdir("race");
    let source = dir.join("race_box.ds");
    fs::write(&source, RACE_BOX_APP).expect("the race box script writes");
    let out = run(ds_in(&dir).arg("run").arg(&source));
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        text(&out.stdout),
        concat!(
            "boxed race expired\n",
            "field race_err\n",
            "arm race_err\n",
            "union member\n",
        ),
        "the race box's golden stdout drifted"
    );
}

/// The label precedence doors: a user `struct not_found` beside the
/// ambient taxonomy coexists with it — a directed position (an `is`
/// test, a bare match arm) over an `io_err` value reads the label as
/// the enum's case, the payload narrowing included, while an
/// undirected position (the construction, the field read) keeps the
/// user struct's reading.
#[test]
fn the_directed_label_reads_the_case_beside_the_user_type() {
    let dir = workdir("label-precedence");
    let out = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("label_precedence_face.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        text(&out.stdout),
        concat!(
            "app.cfg\n",
            "missing q\n",
            "clear\n",
            "bare y\n",
            "floor\n",
            "",
        ),
        "the label precedence face's golden stdout drifted"
    );
}

/// The containment check is unchanged: a `?` whose operand carries
/// `io_err` against a return union naming only `box_err` refuses — no
/// implicit widening valve opens, the conversion is the only way in.
#[test]
fn the_propagation_refuses_outside_the_return_union() {
    const REFUSAL: &str = concat!(
        "fn load(path: string) -> string | box_err {\n",
        "  read_file(path)?\n",
        "}\n",
    );
    let dir = workdir("refusal");
    let source = dir.join("error_box_refusal.ds");
    fs::write(&source, REFUSAL).expect("the refusing script writes");
    let out = run(ds_in(&dir).arg("check").arg(&source));
    let _ = fs::remove_dir_all(&dir);
    assert!(
        !out.status.success(),
        "the unchecked containment refuses: {out:?}"
    );
    let rendered = text(&out.stderr);
    assert!(
        rendered.contains("DS2008"),
        "the refusal names the propagation class: {rendered}"
    );
    assert!(
        rendered.contains("which the return union `string | box_err` does not contain"),
        "the refusal names both unions: {rendered}"
    );
}

/// The taxonomy's namespace exit end to end: a user `struct not_found`
/// and its own trait declare beside the ambient enums (the labels claim
/// no entry of the shared type namespace), the brace construction and
/// the trait dispatch run through the ambient serve, and the qualified
/// spellings carry the ambient's members in the match arms wherever
/// both families answer for one label. The absent path's stat failure
/// lands on the ambient class and extracts through the handler chain.
#[test]
fn the_taxonomy_labels_host_user_declarations_beside_the_enums() {
    let dir = workdir("coexistence");
    let out = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("taxonomy_label_coexistence.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        text(&out.stdout),
        concat!(
            "app.cfg\n",
            "user struct\n",
            "missing coexistence_absent/probe.txt\n",
            "done\n",
        ),
        "the coexistence probe answers its own declaration and the ambient's class"
    );
}
