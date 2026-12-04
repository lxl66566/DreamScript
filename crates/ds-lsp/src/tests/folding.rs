use super::*;

/// The exact fold set over a document carrying every foldable shape:
/// a `##` separator section, a struct member list, a trait member list
/// with a member body, an impl member list with its member body, an
/// enum case list with a struct payload, a tag struct payload, and a
/// function body with an `if`/`else` pair.
#[test]
fn folding_ranges_answer_every_foldable_shape() {
    let mut session = Session::new();
    let source = concat!(
        "## setup\n",
        "struct dog {\n",
        "  name: string\n",
        "  age: int\n",
        "}\n",
        "\n",
        "trait pretty {\n",
        "  type Output\n",
        "  fn show(self) -> string {\n",
        "    \"pretty\"\n",
        "  }\n",
        "}\n",
        "\n",
        "impl pretty for dog {\n",
        "  fn show(self) -> string {\n",
        "    \"woof\"\n",
        "  }\n",
        "}\n",
        "\n",
        "enum tone {\n",
        "  loud {\n",
        "    volume: int\n",
        "  }\n",
        "  quiet\n",
        "}\n",
        "\n",
        "tag marker {\n",
        "  id: int\n",
        "}\n",
        "\n",
        "fn area(width: int) -> int {\n",
        "  if width > 0 {\n",
        "    width\n",
        "  } else {\n",
        "    0\n",
        "  }\n",
        "}\n",
    );
    let file = open(&mut session, "a.ds", source);
    let ranges = session.folding(file).expect("the pass runs");
    let got: Vec<(u32, u32, bool)> = ranges
        .iter()
        .map(|range| {
            (
                range.start_line,
                range.end_line,
                range.kind == Some(lsp::FoldingRangeKind::Region),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (0, 36, true),
            (1, 3, false),
            (6, 10, false),
            (8, 10, false),
            (13, 16, false),
            (14, 16, false),
            (19, 23, false),
            (20, 21, false),
            (26, 27, false),
            (30, 36, false),
            (31, 33, false),
            (33, 35, false),
        ],
        "the exact fold set answers"
    );
}

/// No foldable shape answers nothing: a one-line body and a document
/// whose parse failed both fold nothing.
#[test]
fn folding_answers_nothing_without_a_foldable_shape() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "const one = 1\nfn one_line() -> int { 1 }\n",
    );
    assert!(
        session.folding(file).expect("the pass runs").is_empty(),
        "a one-line body folds nothing"
    );
    let broken = open(&mut session, "b.ds", "const broken = ,\n");
    assert!(
        session.folding(broken).expect("the pass runs").is_empty(),
        "a poisoned parse folds nothing"
    );
}
