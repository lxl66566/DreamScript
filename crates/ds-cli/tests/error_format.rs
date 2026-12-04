//! The compile-facing verbs share one `--error-format` flag and one
//! reporting writer: a refusal answers plain text without the flag, the
//! same bytes under `--error-format human`, and one JSON envelope under
//! `--error-format json`. `ds check`'s own usage refusal honours the
//! flag too; `ds test` and `ds repl` own their rendering and flatten no
//! flag.

use std::{
    env,
    ffi::OsStr,
    fs,
    path::Path,
    process::{Command, Output},
};

mod support;

fn ds<S: AsRef<OsStr>>(args: &[S]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ds"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the ds binary builds with the test")
}

/// One verb's refusal: a target that does not exist, so the verb
/// answers before any compile.
struct Case {
    verb: &'static str,
    args: Vec<String>,
}

fn missing(verb: &'static str, args: &[&str]) -> Case {
    Case {
        verb,
        args: args.iter().map(ToString::to_string).collect(),
    }
}

fn cases(out: &Path) -> Vec<Case> {
    let absent = "tests/fixtures/absent.ds";
    vec![
        missing("run", &["run", absent]),
        missing("build", &[
            "build",
            absent,
            "--out",
            out.join("absent.dsmod")
                .to_str()
                .expect("temp path is UTF-8"),
        ]),
        missing("save", &[
            "save",
            out.join("absent-pkg").to_str().expect("temp path is UTF-8"),
        ]),
        missing("bind", &["bind", absent]),
        missing("info", &["info", absent]),
        missing("doc", &["doc", absent]),
    ]
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("stderr is UTF-8")
}

/// Every compile-facing verb answers one refusal envelope in JSON mode:
/// exit 1, empty stdout, one object line naming the event family.
#[test]
fn every_compile_verb_answers_one_json_refusal() {
    let dir = support::guarded_dir("ds-cli-error-format-");
    for case in cases(&dir) {
        let mut args = case.args.clone();
        args.extend(["--error-format".to_owned(), "json".to_owned()]);
        let out = ds(&args);
        assert_eq!(out.status.code(), Some(1), "{}: exit", case.verb);
        assert_eq!(out.stdout, [] as [u8; 0], "{}: stdout", case.verb);
        let stderr = stderr(&out);
        let lines: Vec<&str> = stderr.lines().collect();
        assert_eq!(
            lines.len(),
            1,
            "{}: one refusal object: {stderr}",
            case.verb
        );
        assert!(
            lines[0].starts_with(r#"{"kind":"refusal","message":"#),
            "{}: refusal envelope: {stderr}",
            case.verb
        );
        assert!(
            lines[0].contains("absent"),
            "{}: the message names the refusal: {stderr}",
            case.verb
        );
    }
}

/// `ds check`'s own usage refusals ride the same writer: a missing file
/// answers the envelope instead of a plain line interleaved into JSONL.
#[test]
fn check_usage_refusal_honours_json() {
    let out = ds(&[
        "check",
        "--error-format",
        "json",
        "tests/fixtures/absent.ds",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, [] as [u8; 0]);
    let stderr = stderr(&out);
    assert_eq!(stderr.lines().count(), 1, "one refusal object: {stderr}");
    assert!(
        stderr.starts_with(r#"{"kind":"refusal","message":"#),
        "the usage refusal renders JSON: {stderr}"
    );
    assert!(
        stderr.contains("`tests/fixtures/absent.ds` does not exist"),
        "the message keeps the verb's words: {stderr}"
    );
}

/// The flag is additive: absent or spelled `human`, a refusal prints the
/// same bytes the verb always printed.
#[test]
fn human_mode_output_is_byte_identical() {
    let dir = support::guarded_dir("ds-cli-error-format-human-");
    for case in cases(&dir) {
        let plain = ds(&case.args);
        let mut explicit = case.args.clone();
        explicit.extend(["--error-format".to_owned(), "human".to_owned()]);
        let human = ds(&explicit);
        assert_eq!(plain.status.code(), human.status.code(), "{}", case.verb);
        assert_eq!(plain.stdout, human.stdout, "{}: stdout", case.verb);
        assert_eq!(plain.stderr, human.stderr, "{}: stderr", case.verb);
        let stderr = stderr(&plain);
        assert!(!stderr.contains("\"kind\":\"refusal\""), "{}", case.verb);
        assert!(
            stderr.contains("absent"),
            "{}: the human line names the refusal: {stderr}",
            case.verb
        );
    }
}

/// A compile refusal's diagnostics render in JSON too, then the summary
/// refusal closes the stream: `ds run` drives the same renderer
/// `ds check` does.
#[test]
fn run_compile_diagnostics_render_json() {
    let out = ds(&[
        "run",
        "--no-ambient",
        "--error-format",
        "json",
        "tests/fixtures/moved_overlap.ds",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, [] as [u8; 0]);
    let stderr = stderr(&out);
    let lines: Vec<&str> = stderr.lines().collect();
    assert!(
        lines.len() >= 2,
        "diagnostics then the summary refusal: {stderr}"
    );
    assert!(
        lines[0].starts_with(r#"{"code":"DS2006""#),
        "the first diagnostic is JSON: {stderr}"
    );
    assert!(
        lines
            .last()
            .is_some_and(|line| line.starts_with(r#"{"kind":"refusal","message":"#)),
        "the summary closes with the refusal envelope: {stderr}"
    );
}

/// `ds info` and `ds doc` refuse a member that does not parse through
/// their own rendered diagnostics: JSON mode answers the diagnostic
/// objects, never a human excerpt.
#[test]
fn info_and_doc_parse_refusals_render_json() {
    let dir = support::guarded_dir("ds-cli-error-format-parse-");
    let path = dir.join("broken.ds");
    fs::write(&path, "pub fn broken(\n").expect("the broken fixture writes");
    for verb in ["info", "doc"] {
        let out = ds(&[
            verb,
            "--error-format",
            "json",
            path.to_str().expect("temp path is UTF-8"),
        ]);
        assert_eq!(out.status.code(), Some(1), "{verb}: exit");
        let stderr = stderr(&out);
        assert!(
            stderr
                .lines()
                .next()
                .is_some_and(|line| line.starts_with(r#"{"code":"DS"#)),
            "{verb}: a JSON diagnostic: {stderr}"
        );
        assert!(
            !stderr.contains("error[DS"),
            "{verb}: no human excerpt in JSON mode: {stderr}"
        );
    }
}

/// `ds test` owns its rendering and carries no flag: the typo refuses at
/// the usage gate instead of silently taking the shared one.
#[test]
fn test_carries_no_error_format_flag() {
    let dir = support::guarded_dir("ds-cli-error-format-test-");
    let out = ds(&[
        "test",
        "--error-format",
        "json",
        dir.to_str().expect("temp path is UTF-8"),
    ]);
    assert_eq!(out.status.code(), Some(2), "a clap usage refusal");
    assert!(
        stderr(&out).contains("unexpected argument '--error-format'"),
        "the flag is not flattened into ds test: {}",
        stderr(&out)
    );
}
