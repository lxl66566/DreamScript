//! The expansion's identity contract: the tree an expansion answers is a
//! fixed point (expanding it again synthesizes nothing and mints nothing
//! new), a refused argument is the only work an attribute keeps, and two
//! expansions of one source agree byte-for-byte.

use ds_diag::{Diagnostic, Files};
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
    assert_eq!(
        diags.iter().map(|d| d.message.clone()).collect::<Vec<_>>(),
        again.iter().map(|d| d.message.clone()).collect::<Vec<_>>(),
        "the refusals a kept argument reports repeat verbatim"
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
