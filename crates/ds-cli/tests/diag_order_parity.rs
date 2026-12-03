//! The diagnostic-order parity pin: one broken file renders its syntax
//! diagnostics in one order through every verb. `ds check` collects and
//! sorts by position; `ds run` and `ds fmt` render the parser's returned
//! Vec raw — the position order those verbs see is the parser's own
//! collection boundary, so all three list the same sequence, the
//! EOF-recovery unclosed delimiter included in source position rather
//! than appended last.

use std::{
    env, fs,
    process::{Command, Output},
};

mod support;

/// Runs the built binary with a private cache root.
fn ds(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", support::shared_dir("ds-cli-diag-order-cache-"))
        .args(args)
        .output()
        .expect("the ds binary runs")
}

/// The positions (`line:col`) of the rendered `-->` headers, in print
/// order.
fn arrow_order(out: &Output) -> Vec<String> {
    let stderr = String::from_utf8_lossy(&out.stderr);
    stderr
        .lines()
        .filter_map(|line| line.strip_prefix(" --> "))
        .map(|rest| {
            rest.rsplit(':')
                .take(2)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join(":")
        })
        .collect()
}

/// A file with four independent syntax errors, one of them the
/// EOF-recovery unclosed delimiter the pre-scan appends last.
const BROKEN: &str =
    "const a = 1\nconst b = )\nfn f(x: int {\n  x + 1\n}\nconst c = \"unterminated\nconst d = 2;\n";

#[test]
fn one_broken_file_renders_one_order_through_every_verb() {
    let scratch = support::guarded_dir("ds-cli-diag-order-");
    let path = scratch.join("broken.ds");
    fs::write(&path, BROKEN).expect("the scratch source writes");
    let arg = path.to_str().expect("temp path is UTF-8");

    let wanted = ["2:11", "3:5", "6:24", "7:12"];
    let mut seen: Option<Vec<String>> = None;
    let verbs = [["check", arg, ""], ["run", arg, ""], [
        "fmt", "--check", arg,
    ]];
    for verb in verbs {
        let argv: Vec<&str> = verb.into_iter().filter(|a| !a.is_empty()).collect();
        let out = ds(&argv);
        assert_eq!(out.status.code(), Some(1), "{:?}: {out:?}", verb[0]);
        let order = arrow_order(&out);
        let cols: Vec<&str> = order.iter().map(String::as_str).collect();
        assert_eq!(cols, wanted, "{:?}: {order:?}", verb[0]);
        match &seen {
            None => seen = Some(order),
            Some(first) => assert_eq!(&order, first, "{:?} disagrees", verb[0]),
        }
    }
}
