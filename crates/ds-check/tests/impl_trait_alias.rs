//! An impl spelling its trait through a type alias: the alias def
//! carries no trait rows of its own, so the reference resolves through
//! the alias chain to the underlying trait's def before the member
//! obligations (name agreement, signature agreement, completeness)
//! and the instance declaration run — the same route a linked trait
//! takes through the link table. An alias-spelled impl checks its
//! obligations, declares its instance, and dispatches, the local
//! direct spelling's twin in every respect. A local alias naming a
//! trait already held by the ambient refuses its declaration
//! (DS2005), so no same-named alias ever shadows the resolution.

use ds_check::analyze;
use ds_diag::{Files, Span};
use ds_parse::{Ast, Expr, ItemKind};

fn analyze_source(name: &str, source: &str) -> (Ast, ds_check::Analyzed) {
    let mut files = Files::new();
    let id = files.add_source(name, source);
    let ast = ds_parse::parse(&files, id).expect("parses");
    let analyzed = analyze(&files, std::slice::from_ref(&ast));
    (ast, analyzed)
}

fn messages(analyzed: &ds_check::Analyzed) -> Vec<String> {
    analyzed
        .checked
        .diags
        .iter()
        .map(|d| format!("{} {}", d.code, d.message))
        .collect()
}

const MARKS: &str = concat!(
    "tag int\n",
    "tag string\n",
    "trait marks {\n",
    "  fn mark(self) -> string\n",
    "}\n",
    "type spelled = marks\n",
    "type chained = spelled\n",
);

/// The fixture source: the shared trait/alias prefix plus one impl
/// spelling and its dispatching call site.
fn marks_source(extra: &str) -> String {
    format!("{MARKS}{extra}")
}

/// The spans of every impl item, in source order.
fn impl_spans(ast: &Ast) -> Vec<Span> {
    ast.blocks
        .iter()
        .flat_map(|b| b.items.iter())
        .filter(|item| matches!(item.kind, ItemKind::Impl(_)))
        .map(|item| item.span)
        .collect()
}

/// The spans of every call expression inside top-level function
/// bodies, in source order.
fn call_spans(ast: &Ast) -> Vec<Span> {
    fn expr(e: &Expr, out: &mut Vec<Span>) {
        if let Expr::Call { span, callee, .. } = e {
            out.push(*span);
            expr(callee, out);
        }
    }
    let mut out = Vec::new();
    for item in ast.blocks.iter().flat_map(|b| b.items.iter()) {
        if let ItemKind::Local(l) = &item.kind
            && let Expr::Lambda {
                body: lambda_body, ..
            } = &l.init
            && let Expr::Block(b) = &**lambda_body
        {
            for stmt in &b.stmts {
                if let ds_parse::StmtKind::Expr(e) = &stmt.kind {
                    expr(e, &mut out);
                }
            }
        }
    }
    out
}

/// The obligation walk reads the trait through the alias: a member the
/// trait never declared refuses at the impl member's own name, a
/// divergent signature refuses DS2018, and a bodiless member's
/// omission refuses DS2023 — every door the direct spelling runs.
#[test]
fn an_alias_spelled_impl_checks_its_member_obligations() {
    for (tag, source, refusal) in [
        (
            "bogus-member",
            concat!(
                "tag int\n",
                "tag string\n",
                "trait marks {\n",
                "  fn mark(self) -> string\n",
                "}\n",
                "type spelled = marks\n",
                "impl spelled for int {\n",
                "  fn bogus(self) -> string { \"x\" }\n",
                "}\n",
            ),
            "the implemented trait has no member `bogus`",
        ),
        (
            "divergent-return",
            concat!(
                "tag int\n",
                "tag string\n",
                "trait marks {\n",
                "  fn mark(self) -> string\n",
                "}\n",
                "type spelled = marks\n",
                "impl spelled for int {\n",
                "  fn mark(self) -> int { 1 }\n",
                "}\n",
            ),
            "impl member `mark` returns `int`, the trait member declares `string`",
        ),
        (
            "bodiless-omission",
            concat!(
                "tag int\n",
                "tag string\n",
                "trait marks {\n",
                "  fn mark(self) -> string\n",
                "}\n",
                "type spelled = marks\n",
                "impl spelled for int {\n",
                "}\n",
            ),
            "implements no `mark` member, and the trait member declares no default body",
        ),
    ] {
        let (_, analyzed) = analyze_source(&format!("{tag}.ds"), source);
        let rendered = messages(&analyzed);
        assert!(
            rendered.iter().any(|m| m.contains(refusal)),
            "the {tag} obligation refuses through the alias: {rendered:?}"
        );
    }
}

/// An alias-spelled impl declares its instance: the dispatch site
/// solves it, records the per-site trait-call evidence, and ties the
/// instance back to the declaring impl item — never refusing DS2013
/// as the alias def's missing rows once made it.
#[test]
fn an_alias_spelled_impl_declares_its_instance_and_dispatches() {
    let source = marks_source(concat!(
        "impl spelled for int {\n",
        "  fn mark(self) -> string { \"i\" }\n",
        "}\n",
        "fn calls(x: int) -> () {\n",
        "  x.mark()\n",
        "  ()\n",
        "}\n",
    ));
    let (ast, analyzed) = analyze_source("dispatch.ds", &source);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the alias-spelled impl checks clean"
    );
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 1, "the fixture makes one call");
    let record = &analyzed.checked.trait_calls[&spans[0]];
    assert_eq!(
        record.impl_site,
        Some(impl_spans(&ast)[0]),
        "the solved instance ties to the alias-spelled impl item"
    );
}

/// An alias chain ends at the trait its final link names, so an impl
/// spelled through the chain declares its instance exactly like the
/// one-link spelling.
#[test]
fn an_alias_chain_spelled_impl_declares_its_instance() {
    let source = marks_source(concat!(
        "impl chained for int {\n",
        "  fn mark(self) -> string { \"c\" }\n",
        "}\n",
        "fn calls(x: int) -> () {\n",
        "  x.mark()\n",
        "  ()\n",
        "}\n",
    ));
    let (ast, analyzed) = analyze_source("chain.ds", &source);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the chain-spelled impl checks clean: {:?}",
        messages(&analyzed)
    );
    let spans = call_spans(&ast);
    let record = &analyzed.checked.trait_calls[&spans[0]];
    assert_eq!(
        record.impl_site,
        Some(impl_spans(&ast)[0]),
        "the chain's instance ties to the chain-spelled impl item"
    );
}

/// A cycle of aliases names no trait, so an impl spelled through it
/// resolves no def and stays refused at the call sites it would
/// otherwise silently dispatch.
#[test]
fn an_alias_cycle_names_no_trait() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "trait marks {\n",
        "  fn mark(self) -> string\n",
        "}\n",
        "type one = two\n",
        "type two = one\n",
        "impl one for int {\n",
        "  fn mark(self) -> string { \"x\" }\n",
        "}\n",
        "fn calls(x: int) -> () {\n",
        "  x.mark()\n",
        "  ()\n",
        "}\n",
    );
    let (_, analyzed) = analyze_source("cycle.ds", source);
    let rendered = messages(&analyzed);
    assert!(
        rendered
            .iter()
            .any(|m| m.contains("DS2013") && m.contains("no instance of `marks`")),
        "the cycle's impl declares no instance: {rendered:?}"
    );
}
