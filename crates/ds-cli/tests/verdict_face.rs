//! The entry verdict end to end through the `ds` binary: the entry's
//! declared return type — never the raw answer words alone — classifies
//! the run's outcome. A declared `int` answer is the exit code (0
//! clean, 1 a deliberate status, a value outside 0..=255 clamping to
//! 255, the answer still printing under `--print-result`); a member
//! of the standard failure family landing on the boundary renders the
//! same failure line the folded script entry prints plus the armed
//! error trace, exit 1; every other answer — a bool, a record, a
//! custom union — is data, printing under the switch and exiting 0.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

/// The binary with a private working directory and a private
/// script-cache root.
fn ds_in(dir: &PathBuf) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(dir);
    command.env("DS_CACHE", dir.join("cache"));
    command
}

/// A fresh empty working directory per call, below the OS temp root.
fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-verdict-{name}-"))
}

/// Writes one source into the workdir and answers its path.
fn source(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, text).expect("the source writes");
    path
}

/// Runs the command and flattens the outcome.
fn run(command: &mut Command) -> Output {
    command.output().expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The same parse failure over both entry shapes: the folded script's
/// boundary halt and a written main whose declared return carries the
/// failure members render the same failure line on stdout, the same
/// armed error trace beside the same host note, and the same exit 1 —
/// the verdict contract's own differential.
#[test]
fn the_same_failure_renders_identically_over_both_entry_shapes() {
    let dir = workdir("same-failure");
    let script = source(
        &dir,
        "script.ds",
        "const j = parse_json(\"{ broken\")?\nprintln(\"past\")\n",
    );
    let written = source(
        &dir,
        "written.ds",
        concat!(
            "fn main() -> parse_err | utf8_err {\n",
            "  const j = parse_json(\"{ broken\")?\n",
            "  utf8_err\n",
            "}\n",
        ),
    );
    let script = run(ds_in(&dir).arg("run").arg(&script));
    let written = run(ds_in(&dir).arg("run").arg(&written));
    let _ = fs::remove_dir_all(&dir);
    for (tag, out) in [("script", &script), ("written", &written)] {
        assert_eq!(
            out.status.code(),
            Some(1),
            "the {tag} entry's verdict exits 1: {out:?}"
        );
        assert_eq!(
            text(&out.stdout),
            "parse error: at position 2\n",
            "the {tag} entry renders the failure line"
        );
        let err = text(&out.stderr);
        assert!(
            err.contains("error trace (innermost first):"),
            "the {tag} entry arms the error trace: {err}"
        );
        assert!(
            err.contains("unhandled parse failure"),
            "the {tag} entry's host note spells the family: {err}"
        );
    }
}

/// The declared int answer is the exit code: 0 answers clean, 1 names
/// the deliberate status, a value past the byte range clamps to 255 —
/// and the value prints under `--print-result` on every leg, the print
/// and the verdict orthogonal.
#[test]
fn int_verdicts_answer_0_1_and_the_clamped_255() {
    let dir = workdir("int-verdicts");
    for (name, body, code) in [
        ("zero.ds", "  0\n", 0),
        ("one.ds", "  1\n", 1),
        ("wide.ds", "  300\n", 255),
    ] {
        let entry = source(&dir, name, &format!("fn main() -> int {{\n{body}}}\n"));
        let plain = run(ds_in(&dir).arg("run").arg(&entry));
        assert_eq!(
            plain.status.code(),
            Some(code),
            "the plain run answers the verdict alone: {plain:?}"
        );
        assert_eq!(plain.stdout, [] as [u8; 0], "the plain run prints nothing");
        let printed = run(ds_in(&dir).arg("run").arg("--print-result").arg(&entry));
        assert_eq!(
            printed.status.code(),
            Some(code),
            "the switch never moves the verdict: {printed:?}"
        );
        let printed = text(&printed.stdout);
        assert_eq!(
            printed,
            format!("{}\n", body.trim()),
            "the value prints under the switch beside the same exit"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A declared bool answer is data: the run exits 0 whatever the value,
/// and the answer prints under the switch.
#[test]
fn a_bool_answer_stays_data() {
    let dir = workdir("bool-data");
    let entry = source(&dir, "bool.ds", "fn main() -> bool {\n  true\n}\n");
    let plain = run(ds_in(&dir).arg("run").arg(&entry));
    assert_eq!(
        plain.status.code(),
        Some(0),
        "the bool run exits 0: {plain:?}"
    );
    assert_eq!(plain.stdout, [] as [u8; 0]);
    let printed = run(ds_in(&dir).arg("run").arg("--print-result").arg(&entry));
    assert_eq!(
        printed.status.code(),
        Some(0),
        "the switch never turns data into a status: {printed:?}"
    );
    assert_eq!(text(&printed.stdout), "true\n", "the bool prints as data");
    let _ = fs::remove_dir_all(&dir);
}

/// A record answer and a custom union answer are data too: neither
/// becomes an exit code or a failure report, the union's tag word
/// printing as the data it is.
#[test]
fn record_and_custom_union_answers_stay_data() {
    let dir = workdir("data-answers");
    let record = source(
        &dir,
        "record.ds",
        concat!(
            "struct pt {\n",
            "  x: int,\n",
            "}\n",
            "\n",
            "fn main() -> pt {\n",
            "  pt { x: 3 }\n",
            "}\n",
        ),
    );
    let printed = run(ds_in(&dir).arg("run").arg("--print-result").arg(&record));
    assert_eq!(
        printed.status.code(),
        Some(0),
        "the record run exits 0: {printed:?}"
    );
    assert_eq!(
        text(&printed.stdout),
        "3\n",
        "the record's word prints as data"
    );
    let union = source(
        &dir,
        "union.ds",
        concat!(
            "enum pick {\n",
            "  a,\n",
            "  b,\n",
            "}\n",
            "\n",
            "fn main() -> pick {\n",
            "  a\n",
            "}\n",
        ),
    );
    let plain = run(ds_in(&dir).arg("run").arg(&union));
    assert_eq!(
        plain.status.code(),
        Some(0),
        "the custom-union run exits 0: {plain:?}"
    );
    assert_eq!(plain.stdout, [] as [u8; 0]);
    let printed = run(ds_in(&dir).arg("run").arg("--print-result").arg(&union));
    assert_eq!(
        printed.status.code(),
        Some(0),
        "the union answer never becomes a status: {printed:?}"
    );
    let stdout = text(&printed.stdout);
    assert!(
        stdout.ends_with('\n') && stdout.lines().count() == 1,
        "the union's tag word prints once as data: {stdout:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// Every failure family's member lands through a written main and
/// reports exactly once: one failure line on stdout, the family's host
/// note beside the armed trace on stderr, exit 1 — the io and net
/// message cases carrying their payload, the bare labels their own
/// spelling, the parse position, the utf8 tag, and the box its
/// message.
#[test]
fn every_failure_family_member_reports_once() {
    let dir = workdir("family-members");
    for (name, ret, body, line, note) in [
        (
            "io_message.ds",
            "io_err",
            "not_found(\"gone\")\n",
            "io error: gone\n",
            "unhandled io failure",
        ),
        (
            "io_label.ds",
            "io_err",
            "timed_out\n",
            "io error: timed_out\n",
            "unhandled io failure",
        ),
        (
            "net_label.ds",
            "net_err",
            "refused\n",
            "net error: refused\n",
            "unhandled net failure",
        ),
        (
            "net_message.ds",
            "net_err",
            "net_other(\"no route\")\n",
            "net error: no route\n",
            "unhandled net failure",
        ),
        (
            "parse.ds",
            "parse_err",
            "parse_err(4, \"\")\n",
            "parse error: at position 4\n",
            "unhandled parse failure",
        ),
        (
            "utf8.ds",
            "utf8_err",
            "utf8_err\n",
            "utf8 error: utf8_err\n",
            "unhandled utf8 failure",
        ),
        (
            "box.ds",
            "box_err",
            "box_err.of(parse_err(1, \"\"), \"boom\")\n",
            "boom\n",
            "unhandled box failure",
        ),
    ] {
        let entry = source(&dir, name, &format!("fn main() -> {ret} {{\n  {body}}}\n"));
        let out = run(ds_in(&dir).arg("run").arg(&entry));
        assert_eq!(
            out.status.code(),
            Some(1),
            "the {name} member's verdict exits 1: {out:?}"
        );
        assert_eq!(
            text(&out.stdout),
            line,
            "the {name} member reports its line exactly once"
        );
        let err = text(&out.stderr);
        assert!(
            err.contains(note),
            "the {name} member's host note names the family: {err}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

/// The differential's payloaded half: a failure member carrying a
/// payload renders the same line, the same armed trace, and the same
/// exit 1 over both entry shapes — the folded script's boundary halt
/// and a written main whose declared return is a wider union. The union
/// places the member's payload word past the success, so a fixed word
/// read loses the line on the written side alone.
#[test]
fn a_payloaded_failure_renders_identically_over_both_entry_shapes() {
    let dir = workdir("same-payloaded-failure");
    let script = source(
        &dir,
        "script.ds",
        concat!(
            "const b = read_file(\"missing-verdict-input\")?\n",
            "println(str(b.len()))\n",
        ),
    );
    let written = source(
        &dir,
        "written.ds",
        concat!(
            "fn main() -> int | io_err {\n",
            "  const b = read_file(\"missing-verdict-input\")?\n",
            "  0\n",
            "}\n",
        ),
    );
    let script = run(ds_in(&dir).arg("run").arg(&script));
    let written = run(ds_in(&dir).arg("run").arg(&written));
    let _ = fs::remove_dir_all(&dir);
    for (tag, out) in [("script", &script), ("written", &written)] {
        assert_eq!(
            out.status.code(),
            Some(1),
            "the {tag} entry's verdict exits 1: {out:?}"
        );
        assert_eq!(
            text(&out.stdout),
            "io error: missing-verdict-input\n",
            "the {tag} entry renders the failure line"
        );
        let err = text(&out.stderr);
        assert!(
            err.contains("error trace (innermost first):"),
            "the {tag} entry arms the error trace: {err}"
        );
        assert!(
            err.contains("unhandled io failure"),
            "the {tag} entry's host note spells the family: {err}"
        );
    }
}

/// The failure line reads the member's own payload word: the union's
/// success side decides where its region words land, so a scalar success
/// side (`int`), a `string` sharing the message word's kind, and a
/// two-field struct each place the same failure payload at a different
/// offset. A payloaded member of a `parse_err` or `box_err` union rides
/// the same fact.
#[test]
fn a_union_return_renders_the_members_own_payload_word() {
    let dir = workdir("union-payloads");
    let pt = concat!("struct pt {\n", "  x: int,\n", "  y: int,\n", "}\n\n");
    for (name, prelude, ret, body, line, note) in [
        (
            "int_io.ds",
            "",
            "int | io_err",
            "io_err::io_other(\"nope\")\n",
            "io error: nope\n",
            "unhandled io failure",
        ),
        (
            "int_path.ds",
            "",
            "int | io_err",
            "io_err::not_found(\"gone\")\n",
            "io error: gone\n",
            "unhandled io failure",
        ),
        (
            "string_io.ds",
            "",
            "string | io_err",
            "io_err::not_found(\"gone\")\n",
            "io error: gone\n",
            "unhandled io failure",
        ),
        (
            "struct_io.ds",
            pt,
            "pt | io_err",
            "io_err::io_other(\"nope\")\n",
            "io error: nope\n",
            "unhandled io failure",
        ),
        (
            "string_parse.ds",
            "",
            "string | parse_err",
            "parse_err(4, \"\")\n",
            "parse error: at position 4\n",
            "unhandled parse failure",
        ),
        (
            "string_box.ds",
            "",
            "string | box_err",
            "box_err.of(parse_err(1, \"\"), \"boom\")\n",
            "boom\n",
            "unhandled box failure",
        ),
        (
            "box_io.ds",
            "",
            "box_err | io_err",
            "box_err.of(parse_err(1, \"\"), \"boom\")\n",
            "boom\n",
            "unhandled box failure",
        ),
    ] {
        let entry = source(
            &dir,
            name,
            &format!("{prelude}fn main() -> {ret} {{\n  {body}}}\n"),
        );
        let out = run(ds_in(&dir).arg("run").arg(&entry));
        assert_eq!(
            out.status.code(),
            Some(1),
            "the {name} member's verdict exits 1: {out:?}"
        );
        assert_eq!(
            text(&out.stdout),
            line,
            "the {name} member reports its own evidence, not a neighbouring member's"
        );
        let err = text(&out.stderr);
        assert!(
            err.contains(note),
            "the {name} member's host note names the family: {err}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

/// The same unions' success sides stay data: the payload offset never
/// turns a clean answer into a status, and the run exits 0 silent.
#[test]
fn a_union_success_answer_stays_data() {
    let dir = workdir("union-success");
    for (name, ret, body) in [
        ("int_io.ds", "int | io_err", "3\n"),
        ("string_io.ds", "string | io_err", "\"ok\"\n"),
        ("string_parse.ds", "string | parse_err", "\"ok\"\n"),
        ("struct_io.ds", "pt | io_err", "pt { x: 1, y: 2 }\n"),
    ] {
        let prelude = if ret.starts_with("pt") {
            concat!("struct pt {\n", "  x: int,\n", "  y: int,\n", "}\n\n")
        } else {
            ""
        };
        let entry = source(
            &dir,
            name,
            &format!("{prelude}fn main() -> {ret} {{\n  {body}}}\n"),
        );
        let out = run(ds_in(&dir).arg("run").arg(&entry));
        assert_eq!(
            out.status.code(),
            Some(0),
            "the {name} success side exits 0: {out:?}"
        );
        assert_eq!(
            out.stdout,
            [] as [u8; 0],
            "the {name} success side stays silent without the switch"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
