use super::*;
use crate::completion;

/// Completion answers the names visible at the position: the
/// ambient's declarations, the package's others, then the local
/// scopes innermost-first, with shadowing.
#[test]
fn completion_answers_the_visible_names() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        concat!(
            "const top = 1\n",
            "fn add(n: int) -> int {\n",
            "  const m = n + top\n",
            "  m + n\n",
            "}\n",
        ),
    );
    let items = session.completion(file, 3, 5).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    let idx = |name: &str| {
        labels
            .iter()
            .position(|got| *got == name)
            .unwrap_or_else(|| panic!("`{name}` answers: {labels:?}"))
    };
    // An ambient spelling answers ahead of the document's own
    // declarations (the ambient registers as the first member).
    assert!(idx("println") < idx("top"), "{labels:?}");
    assert!(idx("top") < idx("add"), "{labels:?}");
    // Locals come last, innermost-first: the block binding ahead of
    // the enclosing parameter.
    assert!(idx("add") < idx("m"), "{labels:?}");
    assert!(idx("m") < idx("n"), "{labels:?}");
    // Kinds answer too: the parameter and the block binding are
    // variables, the top-level binding a constant.
    assert_eq!(
        items[idx("n")].kind,
        Some(tower_lsp::lsp_types::CompletionItemKind::VARIABLE)
    );
    assert_eq!(
        items[idx("top")].kind,
        Some(tower_lsp::lsp_types::CompletionItemKind::CONSTANT)
    );
}

/// A local shadows the package value declaration of its name: one
/// item answers, the local's.
#[test]
fn completion_drops_shadowed_names() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "const same = 1\nfn f(same: int) -> int { same }\n",
    );
    let items = session
        .completion(file, 1, 25)
        .expect("the pass runs")
        .into_iter()
        .filter(|item| item.label == "same")
        .collect::<Vec<_>>();
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(
        items[0].kind,
        Some(tower_lsp::lsp_types::CompletionItemKind::VARIABLE)
    );
}

/// The document table holds [`session::DOCS_CAP`] registrations at
/// most: the oldest evicts first, its file id's answers (the path,
/// the URI) leaving with it, and a re-registration of the evicted
/// path starts a new file id.
#[test]
fn the_document_table_stays_bounded() {
    let mut session = Session::new();
    let first = open(&mut session, "d0000.ds", "const zero = 0\n");
    for i in 1..=DOCS_CAP {
        open(&mut session, &format!("d{i:04}.ds"), "const one = 1\n");
    }
    assert!(
        session.file(&doc_path("d0000.ds")).is_none(),
        "the oldest registration left the table"
    );
    assert!(session.uri(first).is_none(), "its answers left with it");
    // The last registration stands, and the evicted path re-opens
    // onto a new file id.
    let last = format!("d{DOCS_CAP:04}.ds");
    assert!(session.file(&doc_path(&last)).is_some());
    let again = open(&mut session, "d0000.ds", "const zero = 0\n");
    assert_ne!(again, first, "a fresh registration mints a new id");
    assert_eq!(session.file(&doc_path("d0000.ds")), Some(again));
}

/// A member position answers the receiver's members: the struct's
/// fields, the inherent impl's member fns, and the UFCS free fns
/// whose first parameter takes the receiver's type.
#[test]
fn completion_answers_members_of_a_struct_receiver() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        concat!(
            "struct point { x: int, y: int }\n",
            "impl point {\n",
            "  fn norm(self) -> int {\n",
            "    self.x\n",
            "  }\n",
            "}\n",
            "fn pick(p: point) -> int {\n",
            "  p.x\n",
            "}\n",
        ),
    );
    // The cursor sits between the dot and the member of `p.x`.
    let items = session.completion(file, 7, 4).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    // Fields first (declaration order), then the inherent member, then
    // the UFCS candidate (`p.pick()` feeds `pick`'s first parameter).
    assert_eq!(labels, ["x", "y", "norm", "pick"], "{items:?}");
    assert_eq!(items[0].kind, Some(lsp::CompletionItemKind::FIELD));
    assert_eq!(items[2].kind, Some(lsp::CompletionItemKind::METHOD));
    assert_eq!(items[3].kind, Some(lsp::CompletionItemKind::FUNCTION));
}

/// The member answer rides the parse tree's own candidate spans:
/// at every dot-bearing offset of a receiver chain mixing calls,
/// fields, and parens, the tree's reading and the table's own scan
/// answer the same receiver — and a compound chain names the
/// chain's head, so the members are the head type's.
#[test]
fn member_positions_answer_the_same_through_tree_and_scan() {
    let source = concat!(
        "struct pt { v: int, w: int }\n",
        "struct wrap { inner: pt }\n",
        "fn lift(p: pt) -> pt { p }\n",
        "fn pick(w: wrap) -> int {\n",
        "  const inner = lift(w.inner)\n",
        "  (inner).v + w.inner.v\n",
        "}\n",
    );
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", source);
    let analyzed = session
        .db
        .get::<ds_query::Analyzed>(session.package_of(file))
        .expect("the package analyzes")
        .analyzed;
    let ast = session
        .db
        .get::<ds_query::ParseFile>(file)
        .expect("the parse answers")
        .ast;
    let render = |val: Option<ds_check::Val>| val.map(|val| analyzed.decls.universe.render(val.ty));
    let mut checked = 0;
    let mut line_start = 0usize;
    for line in source.lines() {
        for (byte, ch) in line.char_indices() {
            let end = byte + ch.len_utf8();
            if !line[..end].ends_with('.') {
                continue;
            }
            let dot = u32::try_from(line_start + end).expect("an offset fits u32");
            let through_tree = render(completion::receiver_val(
                &analyzed,
                ast.as_deref(),
                file,
                dot,
            ));
            let through_scan = render(completion::receiver_val(&analyzed, None, file, dot));
            assert_eq!(
                through_tree, through_scan,
                "the tree and the scan disagree at offset {dot}"
            );
            checked += 1;
        }
        line_start += line.len() + 1;
    }
    assert!(checked >= 3, "the chain carries its dots: {checked}");
    // The parenthesized receiver `(inner).` names the wrapped value's
    // type, so its members are `pt`'s own; the chain receiver
    // `w.inner.` answers the same.
    let items = session.completion(file, 5, 10).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["v", "w", "lift"], "{items:?}");
    let items = session.completion(file, 5, 23).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["v", "w", "lift"], "{items:?}");
}

/// A `self` receiver inside an inherent impl answers the impl's own
/// target members: the fields and the impl's fns.
#[test]
fn completion_answers_a_self_receiver_inside_an_inherent_impl() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        concat!(
            "struct point { x: int, y: int }\n",
            "impl point {\n",
            "  fn norm(self) -> int {\n",
            "    self.x\n",
            "  }\n",
            "}\n",
        ),
    );
    // The cursor sits between the dot and the member of `self.x`.
    let items = session.completion(file, 3, 9).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["x", "y", "norm"], "{items:?}");
    assert_eq!(items[0].kind, Some(lsp::CompletionItemKind::FIELD));
    assert_eq!(items[2].kind, Some(lsp::CompletionItemKind::METHOD));
}

/// A primitive receiver answers the ambient surface: trait members
/// through the solved instances, the inherent `default` member, and
/// the UFCS extern fns taking the primitive.
#[test]
fn completion_answers_ufcs_and_trait_candidates_of_a_string_receiver() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "fn clean(s: string) -> string {\n  s.pan\n}\n",
    );
    // The cursor sits between the dot and the typed prefix of
    // `s.pan`.
    let items = session.completion(file, 1, 6).expect("the pass runs");
    let kind = |name: &str| {
        items
            .iter()
            .find(|item| item.label == name)
            .map(|item| item.kind)
    };
    assert_eq!(
        kind("panic"),
        Some(Some(lsp::CompletionItemKind::FUNCTION)),
        "the UFCS extern fn answers as a function: {items:?}"
    );
    assert_eq!(
        kind("show"),
        Some(Some(lsp::CompletionItemKind::METHOD)),
        "the ambient `show` impl answers as a method: {items:?}"
    );
    assert_eq!(
        kind("default"),
        Some(Some(lsp::CompletionItemKind::METHOD)),
        "the ambient inherent member answers: {items:?}"
    );
}

/// A type position answers the in-scope type variables ahead of the
/// visible type names, and never the value names; `Self` answers
/// inside an impl.
#[test]
fn completion_answers_type_variables_in_type_positions() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        concat!(
            "fn first[t](v: t) -> t? {\n",
            "  none\n",
            "}\n",
            "struct point { x: int }\n",
            "impl point {\n",
            "  fn twin(self) -> Self {\n",
            "    self\n",
            "  }\n",
            "}\n",
        ),
    );
    // The cursor sits inside the return annotation's `t` of `t?`.
    let items = session.completion(file, 0, 22).expect("the pass runs");
    assert_eq!(items[0].label, "t", "{items:?}");
    assert_eq!(items[0].kind, Some(lsp::CompletionItemKind::TYPE_PARAMETER));
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    // Type names answer; the value names of the package never do.
    for name in ["string", "int", "list", "point"] {
        assert!(labels.contains(&name), "`{name}` answers: {labels:?}");
    }
    for name in ["first", "join"] {
        assert!(!labels.contains(&name), "`{name}` stays out: {labels:?}");
    }
    // The cursor sits inside the `Self` return of the impl member:
    // `Self` is a type variable in scope there.
    let items = session.completion(file, 5, 21).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(labels.contains(&"Self"), "{labels:?}");
    let self_item = items
        .iter()
        .find(|item| item.label == "Self")
        .expect("pinned");
    assert_eq!(
        self_item.kind,
        Some(lsp::CompletionItemKind::TYPE_PARAMETER)
    );
}

/// Every answer ranks by the typed prefix: exact prefix first, then
/// word-boundary matches, then substrings, then the rest.
#[test]
fn completion_ranks_by_the_typed_prefix() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        concat!(
            "const my_print = 1\n",
            "const extra = 2\n",
            "const other = 3\n",
            "fn probe() -> int {\n",
            "  print\n",
            "}\n",
        ),
    );
    // The cursor sits right after the typed prefix `print`.
    let items = session.completion(file, 4, 7).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    let idx = |name: &str| {
        labels
            .iter()
            .position(|got| *got == name)
            .unwrap_or_else(|| panic!("`{name}` answers: {labels:?}"))
    };
    // The ambient's `print` and `println` carry the exact prefix —
    // the two ranking ahead of the word-boundary match in either
    // order (their relative order follows the ambient's declaration
    // order, which a composed-tail migration moves); the
    // underscore-boundary match follows that; the non-matching rest
    // answers last.
    assert!(idx("print") < idx("my_print"), "{labels:?}");
    assert!(idx("println") < idx("my_print"), "{labels:?}");
    assert!(idx("my_print") < idx("extra"), "{labels:?}");
    assert!(idx("extra") < idx("other"), "{labels:?}");
}

/// A member position with no checked receiver falls back to the
/// ordinary scope answer and never guesses members: an unresolved
/// receiver, and a trailing dot the parse refuses, both answer scope
/// names without panicking.
#[test]
fn completion_falls_back_honestly_without_a_checked_receiver() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const broken = missing.x\n");
    // The cursor sits between the dot and the member of `missing.x`;
    // the receiver has no checked type, so the scope answer serves.
    let items = session.completion(file, 0, 22).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(
        labels.contains(&"println"),
        "an ambient name answers: {labels:?}"
    );
    assert!(
        labels.contains(&"broken"),
        "the package name answers: {labels:?}"
    );
    // A trailing dot refuses the parse: the whole file answers through
    // the degraded path, and the position still answers scope names.
    let tail = open(&mut session, "b.ds", "const tail = \"hi\".\n");
    let items = session.completion(tail, 0, 18).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(
        labels.contains(&"println"),
        "an ambient name answers: {labels:?}"
    );
}

/// The fixed skeletons answer behind a typed keyword prefix at the
/// site the probe parses name: the declaration spellings at item
/// level, the expression skeletons inside a body, the fn skeleton
/// alone inside an impl or trait member list — each carrying its
/// expansion in snippet format.
#[test]
fn snippets_answer_at_the_probe_decided_site() {
    fn snippet<'a>(
        items: &'a [lsp::CompletionItem],
        label: &str,
    ) -> Option<&'a lsp::CompletionItem> {
        items
            .iter()
            .find(|item| item.label == label && item.kind == Some(lsp::CompletionItemKind::SNIPPET))
    }
    let mut session = Session::new();
    // Top level after `st`: the struct skeleton, never a body's
    // expression skeletons.
    let item = open(&mut session, "a.ds", "const one = 1\nst\n");
    let items = session.completion(item, 1, 2).expect("the pass runs");
    let skeleton = snippet(&items, "struct").expect("the struct skeleton answers");
    assert!(
        skeleton
            .insert_text
            .as_deref()
            .is_some_and(|text| text.starts_with("struct ${1:name}"))
    );
    assert_eq!(
        skeleton.insert_text_format,
        Some(lsp::InsertTextFormat::SNIPPET)
    );
    assert!(
        snippet(&items, "if").is_none(),
        "a body skeleton stays out: {items:?}"
    );
    assert!(snippet(&items, "spawn").is_none(), "{items:?}");
    // Inside a fn body after `if`: the expression skeleton, never an
    // item-level declaration.
    let body = open(&mut session, "b.ds", "fn probe() {\n  if\n}\n");
    let items = session.completion(body, 1, 4).expect("the pass runs");
    let skeleton = snippet(&items, "if").expect("the if skeleton answers");
    assert!(
        skeleton
            .insert_text
            .as_deref()
            .is_some_and(|text| text.starts_with("if ${1:cond}"))
    );
    assert!(snippet(&items, "struct").is_none(), "{items:?}");
    // Inside an impl member list after `fn`: the fn skeleton alone.
    let member = open(&mut session, "c.ds", "impl point {\n  fn\n}\n");
    let items = session.completion(member, 1, 4).expect("the pass runs");
    let skeleton = snippet(&items, "fn").expect("the member fn skeleton answers");
    assert!(
        skeleton
            .insert_text
            .as_deref()
            .is_some_and(|text| text.starts_with("fn ${1:name}"))
    );
    assert!(snippet(&items, "struct").is_none(), "{items:?}");
    assert!(snippet(&items, "if").is_none(), "{items:?}");
}

/// The skeletons ride the ranked scope answer — behind every
/// same-prefix name match — and nothing snippet-shaped answers on an
/// empty prefix.
#[test]
fn snippets_rank_behind_prefix_matches_and_skip_the_empty_prefix() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "const spree = 1\nfn probe() {\n  sp\n}\n",
    );
    // The cursor sits right after the typed prefix `sp`.
    let items = session.completion(file, 2, 4).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    let idx = |name: &str| {
        labels
            .iter()
            .position(|got| *got == name)
            .unwrap_or_else(|| panic!("`{name}` answers: {labels:?}"))
    };
    assert!(
        idx("spree") < idx("spawn"),
        "the name match outranks the skeleton: {labels:?}"
    );
    assert!(
        idx("spawn") < idx("probe"),
        "the skeleton still outranks the non-matching rest: {labels:?}"
    );
    // The same position before any typed character (the cursor behind
    // the word start) answers no snippet at all.
    let items = session.completion(file, 2, 2).expect("the pass runs");
    assert!(
        items
            .iter()
            .all(|item| item.kind != Some(lsp::CompletionItemKind::SNIPPET)),
        "{items:?}"
    );
}

/// No skeleton answers where the server serves a position-specific
/// answer instead of the scope list: a member position (the checked
/// receiver's members, and the honest scope fallback behind an
/// unchecked dot alike) and a type position.
#[test]
fn snippets_stay_out_of_member_and_type_positions() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        concat!(
            "struct point { x: int, y: int }\n",
            "fn pick(p: point) -> int {\n",
            "  p.x\n",
            "}\n",
            "fn first[t](v: t) -> t? {\n",
            "  none\n",
            "}\n",
        ),
    );
    let no_snippets = |items: &[lsp::CompletionItem]| {
        assert!(
            items
                .iter()
                .all(|item| item.kind != Some(lsp::CompletionItemKind::SNIPPET)),
            "{items:?}"
        );
    };
    // The checked member position of `p.x`.
    no_snippets(&session.completion(file, 2, 4).expect("the pass runs"));
    // The type position inside the `t?` return annotation.
    no_snippets(&session.completion(file, 4, 22).expect("the pass runs"));
    // The unchecked-dot fallback: a member position no receiver
    // answers, however keyword-shaped the typed prefix.
    let broken = open(&mut session, "b.ds", "const broken = missing.fn\n");
    no_snippets(&session.completion(broken, 0, 24).expect("the pass runs"));
}

/// Completion inside a bare script's folded body answers the script's
/// own top-level bindings: the fold's body block names the statements
/// it folded, so the span-sliced scope walk's frame contains the
/// positions inside it. The entry reading is the bare file's own — no
/// manifest beside — and the ambient still composes.
#[test]
fn completion_inside_a_bare_script_answers_the_folded_names() {
    let mut session = Session::new();
    let file = open_bare(
        &mut session,
        "fold.ds",
        concat!(
            "const alpha = 1\n",
            "const beta = alpha + 1\n",
            "println()\n",
        ),
    );
    // The cursor sits in the last statement's argument list, behind no
    // typed prefix: the plain scope answer, unranked.
    let items = session.completion(file, 2, 8).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    let idx = |name: &str| {
        labels
            .iter()
            .position(|got| *got == name)
            .unwrap_or_else(|| panic!("`{name}` answers: {labels:?}"))
    };
    // The ambient, the fold's own `main`, then the folded bindings in
    // their source order.
    assert!(idx("println") < idx("main"), "{labels:?}");
    assert!(idx("main") < idx("alpha"), "{labels:?}");
    assert!(idx("alpha") < idx("beta"), "{labels:?}");
    assert_eq!(
        items[idx("alpha")].kind,
        Some(tower_lsp::lsp_types::CompletionItemKind::VARIABLE)
    );
    assert_eq!(
        items[idx("beta")].kind,
        Some(tower_lsp::lsp_types::CompletionItemKind::VARIABLE)
    );
    // The fold's `main` answers through the package table, whose
    // top-level bindings are constants.
    assert_eq!(
        items[idx("main")].kind,
        Some(tower_lsp::lsp_types::CompletionItemKind::CONSTANT)
    );
}

/// The same overlap shape beside the staged manifest keeps the package
/// reading: the top-level binding stays a declaration, and a position
/// inside a member fn's body answers it once, as the package's own.
#[test]
fn completion_beside_a_manifest_keeps_the_package_names() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "pkg.ds",
        "const alpha = 1\nfn read() -> int {\n  alp\n}\n",
    );
    let items = session.completion(file, 2, 5).expect("the pass runs");
    let alphas: Vec<_> = items.iter().filter(|item| item.label == "alpha").collect();
    assert_eq!(alphas.len(), 1, "one `alpha` answers");
    assert_eq!(
        alphas[0].kind,
        Some(tower_lsp::lsp_types::CompletionItemKind::CONSTANT)
    );
}

/// An import row answers the row's own vocabulary: the link-name stem
/// offers the graph's package names beside the reserved `@std`, never
/// the file's value or type scope.
#[test]
fn the_import_row_stem_answers_the_graphs_packages() {
    let mut session = linking_session();
    let file = open(
        &mut session,
        "main.ds",
        "import @\n\nfn main() -> int {\n  pick(3)\n}\n",
    );
    let items = session.completion(file, 0, 8).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(
        labels.contains(&"@std"),
        "the reserved stem is always a candidate: {labels:?}"
    );
    assert!(
        labels.contains(&"@lib"),
        "the graph's package names answer: {labels:?}"
    );
    assert!(
        labels.iter().all(|label| label.starts_with('@')),
        "no scope name leaks into the stem's answer: {labels:?}"
    );
    for item in &items {
        assert_eq!(
            item.kind,
            Some(tower_lsp::lsp_types::CompletionItemKind::MODULE),
            "a link name is a module candidate: {item:?}"
        );
    }
}

/// The stem ranks its candidates by the typed prefix, and the sigil the
/// row already spells stays out of the match (the prefix scan stops at
/// the sigil).
#[test]
fn the_stem_ranks_by_the_typed_prefix() {
    let mut session = linking_session();
    let file = open(
        &mut session,
        "main.ds",
        "import @l\n\nfn main() -> int {\n  pick(3)\n}\n",
    );
    let items = session.completion(file, 0, 9).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels.first(), Some(&"@lib"), "{labels:?}");
    assert!(
        labels.contains(&"@std"),
        "the reserved stem stays behind the prefix match: {labels:?}"
    );
}

/// A selection list answers the served dep's export names with their
/// `.dsi` typing — the same cached facts the hover tier renders — and
/// never the file's scope.
#[test]
fn the_selection_list_answers_the_served_exports() {
    let mut session = linking_session();
    let file = open(
        &mut session,
        "main.ds",
        "import @lib (p\n\nfn main() -> int {\n  pick(3)\n}\n",
    );
    let items = session.completion(file, 0, 14).expect("the pass runs");
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].label, "pick");
    assert_eq!(
        items[0].detail.as_deref(),
        Some("pub fn pick(n: int) -> int"),
        "the served declaring fact rides as the candidate's typing: {items:?}"
    );
}

/// The reserved stem's selection answers the merged ambient's exported
/// members — the namespace an `@std` selection validates against — with
/// no local or own-package name among them.
#[test]
fn the_reserved_stems_selection_answers_the_ambient_exports() {
    let mut session = linking_session();
    let file = open(
        &mut session,
        "main.ds",
        "import @std (par\n\nfn main() -> int {\n  const party = 1\n  party\n}\n",
    );
    let items = session.completion(file, 0, 16).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(
        labels.contains(&"parse_json"),
        "the ambient's exported members answer: {labels:?}"
    );
    assert!(
        !labels.contains(&"party") && !labels.contains(&"main"),
        "no local or own-package name leaks into the row's answer: {labels:?}"
    );
}

/// The reserved stem's module segment answers the module table.
#[test]
fn the_module_segment_answers_the_module_table() {
    let mut session = linking_session();
    let file = open(&mut session, "main.ds", "import @std/j\n");
    let items = session.completion(file, 0, 13).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    // The prefix match ranks the segment first; the table's rest rides
    // behind it, the rank keeping every candidate.
    assert_eq!(labels.first(), Some(&"json"), "{labels:?}");
    for module in ["io", "codec", "datetime", "error"] {
        assert!(labels.contains(&module), "`{module}` answers: {labels:?}");
    }
    assert_eq!(
        items[0].kind,
        Some(tower_lsp::lsp_types::CompletionItemKind::MODULE)
    );
}

/// A selection list of a link no surface serves answers nothing: the
/// session renders no package it cannot read, and a paren no path
/// precedes admits no name at all.
#[test]
fn an_unserved_link_or_pathless_paren_answers_nothing() {
    let mut session = linking_session();
    let file = open(
        &mut session,
        "main.ds",
        "import acme/pipe (\n\nfn main() -> int {\n  1\n}\n",
    );
    let items = session.completion(file, 0, 18).expect("the pass runs");
    assert!(items.is_empty(), "{items:?}");
    let file = open(
        &mut session,
        "other.ds",
        "import (\n\nfn main() -> int {\n  1\n}\n",
    );
    let items = session.completion(file, 0, 8).expect("the pass runs");
    assert!(items.is_empty(), "{items:?}");
}

/// A row's bytes behind a comment answer the ordinary scope: the line
/// spells no row head, so the tier never fires on a comment.
#[test]
fn a_comment_line_keeps_the_scope_answer() {
    let mut session = linking_session();
    let file = open(
        &mut session,
        "main.ds",
        "// import @lib (p\n\nfn main() -> int {\n  pick(3)\n}\n",
    );
    let items = session.completion(file, 0, 17).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(
        labels.contains(&"println"),
        "the scope answer stands: {labels:?}"
    );
    assert!(
        !labels.contains(&"pick"),
        "the served export never leaks into a comment's answer: {labels:?}"
    );
}

/// A nominal enum receiver answers its enum's cases: the written name
/// denotes the case atoms, so the case defs map back to their enum head
/// for the inherent tier. A union of enums answers both case sets.
#[test]
fn completion_answers_the_cases_of_an_enum_union() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        concat!(
            "enum color { red, green }\n",
            "enum tone { loud, quiet }\n",
            "impl tone {\n",
            "  fn volume(self) -> int { 1 }\n",
            "}\n",
            "fn f(x: color | tone) -> int {\n",
            "  const r = x.loud\n",
            "  0\n",
            "}\n",
        ),
    );
    // The cursor sits between the dot and the member of `x.loud`.
    let items = session.completion(file, 6, 14).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    let idx = |name: &str| {
        labels
            .iter()
            .position(|got| *got == name)
            .unwrap_or_else(|| panic!("`{name}` answers: {labels:?}"))
    };
    let case = lsp::CompletionItemKind::ENUM_MEMBER;
    for name in ["red", "green", "loud", "quiet"] {
        assert_eq!(items[idx(name)].kind, Some(case), "{items:?}");
    }
    assert!(idx("red") < idx("green"), "declaration order: {labels:?}");
    assert!(idx("green") < idx("loud"), "atom order: {labels:?}");
    // The head keys the inherent tier: the enum's own impl member rides
    // the receiver.
    assert_eq!(
        items[idx("volume")].kind,
        Some(lsp::CompletionItemKind::METHOD),
        "{items:?}"
    );
}

/// A member answer reads the edited declaration: the checked tables the
/// slice rides carry the engine revision, so a save re-keys them.
#[test]
fn completion_answers_the_edited_member_rows() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "struct point { x: int }\nfn f(p: point) -> int {\n  p.x\n}\n",
    );
    let labels = |session: &mut Session| -> Vec<String> {
        session
            .completion(file, 2, 4)
            .expect("the pass runs")
            .into_iter()
            .map(|item| item.label)
            .collect()
    };
    let before = labels(&mut session);
    assert_eq!(before, ["x", "f"], "the pre-edit rows: {before:?}");
    session
        .set(
            &doc_path("a.ds"),
            "struct point { x: int, y: int }\nfn f(p: point) -> int {\n  p.y\n}\n",
        )
        .expect("the edit runs");
    let after = labels(&mut session);
    assert_eq!(after, ["x", "y", "f"], "the edited rows: {after:?}");
}

/// A session whose import tier serves one `@lib` data type: `point`, a
/// flat struct the link pass mints into the document's own tables. The
/// receiver's annotated type resolves through the document's import
/// selection alone, so only the linked analysis carries its fields.
fn struct_import_session() -> Session {
    let imports: ImportProvider = std::sync::Arc::new(
        |doc: &Path,
         asts: &[std::sync::Arc<ds_parse::Ast>],
         _files: &mut dyn ds_diag::LinkFiles| {
            if doc.file_name().is_none_or(|name| name != "main.ds") {
                return None;
            }
            let fact = ds_check::TypeFact::Struct {
                fields: vec![ds_check::import::TypeField {
                    name: "x".to_owned(),
                    word: ds_check::import::TypeWord::Scalar(ds_check::import::ScalarWord::Int),
                }],
                linear: false,
                deinit: None,
            };
            let surface = ds_check::ImportSurface::Linked(ds_check::MemberSurface {
                templates: Vec::new(),
                entries: vec![ds_check::ForeignEntry {
                    name: "point".to_owned(),
                    vis: ds_check::Vis::Pub,
                    kind: ds_check::ForeignKind::Type,
                    generic: false,
                    defaulted: false,
                    decl_span: Span::new(FileId::new(u32::MAX), 0, 5),
                    sig: None,
                    row: ds_check::EffectRow::PURE,
                    caps: 0,
                    value: None,
                    ty: Some(std::sync::Arc::new(fact)),
                    link: 0,
                    origin: None,
                    via: None,
                    func: None,
                    std: false,
                }],
                impls: Vec::new(),
                inherent: Vec::new(),
                tags: Vec::new(),
            });
            let mut imports = ImportGraph::new();
            for ast in asts {
                for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
                    if let ds_parse::ItemKind::Import(import) = &item.kind {
                        imports.add(import.span, surface.clone());
                    }
                }
            }
            (!imports.is_empty()).then_some(imports)
        },
    );
    Session::with_providers(Providers {
        surfaces: no_surface(),
        imports,
        link_names: no_link_names(),
    })
}

/// A dot receiver whose type only an import selection binds answers its
/// members: the linked analysis records the parameter's type and the
/// minted field row, while the package-free query values leave the
/// annotation unknown. Hover already reads the linked bundle, so the
/// completion tier reads the same table.
#[test]
fn completion_answers_a_linked_types_members() {
    let mut session = struct_import_session();
    let file = open(
        &mut session,
        "main.ds",
        "import @lib (point)\n\nfn probe(p: point) -> int {\n  p.x\n}\n",
    );
    let items = session.completion(file, 3, 4).expect("the pass runs");
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(
        labels.contains(&"x"),
        "the imported field answers: {labels:?}"
    );
}
