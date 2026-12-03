//! The acceptance gates over the corpus: `fmt(fmt(x)) == fmt(x)`, re-parsing
//! the formatted output yields the same AST, and the comment and blank-line
//! budgets hold, for every `conformance/*.ds` and every positive fixture of
//! the ds-parse surface.

mod common;

use common::{POSITIVE, check};
use ds_diag::Files;
use ds_fmt::format_source;
use ds_parse::parse_script;

// The gates over one script-entry source: format, re-parse the output as
// the entry, re-format, and compare.
fn script_round_trip(name: &str, src: &str) -> String {
    let mut files = Files::new();
    let file = files.add_source(name, src);
    let ast = parse_script(&files, file)
        .unwrap_or_else(|d| panic!("{name} should parse as the entry: {}", d[0].message));
    let out = format_source(&files, file, &ast);
    let mut re_files = Files::new();
    let re = re_files.add_source(name, &out);
    let re_ast = parse_script(&re_files, re).unwrap_or_else(|d| {
        panic!(
            "{name}: formatted output does not parse as the entry: {}\n--- output:\n{out}",
            d[0].message
        )
    });
    let out2 = format_source(&re_files, re, &re_ast);
    assert_eq!(
        out, out2,
        "{name} not idempotent\n--- first:\n{out}\n--- second:\n{out2}"
    );
    out
}

#[test]
fn conformance_corpus_round_trips() {
    let dir = ds_corpus_path::dir();
    let entries = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("conformance corpus missing at {}: {e}", dir.display()));
    let mut checked = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "ds") {
            continue;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {name}: {e}"));
        check(&name, &source);
        checked += 1;
    }
    assert!(
        checked >= 6,
        "expected the six conformance files, saw {checked}"
    );
}

#[test]
fn positive_fixtures_round_trip() {
    assert_eq!(
        POSITIVE.len(),
        111,
        "fixture count drifted; keep in sync with ds-parse positives"
    );
    for (i, src) in POSITIVE.iter().enumerate() {
        check(&format!("positive[{i}]"), src);
    }
}

/// Script-mode entry files: the synthesized `main` block carries a
/// zero-width span (the parse-side alias guard), which the inline probe must
/// not trust. The formatted output keeps the entry's script shape — the
/// statements back at top level, never a written `fn main` (the written
/// spelling cannot carry the entry's implicit failure-union return and
/// script statement rules) — so the gates are: re-parse as the entry,
/// idempotence, and the statements keeping their own lines.
#[test]
fn script_entry_files_round_trip() {
    let fixtures: &[&str] = &[
        // Multi-statement body: never inline, whatever the span says.
        "const a = 1\nconst b = 2\nprintln(a + b)\n",
        // One multi-line statement: the body's own extent decides.
        "if ready {\n  run(a,\n    b)\n}\n",
        // One one-line statement stays inline.
        "println(\"hi\")\n",
        // Declarations beside the fold stay their own items.
        "extern fn println (msg: string) -> ()\nconst n = 1\nprintln(n)\n",
    ];
    for (i, src) in fixtures.iter().enumerate() {
        let name = format!("script-entry[{i}]");
        let mut files = Files::new();
        let file = files.add_source(&name, src);
        let ast = parse_script(&files, file)
            .unwrap_or_else(|d| panic!("{name} should parse as the entry: {}", d[0].message));
        let out = format_source(&files, file, &ast);
        let mut re_files = Files::new();
        let re = re_files.add_source(&name, &out);
        let re_ast = parse_script(&re_files, re).unwrap_or_else(|d| {
            panic!(
                "{name}: formatted output does not parse as the entry: {}\n--- output:\n{out}",
                d[0].message
            )
        });
        let out2 = format_source(&re_files, re, &re_ast);
        assert_eq!(
            out, out2,
            "{name} not idempotent\n--- first:\n{out}\n--- second:\n{out2}"
        );
    }
    // The multi-statement entry keeps its script shape: one statement
    // per line, no written `fn main`.
    let mut files = Files::new();
    let file = files.add_source("multi.ds", "const a = 1\nconst b = 2\nprintln(a + b)\n");
    let ast = parse_script(&files, file).expect("parses as the entry");
    let out = format_source(&files, file, &ast);
    assert_eq!(out, "const a = 1\nconst b = 2\nprintln(a + b)\n");
}

/// `##` separators between the statements that fold into the synthesized
/// `main` keep their place: the grammar admits `##` only between
/// top-level blocks, so the one-`fn main` spelling cannot carry them —
/// a separator-carrying entry renders back in its script shape, the
/// statement groups at top level with every separator between (or
/// around) them. Gates for every fixture: the expected bytes, a re-parse
/// of the output as the entry, and idempotence. An unseparated entry
/// keeps the same script shape minus the separators (the test above).
#[test]
fn script_entry_separators_stay_between_the_statement_groups() {
    let fixtures: &[(&str, &str)] = &[
        // The review's two-block repro, already canonical.
        (
            "const a = 1\nprintln(\"hi\")\n## part two\nconst b = 2\nprintln(\"bye\")\n",
            "const a = 1\nprintln(\"hi\")\n## part two\nconst b = 2\nprintln(\"bye\")\n",
        ),
        // Messy groups normalize around a separator that never moves.
        (
            "const   a=1\n## section\nprintln( a )\n",
            "const a = 1\n## section\nprintln(a)\n",
        ),
        // A comment between the last folded statement of a block and the
        // separator rides the block's trailing trivia, ahead of the
        // separator like in the source.
        (
            "const   a=1\n// mid\n## section\nprintln(a)\n",
            "const a = 1\n// mid\n## section\nprintln(a)\n",
        ),
        // Consecutive folded groups: both separators keep their lines.
        (
            "const   a=1\n## s1\nprintln(a)\n## s2\nprintln(b)\n",
            "const a = 1\n## s1\nprintln(a)\n## s2\nprintln(b)\n",
        ),
        // Declarations between the statement groups stay their own
        // items, in source order against the folded statements.
        (
            "const   a=1\n## helpers\nfn   helper() -> () {}\n## run\nprintln(a)\n",
            "const a = 1\n## helpers\nfn helper() -> () {}\n## run\nprintln(a)\n",
        ),
        // A separator behind the last statement stays behind it.
        ("println(a)\n## tail\n", "println(a)\n## tail\n"),
    ];
    for (i, (src, expected)) in fixtures.iter().enumerate() {
        let name = format!("script-entry-sep[{i}]");
        let out = script_round_trip(&name, src);
        assert_eq!(
            out, *expected,
            "{name} separator lost or moved\n--- src:\n{src}"
        );
    }
}
