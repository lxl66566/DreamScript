//! The expansion's identity contract: the tree an expansion answers is a
//! fixed point (expanding it again synthesizes nothing and mints nothing
//! new), a refused argument is the only work an attribute keeps — and an
//! attribute that names nothing keeps nothing, refusing whole — and two
//! expansions of one source agree byte-for-byte.

use ds_diag::{Diagnostic, ErrorCode, Files, LabelStyle, Span};
use ds_meta::expand_derives;
use ds_parse::{Ast, ItemKind, parse};

/// Every family the ambient would answer, plus one refused name: the
/// spent arguments and the refused one share one attribute, so the
/// kept-arguments rule is under test beside the plain consumption.
const SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "enum tone { low, high }\n",
    "#[derive(show, ord, mystery)] struct p { x: int }\n",
    "#[derive(show)] #[derive(bogus)] struct q { y: int }\n",
    "#[derive()] struct r { z: int }\n",
);

/// One expansion of `SOURCE`, its diagnostics, and the tree it answers.
fn expand(source: &str) -> (Ast, Vec<Diagnostic>) {
    let mut files = Files::new();
    let id = files.add_source("m.ds", source);
    let ast = parse(&files, id).unwrap_or_else(|diags| panic!("parses: {diags:?}"));
    let (mut asts, diags) = expand_derives(std::slice::from_ref(&ast));
    (asts.remove(0).as_ref().clone(), diags)
}

/// The synthesized impls of one tree, in item order.
fn impls(ast: &Ast) -> Vec<String> {
    ast.blocks
        .iter()
        .flat_map(|block| block.items.iter())
        .filter_map(|item| match &item.kind {
            ItemKind::Impl(decl) => Some(
                decl.trait_ref
                    .as_ref()
                    .map_or_else(|| "inherent".to_owned(), |trait_ref| trait_ref.path.text()),
            ),
            _ => None,
        })
        .collect()
}

/// The derive attributes one named struct keeps, each as its argument
/// names.
fn kept_derives(ast: &Ast, struct_name: &str) -> Vec<Vec<String>> {
    ast.blocks
        .iter()
        .flat_map(|block| block.items.iter())
        .find(|item| match &item.kind {
            ItemKind::Struct(decl) => decl.name.name == struct_name,
            _ => false,
        })
        .unwrap_or_else(|| panic!("`{struct_name}` answers"))
        .attrs
        .iter()
        .filter(|attr| attr.name.name == "derive")
        .map(|attr| {
            attr.args
                .iter()
                .filter_map(|arg| arg.segments.last().map(|seg| seg.name.clone()))
                .collect()
        })
        .collect()
}

/// A spent argument never expands twice: the second expansion of one
/// tree answers the same tree, so a caller that expanded a tree itself
/// holds exactly what the `preexpanded` mark promises.
#[test]
fn expanding_an_expanded_tree_synthesizes_nothing() {
    let (once, diags) = expand(SOURCE);
    let (twice, again) = expand_derives(std::slice::from_ref(&once));
    let twice = twice.into_iter().next().expect("one tree").as_ref().clone();
    assert_eq!(impls(&once), impls(&twice), "the impl set is a fixed point");
    assert_eq!(
        once, twice,
        "the expanded tree is the expansion's fixed point"
    );
    // The refusals a kept argument reports repeat verbatim; the empty
    // list's refusal does not — the attribute names nothing, so the
    // first expansion consumes it whole and it reports exactly once.
    let messages =
        |diags: &[Diagnostic]| diags.iter().map(|d| d.message.clone()).collect::<Vec<_>>();
    assert_eq!(
        messages(&diags),
        vec![
            "`mystery` is not a derive name".to_owned(),
            "`bogus` is not a derive name".to_owned(),
            "a derive attribute names nothing: the list is empty".to_owned(),
        ],
        "each refused argument once, the empty list once"
    );
    assert_eq!(
        messages(&again),
        vec![
            "`mystery` is not a derive name".to_owned(),
            "`bogus` is not a derive name".to_owned(),
        ],
        "kept arguments re-report verbatim; the spent empty attribute does not"
    );
}

/// An attribute keeps exactly the arguments that refused, so the tree's
/// remaining work is the refusal already reported.
#[test]
fn a_kept_attribute_carries_only_the_refused_arguments() {
    let (expanded, _diags) = expand(SOURCE);
    assert_eq!(
        kept_derives(&expanded, "p"),
        vec![vec!["mystery".to_owned()]],
        "the spent `show` and `ord` arguments leave the attribute"
    );
    assert_eq!(
        kept_derives(&expanded, "q"),
        vec![vec!["bogus".to_owned()]],
        "the spent `show` attribute leaves; the refused `bogus` argument stays"
    );
    assert_eq!(
        kept_derives(&expanded, "r"),
        Vec::<Vec<String>>::new(),
        "the empty list's attribute keeps no arguments and leaves the tree"
    );
    assert_eq!(
        impls(&expanded),
        vec!["show".to_owned(), "ord".to_owned(), "show".to_owned()],
        "`p` answers its `show` and `ord` impls, `q` its one `show` impl"
    );
}

/// Two expansions of one source agree byte-for-byte: every minted span
/// follows the source order alone, never hash iteration or an address.
#[test]
fn two_expansions_of_one_source_agree() {
    let (first, first_diags) = expand(SOURCE);
    let (second, second_diags) = expand(SOURCE);
    assert_eq!(first, second);
    assert_eq!(first_diags, second_diags);
}

/// The derive attribute a fresh parse keeps, before any expansion: its
/// own span, so the empty-list refusal can pin its primary label to it.
fn parsed_derive_span(source: &str) -> Span {
    let mut files = Files::new();
    let id = files.add_source("m.ds", source);
    let ast = parse(&files, id).unwrap_or_else(|diags| panic!("parses: {diags:?}"));
    ast.blocks
        .iter()
        .flat_map(|block| block.items.iter())
        .find_map(|item| match &item.kind {
            ItemKind::Struct(decl) if decl.name.name == "r" => item
                .attrs
                .iter()
                .find(|attr| attr.name.name == "derive")
                .map(|attr| attr.span),
            _ => None,
        })
        .expect("the derive attribute parses")
}

/// An attribute that names nothing — `#[derive]` bare or `#[derive()]` —
/// refuses at the attribute's own span with one diagnostic and leaves
/// the tree carrying no kept work: the spelling's entire effect is
/// absent, so it is a refusal, never a silent no-op.
#[test]
fn an_empty_list_refuses_at_the_attribute() {
    for spelling in [
        "#[derive] struct r { z: int }",
        "#[derive()] struct r { z: int }",
    ] {
        let source = format!("tag int\n{spelling}\n");
        let span = parsed_derive_span(&source);
        let (expanded, diags) = expand(&source);
        assert_eq!(diags.len(), 1, "one refusal per empty attribute: {diags:?}");
        assert_eq!(diags[0].code, ErrorCode::DeriveEmptyList);
        assert_eq!(diags[0].code.as_str(), "DS2063");
        assert_eq!(
            diags[0]
                .labels
                .iter()
                .filter(|label| label.style == LabelStyle::Primary
                    && label.span.file == span.file
                    && label.span.start == span.start
                    && label.span.end == span.end)
                .count(),
            1,
            "the primary label covers the attribute's own bytes: {diags:?}"
        );
        assert_eq!(
            kept_derives(&expanded, "r"),
            Vec::<Vec<String>>::new(),
            "the refused attribute keeps no arguments"
        );
        // The refusal is total: expanding the expanded tree reports
        // nothing again.
        let (_, again) = expand_derives(std::slice::from_ref(&expanded));
        assert!(
            again.is_empty(),
            "the spent attribute re-reports: {again:?}"
        );
    }
}

/// A package the cold path expands through the owned entry and the same
/// package through the borrowed entry answer one expansion: the linear
/// heads are collected over the whole package either way, so a drift
/// between the two entries would only surface at one entry's callers.
#[test]
fn both_entries_answer_one_expansion() {
    let sources = [
        "struct res: ~Copyable { }\n".to_owned(),
        format!("tag int\n{SOURCE}#[derive(show)] struct holder {{ kept: res }}\n"),
    ];
    let mut files = Files::new();
    let trees: Vec<Ast> = sources
        .iter()
        .map(|source| {
            let id = files.add_source("m.ds", source);
            parse(&files, id).unwrap_or_else(|diags| panic!("parses: {diags:?}"))
        })
        .collect();
    let (borrowed, borrowed_diags) = expand_derives(&trees);
    let (owned, owned_diags) = ds_meta::expand_owned(
        trees
            .iter()
            .map(|tree| std::sync::Arc::new(tree.clone()))
            .collect(),
        &[],
    );
    let borrowed: Vec<Ast> = borrowed.iter().map(|tree| tree.as_ref().clone()).collect();
    let owned: Vec<Ast> = owned.iter().map(|tree| tree.as_ref().clone()).collect();
    assert_eq!(borrowed, owned);
    assert_eq!(borrowed_diags, owned_diags);
}
