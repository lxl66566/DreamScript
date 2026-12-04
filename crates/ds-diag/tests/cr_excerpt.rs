//! Excerpt rendering over a source whose last line carries a lone `\r`.

use ds_diag::{Diagnostic, ErrorCode, Files, Span, human};

/// A lone `\r` ending the file is not excerpt text: a raw CR in the rendered
/// line returns the terminal's cursor to column 0 and the caret line lands on
/// top of the excerpt.
#[test]
fn a_trailing_lone_carriage_return_stays_out_of_the_excerpt() {
    let mut files = Files::new();
    let source = "const x = 1\r";
    let file = files.add_source("t.ds", source);
    let cr = u32::try_from(source.len() - 1).expect("the fixture fits u32");
    let diag = Diagnostic::error(ErrorCode::InvalidChar, "invalid character")
        .with_primary(Span::new(file, cr, cr + 1), "not source");
    let expected = "\
error[DS1006]: invalid character
 --> t.ds:1:12
  |
1 | const x = 1
  |            ^ not source
";
    let rendered = human(&diag, &files);
    assert!(
        !rendered.contains('\r'),
        "a raw CR survives into the excerpt: {rendered:?}"
    );
    assert_eq!(rendered, expected);
}

/// The CR of a CRLF terminator is stripped from every line the excerpt shows,
/// the last one included.
#[test]
fn crlf_terminators_are_stripped_from_every_excerpt_line() {
    let mut files = Files::new();
    let file = files.add_source("t.ds", "a\r\nb\r");
    let diag = Diagnostic::error(ErrorCode::InvalidChar, "invalid character")
        .with_primary(Span::new(file, 3, 4), "second line");
    let rendered = human(&diag, &files);
    assert!(
        !rendered.contains('\r'),
        "a raw CR survives into the excerpt: {rendered:?}"
    );
    assert!(rendered.contains("2 | b\n"), "{rendered:?}");
}

/// A control scalar no terminator owns — a carriage return mid-line, the NUL
/// of a binary-ish file — draws one blank cell: drawing it raw moves the
/// terminal's cursor (a CR returns it to the column start), and the blank
/// keeps the cells the caret line counts.
#[test]
fn control_scalars_draw_one_blank_cell() {
    for raw in ['\r', '\u{0}', '\u{7}'] {
        let mut files = Files::new();
        let file = files.add_source("t.ds", &format!("a{raw}b\n"));
        let diag = Diagnostic::error(ErrorCode::InvalidChar, "invalid character")
            .with_primary(Span::new(file, 2, 3), "not source");
        let rendered = human(&diag, &files);
        assert!(
            rendered.chars().all(|c| c == '\n' || !c.is_control()),
            "a raw control scalar survives into the excerpt: {rendered:?}"
        );
        assert!(rendered.contains("\n1 | a b\n"), "{rendered:?}");
        assert!(rendered.contains("\n  |   ^ not source\n"), "{rendered:?}");
    }
}
