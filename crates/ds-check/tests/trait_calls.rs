//! The solved-dispatch side table of trait-method call sites: every
//! call whose instance the environment statically resolves records the
//! selected member, the trait, the unique instance, the declaring impl
//! item, and the receiver's type, keyed by the call's own span. Sites an
//! in-scope assumption covers record nothing — they are the
//! runtime-resolved evidence form.

use ds_check::{Analyzed, Res, analyze};
use ds_diag::{Files, LabelStyle, Span};
use ds_parse::{Ast, Expr, ItemKind, parse};

fn analyze_source(name: &str, source: &str) -> (Ast, Analyzed) {
    let mut files = Files::new();
    let id = files.add_source(name, source);
    let ast = parse(&files, id).expect("parses");
    let analyzed = analyze(&files, std::slice::from_ref(&ast));
    (ast, analyzed)
}

/// The spans of every call expression inside top-level function bodies,
/// in source order.
fn call_spans(ast: &Ast) -> Vec<Span> {
    fn expr(e: &Expr, out: &mut Vec<Span>) {
        if let Expr::Call {
            span, callee, args, ..
        } = e
        {
            out.push(*span);
            expr(callee, out);
            for arg in args {
                expr(&arg.value, out);
            }
            return;
        }
        if let Expr::Field { recv, .. } = e {
            expr(recv, out);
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

/// The spans of every impl item, in source order.
fn impl_spans(ast: &Ast) -> Vec<Span> {
    ast.blocks
        .iter()
        .flat_map(|b| b.items.iter())
        .filter(|item| matches!(item.kind, ItemKind::Impl(_)))
        .map(|item| item.span)
        .collect()
}

const DISPATCH_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct box_a { n: int }\n",
    "struct box_b { n: int }\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl showable for box_a {\n",
    "  fn show(self) -> string { \"a\" }\n",
    "}\n",
    "impl showable for box_b {\n",
    "  fn show(self) -> string { \"b\" }\n",
    "}\n",
    "fn calls(a: box_a, b: box_b) -> () {\n",
    "  a.show()\n",
    "  b.show()\n",
    "  showable::show(b)\n",
    "  ()\n",
    "}\n",
);

/// Two impls of one trait record their own solved instance at the call
/// site, and the qualification spelling records the same evidence as the
/// dot-call on the same receiver. The instance ties back to the declaring
/// impl item's span, the identity the dispatch seam reaches the bodies
/// through.
#[test]
fn dot_calls_record_one_solved_instance_per_impl() {
    let (ast, analyzed) = analyze_source("dispatch.ds", DISPATCH_SOURCE);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the dispatch fixture checks clean"
    );
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 3, "the fixture makes three calls");
    let universe = &analyzed.decls.universe;
    let first = &analyzed.checked.trait_calls[&spans[0]];
    let second = &analyzed.checked.trait_calls[&spans[1]];
    let qualified = &analyzed.checked.trait_calls[&spans[2]];
    assert_eq!(universe.render(first.recv), "box_a");
    assert_eq!(universe.render(second.recv), "box_b");
    assert_ne!(
        first.instance, second.instance,
        "distinct receivers solve distinct instances"
    );
    assert_eq!(
        second.instance, qualified.instance,
        "the qualified spelling records the same evidence"
    );
    assert_eq!(first.trait_id, second.trait_id);
    let impls = impl_spans(&ast);
    assert_eq!(impls.len(), 2);
    assert_eq!(
        first.impl_site,
        Some(impls[0]),
        "the box_a receiver ties to the box_a impl"
    );
    assert_eq!(
        second.impl_site,
        Some(impls[1]),
        "the box_b receiver ties to the box_b impl"
    );
}

const FREE_FIRST_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct box_a { n: int }\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl showable for box_a {\n",
    "  fn show(self) -> string { \"trait\" }\n",
    "}\n",
    "fn show(x: box_a) -> string { \"free\" }\n",
    "fn calls(a: box_a) -> () {\n",
    "  a.show()\n",
    "  ()\n",
    "}\n",
);

/// When a free function and a trait method share the dotted name, the
/// free tier wins and the call site records no trait dispatch.
#[test]
fn free_functions_win_the_dot_position() {
    let (ast, analyzed) = analyze_source("free_first.ds", FREE_FIRST_SOURCE);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the free-first fixture checks clean"
    );
    assert!(
        analyzed.checked.trait_calls.is_empty(),
        "the free function won, so no trait dispatch is recorded"
    );
    // the dot position itself resolved to the free function
    let res = &analyzed.resolutions[0];
    let mut dot = None;
    for item in ast.blocks.iter().flat_map(|b| b.items.iter()) {
        if let ItemKind::Local(l) = &item.kind
            && let Expr::Lambda {
                body: lambda_body, ..
            } = &l.init
            && let Expr::Block(b) = &**lambda_body
            && let Some(ds_parse::StmtKind::Expr(Expr::Call { callee, .. })) =
                b.stmts.first().map(|s| &s.kind)
            && let Expr::Field { name, .. } = &**callee
        {
            dot = res.get(name.span);
        }
    }
    assert!(
        matches!(dot, Some(Res::Dot(ds_check::DotRes::Free { .. }))),
        "the method position resolved through the free-function tier"
    );
}

const AMBIGUITY_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct box_a { n: int }\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "trait pretty {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl showable for box_a {\n",
    "  fn show(self) -> string { \"showable\" }\n",
    "}\n",
    "impl pretty for box_a {\n",
    "  fn show(self) -> string { \"pretty\" }\n",
    "}\n",
    "fn calls(a: box_a) -> () {\n",
    "  a.show()\n",
    "  showable::show(a)\n",
    "  ()\n",
    "}\n",
);

/// Two traits whose members both accept the receiver are true ambiguity —
/// a compile error, never a priority order — and only the qualified
/// spelling records its dispatch.
#[test]
fn two_traits_sharing_the_name_are_true_ambiguity() {
    let (ast, analyzed) = analyze_source("ambiguity.ds", AMBIGUITY_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.iter().any(|m| m.contains("truly ambiguous")),
        "the dot-call reports the ambiguity: {rendered:?}"
    );
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 2);
    assert!(
        analyzed.checked.trait_calls.contains_key(&spans[1]),
        "the qualified spelling still records its dispatch"
    );
    assert!(
        !analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the ambiguous dot-call records nothing"
    );
}

const UNRECORDED_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct box_a { n: int }\n",
    "struct box_c { n: int }\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl showable for box_a {\n",
    "  fn show(self) -> string { \"a\" }\n",
    "}\n",
    "fn unsatisfied(c: box_c) -> () {\n",
    "  c.show()\n",
    "  ()\n",
    "}\n",
    "fn assumed[t: showable](x: t) -> () {\n",
    "  x.show()\n",
    "  ()\n",
    "}\n",
);

/// A receiver with no instance reports the unimplemented trait, and a
/// site only an in-scope assumption covers records nothing — its
/// dispatch is the runtime-resolved evidence form, not a solved instance.
#[test]
fn unsatisfied_and_assumption_only_sites_record_nothing() {
    let (_ast, analyzed) = analyze_source("unrecorded.ds", UNRECORDED_SOURCE);
    assert!(
        analyzed
            .checked
            .diags
            .iter()
            .any(|d| d.message.contains("no instance of `showable` for `box_c`")),
        "the unsatisfied receiver reports its missing instance"
    );
    assert!(
        analyzed.checked.trait_calls.is_empty(),
        "neither the unsatisfied site nor the assumption-only site records a solved instance"
    );
}

const SAME_PARAM_NAME_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "struct pair[t]\n",
    "trait json {\n",
    "  fn to_json(self) -> string\n",
    "}\n",
    "impl[t: json] json for list[t] {\n",
    "  fn to_json(self) -> string { \"list\" }\n",
    "}\n",
    "impl[t: json] json for pair[t] {\n",
    "  fn to_json(self) -> string { \"pair\" }\n",
    "}\n",
);

/// Two generic impls whose parameters share the name `t` both declare and
/// check: the package universe mints each impl's variable as a uniquely
/// named tag, so the first impl never occupies the second's name.
#[test]
fn same_named_generic_params_across_impls_both_declare() {
    let (_ast, analyzed) = analyze_source("same_param.ds", SAME_PARAM_NAME_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "both generic impls declare and check cleanly: {rendered:?}"
    );
    assert_eq!(
        analyzed.decls.instance_impls.len(),
        2,
        "each impl contributes its instance"
    );
}

const GENERIC_IMPL_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl shows for int {\n",
    "  fn show(self) -> string { \"i\" }\n",
    "}\n",
    "impl [t: shows] shows for list[t] {\n",
    "  fn show(self) -> string { \"l\" }\n",
    "}\n",
    "fn calls(xs: list[int]) -> () {\n",
    "  xs.show()\n",
    "  ()\n",
    "}\n",
);

/// A generic impl's head `list[t]` declares an opaque application atom no
/// containment ever matches for a concrete receiver; the call site over
/// `list[int]` checks clean because the head unifies with the receiver and
/// the `shows` bound holds for the substituted `int`. The recorded
/// instance is the declared generic instance — no per-substitution
/// instance is minted; the recorded receiver type carries the
/// substitution.
#[test]
fn generic_impl_call_site_records_the_declared_instance() {
    let (ast, analyzed) = analyze_source("generic_impl.ds", GENERIC_IMPL_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "the generic-impl call site checks clean: {rendered:?}"
    );
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 1, "the fixture makes one call");
    let universe = &analyzed.decls.universe;
    let solved = &analyzed.checked.trait_calls[&spans[0]];
    assert_eq!(universe.render(solved.recv), "list[int]");
    let impls = impl_spans(&ast);
    assert_eq!(impls.len(), 2);
    assert_eq!(
        solved.impl_site,
        Some(impls[1]),
        "the list impl's own instance serves the call"
    );
    let (head, _) = (
        analyzed.decls.instances.head(solved.instance),
        analyzed.decls.instances.trait_of(solved.instance),
    );
    assert_eq!(
        universe.render(head.unwrap()),
        "list[$t#1]",
        "the solved instance is the declared generic head"
    );
}

const GENERIC_BOUND_MISS_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "trait unrelated {\n",
    "  fn peek(self) -> int\n",
    "}\n",
    "impl [t: unrelated] shows for list[t] {\n",
    "  fn show(self) -> string { \"l\" }\n",
    "}\n",
    "fn calls(xs: list[int]) -> () {\n",
    "  shows::show(xs)\n",
    "  ()\n",
    "}\n",
);

/// A head that matches while its declared bound fails reports the
/// unsatisfied bound, never a bare missing-instance message: the head
/// unified (`t` solved to `int`) and the bound `unrelated` for `int` is
/// the missing proof. Both call spellings carry the detail — the dot
/// call resolves the same nearest miss the qualification does.
#[test]
fn generic_impl_with_unsatisfied_bound_names_the_bound() {
    let (_ast, analyzed) = analyze_source("bound_miss.ds", GENERIC_BOUND_MISS_SOURCE);
    assert!(
        analyzed
            .checked
            .diags
            .iter()
            .any(|d| d.code.as_str() == "DS2013"
                && d.message.contains("no instance of `unrelated` for `int`")),
        "the missing bound is named: {:?}",
        analyzed.checked.diags
    );
    assert!(
        analyzed.checked.trait_calls.is_empty(),
        "an unsatisfied bound records no dispatch"
    );
}

const DOT_BOUND_MISS_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "trait unrelated {\n",
    "  fn peek(self) -> int\n",
    "}\n",
    "impl [t: unrelated] shows for list[t] {\n",
    "  fn show(self) -> string { \"l\" }\n",
    "}\n",
    "fn calls(xs: list[int]) -> () {\n",
    "  xs.show()\n",
    "  ()\n",
    "}\n",
);

/// The dot-call spelling reports the same substituted-bound detail the
/// qualification shows — the receiver-level message alone would hide the
/// root cause.
#[test]
fn dot_call_with_unsatisfied_bound_names_the_bound() {
    let (_ast, analyzed) = analyze_source("dot_bound_miss.ds", DOT_BOUND_MISS_SOURCE);
    let detail = analyzed
        .checked
        .diags
        .iter()
        .find(|d| d.code.as_str() == "DS2013")
        .expect("the dot call reports DS2013");
    assert!(
        detail
            .message
            .contains("no instance of `unrelated` for `int`"),
        "the dot call names the missing bound: {}",
        detail.message
    );
    assert!(
        detail
            .message
            .contains("the `shows` impl's bound is unsatisfied there"),
        "the dot call names the serving impl's bound: {}",
        detail.message
    );
    assert!(
        analyzed.checked.trait_calls.is_empty(),
        "an unsatisfied bound records no dispatch"
    );
}

const SELF_MEMBER_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "  fn twice(self) -> string { self.show() + self.show() }\n",
    "  fn qualified(self) -> string { shows::show(self) }\n",
    "}\n",
    "impl shows for int {\n",
    "  fn show(self) -> string { \"i\" }\n",
    "}\n",
    "fn calls(x: int) -> () {\n",
    "  x.twice()\n",
    "  ()\n",
    "}\n",
);

/// A trait's own members see `Self` as satisfying their trait: default
/// bodies call sibling members on `self` through both spellings with no
/// instance — the assumption is scoped to the member bodies and sites an
/// assumption covers still record no dispatch.
#[test]
fn trait_members_see_self_as_satisfying_their_trait() {
    let (ast, analyzed) = analyze_source("self_member.ds", SELF_MEMBER_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "the trait's default bodies check clean: {rendered:?}"
    );
    // The member-body calls are covered by the scoped Self-assumption and
    // record nothing (the runtime-resolved evidence form); the concrete
    // receiver's call is the one recorded dispatch.
    assert_eq!(
        analyzed.checked.trait_calls.len(),
        1,
        "exactly the concrete site records a solved instance"
    );
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 1, "the fixture makes one top-level call");
    assert!(
        analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the concrete receiver's call records its dispatch"
    );
}

const CONCRETE_GENERIC_OVERLAP_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl shows for int {\n",
    "  fn show(self) -> string { \"i\" }\n",
    "}\n",
    "impl shows for list[int] {\n",
    "  fn show(self) -> string { \"li\" }\n",
    "}\n",
    "impl [t: shows] shows for list[t] {\n",
    "  fn show(self) -> string { \"l\" }\n",
    "}\n",
);

/// A concrete head and a generic head the set algebra reads disjoint are
/// still one overlap: the probe grounds the generic head at `int` and
/// both impls serve `list[int]`, so the later declaration is rejected
/// with the coherence error instead of deferring to the call site.
#[test]
fn concrete_and_generic_heads_overlap_at_declaration() {
    let (_ast, analyzed) = analyze_source("concrete_overlap.ds", CONCRETE_GENERIC_OVERLAP_SOURCE);
    let overlap = analyzed
        .checked
        .diags
        .iter()
        .find(|d| d.code.as_str() == "DS2006")
        .expect("the concrete-generic overlap reports as DS2006");
    assert!(
        overlap
            .message
            .contains("instance head `list[t]` intersects the `list[int]` instance"),
        "the message names both heads: {}",
        overlap.message
    );
    assert!(
        overlap.message.contains("witness value type `list[int]`"),
        "the witness is the shared instantiation: {}",
        overlap.message
    );
}

const GENERIC_ASSUMED_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl shows for int {\n",
    "  fn show(self) -> string { \"i\" }\n",
    "}\n",
    "impl [t: shows] shows for list[t] {\n",
    "  fn show(self) -> string { \"l\" }\n",
    "}\n",
    "fn calls[u: shows](ys: list[u]) -> () {\n",
    "  ys.show()\n",
    "  ()\n",
    "}\n",
);

/// A generic impl also serves receivers that are themselves bound
/// variables: the head unifies (`t` binds the caller's variable) and the
/// bound holds through the in-scope assumption. The dispatch target is
/// statically the generic impl, so the site records it — the receiver's
/// element type is the runtime-resolved half, and the lowerer refuses it
/// honestly.
#[test]
fn generic_impl_serves_bound_variable_receivers() {
    let (ast, analyzed) = analyze_source("generic_assumed.ds", GENERIC_ASSUMED_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "the bound-variable receiver checks clean: {rendered:?}"
    );
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 1);
    assert!(
        analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the statically-known generic impl records its dispatch"
    );
}

const GENERIC_AMBIGUITY_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl shows for int {\n",
    "  fn show(self) -> string { \"i\" }\n",
    "}\n",
    "impl [t: shows] shows for list[t] {\n",
    "  fn show(self) -> string { \"one\" }\n",
    "}\n",
    "impl [u: shows] shows for list[u] {\n",
    "  fn show(self) -> string { \"two\" }\n",
    "}\n",
    "fn calls(xs: list[int]) -> () {\n",
    "  xs.show()\n",
    "  ()\n",
    "}\n",
);

/// Two generic impls of one trait with the same head shape whose bounds
/// provably intersect (the atom `int` satisfies both) are a
/// declaration-time overlap: the instantiation probe grounds both heads
/// at `int` and both serve `list[int]`, so the second declaration is
/// rejected with the witness-carrying coherence error — never a
/// deferred call-site ambiguity.
#[test]
fn two_generic_impls_of_one_shape_overlap_at_declaration() {
    let (ast, analyzed) = analyze_source("generic_amb.ds", GENERIC_AMBIGUITY_SOURCE);
    let overlap = analyzed
        .checked
        .diags
        .iter()
        .find(|d| d.code.as_str() == "DS2006")
        .expect("the generic-generic overlap reports as DS2006");
    assert!(
        overlap
            .message
            .contains("instance head `list[u]` intersects the `list[$t#1]` instance"),
        "the message names both heads: {}",
        overlap.message
    );
    assert!(
        overlap.message.contains("witness value type `list[int]`"),
        "the witness is the shared instantiation: {}",
        overlap.message
    );
    assert!(
        !analyzed
            .checked
            .diags
            .iter()
            .any(|d| d.code.as_str() == "DS2010"),
        "the conflict never defers to the call site"
    );
    let impls = impl_spans(&ast);
    assert_eq!(impls.len(), 3, "the monomorphic impl plus both generics");
    let spans = call_spans(&ast);
    let recorded = &analyzed.checked.trait_calls[&spans[0]];
    assert_eq!(
        recorded.impl_site,
        Some(impls[1]),
        "the call site resolves against the surviving generic impl alone"
    );
}

const ORDERED_AMBIGUITY_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl [t: shows] shows for list[t] {\n",
    "  fn show(self) -> string { \"one\" }\n",
    "}\n",
    "impl [u: shows] shows for list[u] {\n",
    "  fn show(self) -> string { \"two\" }\n",
    "}\n",
    "impl shows for int {\n",
    "  fn show(self) -> string { \"i\" }\n",
    "}\n",
    "fn calls(xs: list[int]) -> () {\n",
    "  xs.show()\n",
    "  ()\n",
    "}\n",
);

/// The declaration probe proves a generic-generic overlap only through an
/// existing atom satisfying both bounds; when the bound-providing impl
/// is declared after both generics, no per-declaration probe can prove
/// the pair. The package-level closure pass re-solves the closed
/// instance environment once declarations settle and reports the
/// overlap at the later declaration — the first-error-only tradeoff.
#[test]
fn ordered_generic_pair_closes_at_package_level() {
    let (ast, analyzed) = analyze_source("ordered_amb.ds", ORDERED_AMBIGUITY_SOURCE);
    let overlap = analyzed
        .checked
        .diags
        .iter()
        .find(|d| d.code.as_str() == "DS2006")
        .expect("the package-level pass reports the hidden pair as DS2006");
    assert!(
        overlap
            .message
            .contains("instance head `list[$u#2]` intersects the `list[$t#1]` instance"),
        "the message names both solved heads: {}",
        overlap.message
    );
    assert!(
        overlap.message.contains("witness value type `list[int]`"),
        "the witness is the shared instantiation: {}",
        overlap.message
    );
    let impls = impl_spans(&ast);
    let primary = overlap
        .labels
        .iter()
        .find(|label| label.style == LabelStyle::Primary)
        .expect("the overlap carries a primary label");
    assert_eq!(
        primary.span, impls[1],
        "the report site is the later declaration of the overlapping pair"
    );
    let spans = call_spans(&ast);
    assert!(
        !analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the call site of an incoherent pair records no dispatch"
    );
    // The body check still walks an incoherent environment, so the call
    // site keeps its follow-on ambiguity; the pair does not depend on it
    // to surface.
    let follow_on = analyzed
        .checked
        .diags
        .iter()
        .find(|d| d.code.as_str() == "DS2010")
        .expect("the follow-on ambiguity still names the incoherent call");
    assert!(
        follow_on
            .message
            .contains("2 impls of `shows` accept receiver `list[int]`"),
        "the ambiguity message keeps naming the trait and receiver: {}",
        follow_on.message
    );
}

const GENERIC_UNION_RECEIVER_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl shows for int {\n",
    "  fn show(self) -> string { \"i\" }\n",
    "}\n",
    "impl shows for string {\n",
    "  fn show(self) -> string { \"s\" }\n",
    "}\n",
    "impl [t: shows] shows for list[t] {\n",
    "  fn show(self) -> string { \"l\" }\n",
    "}\n",
    "fn calls(xs: list[int] | list[string]) -> () {\n",
    "  xs.show()\n",
    "  ()\n",
    "}\n",
);

/// A union receiver is served when every member unifies with the head
/// under its own substitution: `list[int]` and `list[string]` both cover
/// under `t`, each proving the bound against its own element.
#[test]
fn generic_impl_serves_union_receivers_member_wise() {
    let (ast, analyzed) = analyze_source("generic_union.ds", GENERIC_UNION_RECEIVER_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "the union receiver checks clean: {rendered:?}"
    );
    let spans = call_spans(&ast);
    assert!(analyzed.checked.trait_calls.contains_key(&spans[0]));
}

const UNION_HEAD_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "trait ordered {\n",
    "  fn compare(self, other: Self) -> int\n",
    "}\n",
    "enum mark { miss, hit(int) }\n",
    "impl showable for mark {\n",
    "  fn show(self) -> string { \"m\" }\n",
    "}\n",
    "impl ordered for mark {\n",
    "  fn compare(self, other: Self) -> int { 0 }\n",
    "}\n",
    "fn order[t: ordered](a: t, b: t) -> int { a.compare(b) }\n",
    "fn calls(u: mark, o: mark) -> () {\n",
    "  u.show()\n",
    "  showable::show(u)\n",
    "  const c1 = u.compare(o)\n",
    "  if u is miss {\n",
    "    const c3 = u.compare(o)\n",
    "  }\n",
    "  ()\n",
    "}\n",
);

/// A union-head impl decomposes into per-branch instances, and a union
/// receiver is served branch-wise by those siblings: one impl item sits
/// behind them, so dispatch records a representative branch and the
/// member's `Self` binds to the written head — a case-narrowed receiver
/// accepts a union `other: Self`.
#[test]
fn union_receiver_resolves_through_sibling_branches() {
    let (ast, analyzed) = analyze_source("union_head.ds", UNION_HEAD_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "every union-receiver spelling checks clean: {rendered:?}"
    );
    let impls = impl_spans(&ast);
    assert_eq!(impls.len(), 2, "the showable and ordered impls");
    // Four calls record: the union-receiver dot call and its qualified
    // spelling over the showable impl, the union-operand compare, and the
    // `is`-narrowed compare against a union other. The free generic's
    // own body call (the first span collected) records nothing — an
    // in-scope assumption serves it — and the free call over the whole
    // union refuses at the demand gate, so it rides in no recording.
    let spans = call_spans(&ast);
    assert!(
        !analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the generic body's call rides its assumption"
    );
    let mut by_site: Vec<_> = analyzed.checked.trait_calls.values().collect();
    by_site.sort_by_key(|call| call.impl_site.map(|span| span.start));
    assert_eq!(
        by_site.len(),
        4,
        "dot, qualified, union-operand compare, narrowed compare"
    );
    let shows = by_site[0];
    assert_eq!(shows.impl_site, Some(impls[0]), "the shared showable item");
    assert_eq!(
        analyzed.decls.universe.render(shows.recv),
        "miss | hit",
        "the recorded receiver is the whole union"
    );
    let written = analyzed
        .decls
        .instances
        .written(shows.instance)
        .expect("the representative names a declared branch");
    assert_eq!(
        analyzed.decls.universe.render(written),
        "miss | hit",
        "the written head survived decomposition"
    );
    let head = analyzed
        .decls
        .instances
        .head(shows.instance)
        .expect("the representative is a branch instance");
    assert!(
        ["miss", "hit"].contains(&analyzed.decls.universe.render(head).as_str()),
        "the representative is one branch, not the union: {}",
        analyzed.decls.universe.render(head)
    );
    for call in &by_site[2..] {
        assert_eq!(call.impl_site, Some(impls[1]), "the compare spellings");
    }
}

const GENERIC_UNION_HEAD_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl showable for string {\n",
    "  fn show(self) -> string { \"s\" }\n",
    "}\n",
    "impl [t: showable] showable for int | list[t] {\n",
    "  fn show(self) -> string { \"x\" }\n",
    "}\n",
    "fn calls(n: int, xs: list[string]) -> () {\n",
    "  n.show()\n",
    "  showable::show(xs)\n",
    "  ()\n",
    "}\n",
);

/// A decomposed generic union head solves its own conditions per branch:
/// the `int` branch names no bound variable, so it solves unconditionally
/// and its call site resolves with no staged evidence, while the
/// `list[t]` branch keeps the `t` condition and its call site records
/// the element's serving instance. The impl's requirement set is the
/// union over branches, so a list site instantiating the condition
/// still shows its evidence.
#[test]
fn generic_union_head_solves_conditions_per_branch() {
    let (ast, analyzed) = analyze_source("generic_union_head.ds", GENERIC_UNION_HEAD_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "both branch call sites resolve: {rendered:?}"
    );
    let universe = &analyzed.decls.universe;
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 2, "the fixture makes two calls");
    let int_site = &analyzed.checked.trait_calls[&spans[0]];
    assert_eq!(universe.render(int_site.recv), "int");
    assert_eq!(
        universe.render(analyzed.decls.instances.head(int_site.instance).unwrap()),
        "int",
        "the unconditioned branch serves the int receiver"
    );
    assert!(
        int_site.bounds.is_empty(),
        "a branch naming no bound variable stages no evidence"
    );
    let list_site = &analyzed.checked.trait_calls[&spans[1]];
    assert_eq!(universe.render(list_site.recv), "list[string]");
    assert_eq!(
        universe.render(analyzed.decls.instances.head(list_site.instance).unwrap()),
        "list[$t#1]",
        "the conditioned branch serves the list receiver"
    );
    let [(var, bound, served)] = list_site.bounds.as_slice() else {
        panic!("the list site records its own branch's bound");
    };
    assert_eq!(*bound, int_site.trait_id, "the kept condition's trait");
    assert_eq!(universe.atom_decl(*var).unwrap().name, "$t#1");
    let ds_check::instance_solve::BoundAnswer::One(served) = served else {
        panic!("the string instance serves the element: {served:?}");
    };
    assert_eq!(
        universe.render(analyzed.decls.instances.head(*served).unwrap()),
        "string",
        "the substituted element's instance is the staged evidence"
    );
}

const GENERIC_UNION_HEAD_MISS_SOURCE: &str = concat!(
    "tag int\n",
    "tag unit\n",
    "struct list[t]\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl [t: showable] showable for int | list[t] {\n",
    "  fn show(self) -> string { \"x\" }\n",
    "}\n",
    "fn calls(xs: list[unit]) -> () {\n",
    "  xs.show()\n",
    "  ()\n",
    "}\n",
);

/// A branch head whose own condition is unsatisfiable at a call site
/// still refuses with the bound-miss diagnostic naming the substituted
/// element — the per-branch solving never papers over a missing proof.
#[test]
fn generic_union_head_branch_condition_miss_names_the_element() {
    let (_ast, analyzed) = analyze_source("union_head_miss.ds", GENERIC_UNION_HEAD_MISS_SOURCE);
    let detail = analyzed
        .checked
        .diags
        .iter()
        .find(|d| d.code.as_str() == "DS2013")
        .expect("the call site refuses");
    assert!(
        detail
            .message
            .contains("no instance of `showable` for `unit`")
            && detail
                .message
                .contains("the `showable` impl's bound is unsatisfied there"),
        "the refusal names the branch's own unsolved bound: {}",
        detail.message
    );
    assert!(
        analyzed.checked.trait_calls.is_empty(),
        "an unsatisfied branch records no dispatch"
    );
}

const GENERIC_UNION_HEAD_UNION_RECV_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl showable for string {\n",
    "  fn show(self) -> string { \"s\" }\n",
    "}\n",
    "impl [t: showable] showable for int | list[t] {\n",
    "  fn show(self) -> string { \"x\" }\n",
    "}\n",
    "fn calls(u: int | list[string]) -> () {\n",
    "  u.show()\n",
    "  ()\n",
    "}\n",
);

/// A union receiver over both branches of one decomposed generic head
/// resolves through the covering group: the int branch is unconditioned,
/// the list branch proves its own condition for the substituted element,
/// and the recorded representative is the first branch with the written
/// head intact.
#[test]
fn generic_union_head_union_receiver_resolves_through_the_covering_group() {
    let (ast, analyzed) = analyze_source(
        "union_head_union_recv.ds",
        GENERIC_UNION_HEAD_UNION_RECV_SOURCE,
    );
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(rendered.is_empty(), "the union site resolves: {rendered:?}");
    let universe = &analyzed.decls.universe;
    let spans = call_spans(&ast);
    let site = &analyzed.checked.trait_calls[&spans[0]];
    assert_eq!(universe.render(site.recv), "int | list[string]");
    assert_eq!(
        universe.render(analyzed.decls.instances.head(site.instance).unwrap()),
        "int",
        "the representative is the unconditioned first branch"
    );
    assert_eq!(
        universe.render(analyzed.decls.instances.written(site.instance).unwrap()),
        "int | list[$t#1]",
        "the written head survived decomposition"
    );
    assert!(
        site.bounds.is_empty(),
        "the representative names no bound the union receiver could solve"
    );
}

// the member steers off the `show` spelling: the all-unit member-keyed
// cover is every trait member's served face (the keyed chain stages the
// receiver as its one Tag word); a cover whose union certainly spans
// more refuses at the gate, the face the next pin holds
const DISTINCT_IMPLS_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "trait showable {\n",
    "  fn render(self) -> string\n",
    "}\n",
    "enum mark { miss, hit }\n",
    "impl showable for miss {\n",
    "  fn render(self) -> string { \"m\" }\n",
    "}\n",
    "impl showable for hit {\n",
    "  fn render(self) -> string { \"h\" }\n",
    "}\n",
    "fn calls(u: mark) -> () {\n",
    "  u.render()\n",
    "  ()\n",
    "}\n",
);

/// Members covered by distinct impl items answer a union receiver
/// member-wise, and a direct call site records the per-member table its
/// runtime dispatch reads: no one impl item exists for it to name, so
/// the record carries the member rows instead of a solved instance and
/// the lowering bakes the keyed chain.
#[test]
fn union_members_covered_by_distinct_impls_record_the_member_table() {
    let (ast, analyzed) = analyze_source("distinct_impls.ds", DISTINCT_IMPLS_SOURCE);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the cover checks clean: {:?}",
        analyzed.checked.diags
    );
    let universe = &analyzed.decls.universe;
    let spans = call_spans(&ast);
    let site = &analyzed.checked.trait_calls[&spans[0]];
    assert_eq!(universe.render(site.recv), "miss | hit");
    let table = site
        .member_table
        .as_ref()
        .expect("the member-keyed cover records its table");
    let heads: Vec<String> = table
        .iter()
        .map(|id| universe.render(analyzed.decls.instances.head(*id).expect("a server head")))
        .collect();
    assert_eq!(heads, ["miss", "hit"], "one row per receiver member");
    assert_eq!(
        site.instance, table[0],
        "the first row stands in the instance field"
    );
    assert!(
        site.impl_site.is_none(),
        "no one impl item serves the union"
    );
    assert!(
        site.bounds.is_empty(),
        "a member-keyed cover names no bound"
    );
}

// the wide twin: the payloaded case spans a tag word beside its payload
// word, the union exceeds the one Tag word the keyed chain stages
const WIDE_DISTINCT_IMPLS_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "trait showable {\n",
    "  fn render(self) -> string\n",
    "}\n",
    "enum mark { miss, hit(int) }\n",
    "impl showable for miss {\n",
    "  fn render(self) -> string { \"m\" }\n",
    "}\n",
    "impl showable for hit {\n",
    "  fn render(self) -> string { \"h\" }\n",
    "}\n",
    "fn calls(u: mark) -> () {\n",
    "  u.render()\n",
    "  ()\n",
    "}\n",
);

/// A member-keyed cover whose union certainly spans more than the one
/// Tag word the keyed chain stages refuses at the dot-call's own span,
/// naming the member and the union — the checker's word agreeing with
/// the lowerer's keyed-chain guard, the DS4009 door unreachable behind
/// it.
#[test]
fn a_wide_member_keyed_cover_refuses_at_the_gate() {
    let (_ast, analyzed) = analyze_source("wide_distinct_impls.ds", WIDE_DISTINCT_IMPLS_SOURCE);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message
            .contains("`render` dispatch's keyed union chain")
            && diag
                .message
                .contains("`miss | hit` spans a tag word beside its payload"),
        "the refusal names the member and the union: {}",
        diag.message
    );
}

// the card face itself: a fn over a trait-typed parameter whose
// instance set holds two struct heads
const TRAIT_PARAM_DISPATCH_SOURCE: &str = concat!(
    "tag int\n",
    "trait draw_t {\n",
    "  fn draw(self) -> int\n",
    "}\n",
    "struct widget { n: int }\n",
    "struct gadget { k: int }\n",
    "impl draw_t for widget {\n",
    "  fn draw(self) -> int { self.n }\n",
    "}\n",
    "impl draw_t for gadget {\n",
    "  fn draw(self) -> int { self.k }\n",
    "}\n",
    "fn use_draw(s: draw_t) -> int {\n",
    "  s.draw()\n",
    "}\n",
);

/// The trait-typed parameter's existential dispatch: the parameter
/// solves to its trait's instance set, the body's member call dispatches
/// over the heads' union, and a union spanning a tag word beside each
/// struct's payload word refuses at the dispatch's own span — whether
/// the fn is ever called or not, the checker's voice the lowerer's
/// DS4009 door hides behind.
#[test]
fn a_trait_typed_parameter_over_two_heads_refuses_at_its_dispatch() {
    let (_ast, analyzed) = analyze_source("trait_param_dispatch.ds", TRAIT_PARAM_DISPATCH_SOURCE);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains("`draw` dispatch's keyed union chain")
            && diag
                .message
                .contains("`widget | gadget` spans a tag word beside its payload"),
        "the refusal names the member and the union: {}",
        diag.message
    );
}

// the served twin: unit heads keep the keyed cover checking clean
// through the trait-typed parameter, the table recording one row per
// head
const TRAIT_PARAM_UNIT_COVER_SOURCE: &str = concat!(
    "trait tone_t {\n",
    "  fn tone(self)\n",
    "}\n",
    "enum mark { miss, hit }\n",
    "impl tone_t for miss {\n",
    "  fn tone(self) { () }\n",
    "}\n",
    "impl tone_t for hit {\n",
    "  fn tone(self) { () }\n",
    "}\n",
    "fn use_tone(s: tone_t) {\n",
    "  s.tone()\n",
    "}\n",
);

/// The trait-typed parameter over an all-unit instance set keeps the
/// served face: the cover checks clean and the dispatch records the
/// per-member table its runtime dispatch reads.
#[test]
fn a_trait_typed_parameter_over_unit_heads_keeps_the_keyed_cover() {
    let (ast, analyzed) =
        analyze_source("trait_param_unit_cover.ds", TRAIT_PARAM_UNIT_COVER_SOURCE);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the all-unit cover checks clean: {:?}",
        analyzed.checked.diags
    );
    let universe = &analyzed.decls.universe;
    let spans = call_spans(&ast);
    let site = &analyzed.checked.trait_calls[&spans[0]];
    let table = site
        .member_table
        .as_ref()
        .expect("the member-keyed cover records its table");
    let heads: Vec<String> = table
        .iter()
        .map(|id| universe.render(analyzed.decls.instances.head(*id).expect("a server head")))
        .collect();
    assert_eq!(heads, ["miss", "hit"], "one row per instance head");
}

const UNCOVERED_MEMBER_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "trait showable {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "enum mark { miss, hit(int), rect { w: int } }\n",
    "impl showable for miss | hit {\n",
    "  fn show(self) -> string { \"m\" }\n",
    "}\n",
    "fn calls(u: mark) -> () {\n",
    "  u.show()\n",
    "  ()\n",
    "}\n",
);

/// A union with an uncovered member still refuses: the sibling group
/// covers `miss` and `hit` but never `rect`, so branch-wise aggregation
/// stays out and the missing-instance diagnostic names the union.
#[test]
fn a_union_with_an_uncovered_member_still_refuses() {
    let (_ast, analyzed) = analyze_source("uncovered_member.ds", UNCOVERED_MEMBER_SOURCE);
    assert!(
        analyzed.checked.diags.len() == 1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2013");
    assert!(
        diag.message.starts_with("no instance of `showable` for `"),
        "the refusal names the union: {}",
        diag.message
    );
}

/// A union argument wider than a lone row's application: the refined
/// substitution binds the trait's generic to the row's own face and the
/// recheck loop then demands the argument stay within that face, so a
/// binding wider than the row face cannot hold it. The row keyed on the
/// narrower face must not be admitted, keeping the site's ambiguity
/// report instead of a plain argument mismatch.
const UNION_BINDING_AMBIGUITY_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag json\n",
    "struct box_b { n: int }\n",
    "trait encodes[d] {\n",
    "  fn encode(self, doc: d) -> d\n",
    "}\n",
    "impl encodes[int] for box_b { fn encode(self, doc: int) -> int { doc } }\n",
    "impl encodes[json] for box_b { fn encode(self, doc: json) -> json { doc } }\n",
    "fn rows(b: box_b, u: int | string) -> () {\n",
    "  b.encode(u)\n",
    "  ()\n",
    "}\n",
);

/// A call whose generic argument binds a union keeps its instance
/// ambiguity: no lone row's application holds the whole binding, so the
/// dispatch stays the unresolved ambiguity it is.
#[test]
fn a_union_binding_wider_than_a_lone_row_keeps_the_ambiguity() {
    let (_ast, analyzed) =
        analyze_source("union_binding_ambiguity.ds", UNION_BINDING_AMBIGUITY_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered
            .iter()
            .any(|m| m.contains("impls of `encodes` accept receiver")),
        "the union binding keeps the site's ambiguity: {rendered:?}"
    );
    assert!(
        !rendered
            .iter()
            .any(|m| m.contains("not contained in `int`")),
        "no plain argument mismatch replaces the ambiguity: {rendered:?}"
    );
}

const BOUND_APPLICATION_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag doc\n",
    "struct wrap[t] { v: t }\n",
    "trait encodes[d] {\n",
    "  fn encode(self, doc: d) -> d\n",
    "}\n",
    "impl[t: encodes[doc]] encodes[doc] for wrap[t] {\n",
    "  fn encode(self, doc: doc) -> doc {\n",
    "    self.v.encode(doc)\n",
    "  }\n",
    "}\n",
);

/// The first call expression's span inside an impl member body, callee and
/// arguments walked first.
fn impl_body_call_span(ast: &Ast) -> Option<Span> {
    fn walk(e: &Expr, out: &mut Option<Span>) {
        if let Expr::Call {
            span, callee, args, ..
        } = e
        {
            walk(callee, out);
            for arg in args {
                walk(&arg.value, out);
            }
            out.get_or_insert(*span);
            return;
        }
        if let Expr::Field { recv, .. } = e {
            walk(recv, out);
        }
    }
    for item in ast.blocks.iter().flat_map(|b| b.items.iter()) {
        let ItemKind::Impl(imp) = &item.kind else {
            continue;
        };
        for f in &imp.fns {
            let Some(body) = &f.body else { continue };
            for stmt in &body.stmts {
                if let ds_parse::StmtKind::Expr(e) = &stmt.kind {
                    let mut out = None;
                    walk(e, &mut out);
                    if out.is_some() {
                        return out;
                    }
                }
            }
        }
    }
    None
}

/// A member call over a generic impl's bound variable types through the
/// bound's own trait application: `t: encodes[doc]` binds `encodes`'s
/// declared generic at the body's dispatch, so `self.v.encode(doc)` answers
/// the document instead of the uninferred unit. No instance serves the
/// variable, so the site records no solved dispatch — the runtime-resolved
/// evidence form the lowering re-instantiates per entered shape.
#[test]
fn a_bound_variable_dispatches_through_its_applied_bound() {
    let (ast, analyzed) = analyze_source("bound_application.ds", BOUND_APPLICATION_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "the bound's application types the dispatch: {rendered:?}"
    );
    let span = impl_body_call_span(&ast).expect("the impl body calls the bound variable's member");
    let val = &analyzed.checked.expr_types[&span];
    assert_eq!(
        analyzed.decls.universe.render(val.ty),
        "doc",
        "the call answers the bound's applied argument"
    );
    assert!(
        !analyzed.checked.trait_calls.contains_key(&span),
        "the assumption-only site records no solved instance"
    );
}

/// Two drivers' full row sets over one set of scalar heads: the trait
/// application's arguments are the dispatch identity, so `json`'s and
/// `toml`'s `encodes`/`decodes` rows declare beside each other and each
/// call's argument picks its own row.
const ROW_SET_PAIR_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag json\n",
    "tag toml\n",
    "tag parse_err { pos: int }\n",
    "trait encodes[d] {\n",
    "  fn encode(self, doc: d) -> d\n",
    "}\n",
    "trait decodes[d] {\n",
    "  fn decode(self, doc: d) -> Self | parse_err\n",
    "}\n",
    "impl encodes[json] for int { fn encode(self, doc: json) -> json { doc } }\n",
    "impl encodes[toml] for int { fn encode(self, doc: toml) -> toml { doc } }\n",
    "impl encodes[json] for string { fn encode(self, doc: json) -> json { doc } }\n",
    "impl encodes[toml] for string { fn encode(self, doc: toml) -> toml { doc } }\n",
    "impl decodes[json] for int { fn decode(self, doc: json) -> int | parse_err { parse_err(pos: \
     0) } }\n",
    "impl decodes[toml] for int { fn decode(self, doc: toml) -> int | parse_err { parse_err(pos: \
     0) } }\n",
    "fn rows(x: int, s: string, j: json, t: toml) -> () {\n",
    "  x.encode(j)\n",
    "  x.encode(t)\n",
    "  s.encode(j)\n",
    "  s.encode(t)\n",
    "  x.decode(j)\n",
    "  x.decode(t)\n",
    "  ()\n",
    "}\n",
);

/// Both row sets declare and dispatch by the call's own argument: every
/// argument inside its row's document type, so no containment refusal.
#[test]
fn two_drivers_row_sets_dispatch_by_the_call_arguments() {
    let (_ast, analyzed) = analyze_source("row_sets.ds", ROW_SET_PAIR_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "both row sets dispatch by their own arguments: {rendered:?}"
    );
}

/// The same application over one head in one compile still overlaps: a
/// second `encodes[json] for int` refuses at the coherence gate.
#[test]
fn the_same_row_set_twice_still_overlaps() {
    let source = concat!(
        "tag int\n",
        "tag json\n",
        "trait encodes[d] {\n",
        "  fn encode(self, doc: d) -> d\n",
        "}\n",
        "impl encodes[json] for int { fn encode(self, doc: json) -> json { doc } }\n",
        "impl encodes[json] for int { fn encode(self, doc: json) -> json { doc } }\n",
    );
    let (_ast, analyzed) = analyze_source("row_sets_overlap.ds", source);
    assert!(
        analyzed
            .checked
            .diags
            .iter()
            .any(|d| d.code.as_str() == "DS2006"),
        "the duplicate application refuses as an overlap: {:?}",
        analyzed.checked.diags
    );
}

// the member steers off the `show` spelling: the mixed-head cover's
// receiver claims a Ref word beside the tag for every member, past the
// one Tag word the keyed chain stages — the gate owns the face at the
// check, never recording the table
const MIXED_HEAD_COVER_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "trait showable {\n",
    "  fn render(self) -> string\n",
    "}\n",
    "impl showable for string {\n",
    "  fn render(self) -> string { \"s\" }\n",
    "}\n",
    "impl [t: showable] showable for int | list[t] {\n",
    "  fn render(self) -> string { \"x\" }\n",
    "}\n",
    "fn calls(u: list[string] | string) -> () {\n",
    "  u.render()\n",
    "  ()\n",
    "}\n",
);

/// The mixed-head cover over heap-ref members refuses at the gate: the
/// keyed chain stages the receiver as its one Tag word and every member
/// claims its Ref word beside it, so the dot-call refuses naming the
/// member and the union at its own span.
#[test]
fn a_mixed_head_cover_over_heap_members_refuses_at_the_gate() {
    let (_ast, analyzed) = analyze_source("mixed_head_cover.ds", MIXED_HEAD_COVER_SOURCE);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message
            .contains("`render` dispatch's keyed union chain")
            && diag
                .message
                .contains("`string | list[string]` spans a tag word beside its payload"),
        "the refusal names the member and the union: {}",
        diag.message
    );
}

// the single-instance face of the trait-typed parameter over a head a
// second trait also covers: the dot-call is a true two-trait ambiguity
// (the member name answers two traits, both instantiated for the head),
// never a priority order
const TWO_TRAIT_COLLISION_SOURCE: &str = concat!(
    "tag string\n",
    "trait show {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "struct doc { s: string }\n",
    "impl show for doc {\n",
    "  fn show(self) -> string { self.s }\n",
    "}\n",
    "impl shows for doc {\n",
    "  fn show(self) -> string { self.s }\n",
    "}\n",
    "fn use_shows(s: shows) -> () {\n",
    "  s.show()\n",
    "  ()\n",
    "}\n",
);

/// A trait-typed parameter whose single instance head a second trait's
/// same-named member also covers refuses the dot-call as the true
/// two-trait ambiguity it is: the parameter solves to its instance set,
/// the head carries both traits' members, and the survivors name both
/// traits with the qualification escape.
#[test]
fn a_trait_typed_parameter_over_a_shared_head_names_the_two_traits() {
    let (_ast, analyzed) = analyze_source("two_trait_collision.ds", TWO_TRAIT_COLLISION_SOURCE);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2014");
    assert!(
        diag.message
            .contains("truly ambiguous between `show` and `shows`")
            && diag.message.contains("qualify with `Trait::show`"),
        "the refusal names both traits and the escape: {}",
        diag.message
    );
}

// the escape: the qualified spelling selects the trait, and the
// trait-typed parameter's body serves through the sole instance
const QUALIFIED_TRAIT_PARAM_SOURCE: &str = concat!(
    "tag string\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "struct doc { s: string }\n",
    "impl shows for doc {\n",
    "  fn show(self) -> string { self.s }\n",
    "}\n",
    "fn use_shows(s: shows) -> string {\n",
    "  shows::show(s)\n",
    "}\n",
);

/// The qualified spelling through a trait-typed parameter keeps the
/// served face: the selection narrows the member to one vocabulary slot,
/// the sole instance answers, and the site records the static dispatch
/// (no member table, the declaring impl item named).
#[test]
fn the_qualified_selection_serves_the_trait_typed_parameter() {
    let (ast, analyzed) = analyze_source("qualified_trait_param.ds", QUALIFIED_TRAIT_PARAM_SOURCE);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the qualified body checks clean: {:?}",
        analyzed.checked.diags
    );
    let spans = call_spans(&ast);
    let site = &analyzed.checked.trait_calls[&spans[0]];
    assert!(
        site.member_table.is_none(),
        "the sole instance answers without a member table"
    );
    assert!(
        site.impl_site.is_some(),
        "the declaring impl item names the dispatch"
    );
}

const TWO_HEAD_ARGUMENT_SOURCE: &str = concat!(
    "tag int\n",
    "struct docj { n: int }\n",
    "struct doct { s: int }\n",
    "tag left\n",
    "tag right\n",
    "trait enc2[d] {\n",
    "  fn encode(self, doc: d) -> d\n",
    "}\n",
    "impl enc2[docj] for left {\n",
    "  fn encode(self, doc: docj) -> docj { docj { n: doc.n } }\n",
    "}\n",
    "impl enc2[doct] for right {\n",
    "  fn encode(self, doc: doct) -> doct { doct { s: doc.s } }\n",
    "}\n",
);

/// One static argument feeds whichever covering row serves the value at
/// runtime, so the member-keyed cover checks it against every row's
/// substituted parameter type: an `int` argument satisfies neither
/// `docj` nor `doct`, and the refusal names the representative row's
/// type.
#[test]
fn a_member_keyed_cover_refuses_an_argument_no_row_holds() {
    let source = format!(
        "{TWO_HEAD_ARGUMENT_SOURCE}fn calls(u: left | right) -> docj {{\n  u.encode(3)\n}}\n"
    );
    let (_ast, analyzed) = analyze_source("two_head_argument.ds", &source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains("`int`") && diag.message.contains("`docj`"),
        "the refusal names the argument's and the row's types: {}",
        diag.message
    );
}

const SHARED_ARGUMENT_SOURCE: &str = concat!(
    "tag int\n",
    "struct docj { n: int }\n",
    "tag left\n",
    "tag right\n",
    "trait enc2[d] {\n",
    "  fn encode(self, doc: d) -> d\n",
    "}\n",
    "impl enc2[docj] for left {\n",
    "  fn encode(self, doc: docj) -> docj { docj { n: doc.n } }\n",
    "}\n",
    "impl enc2[docj] for right {\n",
    "  fn encode(self, doc: docj) -> docj { docj { n: doc.n } }\n",
    "}\n",
    "fn calls(u: left | right) -> docj {\n",
    "  u.encode(docj { n: 3 })\n",
    "}\n",
);

/// A value every covering row holds checks clean, and the cover records
/// one parameter row per serving instance, the representative first: the
/// lowering stages a single argument set and refuses a row whose words
/// disagree, so it reads every row the site checked against.
#[test]
fn a_member_keyed_cover_records_every_row_it_checked() {
    let (ast, analyzed) = analyze_source("shared_argument.ds", SHARED_ARGUMENT_SOURCE);
    assert!(
        analyzed.checked.diags.is_empty(),
        "a value every row holds checks clean: {:?}",
        analyzed.checked.diags
    );
    let universe = &analyzed.decls.universe;
    let spans = call_spans(&ast);
    let rows = analyzed
        .checked
        .member_call_param_rows
        .get(&spans[0])
        .expect("the cover records its rows");
    assert_eq!(rows.len(), 2, "one row per serving instance");
    let rendered: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.iter().map(|ty| universe.render(*ty)).collect())
        .collect();
    assert_eq!(
        rendered,
        vec![vec!["left".to_owned(), "docj".to_owned()], vec![
            "right".to_owned(),
            "docj".to_owned()
        ],],
        "each row carries its member's `Self` and its substituted parameter"
    );
}

const ARG_BOUND_INSTANCE_SOURCE: &str = concat!(
    "tag int\n",
    "tag word\n",
    "struct cell[e] { n: int }\n",
    "trait item[e] {\n",
    "  fn head(self, w: e) -> e\n",
    "}\n",
    "impl[e] item[e] for cell[int] {\n",
    "  fn head(self, w: e) -> e { w }\n",
    "}\n",
    "fn probe(xs: cell[int], t: word) -> () {\n",
    "  xs.head(5)\n",
    "  xs.head(t)\n",
    "  ()\n",
    "}\n",
);

/// A unique instance whose head never mentions the trait's generic (the
/// polymorphic `impl[e] item[e] for cell[int]`) leaves the application
/// generic to the call's arguments: each site's written parameter binds
/// from its own argument type, the walk rechecks containment under the
/// binding, and the result carries the substituted type instead of the
/// unit fallback — `head(5)` is an `int` call and `head(t)` a `word`
/// call over the same receiver.
#[test]
fn an_argument_bound_trait_generic_types_every_written_parameter() {
    let (ast, analyzed) = analyze_source("arg_bound.ds", ARG_BOUND_INSTANCE_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(rendered.is_empty(), "both calls check clean: {rendered:?}");
    let universe = &analyzed.decls.universe;
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 2, "the two member calls");
    let params: Vec<String> = spans
        .iter()
        .map(|span| {
            let site = analyzed
                .checked
                .member_call_params
                .get(span)
                .expect("every written parameter solved under the argument binding");
            site.iter()
                .map(|ty| universe.render(*ty))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect();
    assert_eq!(
        params,
        ["cell[int], int", "cell[int], word"],
        "each site's substitution binds the receiver, then its own argument's type: {params:?}"
    );
    let results: Vec<String> = spans
        .iter()
        .map(|span| universe.render(analyzed.checked.expr_types[span].ty))
        .collect();
    assert_eq!(
        results,
        ["int", "word"],
        "the results carry the substituted trait generic, never the unit fallback"
    );
    for span in &spans {
        assert!(
            analyzed.checked.trait_calls.contains_key(span),
            "the unique instance records its dispatch"
        );
    }
}

const RECEIVER_BOUND_ARGUMENT_SOURCE: &str = concat!(
    "tag int\n",
    "tag word\n",
    "struct box { n: int }\n",
    "trait item[e] {\n",
    "  fn head(self, w: e) -> e\n",
    "}\n",
    "impl item[int] for box {\n",
    "  fn head(self, w: int) -> int { w }\n",
    "}\n",
    "fn probe(xs: box, t: word) -> () {\n",
    "  xs.head(5)\n",
    "  xs.head(t)\n",
    "  ()\n",
    "}\n",
);

/// A generic the impl's own application names is bound by the site's
/// substitution before the walk, so a mismatched argument refuses at the
/// walk and the argument-driven binding adds nothing: the containment
/// refusal names the argument's and the substitution's types.
#[test]
fn a_receiver_bound_generic_keeps_its_containment_refusal() {
    let (ast, analyzed) = analyze_source("receiver_bound.ds", RECEIVER_BOUND_ARGUMENT_SOURCE);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal, the mismatched argument: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains("`word`") && diag.message.contains("`int`"),
        "the refusal names both types: {}",
        diag.message
    );
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 2);
    let site = analyzed
        .checked
        .member_call_params
        .get(&spans[0])
        .expect("the clean site records its substitution");
    assert_eq!(
        analyzed.decls.universe.render(site[1]),
        "int",
        "the clean site's parameter is the substitution's own"
    );
    // The refused site's row was recorded before the walk refused it: the
    // substitution's own contract is what the containment check read.
    let refused = analyzed
        .checked
        .member_call_params
        .get(&spans[1])
        .expect("the refusal names the substitution's own contract");
    assert_eq!(
        analyzed.decls.universe.render(refused[1]),
        "int",
        "the refused site's parameter is the substitution's own"
    );
}

const ASSUMPTION_BODY_SOURCE: &str = concat!(
    "tag int\n",
    "tag word\n",
    "trait enc[d] {\n",
    "  fn val(self, w: d) -> d\n",
    "}\n",
    "impl enc[word] for word {\n",
    "  fn val(self, w: word) -> word { w }\n",
    "}\n",
    "fn use_it[t: enc](x: t, w: t) -> t {\n",
    "  x.val(w)\n",
    "}\n",
    "fn caller(a: word, b: word) -> word {\n",
    "  use_it(a, b)\n",
    "}\n",
);

/// A bare trait bound stages no application arguments, so the generic
/// body's dispatch binds the trait's generic from the call's own
/// arguments: the body's call types the bound variable (never the unit
/// fallback the written return would swallow), the site records its
/// substitution, and the caller's instantiation answers the written
/// return type — the frame the lowerer plans agrees with the words the
/// call stages.
#[test]
fn an_assumption_satisfied_body_binds_from_its_arguments() {
    let (ast, analyzed) = analyze_source("assumption_body.ds", ASSUMPTION_BODY_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "the generic body and its caller check clean: {rendered:?}"
    );
    let universe = &analyzed.decls.universe;
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 2, "the body call, then the caller's");
    let body = &analyzed.checked.expr_types[&spans[0]];
    let body_ty = universe.render(body.ty);
    assert!(
        body_ty.starts_with('$'),
        "the body's call types the bound variable: {body_ty}"
    );
    let site = analyzed
        .checked
        .member_call_params
        .get(&spans[0])
        .expect("the assumption path records its solved parameters");
    let rendered_params: Vec<String> = site.iter().map(|ty| universe.render(*ty)).collect();
    assert!(
        rendered_params.iter().all(|ty| ty.starts_with('$')),
        "every parameter solves to the bound variable: {rendered_params:?}"
    );
    assert!(
        !analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the assumption-satisfied site records no static dispatch"
    );
    let solved = analyzed
        .checked
        .generic_calls
        .get(&spans[1])
        .expect("the caller's instantiation solved");
    assert_eq!(
        universe.render(solved[0]),
        "word",
        "the caller solves its own variable from its arguments"
    );
    assert_eq!(
        universe.render(analyzed.checked.expr_types[&spans[1]].ty),
        "word",
        "the caller's result is the written return over the solved variable"
    );
}

const HEAD_BOUND_GENERIC_SOURCE: &str = concat!(
    "tag int\n",
    "struct cell[e] { n: int }\n",
    "trait item[e] {\n",
    "  fn head(self, w: e) -> e\n",
    "}\n",
    "impl[e] item[e] for cell[e] {\n",
    "  fn head(self, w: e) -> e { w }\n",
    "}\n",
    "fn probe(xs: cell[int]) -> () {\n",
    "  xs.head(5)\n",
    "  ()\n",
    "}\n",
);

/// A generic the receiver's own head pattern binds stays the
/// substitution's business: the argument walk checks against the bound
/// type, the argument-driven binding adds nothing, and the site resolves
/// as before.
#[test]
fn a_head_bound_generic_keeps_its_substitution() {
    let (ast, analyzed) = analyze_source("head_bound.ds", HEAD_BOUND_GENERIC_SOURCE);
    let rendered: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        rendered.is_empty(),
        "the head-bound call checks clean: {rendered:?}"
    );
    let universe = &analyzed.decls.universe;
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 1);
    let site = analyzed
        .checked
        .member_call_params
        .get(&spans[0])
        .expect("the head-bound substitution solves every parameter");
    assert_eq!(
        universe.render(site[1]),
        "int",
        "the parameter is the receiver's own binding"
    );
    assert_eq!(
        universe.render(analyzed.checked.expr_types[&spans[0]].ty),
        "int",
        "the result is the substituted trait generic"
    );
    assert!(
        analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the head-bound instance records its dispatch"
    );
}

const TWO_GENERIC_HEADS_SOURCE: &str = concat!(
    "tag int\n",
    "struct cell[e] { n: int }\n",
    "trait item[e] {\n",
    "  fn head(self, w: e) -> e\n",
    "}\n",
    "impl[e] item[e] for cell[int] {\n",
    "  fn head(self, w: e) -> e { w }\n",
    "}\n",
    "impl[e] item[e] for cell[e] {\n",
    "  fn head(self, w: e) -> e { w }\n",
    "}\n",
    "fn probe(xs: cell[int]) -> int {\n",
    "  xs.head(0)\n",
    "}\n",
);

/// Two generic heads both eating one concrete receiver stay the honest
/// ambiguity: the call reports DS2010 naming both instance heads, the
/// call's own argument types decide nothing (each face accepts every
/// binding), and no dispatch records.
#[test]
fn two_generic_heads_over_one_receiver_refuse_at_the_call() {
    let (ast, analyzed) = analyze_source("two_heads.ds", TWO_GENERIC_HEADS_SOURCE);
    let ambiguity = analyzed
        .checked
        .diags
        .iter()
        .find(|d| d.code.as_str() == "DS2010")
        .expect("the call reports the honest ambiguity");
    assert!(
        ambiguity
            .message
            .contains("2 impls of `item` accept receiver `cell[int]`"),
        "the ambiguity names the trait and receiver: {}",
        ambiguity.message
    );
    for head in ["cell[int]", "cell[$"] {
        assert!(
            ambiguity.message.contains(head)
                || ambiguity
                    .labels
                    .iter()
                    .any(|label| label.label.contains(head)),
            "both instance heads stay named: {}",
            ambiguity.message
        );
    }
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 1);
    assert!(
        !analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the undecided call records no dispatch"
    );
    assert!(
        !analyzed.checked.member_call_params.contains_key(&spans[0]),
        "the undecided call binds no parameters"
    );
}

const FACE_SPLIT_SOURCE: &str = concat!(
    "tag int\n",
    "tag jdoc\n",
    "trait enc[d] {\n",
    "  fn val(self, w: d) -> d\n",
    "}\n",
    "impl[e] enc[e] for int {\n",
    "  fn val(self, w: e) -> e { w }\n",
    "}\n",
    "impl enc[jdoc] for int {\n",
    "  fn val(self, w: jdoc) -> jdoc { w }\n",
    "}\n",
    "fn probe(x: int, v: jdoc) -> jdoc {\n",
    "  x.val(v)\n",
    "}\n",
);

/// The same-head different-face pair defers to the call (the coherence
/// lexicon never silently picks), and the call keeps the honest refusal:
/// DS2010 naming both rows, the argument types deciding nothing — the
/// generic row's face accepts every binding beside the concrete one.
#[test]
fn a_face_split_pair_still_refuses_at_the_call() {
    let (ast, analyzed) = analyze_source("face_split.ds", FACE_SPLIT_SOURCE);
    let ambiguity = analyzed
        .checked
        .diags
        .iter()
        .find(|d| d.code.as_str() == "DS2010")
        .expect("the call reports the honest ambiguity");
    assert!(
        ambiguity
            .message
            .contains("2 impls of `enc` accept receiver `int`"),
        "the ambiguity names the trait and receiver: {}",
        ambiguity.message
    );
    let spans = call_spans(&ast);
    assert_eq!(spans.len(), 1);
    assert!(
        !analyzed.checked.trait_calls.contains_key(&spans[0]),
        "the undecided call records no dispatch"
    );
    assert!(
        !analyzed.checked.member_call_params.contains_key(&spans[0]),
        "the undecided call binds no parameters"
    );
}

// The stub ambient the wide pins sit beside: the first file the gate
// reads as the compose-first face, carrying the container and the
// ord-routed bodiless sort the serving shapes below spell through.
const WIDE_STUB_AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub struct list[t]\n",
    "pub trait ord {\n",
    "  fn compare(self, other: Self) -> int\n",
    "}\n",
    "impl [t: ord] list[t] {\n",
    "  fn sort (self) -> list[t]\n",
    "}\n",
);

/// The two-file layout the wide member pins need: the user file beside
/// the stub ambient, so its written bodies walk the demand scan the
/// lowerer's pair walk reads — the single-file layout would read the
/// user impls as the ambient's own and keep their declared bounds.
fn analyze_beside_ambient(name: &str, source: &str) -> (Ast, Analyzed) {
    let mut files = Files::new();
    let ambient = files.add_source("ambient.ds", WIDE_STUB_AMBIENT);
    let id = files.add_source(name, source);
    let ambient_ast = parse(&files, ambient).expect("parses");
    let ast = parse(&files, id).expect("parses");
    let analyzed = analyze(&files, &[&ambient_ast, &ast]);
    (ast, analyzed)
}

// The telling family the wide member pins share: the shows bound with
// its scalar, union-member, tuple, and wide-struct instances, and the
// tells member the generic container impl serves through.
const TELL_DECLS: &str = concat!(
    "trait shows { fn show(self) -> string }\n",
    "impl shows for int { fn show(self) -> string { \"i\" } }\n",
    "impl shows for string { fn show(self) -> string { \"s\" } }\n",
    "impl shows for none { fn show(self) -> string { \"n\" } }\n",
    "impl shows for (int, string) { fn show(self) -> string { \"t\" } }\n",
    "struct w { a: int, b: int }\n",
    "impl shows for w { fn show(self) -> string { \"w\" } }\n",
    "trait tells { fn tell(self) -> string }\n",
);

// The serving body that renders each element through the bound member:
// the for-loop's written member call stages the element as its single
// evidence word.
const TELL_BODY: &str = concat!(
    "impl [t: shows] tells for list[t] {\n",
    "  fn tell(self) -> string {\n",
    "    var acc = \"[\"\n",
    "    for x in self {\n",
    "      acc = \"${acc}${x.show()},\"\n",
    "    }\n",
    "    acc + \"]\"\n",
    "  }\n",
    "}\n",
);

/// The gate's every-member seat: a non-show member's dispatch into a
/// generic trait body that renders each element through the bound
/// member refuses when the substitution certainly spans more than the
/// one word the body's own member call stages — here a tuple element, a
/// word per part. The refusal lands at the call's own span, the
/// checker's gate owning the seam the DS4009 door opened alone before.
#[test]
fn a_tell_dispatch_over_a_tuple_element_refuses_at_the_gate() {
    let source = format!(
        "{TELL_DECLS}{TELL_BODY}{}\n",
        "fn probe() -> string { \"${[(1, \"a\"), (2, \"b\")].tell()}\" }\n",
    );
    let (_ast, analyzed) = analyze_beside_ambient("tell_tuple.ds", &source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains(
            "`tell` dispatch enters one generic body that stages the bound element as a single \
             word"
        ) && diag
            .message
            .contains("`(int, string)` spans more than one word"),
        "the refusal names the member and the element: {}",
        diag.message
    );
}

/// The same seat over a union element: the union's tag word beside its
/// payload spans more than the staged word, whatever the render order
/// of its members.
#[test]
fn a_tell_dispatch_over_a_union_element_refuses_at_the_gate() {
    let source = format!(
        "{TELL_DECLS}{TELL_BODY}{}\n",
        concat!(
            "fn probe() -> string {\n",
            "  const xs: list[int | none] = [1, none]\n",
            "  \"${xs.tell()}\"\n",
            "}\n",
        )
    );
    let (_ast, analyzed) = analyze_beside_ambient("tell_union.ds", &source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains(
            "`tell` dispatch enters one generic body that stages the bound element as a single \
             word"
        ) && diag.message.contains("spans more than one word"),
        "the refusal names the member: {}",
        diag.message
    );
}

/// The same seat over a wide struct element: the struct spans its
/// fields' two words.
#[test]
fn a_tell_dispatch_over_a_wide_struct_element_refuses_at_the_gate() {
    let source = format!(
        "{TELL_DECLS}{TELL_BODY}{}\n",
        "fn probe() -> string { \"${[w { a: 1, b: 2 }].tell()}\" }\n",
    );
    let (_ast, analyzed) = analyze_beside_ambient("tell_wide.ds", &source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains(
            "`tell` dispatch enters one generic body that stages the bound element as a single \
             word"
        ) && diag.message.contains("`w` spans more than one word"),
        "the refusal names the member and the struct: {}",
        diag.message
    );
}

/// The inherent arm's every-member seat: a generic inherent impl body
/// that renders its field through the bound member refuses the wide
/// substitution the same way — the field read and the nested member
/// call each carry the bound's one staged word.
#[test]
fn an_inherent_tell_dispatch_over_a_wide_substitution_refuses_at_the_gate() {
    let source = format!(
        "{TELL_DECLS}{}\n{}\n",
        concat!(
            "struct pair[t] { first: t, second: t }\n",
            "impl [t: shows] pair[t] {\n",
            "  fn tell(self) -> string { return \"p(${self.first.show()})\" }\n",
            "}\n",
        ),
        concat!(
            "fn probe() -> string {\n",
            "  const p: pair[w] = pair { first: w { a: 1, b: 2 }, second: w { a: 3, b: 4 } }\n",
            "  \"${p.tell()}\"\n",
            "}\n",
        )
    );
    let (_ast, analyzed) = analyze_beside_ambient("inherent_wide.ds", &source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains(
            "`tell` dispatch enters one generic body that stages the bound element as a single \
             word"
        ) && diag.message.contains("`w` spans more than one word"),
        "the refusal names the member and the substitution: {}",
        diag.message
    );
}

/// The serving side of the demand scan: a wrapper body that dispatches
/// nothing over the bound stages no word, so the wide element keeps
/// checking clean — the gate seats demands, never the member's name.
#[test]
fn a_tell_wrapper_body_that_dispatches_nothing_stays_clean() {
    let source = format!(
        "{TELL_DECLS}{}\n{}\n",
        concat!(
            "impl [t: shows] tells for list[t] {\n",
            "  fn tell(self) -> string { return \"list\" }\n",
            "}\n",
        ),
        "fn probe() -> string { \"${[w { a: 1, b: 2 }].tell()}\" }\n",
    );
    let (_ast, analyzed) = analyze_beside_ambient("tell_plain.ds", &source);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the wrapper body keeps clean: {:?}",
        analyzed.checked.diags
    );
}

/// The ambient bodiless member stages nothing: the ord-routed sort
/// declares its bound as the routing and lowers the comparator word,
/// never the element span, so a wide element's sort keeps checking
/// clean through the same gate.
#[test]
fn a_wide_element_sort_stays_clean_under_the_bodiless_ambient_member() {
    let source = format!(
        "{}\n{}\n",
        concat!(
            "struct w { a: int, b: int }\n",
            "impl ord for w {\n",
            "  fn compare(self, other: Self) -> int {\n",
            "    if self.a != other.a { self.a - other.a } else { self.b - other.b }\n",
            "  }\n",
            "}\n",
        ),
        concat!(
            "fn probe() -> list[w] {\n",
            "  var xs: list[w] = [w { a: 2, b: 1 }, w { a: 1, b: 5 }]\n",
            "  xs.sort()\n",
            "}\n",
        )
    );
    let (_ast, analyzed) = analyze_beside_ambient("sort_wide.ds", &source);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the wide sort keeps clean: {:?}",
        analyzed.checked.diags
    );
}

// The free-call face of the same gate: a solved free generic fn call
// whose serving body dispatches over the bound variable stages the
// substitution as the body's single Raw word, so a certainly-wide
// substitution refuses at the call's own span — the seats the lowerer's
// free-evidence door opened alone before.

/// The direct seat: the callee's parameter is the bound variable itself
/// and the argument is a two-word struct whose impl answers the bound.
/// The refusal names the callee and the substitution at the call's own
/// span.
#[test]
fn a_free_call_over_a_wide_struct_argument_refuses_at_the_gate() {
    let source = concat!(
        "trait shows { fn show(self) -> string }\n",
        "struct w { a: int, b: int }\n",
        "impl shows for w { fn show(self) -> string { \"w\" } }\n",
        "fn shout[t: shows] (x: t) -> string { x.show() }\n",
        "fn probe() -> string { shout(w { a: 1, b: 2 }) }\n",
    );
    let (ast, analyzed) = analyze_beside_ambient("free_wide_struct.ds", source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains(
            "the `shout` call enters one generic body that stages the bound element as a single \
             word"
        ) && diag.message.contains("`w` spans more than one word"),
        "the refusal names the callee and the substitution: {}",
        diag.message
    );
    let primary = diag
        .labels
        .iter()
        .find(|label| label.style == LabelStyle::Primary)
        .expect("the refusal carries a primary label");
    let calls = call_spans(&ast);
    let call = calls.last().expect("the probe body carries the one call");
    assert_eq!(primary.span, *call, "the call's own span");
}

/// The peeled seat: the bound variable rides inside the parameter's
/// constructor (`list[t]`), whose argument stays one Ref word while the
/// substitution the body's element dispatch stages spans more.
#[test]
fn a_free_call_over_a_wide_element_refuses_at_the_gate() {
    let source = concat!(
        "trait shows { fn show(self) -> string }\n",
        "struct w { a: int, b: int }\n",
        "impl shows for w { fn show(self) -> string { \"w\" } }\n",
        "fn first_of[t: shows] (xs: list[t]) -> string { xs[0].show() }\n",
        concat!(
            "fn probe() -> string {\n",
            "  var xs = [w { a: 1, b: 2 }, w { a: 3, b: 4 }]\n",
            "  first_of(xs)\n",
            "}\n",
        ),
    );
    let (_ast, analyzed) = analyze_beside_ambient("free_wide_element.ds", source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains(
            "the `first_of` call enters one generic body that stages the bound element as a \
             single word"
        ) && diag.message.contains("`w` spans more than one word"),
        "the refusal names the callee and the element: {}",
        diag.message
    );
}

/// The tuple seat: the direct parameter over the bound variable fed a
/// tuple argument whose own impl serves the bound — the shape the
/// lowerer's free-evidence door refused alone before, now the checker's.
#[test]
fn a_free_call_over_a_tuple_argument_refuses_at_the_gate() {
    let source = format!(
        "{TELL_DECLS}{}\n{}\n",
        "fn shout[t: shows] (x: t) -> string { x.show() }\n",
        "fn probe() -> string { shout((1, \"a\")) }\n",
    );
    let (_ast, analyzed) = analyze_beside_ambient("free_wide_tuple.ds", &source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains(
            "the `shout` call enters one generic body that stages the bound element as a single \
             word"
        ) && diag
            .message
            .contains("`(int, string)` spans more than one word"),
        "the refusal names the callee and the tuple: {}",
        diag.message
    );
}

/// The union seat: a union substitution lays its tag word beside the
/// payloaded member's own words, so a demanded free call over it refuses
/// the same way the struct seat does.
#[test]
fn a_free_call_over_a_union_argument_refuses_at_the_gate() {
    let source = format!(
        "{TELL_DECLS}{}\n{}\n",
        "fn shout[t: shows] (x: t) -> string { x.show() }\n",
        concat!(
            "fn probe() -> string {\n",
            "  const u: int | none = 1\n",
            "  shout(u)\n",
            "}\n",
        )
    );
    let (_ast, analyzed) = analyze_beside_ambient("free_wide_union.ds", &source);
    assert_eq!(
        analyzed.checked.diags.len(),
        1,
        "one refusal: {:?}",
        analyzed.checked.diags
    );
    let diag = &analyzed.checked.diags[0];
    assert_eq!(diag.code.as_str(), "DS2001");
    assert!(
        diag.message.contains(
            "the `shout` call enters one generic body that stages the bound element as a single \
             word"
        ) && diag
            .message
            .contains("`none | int` spans more than one word"),
        "the refusal names the callee and the union: {}",
        diag.message
    );
}

/// The serving side of the free-call scan: a wrapper body that declares
/// the bound and never dispatches over the variable demands nothing, so
/// the wide argument keeps checking clean — the per-shape instance the
/// site plans serves it whole.
#[test]
fn a_free_wrapper_body_that_dispatches_nothing_stays_clean() {
    let source = concat!(
        "trait shows { fn show(self) -> string }\n",
        "struct w { a: int, b: int }\n",
        "impl shows for w { fn show(self) -> string { \"w\" } }\n",
        "fn wrap[t: shows] (x: t) -> t { x }\n",
        concat!(
            "fn probe() -> int {\n",
            "  var x = wrap(w { a: 1, b: 2 })\n",
            "  x.a\n",
            "}\n",
        ),
    );
    let (_ast, analyzed) = analyze_beside_ambient("free_wide_wrapper.ds", source);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the wrapper call keeps clean: {:?}",
        analyzed.checked.diags
    );
}

/// A boundless callee's body holds no bound to demand, so its wide
/// argument keeps checking clean the same way.
#[test]
fn a_boundless_free_call_over_a_wide_argument_stays_clean() {
    let source = concat!(
        "fn echo[t] (x: t) -> t { x }\n",
        "fn probe() -> (int, string) { echo((1, \"a\")) }\n",
    );
    let (_ast, analyzed) = analyze_beside_ambient("free_wide_boundless.ds", source);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the boundless call keeps clean: {:?}",
        analyzed.checked.diags
    );
}

/// The demanded bound over a one-word substitution keeps serving: a
/// scalar argument rides the staged word, whatever the body's own
/// dispatch over the variable.
#[test]
fn a_free_call_over_a_scalar_argument_stays_clean() {
    let source = concat!(
        "trait shows { fn show(self) -> string }\n",
        "impl shows for int { fn show(self) -> string { \"i\" } }\n",
        "fn shout[t: shows] (x: t) -> string { x.show() }\n",
        "fn probe() -> string { shout(1) }\n",
    );
    let (_ast, analyzed) = analyze_beside_ambient("free_scalar.ds", source);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the scalar call keeps clean: {:?}",
        analyzed.checked.diags
    );
}
