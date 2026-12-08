//! The derive engine: the meta-language is the language, so a
//! derive attribute expands into an ordinary impl declaration —
//! AST-level synthesis after parse, before resolution — and the
//! synthesized impl flows through the normal checker (trait coherence,
//! signature agreement) and the normal lowering. Nothing in the
//! emission paths knows a derive exists.
//!
//! `show`, `ord`, `hash`, `clone`, `default`, `from_json`, and
//! `to_json` are the families, one module each; this module
//! dispatches a derive argument to the family that owns it, and every
//! family mints through the shared vocabulary of `mint`.
//!
//! `==` refuses (equality is universal and never
//! derived); unknown names refuse naming the vocabulary; an
//! empty list refuses at the attribute (the spelling names
//! nothing, so its whole effect is absent); a
//! function-typed or `~Copyable` part refuses naming the part; a
//! generic declaration passes its check-side doors (a generic struct
//! through the added bound, a unit-only generic enum through arms that
//! resolve their case atoms over every application of the head) and the
//! runtime seam owns the refusal (one member body per impl, so a
//! receiver whose shape spans those parameters waits on the JIT's
//! per-instantiation frames); a payloaded case over a generic head
//! refuses at the attribute (no spelling resolves its atom), and so
//! does a generic enum under the constructing families (a constructed
//! case types as its own atom, never the applied head).

use ds_diag::{Diagnostic, ErrorCode, Span};
use ds_parse::{
    AssignOp, Ast, Attribute, BinaryOp, BlockExpr, CallArg, Delim, EnumCase, EnumDecl, EnumPayload,
    Expr, FieldDecl, FnDecl, Ident, ImplDecl, Item, ItemKind, Literal, LocalDecl, MatchArm, Param,
    ParamMode, Path, Pattern, Stmt, StmtKind, StrPart, StructMember, Type, TypeParam, TypeRef,
    UnaryOp,
};

mod clone;
mod codec;
mod default;
mod hash;
mod mint;
mod ord;
mod show;

use clone::clone_impl;
use codec::{driver_decode, driver_encode};
use default::{UnionDefaults, default_impl};
use hash::hash_impl;
use mint::Mint;
pub use mint::written_use_spans;
use ord::ord_impl;
use show::show_impl;

/// The derive vocabulary: the fixed family names a `#[derive(...)]` list
/// accepts, plus the serialization driver pair whose argument names the
/// driver (`to_json` the first spelling, `to_<driver>` any other — the
/// driver's own face binding answers at the check).
pub const RULED_SET: &str = "hash, show, ord, clone, default, to_<driver>, from_<driver>";

/// The hash family's fold constants: FNV-1a's offset basis and prime,
/// the same pair the builtin str/float/char hash natives hash under —
/// the basis exceeds i64's range, so the fold spells its 2^64 wrap as a
/// negated literal (the fold is mod-2^64 arithmetic either way).
const HASH_SEED: &str = "3750763034362895579";

const HASH_MIX: &str = "1099511628211";

/// The written type names the interpolation context prints itself over
/// the raw face's own words; every other part derives through a `show`
/// dispatch, the string included — its `show` is the quoted, escaped
/// face, so a derived record's text parts render the construction form.
const PRINTABLE: &[&str] = &["int", "float", "bool", "char"];

/// Expands every derive attribute in the package: fully spent attributes
/// are stripped and their impls appended beside the attributed item, an
/// attribute keeping only the arguments that refused contributes a
/// diagnostic each. Files without derive attributes come back
/// byte-identical (a plain copy).
/// `asts` may hold shared trees (`Borrow<Ast>`): the query layer
/// expands its parse memos, copying once per tree.
#[must_use]
pub fn expand<T>(asts: &[T]) -> (Vec<std::sync::Arc<Ast>>, Vec<Diagnostic>)
where
    T: std::borrow::Borrow<Ast>,
{
    let trees: Vec<&Ast> = asts.iter().map(std::borrow::Borrow::borrow).collect();
    expand_trees(&trees)
}

/// Expands the package's caller-owned trees by moving each one
/// through: nothing clones while the caller holds the sole reference
/// (`Arc::make_mut` mutates in place; a tree shared past the caller —
/// a query memo's — clones once for the expansion, exactly the copy
/// [`expand`] pays), so the cold run path never pays a deep copy.
/// `preexpanded` marks, aligned with `asts`, the trees already
/// derive-expanded (the ambient blob's decode); a marked tree must
/// carry no derive attribute and passes through untouched — the mark
/// asserts the artifact held its end of the contract, it never gates
/// behavior, because expansion consumes derive attributes and a
/// second expansion over a pre-expanded tree is the identity either
/// way. Linear heads are collected over the whole package first, marked
/// trees included, so a user derive over a linear ambient part refuses
/// identically to the borrowed expansion.
#[must_use]
pub fn expand_owned(
    mut asts: Vec<std::sync::Arc<Ast>>,
    preexpanded: &[bool],
) -> (Vec<std::sync::Arc<Ast>>, Vec<Diagnostic>) {
    let trees: Vec<&Ast> = asts.iter().map(|ast| &**ast).collect();
    let linear = linear_heads(&trees);
    let mut diags = Vec::new();
    for (index, ast) in asts.iter_mut().enumerate() {
        if preexpanded.get(index).copied().unwrap_or(false) {
            debug_assert!(
                !has_expansion(ast),
                "a pre-expanded tree carries no expansion work"
            );
        } else if has_expansion(ast) {
            expand_tree_in_place(std::sync::Arc::make_mut(ast), &linear, &mut diags);
        }
    }
    (asts, diags)
}

/// The expansion over the collected trees; see [`expand`].
fn expand_trees(asts: &[&Ast]) -> (Vec<std::sync::Arc<Ast>>, Vec<Diagnostic>) {
    if !asts.iter().any(|ast| has_expansion(ast)) {
        let cloned: Vec<std::sync::Arc<Ast>> = asts
            .iter()
            .map(|ast| std::sync::Arc::new((*ast).clone()))
            .collect();
        return (cloned, Vec::new());
    }
    let linear = linear_heads(asts);
    let mut diags = Vec::new();
    let mut out = Vec::with_capacity(asts.len());
    for &ast in asts {
        if !has_expansion(ast) {
            out.push(std::sync::Arc::new(ast.clone()));
            continue;
        }
        let mut tree = ast.clone();
        expand_tree_in_place(&mut tree, &linear, &mut diags);
        out.push(std::sync::Arc::new(tree));
    }
    (out, diags)
}

/// The in-place expansion of one tree: consumed attributes stripped,
/// their impls appended beside the attributed item.
fn expand_tree_in_place(ast: &mut Ast, linear: &[String], diags: &mut Vec<Diagnostic>) {
    // The `#[default]` member annotations are declaration data of this
    // file's enums, so the context collects once per tree ahead of the
    // walk: a field key reads an annotation only when the annotated
    // enum is declared in the same file.
    let unions = UnionDefaults::collect(
        &ast.blocks
            .iter()
            .flat_map(|b| b.items.iter())
            .collect::<Vec<_>>(),
        diags,
    );
    // The file's claim ledger, shared by every item's mint: a minted
    // span, a presenting claim, and a written span are unique across
    // the whole tree, and the minted space never covers a presenting
    // claim's byte, so the checker's span-keyed tables, the resolver's
    // use records, and the already-reported suppression never tie two
    // nodes to one byte.
    let mut claimed = mint::Claims::default();
    for block in &mut ast.blocks {
        // Drain and rebuild: synthesized impls insert beside their
        // attributed item without index arithmetic, so a derive late
        // in the block is never shifted past the walk.
        let mut rebuilt = Vec::with_capacity(block.items.len());
        for item in block.items.drain(..) {
            let (extra, attrs) = expand_item(&item, &mut claimed, &unions, linear, diags);
            let mut item = item;
            item.attrs = attrs;
            rebuilt.push(item);
            rebuilt.extend(extra);
        }
        block.items = rebuilt;
    }
}

/// Whether any item of the file carries work the expansion owns: a
/// derive attribute, a `#[default]` member annotation on an enum case,
/// or a `#[default]` attribute on an item (which the expansion refuses
/// — the annotation belongs inside an enum).
fn has_expansion(ast: &Ast) -> bool {
    ast.blocks.iter().flat_map(|b| b.items.iter()).any(|i| {
        i.attrs.iter().any(|a| a.name.name == "derive" || a.name.name == "default")
            || matches!(&i.kind, ItemKind::Enum(decl) if decl.cases.iter().any(|c| c.default.is_some()))
    })
}

/// The names of struct/enum declarations whose supers carry a negated
/// constraint (the `~Copyable` linear layer): a part of such a type
/// refuses structural derivation.
fn linear_heads(asts: &[&Ast]) -> Vec<String> {
    let mut heads = Vec::new();
    for item in asts
        .iter()
        .flat_map(|a| a.blocks.iter())
        .flat_map(|b| b.items.iter())
    {
        let (name, supers) = match &item.kind {
            ItemKind::Struct(s) => (&s.name, &s.supers),
            ItemKind::Enum(e) => (&e.name, &e.supers),
            _ => continue,
        };
        if supers.iter().any(|t| matches!(t, Type::Negation { .. })) {
            heads.push(name.name.clone());
        }
    }
    heads
}

/// Expands one item's derive attributes. Returns the synthesized impl
/// items to insert after it and the attributes the item keeps: a spent
/// derive attribute is consumed whole, one keeping a refused argument
/// keeps exactly those, so expanding an expanded tree synthesizes
/// nothing.
fn expand_item(
    item: &Item,
    claimed: &mut mint::Claims,
    unions: &UnionDefaults,
    linear: &[String],
    diags: &mut Vec<Diagnostic>,
) -> (Vec<Item>, Vec<Attribute>) {
    let mut extra = Vec::new();
    // One mint per attributed item over the tree's shared claim set:
    // every family expanding the item mints through the one allocator
    // (two families minting from scratch would hand the same byte
    // range's spans to two different name uses, and the member fn
    // declarations mint here too, so two families' fns never share one
    // span), and a presentation reaching outside the item — a union
    // default inlining the annotated enum's payload fields — claims
    // bytes no sibling mint will reuse.
    let mut mint = Mint::new(item, claimed);
    let mut attrs = Vec::with_capacity(item.attrs.len());
    for attr in &item.attrs {
        // The annotation belongs to an enum case: the item-level
        // spelling refuses and never stays on the tree.
        if attr.name.name == "default" {
            diags.push(misplaced_default(attr));
            continue;
        }
        if attr.name.name != "derive" {
            attrs.push(attr.clone());
            continue;
        }
        // An attribute that names nothing — `#[derive]` bare or
        // `#[derive()]` — refuses at its own span: the spelling's
        // entire effect is absent, and a silent no-op would leave the
        // author's words unaccounted for. There are no arguments to
        // keep, so the attribute is consumed whole.
        if attr.args.is_empty() {
            diags.push(empty_list(attr));
            continue;
        }
        let mut refused: Vec<Path> = Vec::new();
        for arg in &attr.args {
            let Some(name) = single_segment(arg) else {
                diags.push(unknown(arg.span, &arg.text()));
                refused.push(arg.clone());
                continue;
            };
            // The serialization driver pair routes by the driver name:
            // `to_<driver>`/`from_<driver>` run the one encode/decode
            // synthesis with the named driver (the walkers route every
            // per-type row through the value-tier codec face — the
            // `encodes`/`decodes` traits — the driver's own `default()`
            // seed and `enc_*`/`dec_*` members staying the construction
            // vocabulary the ambient face impls call), the driver's
            // obligation — a declared document type binding the face —
            // discharging at the check through the driver's own
            // declaration, never an engine-side registry.
            if let Some(driver) = name.strip_prefix("to_").filter(|d| !d.is_empty()) {
                let items = driver_encode(item, attr, &mut mint, linear, driver, diags);
                if items.is_empty() {
                    refused.push(arg.clone());
                }
                extra.extend(items);
            } else if let Some(driver) = name.strip_prefix("from_").filter(|d| !d.is_empty()) {
                let items = driver_decode(item, attr, &mut mint, linear, driver, diags);
                if items.is_empty() {
                    refused.push(arg.clone());
                }
                extra.extend(items);
            } else {
                let synthesized = match name {
                    "==" => {
                        diags.push(eq_refused(arg.span));
                        None
                    },
                    "show" => show_impl(item, attr, &mut mint, linear, diags),
                    "ord" => ord_impl(item, attr, &mut mint, linear, diags),
                    "hash" => hash_impl(item, attr, &mut mint, linear, diags),
                    "clone" => clone_impl(item, attr, &mut mint, linear, diags),
                    "default" => default_impl(item, attr, &mut mint, unions, linear, diags),
                    _ => {
                        diags.push(unknown(arg.span, name));
                        None
                    },
                };
                match synthesized {
                    Some(impl_item) => extra.push(impl_item),
                    None => refused.push(arg.clone()),
                }
            }
        }
        // An attribute keeps exactly the arguments that refused: a spent
        // argument never expands twice over one tree.
        if !refused.is_empty() {
            attrs.push(Attribute {
                span: attr.span,
                name: attr.name.clone(),
                args: refused,
            });
        }
    }
    (extra, attrs)
}

/// The derive name: a single-segment path argument.
fn single_segment(path: &Path) -> Option<&str> {
    match path.segments.as_slice() {
        [only] => Some(only.name.as_str()),
        _ => None,
    }
}

fn unknown(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DeriveUnknown,
        format!("`{name}` is not a derive name"),
    )
    .with_primary(span, "not in the ruled set")
    .with_note(format!("the ruled set is: {RULED_SET}"))
}

/// The empty-list refusal: the attribute names no family, so there is
/// no expansion to owe and no argument to keep.
fn empty_list(attr: &Attribute) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DeriveEmptyList,
        "a derive attribute names nothing: the list is empty",
    )
    .with_primary(attr.span, "this derive names no family")
    .with_note(format!("the ruled set is: {RULED_SET}"))
}

/// A `#[default]` attribute on an item: the annotation belongs to an
/// enum case, the union member a default derivation reads.
fn misplaced_default(attr: &Attribute) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DeriveMemberAnnotation,
        "`#[default]` annotates an enum case, the union member a default derives over",
    )
    .with_primary(
        attr.span,
        "place the annotation on one case inside the enum",
    )
}

fn eq_refused(span: Span) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DeriveEqRefused,
        "`==` is universal structural equality and is never derived",
    )
    .with_primary(span, "remove `==` from the derive list")
    .with_note(
        "equality stays bit-structural; hash is bucket behavior over it: equal values hash equal, \
         unequal values may collide, the float fold's `-0.0`/NaN canonicalization a legal \
         collision",
    )
}

/// The first payloaded case of a generic enum: the pattern seam's
/// refusal site. A unit-only generic enum derives — its synthesized
/// arms resolve their atoms over every application of the head — while
/// a payloaded case's shape is a per-instantiation fact, so no spelling
/// resolves its atom ahead of any runtime question.
fn payloaded_case_of_generic(item: &Item) -> Option<&EnumCase> {
    let ItemKind::Enum(decl) = &item.kind else {
        return None;
    };
    (!decl.generics.is_empty())
        .then(|| {
            decl.cases
                .iter()
                .find(|case| !matches!(case.payload, EnumPayload::None))
        })
        .flatten()
}

/// A payloaded case over a generic head refuses the matching families:
/// the synthesized arms cannot check, since the case resolves no atom
/// in any spelling. A unit-only generic enum passes; the runtime seam
/// owns its refusal.
fn payloaded_refused(case: &EnumCase, family: &str) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DeriveGenericRefused,
        format!("derive `{family}` refuses a payloaded case over a generic head"),
    )
    .with_primary(
        case.span,
        "this case's pattern resolves no atom over the generic head",
    )
    .with_note(
        "the payload's shape is a per-instantiation fact; a unit-only generic enum derives, the \
         runtime seam owning its refusal",
    )
}

/// A generic enum refuses the constructing families: the synthesized
/// body constructs a case, and a constructed case types as its own
/// atom, never the applied head — the checker's seam, ahead of any
/// runtime question. A generic struct passes: its parts dispatch
/// through the added bound and the runtime seam owns the refusal.
fn generic_refused(span: Span, family: &str) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DeriveGenericRefused,
        format!("derive `{family}` refuses a generic enum"),
    )
    .with_primary(span, "this enum carries its own type parameters")
    .with_note(
        "the synthesized body constructs a case, and a constructed case types as its own atom, \
         never the applied head",
    )
}

/// A part (field or payload element) that refuses structural derivation.
fn part_refused(span: Span, family: &str, what: &str, part: &str, because: &str) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DerivePartRefused,
        format!("derive `{family}` refuses the {what} `{part}`: {because}"),
    )
    .with_primary(span, format!("this part carries no structural {family}"))
}

/// The non-data refusal every family shares.
fn non_data_refused(attr: &Attribute) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::DeriveNonDataItem,
        "a derive applies to a struct, enum, or tag declaration",
    )
    .with_primary(attr.span, "this declaration derives nothing")
}
