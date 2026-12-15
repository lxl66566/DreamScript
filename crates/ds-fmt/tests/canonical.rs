//! Canonical-form suite: the zero-option form as observable behavior — square-bracket generics,
//! no angle form, no trailing commas, 2-space indent, no wrapping, one trailing
//! newline, string literals verbatim.

mod common;

use common::fmt_once;

#[test]
fn tuple_member_chains_round_trip() {
    // the positional member read renders the digits it parsed, so the
    // `.N` spelling is a fixed point: bare chains, a UFCS-composed
    // method, and the next-line dot opening all keep their members
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn p(t: (int, (int, string))) -> string { t.1.1.trim() }\n"
        ),
        "fn p(t: (int, (int, string))) -> string { t.1.1.trim() }\n"
    );
    // the next-line dot opening stays a next-line dot
    assert_eq!(
        fmt_once("t.ds", "fn q(s: string) -> string {\n  s\n    .trim()\n}\n"),
        "fn q(s: string) -> string {\n  s\n    .trim()\n}\n"
    );
}

#[test]
fn angle_generics_never_emitted() {
    assert_eq!(
        fmt_once("t.ds", "struct box[t] { item: list<int> }\n"),
        "struct box[t] { item: list[int] }\n"
    );
    assert_eq!(
        fmt_once("t.ds", "impl stack<int> { fn top(self) -> t? { self }\n}\n"),
        "impl stack[int] {\n  fn top(self) -> t? { self }\n}\n"
    );
}

#[test]
fn case_type_refs_keep_parens() {
    // `bad_number(string)` is a case-type reference, not generic application;
    // the parens must survive (the AST's delimiter field carries them).
    assert_eq!(
        fmt_once("t.ds", "type e = badnumber(string) | missing\n"),
        "type e = badnumber(string) | missing\n"
    );
}

#[test]
fn delim_field_alone_picks_the_spelling() {
    // The delimiter is carried by the AST: flipping a parsed bracket
    // application to the case-type spelling renders parens while the
    // source bytes at the same span still close with `]`, so no source
    // re-reading can be driving the choice.
    use ds_diag::Files;
    use ds_fmt::format_source;
    use ds_parse::{Delim, ItemKind, Type, parse};

    let mut files = Files::new();
    let file = files.add_source("t.ds", "type t = list[int]\n");
    let mut ast = parse(&files, file).expect("parses");
    let ItemKind::TypeAlias(alias) = &mut ast.blocks[0].items[0].kind else {
        panic!("alias item");
    };
    let Type::Path { delim, args, .. } = &mut alias.ty else {
        panic!("path type");
    };
    assert!(!args.is_empty(), "the fixture applies one argument");
    *delim = Delim::Paren;
    assert_eq!(format_source(&files, file, &ast), "type t = list(int)\n");
}

#[test]
fn a_conversion_placeholder_renders_verbatim() {
    // An `Expr::Invalid` node covers rejected source; the formatter keeps
    // its bytes as written instead of spelling a keyword over it.
    use ds_diag::Files;
    use ds_fmt::format_source;
    use ds_parse::{Expr, ItemKind, parse};

    let mut files = Files::new();
    let file = files.add_source("t.ds", "const x = 1 + 2\n");
    let mut ast = parse(&files, file).expect("parses");
    let ItemKind::Local(local) = &mut ast.blocks[0].items[0].kind else {
        panic!("local item");
    };
    let span = local.init.span();
    local.init = Expr::Invalid(span);
    assert_eq!(format_source(&files, file, &ast), "const x = 1 + 2\n");
}

#[test]
fn trailing_commas_not_emitted() {
    assert_eq!(
        fmt_once("t.ds", "fn f(a: int,\n  b: int,\n) -> int { g(a, b,) }\n"),
        "fn f(a: int, b: int) -> int { g(a, b) }\n"
    );
    assert_eq!(
        fmt_once("t.ds", "const t = (1, 2,)\n"),
        "const t = (1, 2)\n"
    );
    assert_eq!(
        fmt_once("t.ds", "fn f() { const (a, b,) = pair\n a\n}\n"),
        "fn f() {\n  const (a, b) = pair\n  a\n}\n"
    );
}

#[test]
fn one_element_tuple_keeps_its_comma() {
    // The comma alone distinguishes the tuple from a paren.
    assert_eq!(fmt_once("t.ds", "const t = (1,)\n"), "const t = (1,)\n");
    assert_eq!(fmt_once("t.ds", "const p = (1)\n"), "const p = (1)\n");
}

#[test]
fn two_space_indent() {
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn f() {\nif a {\nnursery {\ng(1)\n}\n} else {\nh(2)\n}\n}\n"
        ),
        "fn f() {\n  if a {\n    nursery {\n      g(1)\n    }\n  } else {\n    h(2)\n  }\n}\n"
    );
    // `.`-chain continuations sit at base indent + 2.
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn f() { const t = us\n  .filter((u) => u.a >= 1)\n  .map((u) => u.a)\n t\n}\n"
        ),
        "fn f() {\n  const t = us\n    .filter((u) => u.a >= 1)\n    .map((u) => u.a)\n  t\n}\n"
    );
}

#[test]
fn no_wrapping_long_lines_stay_long() {
    let long = format!("const s = \"{}\" + g(a, b, c)\n", "x".repeat(120));
    let out = fmt_once("t.ds", &long);
    assert_eq!(out, long);
}

#[test]
fn exactly_one_trailing_newline() {
    assert_eq!(fmt_once("t.ds", "tag a\n"), "tag a\n");
    assert_eq!(fmt_once("t.ds", "tag a\n\n\n"), "tag a\n");
    assert_eq!(fmt_once("t.ds", ""), "");
    assert_eq!(fmt_once("t.ds", "  \n\n\t\n"), "");
}

#[test]
fn string_literals_verbatim() {
    // Escapes, raw strings, and hash escalation re-render byte-for-byte.
    assert_eq!(
        fmt_once("t.ds", "const s = \"a $b ${x + 1} \\n \\u{1F600} \\\"\"\n"),
        "const s = \"a $b ${x + 1} \\n \\u{1F600} \\\"\"\n"
    );
    assert_eq!(
        fmt_once("t.ds", "const s = r#\"has \"quotes\" inside\"#\n"),
        "const s = r#\"has \"quotes\" inside\"#\n"
    );
    assert_eq!(
        fmt_once("t.ds", "const s = r###\"deeper \"## hash\"###\n"),
        "const s = r###\"deeper \"## hash\"###\n"
    );
}

#[test]
fn numeric_literals_print_the_canonical_bare_digits() {
    // The number-printer contract: the canonical form is the AST's bare
    // digit text, so separators are accepted input sugar the printer
    // never reproduces (radix prefixes and width suffixes keep their
    // spellings, the value is untouched), and the output is a fixed
    // point.
    assert_eq!(
        fmt_once("t.ds", "const a = 1_000_000i64\n"),
        "const a = 1000000i64\n"
    );
    assert_eq!(
        fmt_once("t.ds", "const d = 0b1010_1010u8\n"),
        "const d = 0b10101010u8\n"
    );
    assert_eq!(
        fmt_once("t.ds", "const h = 0xFF_FFu32\nconst o = 0o777_000\n"),
        "const h = 0xFFFFu32\nconst o = 0o777000\n"
    );
    assert_eq!(
        fmt_once("t.ds", "const f = 1_000.5f32\n"),
        "const f = 1000.5f32\n"
    );
    let once = fmt_once("t.ds", "const n = 1_234_567\n");
    assert_eq!(
        fmt_once("t.ds", &once),
        once,
        "the bare form is a fixed point"
    );
}

#[test]
fn inline_containers_stay_inline_multiline_open_up() {
    assert_eq!(
        fmt_once("t.ds", "struct p { x: int, y: int }\n"),
        "struct p { x: int, y: int }\n"
    );
    assert_eq!(
        fmt_once("t.ds", "struct p {\nx: int,\ny: int,\n}\n"),
        "struct p {\n  x: int\n  y: int\n}\n"
    );
    // Match arms: expression bodies keep the comma the grammar requires.
    assert_eq!(
        fmt_once("t.ds", "fn f() {\nmatch x { a => 1, _ => 2, }\n}\n"),
        "fn f() {\n  match x { a => 1, _ => 2 }\n}\n"
    );
}

#[test]
fn converted_fns_render_as_fn() {
    // A top-level `fn` converts onto the const-declaration node (one
    // binding of one lambda); the formatter renders that shape back as
    // the fn spelling — the one named-function form.
    assert_eq!(
        fmt_once("t.ds", "fn  speak ( self ) ->  string { \"\" }\n"),
        "fn speak(self) -> string { \"\" }\n"
    );
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn push[t: ~Copyable] ( s: stack[t] ) -> stack[t] {\n  s\n}\n"
        ),
        "fn push[t: ~Copyable](s: stack[t]) -> stack[t] {\n  s\n}\n"
    );
}

#[test]
fn visibility_and_attrs() {
    assert_eq!(
        fmt_once(
            "t.ds",
            "#[derive(hash, show)]\nstruct point { x: int, y: int }\n"
        ),
        "#[derive(hash, show)]\nstruct point { x: int, y: int }\n"
    );
    assert_eq!(
        fmt_once("t.ds", "pub(pkg)  fn   g ( x : int ) ->  int { x }\n"),
        "pub(pkg) fn g(x: int) -> int { x }\n"
    );
}

#[test]
fn trailing_block_sugar_keeps_the_pair_where_the_bare_form_would_reparse() {
    // `g { 42 }` cannot read as a struct literal, so the no-parens sugar
    // holds for it.
    assert_eq!(
        fmt_once("t.ds", "fn f() { g() { 42 }\n}\n"),
        "fn f() {\n  g { 42 }\n}\n"
    );
    // An empty block or a single bare path reads as a struct literal's field
    // list, so the parenthesis pair is load-bearing and stays.
    assert_eq!(
        fmt_once("t.ds", "fn f() { g() { }\n}\n"),
        "fn f() {\n  g() {}\n}\n"
    );
    assert_eq!(
        fmt_once("t.ds", "fn f() { g() { body }\n}\n"),
        "fn f() {\n  g() { body }\n}\n"
    );
    assert_eq!(
        fmt_once("t.ds", "fn f() { g() { body }.len()\n}\n"),
        "fn f() {\n  g() { body }.len()\n}\n"
    );
    assert_eq!(
        fmt_once("t.ds", "fn f() { g() { x.y }\n}\n"),
        "fn f() {\n  g { x.y }\n}\n"
    );
    // The instance selection attaches to the paren call alone.
    assert_eq!(
        fmt_once("t.ds", "fn f() { x.show() as fast { 42 }\n}\n"),
        "fn f() {\n  x.show() as fast { 42 }\n}\n"
    );
}

#[test]
fn zero_arg_case_type_refs_keep_their_parens() {
    // A case-type reference's parens are load-bearing even with no argument:
    // `badnumber` alone is the nominal path, a different parsed type. The
    // formatted line re-parses with the same delimiter and case-type reading.
    use ds_diag::Files;
    use ds_parse::{Delim, ItemKind, Type, parse};

    let src = "type e = badnumber() | missing\n";
    let out = fmt_once("t.ds", src);
    assert_eq!(out, src);

    let mut files = Files::new();
    let file = files.add_source("t.ds", &out);
    let ast = parse(&files, file).expect("the formatted line parses");
    let ItemKind::TypeAlias(alias) = &ast.blocks[0].items[0].kind else {
        panic!("alias item");
    };
    let Type::Union { left, .. } = &alias.ty else {
        panic!("union");
    };
    let Type::Path { args, delim, .. } = &**left else {
        panic!("case ref");
    };
    assert!(args.is_empty(), "the reference applies no argument");
    assert_eq!(*delim, Delim::Paren);
}

/// An inline container holding no element list prints ` {}` — one space
/// between the braces, whatever the construct: an empty struct declaration, an
/// empty tag payload, an empty enum-case payload, and a statement-less
/// one-line block all answer it.
#[test]
fn an_empty_inline_container_prints_one_space() {
    for src in [
        "tag t {}\n",
        "tag t { }\n",
        "enum e { a {} }\n",
        "enum e { a { } }\n",
        "enum e {\n  a {\n  }\n}\n",
        "fn f() { /* note */ }\n",
        "struct s {}\n",
    ] {
        common::check("empty_inline_container", src);
        let out = fmt_once("t.ds", src);
        assert!(
            !out.contains("{  "),
            "an empty container doubled its opening space:\n--- src:\n{src}--- out:\n{out}"
        );
    }
    assert_eq!(fmt_once("t.ds", "tag t { }\n"), "tag t {}\n");
    assert_eq!(fmt_once("t.ds", "enum e { a { } }\n"), "enum e { a {} }\n");
    assert_eq!(
        fmt_once("t.ds", "fn f() { /* note */ }\n"),
        "fn f() { /* note */ }\n"
    );
}
