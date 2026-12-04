//! Translations between the engine's source coordinates and LSP's: byte
//! offsets against the negotiated position encoding's columns (the
//! handshake picks the unit — byte, UTF-16 code unit, or code point —
//! and every fold names it, never assuming two are equal), diagnostic
//! and symbol mappings over the parse tree.

use ds_check::ScopeKind;
use ds_diag::{Diagnostic, FileId, Files, LabelStyle, Severity, Span};
use ds_parse::{Ast, Expr, Ident, Item, ItemKind, Pattern};
use tower_lsp::lsp_types as lsp;

use crate::LinkedKind;

/// The position encoding the handshake negotiated: the column unit
/// every client position speaks. The house spans are byte offsets, so
/// UTF-8 is the native pick when the client offers it; UTF-16 is the
/// protocol's default when nothing is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Encoding {
    /// Byte columns, the registry's own offsets.
    Utf8,
    /// UTF-16 code-unit columns.
    #[default]
    Utf16,
    /// Unicode code-point columns.
    Utf32,
}

impl Encoding {
    /// The encoding one capability spelling names, `None` for anything
    /// else (an unknown spelling cannot be honored).
    pub(crate) fn from_lsp(kind: &lsp::PositionEncodingKind) -> Option<Self> {
        match kind.as_str() {
            "utf-8" => Some(Self::Utf8),
            "utf-16" => Some(Self::Utf16),
            "utf-32" => Some(Self::Utf32),
            _ => None,
        }
    }

    /// The capability spelling the answer carries.
    pub(crate) fn to_lsp(self) -> lsp::PositionEncodingKind {
        match self {
            Self::Utf8 => lsp::PositionEncodingKind::UTF8,
            Self::Utf16 => lsp::PositionEncodingKind::UTF16,
            Self::Utf32 => lsp::PositionEncodingKind::UTF32,
        }
    }

    /// One character's column count.
    fn char_units(self, ch: char) -> u32 {
        match self {
            Self::Utf8 => u32::try_from(ch.len_utf8()).expect("a UTF-8 length fits u32"),
            Self::Utf16 => u32::try_from(ch.len_utf16()).expect("a UTF-16 length fits u32"),
            Self::Utf32 => 1,
        }
    }

    /// The column count of one byte slice of source.
    fn units(self, text: &str) -> u32 {
        match self {
            Self::Utf8 => u32::try_from(text.len()).expect("a byte length fits u32"),
            Self::Utf32 => u32::try_from(text.chars().count()).expect("a char count fits u32"),
            Self::Utf16 => text.chars().map(|ch| self.char_units(ch)).sum(),
        }
    }

    /// The unit's own name, for a refusal that names the column.
    fn unit_name(self) -> &'static str {
        match self {
            Self::Utf8 => "byte",
            Self::Utf16 => "UTF-16 unit",
            Self::Utf32 => "code point",
        }
    }
}

/// The LSP completion-item kind of one scope kind.
pub(crate) fn completion_kind(kind: ScopeKind) -> lsp::CompletionItemKind {
    match kind {
        ScopeKind::Fn => lsp::CompletionItemKind::FUNCTION,
        ScopeKind::Const => lsp::CompletionItemKind::CONSTANT,
        ScopeKind::Var | ScopeKind::Let | ScopeKind::Param => lsp::CompletionItemKind::VARIABLE,
        ScopeKind::Struct | ScopeKind::TypeAlias => lsp::CompletionItemKind::STRUCT,
        ScopeKind::Enum | ScopeKind::Tag => lsp::CompletionItemKind::ENUM,
        ScopeKind::Case => lsp::CompletionItemKind::ENUM_MEMBER,
        ScopeKind::Trait => lsp::CompletionItemKind::INTERFACE,
    }
}

/// The LSP completion-item kind of one served export tier.
pub(crate) fn linked_kind(kind: LinkedKind) -> lsp::CompletionItemKind {
    match kind {
        LinkedKind::Fn | LinkedKind::Extern => lsp::CompletionItemKind::FUNCTION,
        LinkedKind::Binding => lsp::CompletionItemKind::CONSTANT,
        LinkedKind::Type => lsp::CompletionItemKind::STRUCT,
    }
}

/// The LSP position of one byte offset: 0-based line, character counted
/// in the negotiated encoding's columns from the line's start.
pub(crate) fn position(files: &Files, file: FileId, byte: u32, enc: Encoding) -> lsp::Position {
    let location = files.location(file, byte);
    let line = files.line_span(file, location.line);
    let source = files.source(file);
    let units = enc.units(&source[line.start as usize..byte as usize]);
    lsp::Position::new(location.line - 1, units)
}

/// The byte offset of one LSP position, clamped into the document: a
/// line past the end lands on the last line, a character past the line
/// on the line's end, and a column inside a character (a position the
/// client should never send) on the character's start. The request
/// positions' fold — a hover on a stale document still answers.
pub(crate) fn offset(files: &Files, file: FileId, pos: lsp::Position, enc: Encoding) -> u32 {
    // The client's line is a raw u32 and may sit far past the document
    // (u32::MAX included); the 1-based registry line clamps in u64 before
    // it converts back.
    let line = (u64::from(pos.line) + 1).min(u64::from(files.line_count(file)));
    let line = u32::try_from(line).expect("the clamped line fits u32");
    let span = files.line_span(file, line);
    let source = files.source(file);
    let mut byte = span.start;
    let mut units = 0;
    for ch in source[span.start as usize..span.end as usize].chars() {
        let units_next = units + enc.char_units(ch);
        if units_next > pos.character {
            break;
        }
        units = units_next;
        byte += u32::try_from(ch.len_utf8()).expect("a UTF-8 length fits u32");
    }
    byte
}

/// The byte offset of one didChange position, refused instead of
/// clamped: the range's own bounds are the client's claim about the
/// shared document, and a claim past the document's lines or a line's
/// columns means the two copies have already diverged — splicing at a
/// guess would desync the server's copy permanently behind the client's
/// back. The line must exist, the column must sit on the line's own
/// character boundaries (the line's end included, its terminator's
/// never).
pub(crate) fn strict_offset(
    files: &Files,
    file: FileId,
    pos: lsp::Position,
    enc: Encoding,
) -> Result<u32, String> {
    let count = files.line_count(file);
    if pos.line >= count {
        return Err(format!(
            "a change range's line {} sits past the document's {count} lines",
            pos.line
        ));
    }
    let span = files.line_span(file, pos.line + 1);
    let source = files.source(file);
    let mut byte = span.start;
    let mut units = 0;
    for ch in source[span.start as usize..span.end as usize].chars() {
        if units >= pos.character {
            break;
        }
        let step = enc.char_units(ch);
        if units + step > pos.character {
            return Err(format!(
                "a change range's column {} on line {} sits inside a character",
                pos.character, pos.line
            ));
        }
        units += step;
        byte += u32::try_from(ch.len_utf8()).expect("a UTF-8 length fits u32");
    }
    if units < pos.character {
        return Err(format!(
            "a change range's column {} sits past line {}'s {units} {}",
            pos.character,
            pos.line,
            enc.unit_name()
        ));
    }
    Ok(byte)
}

/// The byte offsets of one change's range over a registry that already
/// indexes the exact text the range addresses: the strict fold
/// [`strict_offset`] does, with the inverted-range refusal. The ranged
/// didChange reads these off the session's own registry — the index is
/// already there — so no second line index is built per change.
pub(crate) fn change_bounds(
    files: &Files,
    file: FileId,
    range: lsp::Range,
    enc: Encoding,
) -> Result<(u32, u32), String> {
    let start = strict_offset(files, file, range.start, enc)?;
    let end = strict_offset(files, file, range.end, enc)?;
    if start > end {
        return Err(format!(
            "a change range ends before it starts: {start} > {end}"
        ));
    }
    Ok((start, end))
}

/// The column count of one byte span of source in the negotiated
/// encoding: the semantic-token stream's lengths speak the same unit
/// its positions do.
pub(crate) fn span_units(source: &str, start: u32, end: u32, enc: Encoding) -> u32 {
    enc.units(&source[start as usize..end as usize])
}

/// The new text of one byte range replaced by `new_text`: the splice
/// both change paths land on.
pub(crate) fn splice(source: &str, start: u32, end: u32, new_text: &str) -> String {
    let mut out = String::with_capacity(source.len() + new_text.len());
    out.push_str(&source[..start as usize]);
    out.push_str(new_text);
    out.push_str(&source[end as usize..]);
    out
}

/// The LSP range of one span, folded into the file's current bounds (a
/// span that predates an edit degrades to the end, like the render
/// paths).
pub(crate) fn range(files: &Files, span: Span, enc: Encoding) -> lsp::Range {
    let span = files.clamp_span(span);
    lsp::Range::new(
        position(files, span.file, span.start, enc),
        position(files, span.file, span.end, enc),
    )
}

/// The LSP range of a byte span inside a text the session holds no
/// registry file for (a served member's own text): 0-based lines and
/// UTF-16 columns, the same coordinates [`position`] answers. A span
/// off a char boundary or past the text answers none.
pub(crate) fn range_in(text: &str, start: u32, end: u32, enc: Encoding) -> Option<lsp::Range> {
    let at = |byte: u32| -> Option<lsp::Position> {
        let before = text.get(..byte as usize)?;
        let line = u32::try_from(before.matches('\n').count()).ok()?;
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let units = enc.units(&before[line_start..]);
        Some(lsp::Position::new(line, units))
    };
    Some(lsp::Range::new(at(start)?, at(end)?))
}

/// The LSP severity of one engine severity: only error and warning exist
/// in the engine.
fn severity(severity: Severity) -> lsp::DiagnosticSeverity {
    match severity {
        Severity::Error => lsp::DiagnosticSeverity::ERROR,
        Severity::Warning => lsp::DiagnosticSeverity::WARNING,
    }
}

/// One engine diagnostic as an LSP diagnostic of `file`: the range is
/// the file's own label (the primary one, else the first), the other
/// labels become related locations when their file has a client URI
/// (same-file labels included, under the document's own URI), and the
/// notes join the message. `None` when no label addresses `file`, so
/// per-file publication is the ambient filter: the ambient's own
/// diagnostics never carry a label in a document.
pub(crate) fn diagnostic(
    files: &Files,
    enc: Encoding,
    uri_of: &dyn Fn(FileId) -> Option<lsp::Url>,
    diag: &Diagnostic,
    file: FileId,
) -> Option<lsp::Diagnostic> {
    let focus = diag
        .labels
        .iter()
        .enumerate()
        .find(|(_, label)| label.span.file == file && label.style == LabelStyle::Primary)
        .or_else(|| {
            diag.labels
                .iter()
                .enumerate()
                .find(|(_, label)| label.span.file == file)
        })
        .map(|(index, _)| index)?;
    let focus_span = diag.labels[focus].span;
    let mut message = diag.message.clone();
    for note in &diag.notes {
        message.push('\n');
        message.push_str(note);
    }
    let related = diag
        .labels
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != focus)
        .filter_map(|(_, label)| {
            let uri = uri_of(label.span.file)?;
            Some(lsp::DiagnosticRelatedInformation {
                location: lsp::Location {
                    uri,
                    range: range(files, label.span, enc),
                },
                message: label.label.clone(),
            })
        })
        .collect::<Vec<_>>();
    Some(lsp::Diagnostic {
        range: range(files, focus_span, enc),
        severity: Some(severity(diag.severity)),
        code: Some(lsp::NumberOrString::String(diag.code.to_string())),
        source: Some("ds".to_owned()),
        message,
        related_information: (!related.is_empty()).then_some(related),
        ..lsp::Diagnostic::default()
    })
}

/// The names one pattern binds, in source order (a plain binding has
/// one).
fn pattern_names(pattern: &Pattern, out: &mut Vec<Ident>) {
    match pattern {
        Pattern::Binding { name, .. } => out.push(name.clone()),
        Pattern::Call { args, .. } => {
            for arg in args {
                pattern_names(arg, out);
            }
        },
        Pattern::Struct { fields, .. } => {
            for (field, pat) in fields {
                match pat {
                    Some(pat) => pattern_names(pat, out),
                    // Punning: the field name binds itself.
                    None => out.push(field.clone()),
                }
            }
        },
        Pattern::Tuple { pats, .. } | Pattern::Or { pats, .. } => {
            for pat in pats {
                pattern_names(pat, out);
            }
        },
        // Wildcard, literal, and path patterns bind nothing.
        _ => {},
    }
}

/// The LSP symbol kind of one top-level item. LSP has no alias kind, so
/// a type alias takes the closest named-type kind (type parameter).
fn symbol_kind(kind: &ItemKind) -> lsp::SymbolKind {
    match kind {
        // A written `fn` converts onto a const binding of a lambda at
        // parse time, so the initializer decides the function kind.
        ItemKind::Local(local) => {
            if matches!(local.init, Expr::Lambda { .. }) {
                lsp::SymbolKind::FUNCTION
            } else if local.mutable {
                lsp::SymbolKind::VARIABLE
            } else {
                lsp::SymbolKind::CONSTANT
            }
        },
        ItemKind::Fn(_) | ItemKind::ExternFn(_) => lsp::SymbolKind::FUNCTION,
        ItemKind::Struct(_) => lsp::SymbolKind::STRUCT,
        ItemKind::Enum(_) => lsp::SymbolKind::ENUM,
        ItemKind::Tag(_) => lsp::SymbolKind::ENUM_MEMBER,
        ItemKind::TypeAlias(_) => lsp::SymbolKind::TYPE_PARAMETER,
        ItemKind::Trait(_) => lsp::SymbolKind::INTERFACE,
        ItemKind::Import(_) => lsp::SymbolKind::NAMESPACE,
        ItemKind::Impl(_) | ItemKind::Platform(_) => lsp::SymbolKind::MODULE,
    }
}

/// One item as a symbol, or `None` when it carries no name (`impl` and
/// `platform` blocks: the impl's target is a type expression, the
/// platform's name a plain string literal — both wait for a later slice).
fn symbol(files: &Files, enc: Encoding, item: &Item) -> Option<lsp::DocumentSymbol> {
    let (name, name_span, kind) = match &item.kind {
        ItemKind::Local(local) => {
            let mut names = Vec::new();
            pattern_names(&local.pat, &mut names);
            let name = names
                .iter()
                .map(|ident| ident.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let span = names.first().map_or(item.span, |ident| ident.span);
            (name, span, symbol_kind(&item.kind))
        },
        ItemKind::Fn(decl) | ItemKind::ExternFn(decl) => (
            decl.name.name.clone(),
            decl.name.span,
            symbol_kind(&item.kind),
        ),
        ItemKind::Struct(decl) => (
            decl.name.name.clone(),
            decl.name.span,
            symbol_kind(&item.kind),
        ),
        ItemKind::Enum(decl) => (
            decl.name.name.clone(),
            decl.name.span,
            symbol_kind(&item.kind),
        ),
        ItemKind::Tag(decl) => (
            decl.name.name.clone(),
            decl.name.span,
            symbol_kind(&item.kind),
        ),
        ItemKind::TypeAlias(decl) => (
            decl.name.name.clone(),
            decl.name.span,
            symbol_kind(&item.kind),
        ),
        ItemKind::Trait(decl) => (
            decl.name.name.clone(),
            decl.name.span,
            symbol_kind(&item.kind),
        ),
        ItemKind::Import(decl) => {
            let name = decl.alias.as_ref().map_or_else(
                || {
                    let mut path = String::new();
                    if decl.path.at_sign {
                        path.push('@');
                    }
                    path.push_str(
                        &decl
                            .path
                            .segments
                            .iter()
                            .map(|segment| segment.name.as_str())
                            .collect::<Vec<_>>()
                            .join("/"),
                    );
                    path
                },
                |alias| alias.name.clone(),
            );
            (name, decl.path.span, symbol_kind(&item.kind))
        },
        ItemKind::Impl(_) | ItemKind::Platform(_) => return None,
    };
    if name.is_empty() {
        return None;
    }
    Some(lsp::DocumentSymbol {
        name,
        detail: None,
        kind,
        tags: None,
        // The protocol requires the field, but `tags` carries the same
        // information; both stay unset.
        #[allow(deprecated)]
        deprecated: None,
        range: range(files, item.span, enc),
        selection_range: range(files, name_span, enc),
        children: None,
    })
}

/// The top-level symbols of one parse tree: every named top-level item of
/// every block, flat (members stay inside the item's range until a
/// nested slice answers them).
pub(crate) fn symbols(files: &Files, ast: &Ast, enc: Encoding) -> Vec<lsp::DocumentSymbol> {
    ast.blocks
        .iter()
        .flat_map(|block| block.items.iter())
        .filter_map(|item| symbol(files, enc, item))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(source: &str) -> (Files, FileId) {
        let mut files = Files::new();
        let file = files.add_source("t.ds", source);
        (files, file)
    }

    /// The ranged didChange's own path: the offsets fold against a
    /// registry that already indexes the text, then the splice runs.
    fn apply_change(source: &str, range: lsp::Range, new_text: &str) -> Result<String, String> {
        apply_change_as(source, range, new_text, Encoding::Utf16)
    }

    /// [`apply_change`] over a chosen encoding: the negotiated unit the
    /// handshake picked decides what a position's column counts.
    fn apply_change_as(
        source: &str,
        range: lsp::Range,
        new_text: &str,
        enc: Encoding,
    ) -> Result<String, String> {
        let (files, file) = files(source);
        let (start, end) = change_bounds(&files, file, range, enc)?;
        Ok(splice(files.source(file), start, end, new_text))
    }

    #[test]
    fn ascii_positions_round_trip() {
        let (files, file) = files("abc\ndef\n");
        assert_eq!(
            offset(&files, file, lsp::Position::new(0, 2), Encoding::Utf16),
            2
        );
        assert_eq!(
            offset(&files, file, lsp::Position::new(1, 0), Encoding::Utf16),
            4
        );
        assert_eq!(
            position(&files, file, 6, Encoding::Utf16),
            lsp::Position::new(1, 2)
        );
        assert_eq!(
            position(&files, file, 8, Encoding::Utf16),
            lsp::Position::new(2, 0)
        );
    }

    #[test]
    fn astral_characters_count_two_utf16_units() {
        let (files, file) = files("🚀x\ny");
        // The rocket is 4 bytes and 2 UTF-16 units; `x` starts at byte 4.
        assert_eq!(
            offset(&files, file, lsp::Position::new(0, 2), Encoding::Utf16),
            4
        );
        assert_eq!(
            offset(&files, file, lsp::Position::new(0, 3), Encoding::Utf16),
            5
        );
        assert_eq!(
            position(&files, file, 4, Encoding::Utf16),
            lsp::Position::new(0, 2)
        );
        assert_eq!(
            position(&files, file, 5, Encoding::Utf16),
            lsp::Position::new(0, 3)
        );
        assert_eq!(
            position(&files, file, 6, Encoding::Utf16),
            lsp::Position::new(1, 0)
        );
        // A position inside the surrogate pair clamps to the rocket's
        // start, never into its bytes.
        assert_eq!(
            offset(&files, file, lsp::Position::new(0, 1), Encoding::Utf16),
            0
        );
    }

    #[test]
    fn request_positions_clamp_into_the_document() {
        let (files, file) = files("one\ntwo\n");
        // A line past the end lands on the last (empty) line; a character
        // past the line end on the line's end.
        assert_eq!(
            offset(&files, file, lsp::Position::new(9, 0), Encoding::Utf16),
            8
        );
        assert_eq!(
            offset(&files, file, lsp::Position::new(0, 99), Encoding::Utf16),
            3
        );
        assert_eq!(
            offset(&files, file, lsp::Position::new(1, 99), Encoding::Utf16),
            7
        );
    }

    #[test]
    fn extreme_request_positions_clamp_instead_of_overflow() {
        let (files, file) = files("one\ntwo\n");
        // A u32::MAX line must clamp to the last line (the 1-based
        // registry line would overflow the client's raw u32 otherwise).
        assert_eq!(
            offset(
                &files,
                file,
                lsp::Position::new(u32::MAX, 0),
                Encoding::Utf16
            ),
            8
        );
        assert_eq!(
            offset(
                &files,
                file,
                lsp::Position::new(u32::MAX, u32::MAX),
                Encoding::Utf16
            ),
            8
        );
        // A character past a line's end lands on that line's end
        // (`one\ntwo\n` has an empty third line starting at byte 8).
        assert_eq!(
            offset(
                &files,
                file,
                lsp::Position::new(1, u32::MAX),
                Encoding::Utf16
            ),
            7
        );
        assert_eq!(
            offset(
                &files,
                file,
                lsp::Position::new(2, u32::MAX),
                Encoding::Utf16
            ),
            8
        );
    }

    #[test]
    fn change_lines_past_the_document_refuse() {
        let (files, file) = files("one\ntwo\n");
        // Line 2 exists (the trailing newline's own empty line); line 3
        // does not. The client claiming it has diverged from the server's
        // copy, so the change refuses instead of guessing.
        assert!(strict_offset(&files, file, lsp::Position::new(2, 0), Encoding::Utf16).is_ok());
        let error = strict_offset(&files, file, lsp::Position::new(3, 0), Encoding::Utf16)
            .expect_err("the line is past the document");
        assert!(error.contains("past the document"), "{error}");
        assert!(
            strict_offset(
                &files,
                file,
                lsp::Position::new(u32::MAX, 0),
                Encoding::Utf16
            )
            .is_err()
        );
    }

    #[test]
    fn change_columns_past_the_line_refuse() {
        let (files, file) = files("one\n\u{1f680}x\n");
        // The line's end is a legal column (an insert at the end); one
        // past it refuses, and so does a column inside the rocket —
        // the client's copy disagrees with the server's about what the
        // line even holds.
        assert!(strict_offset(&files, file, lsp::Position::new(0, 3), Encoding::Utf16).is_ok());
        let error = strict_offset(&files, file, lsp::Position::new(0, 4), Encoding::Utf16)
            .expect_err("the column is past the line");
        assert!(error.contains("past line"), "{error}");
        let error = strict_offset(&files, file, lsp::Position::new(1, 1), Encoding::Utf16)
            .expect_err("the column sits inside the rocket");
        assert!(error.contains("inside a character"), "{error}");
        // The line's end is its own column: two units of rocket plus
        // the x make three.
        assert!(strict_offset(&files, file, lsp::Position::new(1, 3), Encoding::Utf16).is_ok());
        assert!(strict_offset(&files, file, lsp::Position::new(1, 4), Encoding::Utf16).is_err());
    }

    #[test]
    fn same_file_secondary_labels_ride_as_related() {
        let mut files = Files::new();
        let here = files.add_source("a.ds", "const one = 1\nconst one = 2\n");
        let first = Span::new(here, 6, 9);
        let later = Span::new(here, 20, 23);
        let diag = Diagnostic::error(
            ds_diag::ErrorCode::DuplicateDefinition,
            "`one` is already defined",
        )
        .with_secondary(first, "first defined here")
        .with_primary(later, "redefined here");
        let uri_of =
            |file: FileId| (file == here).then(|| lsp::Url::parse("file:///a.ds").unwrap());
        let mapped = diagnostic(&files, Encoding::Utf16, &uri_of, &diag, here)
            .expect("the primary label addresses this file");
        assert_eq!(mapped.range.start.line, 1);
        assert_eq!(mapped.range.start.character, 6);
        assert_eq!(mapped.range.end.character, 9);
        // The same file's secondary label rides along under the
        // document's own URI instead of being dropped.
        let related = mapped
            .related_information
            .as_ref()
            .expect("the same-file label is a related location");
        assert_eq!(related.len(), 1, "{related:?}");
        assert_eq!(
            related[0].location.uri,
            lsp::Url::parse("file:///a.ds").unwrap()
        );
        assert_eq!(related[0].location.range.start.line, 0);
        assert_eq!(related[0].location.range.start.character, 6);
        assert_eq!(related[0].location.range.end.character, 9);
        assert_eq!(related[0].message, "first defined here");
    }

    #[test]
    fn crlf_terminators_stay_out_of_lines() {
        let (files, file) = files("a\r\nb\r\n");
        assert_eq!(files.line_count(file), 3);
        assert_eq!(
            offset(&files, file, lsp::Position::new(1, 0), Encoding::Utf16),
            3
        );
        assert_eq!(
            position(&files, file, 4, Encoding::Utf16),
            lsp::Position::new(1, 1)
        );
    }

    #[test]
    fn a_diagnostic_maps_its_own_file_label() {
        let mut files = Files::new();
        let here = files.add_source("a.ds", "const one = 1\n");
        let there = files.add_source("b.ds", "const one = 2\n");
        let diag = Diagnostic::error(
            ds_diag::ErrorCode::DuplicateDefinition,
            "two definitions claim `one`",
        )
        .with_primary(Span::new(here, 6, 9), "a later definition")
        .with_secondary(Span::new(there, 6, 9), "the first definition");
        let uri_of =
            |file: FileId| (file == there).then(|| lsp::Url::parse("file:///b.ds").unwrap());
        let mapped = diagnostic(&files, Encoding::Utf16, &uri_of, &diag, here)
            .expect("the primary label addresses this file");
        assert_eq!(mapped.range.start.line, 0);
        assert_eq!(mapped.range.start.character, 6);
        assert_eq!(mapped.range.end.character, 9);
        assert_eq!(mapped.severity, Some(lsp::DiagnosticSeverity::ERROR));
        assert_eq!(
            mapped.code,
            Some(lsp::NumberOrString::String("DS2005".to_owned()))
        );
        assert_eq!(
            mapped.related_information.as_ref().map(Vec::len),
            Some(1),
            "the other file's label rides along when it has a URI"
        );
        // Publishing the same diagnostic into the other file maps its own
        // label there; a diagnostic with no label in the file maps to
        // nothing (the ambient filter).
        let other = diagnostic(&files, Encoding::Utf16, &uri_of, &diag, there)
            .expect("the secondary label maps");
        assert_eq!(other.range.start.character, 6);
        let elsewhere = files.add_source("c.ds", "\n");
        assert!(
            diagnostic(&files, Encoding::Utf16, &uri_of, &diag, elsewhere).is_none(),
            "a diagnostic with no label in the file publishes nothing"
        );
    }

    #[test]
    fn symbols_carry_names_and_kinds() {
        let source = concat!(
            "import @std/csv\n",
            "const one = 1\n",
            "fn show_it(x: int) -> int { x }\n",
            "struct rec { v: int }\n",
            "enum pick { yes, no }\n",
            "tag mark\n",
            "type alias_t = int\n",
            "trait pretty { fn show(self) -> int }\n",
            "platform \"std\" provides <console>\n",
        );
        let mut files = Files::new();
        let file = files.add_source("t.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let symbols = symbols(&files, &ast, Encoding::Utf16);
        let names: Vec<(&str, lsp::SymbolKind)> = symbols
            .iter()
            .map(|symbol| (symbol.name.as_str(), symbol.kind))
            .collect();
        assert_eq!(
            names,
            vec![
                ("@std/csv", lsp::SymbolKind::NAMESPACE),
                ("one", lsp::SymbolKind::CONSTANT),
                ("show_it", lsp::SymbolKind::FUNCTION),
                ("rec", lsp::SymbolKind::STRUCT),
                ("pick", lsp::SymbolKind::ENUM),
                ("mark", lsp::SymbolKind::ENUM_MEMBER),
                ("alias_t", lsp::SymbolKind::TYPE_PARAMETER),
                ("pretty", lsp::SymbolKind::INTERFACE),
            ],
            "the platform block carries no symbol name"
        );
    }

    #[test]
    fn range_changes_splice_the_covered_characters() {
        let out = apply_change(
            "const one = 1\n",
            lsp::Range::new(lsp::Position::new(0, 6), lsp::Position::new(0, 9)),
            "value",
        )
        .expect("the range is in bounds");
        assert_eq!(out, "const value = 1\n");
        // An empty range inserts.
        let out = apply_change(
            "ab\n",
            lsp::Range::new(lsp::Position::new(0, 1), lsp::Position::new(0, 1)),
            "X",
        )
        .expect("an empty range inserts");
        assert_eq!(out, "aXb\n");
        // An empty new text deletes, spanning lines included.
        let out = apply_change(
            "one\ntwo\nthree\n",
            lsp::Range::new(lsp::Position::new(0, 2), lsp::Position::new(2, 5)),
            "",
        )
        .expect("the range spans lines");
        assert_eq!(out, "on\n");
    }

    #[test]
    fn multibyte_ranges_count_utf16_units() {
        // The rocket's start is UTF-16 column 14 (`const flag = "` is
        // 14 characters), so the insert lands before it, never inside
        // its two units.
        let out = apply_change(
            "const flag = \"\u{1f680} hi\"\n",
            lsp::Range::new(lsp::Position::new(0, 14), lsp::Position::new(0, 14)),
            "x",
        )
        .expect("the insertion sits on the rocket's start");
        assert_eq!(out, "const flag = \"x\u{1f680} hi\"\n");
        // The full two-unit range deletes the rocket whole.
        let out = apply_change(
            "a\u{1f680}b\n",
            lsp::Range::new(lsp::Position::new(0, 1), lsp::Position::new(0, 3)),
            "",
        )
        .expect("the rocket covers two units");
        assert_eq!(out, "ab\n");
        // A position inside the surrogate pair refuses: the client's
        // copy disagrees with the server's about what the line holds,
        // and clamping would splice at a guess.
        let error = apply_change(
            "\u{1f680}x",
            lsp::Range::new(lsp::Position::new(0, 1), lsp::Position::new(0, 1)),
            "y",
        )
        .expect_err("an inside-pair position refuses");
        assert!(error.contains("inside a character"), "{error}");
    }

    #[test]
    fn out_of_bounds_ranges_refuse_instead_of_clamping() {
        // A range past the document's lines is the client's own claim
        // about the shared text gone wrong; splicing at a guess would
        // desync the server's copy permanently, so the change refuses.
        let error = apply_change(
            "ab\n",
            lsp::Range::new(lsp::Position::new(9, 9), lsp::Position::new(9, 9)),
            "z",
        )
        .expect_err("the range is past the document");
        assert!(error.contains("past the document"), "{error}");
        let error = apply_change(
            "ab\n",
            lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 9)),
            "z",
        )
        .expect_err("the end column is past the line");
        assert!(error.contains("past line"), "{error}");
    }

    #[test]
    fn inverted_ranges_are_refused() {
        let result = apply_change(
            "ab\n",
            lsp::Range::new(lsp::Position::new(0, 2), lsp::Position::new(0, 1)),
            "x",
        );
        assert!(result.is_err(), "{result:?}");
    }

    #[test]
    fn crlf_ranges_stay_terminator_aware() {
        // Line 0 of `one\r\n` ends at byte 3 (the terminator stays
        // out of the line), so the delete joins the lines without
        // touching the surviving terminator.
        let out = apply_change(
            "one\r\ntwo\r\n",
            lsp::Range::new(lsp::Position::new(0, 3), lsp::Position::new(1, 0)),
            "",
        )
        .expect("the range is in bounds");
        assert_eq!(out, "onetwo\r\n");
    }
}
