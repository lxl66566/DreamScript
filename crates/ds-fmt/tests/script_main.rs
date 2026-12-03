//! The script entry keeps its script shape through formatting: the parse
//! folds a top-level statement run into one synthesized `main` whose
//! semantics (the implicit failure-union return, the script statement
//! rules) no written spelling can carry, so emitting a written `fn main`
//! would flip what `ds check` and `ds run` do — a top-level `?` refuses,
//! verdicts change, the halt trace moves. Pins the shape over the audit's
//! flipping spellings (no written `fn main` after formatting; the
//! synthesized entry survives with its statements, separated or not), the
//! idempotence over them, and the on-type path's no-op over the fold.

use ds_diag::Files;
use ds_fmt::{format_item, format_source, item_region};
use ds_parse::{Ast, Expr, ItemKind, Pattern, parse_script};

/// Parses `src` as the entry, formats once, and returns the parse plus
/// the formatted text.
fn fmt_script(name: &str, src: &str) -> (Ast, String) {
    let mut files = Files::new();
    let file = files.add_source(name, src);
    let ast = parse_script(&files, file)
        .unwrap_or_else(|d| panic!("{name} should parse as the entry: {}", d[0].message));
    let out = format_source(&files, file, &ast);
    (ast, out)
}

/// Re-parses formatted output as the entry, panicking with the text on failure.
fn reparse_as_entry(name: &str, out: &str) -> Ast {
    let mut files = Files::new();
    let file = files.add_source(name, out);
    parse_script(&files, file).unwrap_or_else(|d| {
        panic!(
            "{name}: formatted output does not parse as the entry: {}\n--- output:\n{out}",
            d[0].message
        )
    })
}

/// The item a written `fn main` converts to: a `main` binding whose
/// pattern span is a real token span. The synthesized entry's spans are
/// empty, so this predicate answers only the materialized spelling.
fn written_main(ast: &Ast) -> bool {
    ast.blocks.iter().flat_map(|b| b.items.iter()).any(|item| {
        matches!(&item.kind, ItemKind::Local(l) if matches!(
            &l.pat,
            Pattern::Binding { span, name, .. } if name.name == "main" && !span.is_empty()
        ))
    })
}

/// The synthesized entry of a parsed script: the `main` binding with empty
/// pattern and lambda spans, carrying the folded statements.
fn synthesized_entry(ast: &Ast) -> Option<usize> {
    let item = ast
        .blocks
        .iter()
        .flat_map(|b| b.items.iter())
        .find(|item| {
            matches!(&item.kind, ItemKind::Local(l) if matches!(
                &l.pat,
                Pattern::Binding { span, name, .. } if name.name == "main" && span.is_empty()
            ) && matches!(&l.init, Expr::Lambda { span, .. } if span.is_empty()))
        })?;
    let ItemKind::Local(l) = &item.kind else {
        return None;
    };
    let Expr::Lambda { body, .. } = &l.init else {
        return None;
    };
    let Expr::Block(b) = &**body else {
        return None;
    };
    Some(b.stmts.len())
}

/// The audit's flipping spellings: every one formats back to the script
/// shape — the synthesized entry survives with its statements, and no
/// written `fn main` appears — so `ds check` and `ds run` answer the same
/// before and after formatting.
#[test]
fn the_entry_keeps_its_script_shape() {
    let fixtures: &[&str] = &[
        // The `?` probe: the written main spelling refuses DS2008.
        "const t = read_file(\"a3probe.cfg\")?\nprintln(t)\n",
        // The refused-library fixture spelling: the verdict flips when the
        // top-level statement becomes a runnable program.
        "const answer = 6 * 7\nanswer\n",
        // The halt path: the trace line moves when the entry materializes.
        "fail(\"boom\")\nprintln(\"unreachable\")\n",
        // Separators around the statements keep the same shape.
        "const a = 1\n## part two\nprintln(a)\n",
    ];
    for (i, src) in fixtures.iter().enumerate() {
        let name = format!("script-main[{i}]");
        let out = fmt_script(&name, src).1;
        assert!(
            !out.contains("fn main"),
            "{name}: the entry materialized as a written fn\n--- output:\n{out}"
        );
        let before = synthesized_entry(&fmt_script(&name, src).0)
            .unwrap_or_else(|| panic!("{name}: the source parses without the fold"));
        let re = reparse_as_entry(&name, &out);
        assert!(
            !written_main(&re),
            "{name}: the formatted output carries a written fn main\n--- output:\n{out}"
        );
        let after = synthesized_entry(&re).unwrap_or_else(|| {
            panic!("{name}: the synthesized entry vanished\n--- output:\n{out}")
        });
        assert_eq!(
            before, after,
            "{name}: the folded statement run changed size through formatting\n--- output:\n{out}"
        );
    }
}

/// Formatting is stable over the script spellings: a second pass changes
/// nothing, so fmt(fmt(x)) == fmt(x).
#[test]
fn formatting_is_idempotent_over_script_spellings() {
    let fixtures: &[&str] = &[
        "const t = read_file(\"a3probe.cfg\")?\nprintln(t)\n",
        "const answer = 6 * 7\nanswer\n",
        "fail(\"boom\")\nprintln(\"unreachable\")\n",
        "const a = 1\n## part two\nprintln(a)\n",
        "write_file(\"out.txt\", \"k\")\nprintln(\"done\")\n",
        // Messy spacing normalizes once, then holds.
        "const   a=1\nprintln( a )\n",
    ];
    for (i, src) in fixtures.iter().enumerate() {
        let name = format!("script-idempotent[{i}]");
        let out = fmt_script(&name, src).1;
        let (_, out2) = fmt_script(&name, &out);
        assert_eq!(
            out, out2,
            "{name} not idempotent\n--- first:\n{out}\n--- second:\n{out2}"
        );
    }
}

/// The on-type path renders no isolated text for the fold: its region
/// spans first..last statement with real declarations interleaved, so
/// the answer is the region verbatim — a no-op the caller's diff turns
/// into no edits.
#[test]
fn the_on_type_path_leaves_the_fold_alone() {
    let src = "const a = 1\nprintln(a)\n";
    let out = fmt_script("on-type.ds", src).1;
    let mut files = Files::new();
    let file = files.add_source("on-type.ds", &out);
    let ast = parse_script(&files, file).expect("re-parses as the entry");
    let main = ast
        .blocks
        .iter()
        .flat_map(|b| b.items.iter())
        .find(|item| {
            matches!(&item.kind, ItemKind::Local(l) if matches!(
                &l.pat,
                Pattern::Binding { name, .. } if name.name == "main"
            ))
        })
        .expect("the synthesized entry is an item");
    let region = format_item(&files, file, main);
    let (start, end) = item_region(main);
    assert_eq!(region.start, start);
    assert_eq!(region.end, end);
    assert_eq!(
        region.text,
        &out[start as usize..end as usize],
        "the fold's standalone answer is the region verbatim"
    );
}
