use super::*;
use crate::tokens;

/// Byte offset of `units` UTF-16 code units into `slice`.
fn utf16_to_byte(slice: &str, units: u32) -> usize {
    let mut seen = 0u32;
    for (i, ch) in slice.char_indices() {
        if seen >= units {
            return i;
        }
        seen += u32::try_from(ch.len_utf16()).expect("a UTF-16 length fits u32");
    }
    slice.len()
}

/// Decodes a delta stream back into (source text, type index,
/// modifiers), so the exact token stream asserts in source terms.
fn decode_tokens(source: &str, data: &[lsp::SemanticToken]) -> Vec<(String, u32, u32)> {
    let mut line_starts = vec![0usize];
    for (i, b) in source.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let mut line = 0usize;
    let mut char = 0u32;
    let mut out = Vec::new();
    for token in data {
        line += token.delta_line as usize;
        char = if token.delta_line == 0 { char + token.delta_start } else { token.delta_start };
        let line_start = line_starts[line];
        let start = line_start + utf16_to_byte(&source[line_start..], char);
        let end = start + utf16_to_byte(&source[start..], token.length);
        out.push((
            source[start..end].to_owned(),
            token.token_type,
            token.token_modifiers_bitset,
        ));
    }
    out
}

/// The whole-document token stream over a representative document:
/// keywords, operators, comments (a doc run included), literals,
/// locals with shadowing, declarations of every kind, an impl's
/// `self`, a dot-call, and a type position with a variable — the
/// exact stream, in source order.
#[test]
fn semantic_tokens_answer_the_whole_document() {
    use tokens::Tok as T;

    let mut session = Session::new();
    let source = concat!(
        "// a leading comment\n",
        "/// the greeting\n",
        "const msg: string = \"hi \u{1F680}\"\n",
        "const shouty = \"hey ${msg}\"\n",
        "const ready = true\n",
        "enum color { red, green }\n",
        "struct point { x: int, y: int }\n",
        "trait pretty {\n",
        "  fn show(self) -> string {\n",
        "    \"pretty\"\n",
        "  }\n",
        "}\n",
        "impl pretty for point {\n",
        "  fn show(self) -> string {\n",
        "    \"pt\"\n",
        "  }\n",
        "}\n",
        "impl point {\n",
        "  fn norm(self) -> int {\n",
        "    self.x + self.y\n",
        "  }\n",
        "}\n",
        "fn area(p: point, scale: int) -> int {\n",
        "  var total = p.x * scale + p.y\n",
        "  const scale = 2\n",
        "  total + scale\n",
        "}\n",
        "fn wrap[t](v: t) -> t? {\n",
        "  none\n",
        "}\n",
        "fn clean() -> string {\n",
        "  str(msg)\n",
        "}\n",
        "tag marker\n",
        "const tint = red\n",
        "const mark = marker\n",
    );
    let file = open(&mut session, "a.ds", source);
    let data = session.semantic_tokens(file).expect("the pass runs");
    // The first token pins the coordinate math: the leading comment at
    // line 0, character 0, twenty UTF-16 units long.
    assert_eq!(data[0].delta_line, 0);
    assert_eq!(data[0].delta_start, 0);
    assert_eq!(data[0].length, 20);
    assert_eq!(data[0].token_type, tokens::Tok::Comment.index());

    let d = tokens::DECLARATION;
    let r = tokens::READONLY;
    let expected: Vec<(&str, u32, u32)> = vec![
        ("// a leading comment", T::Comment.index(), 0),
        ("/// the greeting", T::Comment.index(), 0),
        ("const", T::Keyword.index(), 0),
        ("msg", T::Variable.index(), d | r),
        ("string", T::Keyword.index(), 0),
        ("=", T::Operator.index(), 0),
        ("\"hi \u{1F680}\"", T::Str.index(), 0),
        ("const", T::Keyword.index(), 0),
        ("shouty", T::Variable.index(), d | r),
        ("=", T::Operator.index(), 0),
        ("hey ", T::Str.index(), 0),
        ("msg", T::Variable.index(), r),
        ("const", T::Keyword.index(), 0),
        ("ready", T::Variable.index(), d | r),
        ("=", T::Operator.index(), 0),
        ("true", T::Keyword.index(), 0),
        ("enum", T::Keyword.index(), 0),
        ("color", T::Enum.index(), d),
        ("red", T::EnumMember.index(), d),
        ("green", T::EnumMember.index(), d),
        ("struct", T::Keyword.index(), 0),
        ("point", T::Struct.index(), d),
        ("x", T::Property.index(), d),
        ("int", T::Keyword.index(), 0),
        ("y", T::Property.index(), d),
        ("int", T::Keyword.index(), 0),
        ("trait", T::Keyword.index(), 0),
        ("pretty", T::Interface.index(), d),
        ("fn", T::Keyword.index(), 0),
        ("show", T::Method.index(), d),
        ("self", T::Keyword.index(), d),
        ("->", T::Operator.index(), 0),
        ("string", T::Keyword.index(), 0),
        ("\"pretty\"", T::Str.index(), 0),
        ("impl", T::Keyword.index(), 0),
        ("pretty", T::Interface.index(), 0),
        ("for", T::Keyword.index(), 0),
        ("point", T::Struct.index(), 0),
        ("fn", T::Keyword.index(), 0),
        ("show", T::Method.index(), d),
        ("self", T::Keyword.index(), d),
        ("->", T::Operator.index(), 0),
        ("string", T::Keyword.index(), 0),
        ("\"pt\"", T::Str.index(), 0),
        ("impl", T::Keyword.index(), 0),
        ("point", T::Struct.index(), 0),
        ("fn", T::Keyword.index(), 0),
        ("norm", T::Method.index(), d),
        ("self", T::Keyword.index(), d),
        ("->", T::Operator.index(), 0),
        ("int", T::Keyword.index(), 0),
        ("self", T::Keyword.index(), 0),
        ("+", T::Operator.index(), 0),
        ("self", T::Keyword.index(), 0),
        ("fn", T::Keyword.index(), 0),
        ("area", T::Function.index(), d),
        ("p", T::Parameter.index(), d),
        ("point", T::Struct.index(), 0),
        ("scale", T::Parameter.index(), d),
        ("int", T::Keyword.index(), 0),
        ("->", T::Operator.index(), 0),
        ("int", T::Keyword.index(), 0),
        ("var", T::Keyword.index(), 0),
        ("total", T::Variable.index(), d),
        ("=", T::Operator.index(), 0),
        ("p", T::Parameter.index(), 0),
        ("*", T::Operator.index(), 0),
        ("scale", T::Parameter.index(), 0),
        ("+", T::Operator.index(), 0),
        ("p", T::Parameter.index(), 0),
        ("const", T::Keyword.index(), 0),
        ("scale", T::Variable.index(), d),
        ("=", T::Operator.index(), 0),
        ("2", T::Number.index(), 0),
        ("total", T::Variable.index(), 0),
        ("+", T::Operator.index(), 0),
        ("scale", T::Variable.index(), 0),
        ("fn", T::Keyword.index(), 0),
        ("wrap", T::Function.index(), d),
        ("t", T::TypeParam.index(), d),
        ("v", T::Parameter.index(), d),
        ("t", T::TypeParam.index(), 0),
        ("->", T::Operator.index(), 0),
        ("t", T::TypeParam.index(), 0),
        ("?", T::Operator.index(), 0),
        ("fn", T::Keyword.index(), 0),
        ("clean", T::Function.index(), d),
        ("->", T::Operator.index(), 0),
        ("string", T::Keyword.index(), 0),
        ("str", T::Function.index(), 0),
        ("msg", T::Variable.index(), r),
        ("tag", T::Keyword.index(), 0),
        ("marker", T::EnumMember.index(), d),
        ("const", T::Keyword.index(), 0),
        ("tint", T::Variable.index(), d | r),
        ("=", T::Operator.index(), 0),
        ("red", T::EnumMember.index(), 0),
        ("const", T::Keyword.index(), 0),
        ("mark", T::Variable.index(), d | r),
        ("=", T::Operator.index(), 0),
        ("marker", T::EnumMember.index(), 0),
    ];
    let got = decode_tokens(source, &data);
    let expected: Vec<(String, u32, u32)> = expected
        .into_iter()
        .map(|(text, ty, mods)| (text.to_owned(), ty, mods))
        .collect();
    assert_eq!(got, expected, "the exact token stream answers");
}

/// The honest boundaries: a name the side table records nothing for
/// stays plain — an unresolved receiver, a bare field access, an
/// unresolved dot-call member, and `none` — and a derive's
/// synthesized trees never emit (the walk reads the raw parse tree,
/// so a `derive(show)` struct carries no method tokens).
#[test]
fn semantic_tokens_stay_plain_where_nothing_answers() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "const broken = missing.x\nconst also = missing.y()\n",
    );
    let data = session.semantic_tokens(file).expect("the pass runs");
    let got = decode_tokens(
        "const broken = missing.x\nconst also = missing.y()\n",
        &data,
    );
    let texts: Vec<&str> = got.iter().map(|(text, ..)| text.as_str()).collect();
    for name in ["missing", "x", "y"] {
        assert!(!texts.contains(&name), "`{name}` stays plain: {got:?}");
    }
    assert!(
        texts.contains(&"also"),
        "the second binding's own declaration answers: {got:?}"
    );
    assert!(
        got.iter().any(|(text, ..)| text == "broken"),
        "the resolved binding still answers: {got:?}"
    );
    // The derive pin: a synthesized member would answer a method
    // token inside the attributed declaration's span.
    let derived = open(
        &mut session,
        "b.ds",
        "#[derive(show)]\nstruct pt { v: int }\n",
    );
    let data = session.semantic_tokens(derived).expect("the pass runs");
    let got = decode_tokens("#[derive(show)]\nstruct pt { v: int }\n", &data);
    assert!(
        got.iter()
            .all(|(_, ty, _)| *ty != tokens::Tok::Method.index()),
        "a derive's synthesized members never emit: {got:?}"
    );
    // `none` names the universe's unit atom; the resolver records no
    // use for it, so it stays plain.
    let optional = open(&mut session, "c.ds", "fn pick() -> int? {\n  none\n}\n");
    let data = session.semantic_tokens(optional).expect("the pass runs");
    let got = decode_tokens("fn pick() -> int? {\n  none\n}\n", &data);
    assert!(
        !got.iter().any(|(text, ..)| text == "none"),
        "`none` stays plain: {got:?}"
    );
}

/// The token stream is cached on the engine revision: two requests
/// over the same revision answer equal streams and the second never
/// walks again, an edit or a registration bumps the revision and the
/// next request walks the changed state, and a didChange shipping
/// identical content bumps nothing (the revision is the queries' own
/// clock, not a second one).
#[test]
fn semantic_tokens_answer_from_the_revision_cache() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const one = 1\n");
    let first = session.semantic_tokens(file).expect("the pass runs");
    assert_eq!(session.token_walks, 1, "the first request walks");
    let second = session.semantic_tokens(file).expect("the pass runs");
    assert_eq!(second, first, "the same revision answers the same stream");
    assert_eq!(session.token_walks, 1, "the second request hits the cache");
    // A didChange shipping identical content bumps no revision, so
    // the cache still answers.
    session
        .set(&doc_path("a.ds"), "const one = 1\n")
        .expect("the no-op change runs");
    let third = session.semantic_tokens(file).expect("the pass runs");
    assert_eq!(third, first);
    assert_eq!(session.token_walks, 1, "an unchanged revision still hits");
    // An edit with new text bumps the revision: the cached stream is
    // stale and the next request walks the edited document.
    session
        .set(&doc_path("a.ds"), "const one = 2\nconst two = one\n")
        .expect("the change runs");
    let fourth = session.semantic_tokens(file).expect("the pass runs");
    assert_eq!(session.token_walks, 2, "the edit invalidates the cache");
    assert_ne!(fourth, first, "the edited document answers its own stream");
    let got = decode_tokens("const one = 2\nconst two = one\n", &fourth);
    let texts: Vec<&str> = got.iter().map(|(text, ..)| text.as_str()).collect();
    assert!(texts.contains(&"two"), "the new binding colors: {got:?}");
    // Opening another document bumps the same global revision (the
    // stream reads package-grain queries), so this document's entry
    // invalidates too and the next request walks.
    let _other = open(&mut session, "b.ds", "const extra = one\n");
    let fifth = session.semantic_tokens(file).expect("the pass runs");
    assert_eq!(session.token_walks, 3, "a registration invalidates alike");
    assert_eq!(
        fifth, fourth,
        "the unchanged document still answers its stream"
    );
}

/// A case label in a type position colors as the enum member it names:
/// the bare `is` spelling through the case namespace, a qualified
/// reference through its enum head and case label alike.
#[test]
fn semantic_tokens_color_case_labels_in_type_positions() {
    use tokens::Tok as T;

    let mut session = Session::new();
    let source = concat!(
        "enum tone { loud, quiet }\n",
        "fn bare(v: tone) -> int {\n  if v is loud { 1 } else { 0 }\n}\n",
        "fn qualified(v: tone) -> int {\n  if v is tone::quiet { 1 } else { 0 }\n}\n",
    );
    let file = open(&mut session, "a.ds", source);
    let data = session.semantic_tokens(file).expect("the pass runs");
    let got = decode_tokens(source, &data);
    let count = |text: &str, tok: tokens::Tok| {
        got.iter()
            .filter(|(got, ty, _)| got == text && *ty == tok.index())
            .count()
    };
    // Each case label spells its declaration and its type use — the
    // bare `is` test and the qualified reference alike.
    assert_eq!(count("loud", T::EnumMember), 2, "{got:?}");
    assert_eq!(count("quiet", T::EnumMember), 2, "{got:?}");
    // `tone` spells the enum declaration and three type uses (the two
    // parameter annotations and the qualified head).
    assert_eq!(count("tone", T::Enum), 4, "{got:?}");
}
