//! The `for comptime` qualifier survives formatting: the flag rides the
//! AST, so the formatted output must re-parse with it still set — a dropped
//! qualifier silently turns the seam's expansion loop into an ordinary
//! loop and a clean program stops checking. Pins both spellings (block
//! body in the plain form, any other body in the parenthesized re-parse
//! shape), the idempotence across the comptime spelling, and the
//! flag-level re-parse equivalence.

mod common;

use common::{check, fmt_once};
use ds_diag::Files;
use ds_fmt::format_source;
use ds_parse::{Expr, ItemKind, StmtKind, parse};

/// Formats `src`, re-parses the output, and returns the first statement's
/// `for` loop's `comptime` flag: the meaning-preservation readout.
fn reformatted_loop_keeps_comptime(src: &str) -> bool {
    let name = "t.ds";
    let mut files = Files::new();
    let file = files.add_source(name, src);
    let ast =
        parse(&files, file).unwrap_or_else(|d| panic!("{name} should parse: {}", d[0].message));
    let out = format_source(&files, file, &ast);
    let mut re_files = Files::new();
    let re = re_files.add_source(name, &out);
    let re_ast = parse(&re_files, re).unwrap_or_else(|d| {
        panic!(
            "{name}: formatted output does not parse: {}\n--- output:\n{out}",
            d[0].message
        )
    });
    let ItemKind::Local(l) = &re_ast.blocks[0].items[0].kind else {
        panic!("{name}: the wrapper fn is item 0");
    };
    let Expr::Lambda { body, .. } = &l.init else {
        panic!("{name}: the fn body is a lambda");
    };
    let Expr::Block(b) = &**body else {
        panic!("{name}: the lambda body is a block");
    };
    let StmtKind::Expr(e) = &b.stmts[0].kind else {
        panic!("{name}: the loop is the body's first statement");
    };
    let Expr::For { comptime, .. } = e else {
        panic!("{name}: the statement is a for loop\n--- output:\n{out}");
    };
    *comptime
}

#[test]
fn the_qualifier_survives_the_plain_form() {
    let src = "fn f() { for comptime x in xs { g(x) } }\n";
    let out = fmt_once("t.ds", src);
    assert!(
        out.contains("for comptime x in xs"),
        "the qualifier must render before the pattern\n--- output:\n{out}"
    );
    assert_eq!(
        fmt_once("t.ds", &out),
        out,
        "not idempotent across the comptime spelling"
    );
    assert!(reformatted_loop_keeps_comptime(src));
}

#[test]
fn the_qualifier_survives_the_paren_form() {
    let src = "fn f() { for comptime (x in xs) println(\"${x}\") }\n";
    let out = fmt_once("t.ds", src);
    assert!(
        out.contains("for comptime (x in xs)"),
        "the qualifier must render before the parenthesized pattern\n--- output:\n{out}"
    );
    assert_eq!(
        fmt_once("t.ds", &out),
        out,
        "not idempotent across the comptime spelling"
    );
    assert!(reformatted_loop_keeps_comptime(src));
}

#[test]
fn the_plain_loop_gains_no_qualifier() {
    let out = fmt_once("t.ds", "fn f() { for x in xs { g(x) } }\n");
    assert!(
        !out.contains("comptime"),
        "an ordinary loop must not grow the qualifier\n--- output:\n{out}"
    );
    assert!(!reformatted_loop_keeps_comptime(
        "fn f() { for x in xs { g(x) } }\n"
    ));
}

#[test]
fn the_comptime_spelling_holds_every_gate() {
    // The acceptance gates over both spellings: idempotence, and the
    // re-parsed AST equal to the source's own (the flag included — the
    // shape dump carries it).
    check(
        "t.ds",
        "fn f() {\nfor comptime u in us { g(u) }\nfor comptime (u in us) println(\"u \
         ${u.n}\")\n}\n",
    );
}
