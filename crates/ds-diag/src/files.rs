//! Source registry and byte-offset span model.

use core::ops::Range;
use std::sync::Arc;

/// Identifier of a source file, handed out by [`Files::add_source`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "ast-serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FileId(u32);

impl FileId {
    /// Wraps a raw identifier.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns the raw identifier.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// The registry seam a linked member's source registers through: the run
/// path's compile hands its own registry, the editor session a display
/// band that re-uses a member's file id across rebuilds, so one member's
/// spans address one file for the consumer's life.
pub trait LinkFiles {
    /// Registers (or re-uses) one linked member file's display source.
    fn link_source(&mut self, display: &str, text: &str) -> FileId;

    /// The display name one registered file id answers.
    fn link_name(&self, file: FileId) -> &str;
}

/// A half-open byte range `[start, end)` within one source file.
///
/// Offsets are raw byte offsets into the registered source. Invariant:
/// `start <= end`, enforced by [`Span::new`] and refused at the `ast-serde`
/// decode door, so no constructor and no decoded artifact can answer an
/// inverted span.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(
    feature = "ast-serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "SpanWire")
)]
pub struct Span {
    /// The file the range lies in.
    pub file: FileId,
    /// First byte offset, inclusive.
    pub start: u32,
    /// Last byte offset, exclusive.
    pub end: u32,
}

/// The wire form of a [`Span`]: `Span`'s `ast-serde` decode reads this and
/// answers through [`TryFrom`], so a decoded artifact carrying `start > end`
/// is a decode error instead of an invariant breach the rendering paths
/// would panic on.
#[cfg(feature = "ast-serde")]
#[derive(serde::Deserialize)]
struct SpanWire {
    file: FileId,
    start: u32,
    end: u32,
}

#[cfg(feature = "ast-serde")]
impl TryFrom<SpanWire> for Span {
    type Error = &'static str;

    fn try_from(wire: SpanWire) -> Result<Self, Self::Error> {
        if wire.start > wire.end {
            return Err("span start must not exceed end");
        }
        Ok(Self {
            file: wire.file,
            start: wire.start,
            end: wire.end,
        })
    }
}

impl Span {
    /// Creates a span spanning `[start, end)` in `file`.
    ///
    /// # Panics
    ///
    /// Panics if `start > end`.
    #[must_use]
    pub const fn new(file: FileId, start: u32, end: u32) -> Self {
        assert!(start <= end, "span start must not exceed end");
        Self { file, start, end }
    }

    /// Whether the span covers no bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Builds a span from `usize` byte offsets into a registered source,
    /// the natural spelling at a diagnostic minted over a `&str` slice.
    /// [`Files::add_source`] refuses a source past the `u32` byte-offset
    /// range, so every offset into a stored source fits — this
    /// constructor is that contract's one statement.
    ///
    /// # Panics
    ///
    /// Panics if an offset exceeds the `u32` byte-offset range (4 GiB):
    /// a source [`Files::add_source`] would have refused.
    #[must_use]
    pub fn from_offsets(file: FileId, start: usize, end: usize) -> Self {
        Self::new(file, source_offset(start), source_offset(end))
    }
}

/// A 1-based line and column position within a source file.
///
/// Columns count Unicode scalar values from the start of the line, so a
/// column points past characters, not bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Location {
    /// 1-based line number.
    pub line: u32,
    /// 1-based column, counted in Unicode scalar values.
    pub col: u32,
}

/// One registered source file; internal bookkeeping of [`Files`].
#[derive(Clone, Debug)]
struct SourceFile {
    name: String,
    source: Arc<str>,
    len: u32,
    /// Byte offset at which each 1-based line starts; entry 0 is always 0.
    line_starts: Arc<[u32]>,
}

/// The span facts one registered file contributes to a shared bundle:
/// the name, the text, and the line index — enough to map any byte
/// offset in the file to its position without the registry. The text
/// and line index ride shared handles, so a bundle's copy is two
/// refcount bumps and one name, never a source re-copy.
#[derive(Clone, Debug)]
pub struct FileSpans {
    name: String,
    source: Arc<str>,
    line_starts: Arc<[u32]>,
    len: u32,
}

impl FileSpans {
    /// The name the file was registered under.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file's current text: the bytes every span in the bundle
    /// addresses, so a bundle consumer can read source-carrying data
    /// (comment trivia) without the registry.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The source length in bytes.
    #[must_use]
    pub const fn len(&self) -> u32 {
        self.len
    }

    /// Whether the source is empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The 1-based line and column of `byte_offset`, offsets past the
    /// source clamped to its end: the rendering paths' degrade rule, so
    /// a span predating a content swap resolves instead of panicking.
    #[must_use]
    pub fn location_clamped(&self, byte_offset: u32) -> Location {
        self.location(byte_offset.min(self.len))
    }

    /// The 1-based line and column of `byte_offset`.
    ///
    /// # Panics
    ///
    /// Panics if `byte_offset` exceeds the source length.
    #[must_use]
    pub fn location(&self, byte_offset: u32) -> Location {
        assert!(
            byte_offset <= self.len,
            "byte offset {} out of bounds for `{}` (len {})",
            byte_offset,
            self.name,
            self.len
        );
        position(&self.line_starts, &self.source, byte_offset)
    }
}

/// Registry of named source files, supporting byte-offset to line/column
/// lookup through a precomputed line index.
///
/// Lines are terminated by `\n`; a `\r` directly before it is treated as
/// part of the terminator (CRLF). A trailing newline opens one final empty
/// line, and an empty file has exactly one empty line.
///
/// Spans are byte offsets into a file's CURRENT content: after
/// [`Files::set_source`] the line index, lengths, and every offset-derived
/// location refer to the new content, so spans derived before the swap
/// must be re-derived against it.
#[derive(Clone, Debug, Default)]
pub struct Files {
    files: Vec<SourceFile>,
}

/// One source byte offset or length as `u32`: [`Files::add_source`]
/// refuses a source past the `u32` byte-offset range, so every offset
/// into a stored source fits. The registry's own non-span bookkeeping
/// (the line index, the file length) narrows through here, the same
/// contract [`Span::from_offsets`] states for spans.
///
/// # Panics
///
/// Panics if `offset` exceeds the `u32` byte-offset range (4 GiB).
fn source_offset(offset: usize) -> u32 {
    u32::try_from(offset).expect("source overflows u32 byte offsets")
}

/// Byte offset at which each 1-based line starts: offset 0 plus the offset
/// after every `\n`. One builder serves every consumer of a line index
/// ([`Files`] itself, the parser's comment routing, the formatter's
/// layout probes), so the scan cannot drift between them.
///
/// # Panics
///
/// Panics if the source is longer than `u32` byte offsets (4 GiB), the
/// [`Files::add_source`] contract.
#[must_use]
pub fn line_starts_of(source: &str) -> Vec<u32> {
    let mut line_starts = vec![0];
    for (i, b) in source.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(source_offset(i + 1));
        }
    }
    line_starts
}

impl LinkFiles for Files {
    fn link_source(&mut self, display: &str, text: &str) -> FileId {
        self.add_source(display, text)
    }

    fn link_name(&self, file: FileId) -> &str {
        self.name(file)
    }
}

impl Files {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `source` under `name` and returns its file id.
    ///
    /// # Panics
    ///
    /// Panics if the source is longer than `u32` byte offsets (4 GiB).
    pub fn add_source(&mut self, name: impl Into<String>, source: &str) -> FileId {
        let file = FileId::new(u32::try_from(self.files.len()).expect("file count overflows u32"));
        let source: Arc<str> = Arc::from(source);
        let line_starts: Arc<[u32]> = line_starts_of(&source).into();
        let len = source_offset(source.len());
        self.files.push(SourceFile {
            name: name.into(),
            len,
            line_starts,
            source,
        });
        file
    }

    /// The registry's file count; ids above it name nothing.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether the registry is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Whether `file` was registered here. The rendering paths consult it
    /// before any lookup: a span may name a file this registry never held,
    /// and every other accessor panics on one.
    #[must_use]
    pub fn is_registered(&self, file: FileId) -> bool {
        (file.as_u32() as usize) < self.files.len()
    }

    /// The span facts of one registered file: the shared text and line
    /// index beside its name, cloned for a bundle that must resolve
    /// spans without the registry.
    ///
    /// # Panics
    ///
    /// Panics if `file` was never registered.
    #[must_use]
    pub fn file_spans(&self, file: FileId) -> FileSpans {
        let f = self.get(file);
        FileSpans {
            name: f.name.clone(),
            source: Arc::clone(&f.source),
            line_starts: Arc::clone(&f.line_starts),
            len: f.len,
        }
    }

    /// Replaces the content of one registered file in place: the file id
    /// and every other file are untouched, and the line index is rebuilt
    /// for the new content only. The old content is not returned; read
    /// [`Files::source`] first if you need it.
    ///
    /// Spans held across this call address the file's previous content and
    /// must be re-derived against the new content (see the type docs).
    ///
    /// # Panics
    ///
    /// Panics if `file` was never registered, or if the new source is
    /// longer than `u32` byte offsets (4 GiB).
    pub fn set_source(&mut self, file: FileId, source: &str) {
        let f = self
            .files
            .get_mut(file.as_u32() as usize)
            .unwrap_or_else(|| panic!("unknown FileId {}", file.as_u32()));
        let source: Arc<str> = Arc::from(source);
        f.len = source_offset(source.len());
        f.line_starts = line_starts_of(&source).into();
        f.source = source;
    }

    fn get(&self, file: FileId) -> &SourceFile {
        self.files.get(file.as_u32() as usize).unwrap_or_else(|| {
            panic!("unknown FileId {}", file.as_u32());
        })
    }

    /// The name `source` was registered under.
    #[must_use]
    pub fn name(&self, file: FileId) -> &str {
        &self.get(file).name
    }

    /// The full source text of `file`.
    #[must_use]
    pub fn source(&self, file: FileId) -> &str {
        &self.get(file).source
    }

    /// Byte offset at which each 1-based line starts; entry 0 is always 0.
    #[must_use]
    pub fn line_starts(&self, file: FileId) -> &[u32] {
        &self.get(file).line_starts
    }

    /// Folds `span` into the file's current bounds: an offset past the end
    /// of the current source becomes the end. The rendering paths use this
    /// to degrade spans that predate a [`Files::set_source`] instead of
    /// panicking in the display layer; in-bounds spans map to themselves.
    ///
    /// # Panics
    ///
    /// Panics if `span.file` was never registered.
    #[must_use]
    pub fn clamp_span(&self, span: Span) -> Span {
        let f = self.get(span.file);
        Span::new(span.file, span.start.min(f.len), span.end.min(f.len))
    }

    /// Number of lines; every file has at least one.
    #[must_use]
    pub fn line_count(&self, file: FileId) -> u32 {
        u32::try_from(self.line_starts(file).len()).expect("line count overflows u32")
    }

    /// The 1-based line and column of `byte_offset`.
    ///
    /// # Panics
    ///
    /// Panics if `byte_offset` exceeds the source length.
    #[must_use]
    pub fn location(&self, file: FileId, byte_offset: u32) -> Location {
        let f = self.get(file);
        assert!(
            byte_offset <= f.len,
            "byte offset {} out of bounds for `{}` (len {})",
            byte_offset,
            f.name,
            f.len
        );
        position(&f.line_starts, &f.source, byte_offset)
    }

    /// Byte range of the 1-based `line`, excluding its terminator (`\n` or
    /// `\r\n`). A lone `\r` at the very end of the file is stripped like a
    /// terminator's: it is not source the excerpt can carry.
    ///
    /// # Panics
    ///
    /// Panics if there is no such line.
    #[must_use]
    pub fn line_span(&self, file: FileId, line: u32) -> Range<u32> {
        let f = self.get(file);
        let starts = &f.line_starts;
        assert!(
            line >= 1 && line as usize <= starts.len(),
            "no line {line} in `{}`",
            f.name
        );
        let start = starts[(line - 1) as usize];
        let Some(&next) = starts.get(line as usize) else {
            // Last line: no terminator follows, but a lone trailing \r is
            // display noise like the \r of a CRLF, and an excerpt cannot carry
            // it without moving the cursor off the caret line.
            let end = if f.len > start && f.source.as_bytes()[(f.len - 1) as usize] == b'\r' {
                f.len - 1
            } else {
                f.len
            };
            return start..end;
        };
        let end = next - 1;
        // Strip the \r of a CRLF terminator.
        let end = if end > start && f.source.as_bytes()[(end - 1) as usize] == b'\r' {
            end - 1
        } else {
            end
        };
        start..end
    }
}

/// Number of Unicode scalar values in `source[from..to]`, falling back to
/// byte distance when the offsets do not land on char boundaries.
pub(crate) fn char_distance(source: &str, from: u32, to: u32) -> usize {
    debug_assert!(from <= to);
    match source.get((from as usize)..(to as usize)) {
        Some(slice) => slice.chars().count(),
        None => (to - from) as usize,
    }
}

/// The 1-based line and column of one bounds-checked byte offset: the
/// registry and a detached bundle answer locations through this one
/// spelling, so a stripped module's rendered positions cannot drift from
/// a fresh registry read.
fn position(line_starts: &[u32], source: &str, byte_offset: u32) -> Location {
    // Last line start <= byte_offset; starts[0] == 0 always satisfies it.
    let line_idx = line_starts.partition_point(|&start| start <= byte_offset) - 1;
    let col = char_distance(source, line_starts[line_idx], byte_offset);
    Location {
        line: u32::try_from(line_idx).expect("line index overflows u32") + 1,
        col: u32::try_from(col + 1).expect("column overflows u32"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_has_one_empty_line() {
        let mut files = Files::new();
        let f = files.add_source("empty.ds", "");
        assert_eq!(files.location(f, 0), Location { line: 1, col: 1 });
        assert_eq!(files.line_span(f, 1), 0..0);
        assert_eq!(files.line_count(f), 1);
    }

    #[test]
    fn offsets_at_eof() {
        let mut files = Files::new();
        let f = files.add_source("a.ds", "abc");
        assert_eq!(files.location(f, 0), Location { line: 1, col: 1 });
        assert_eq!(files.location(f, 3), Location { line: 1, col: 4 });
        let f = files.add_source("b.ds", "a\nb");
        assert_eq!(files.location(f, 1), Location { line: 1, col: 2 });
        assert_eq!(files.location(f, 3), Location { line: 2, col: 2 });
        // A trailing newline opens one final empty line.
        let f = files.add_source("c.ds", "a\n");
        assert_eq!(files.line_starts(f), &[0, 2]);
        assert_eq!(files.location(f, 2), Location { line: 2, col: 1 });
        assert_eq!(files.line_span(f, 2), 2..2);
    }

    #[test]
    fn crlf_terminators_are_excluded_from_line_text() {
        let mut files = Files::new();
        let f = files.add_source("a.ds", "a\r\nbb\r\n");
        assert_eq!(files.line_starts(f), &[0, 3, 7]);
        assert_eq!(files.line_span(f, 1), 0..1);
        assert_eq!(files.line_span(f, 2), 3..5);
        assert_eq!(files.location(f, 5), Location { line: 2, col: 3 });
        // A lone \r is ordinary content, not a line break: it stays on the
        // line, though a trailing one is not excerpt text.
        let f = files.add_source("b.ds", "x\r");
        assert_eq!(files.line_count(f), 1);
        assert_eq!(files.line_span(f, 1), 0..1);
        let f = files.add_source("c.ds", "x\rz");
        assert_eq!(files.line_span(f, 1), 0..3);
    }

    #[test]
    fn columns_count_chars_not_bytes() {
        let mut files = Files::new();
        let f = files.add_source("a.ds", "\u{65e5}\u{672c}\u{8a9e}\nab");
        assert_eq!(files.location(f, 3), Location { line: 1, col: 2 });
        // The newline byte itself still belongs to line 1.
        assert_eq!(files.location(f, 9), Location { line: 1, col: 4 });
        assert_eq!(files.location(f, 10), Location { line: 2, col: 1 });
        assert_eq!(files.location(f, 12), Location { line: 2, col: 3 });
    }

    #[test]
    #[should_panic(expected = "span start must not exceed end")]
    fn span_rejects_start_after_end() {
        let _ = Span::new(FileId::new(0), 5, 3);
    }

    /// A linked artifact's bytes are untrusted: an inverted span refuses at
    /// the decode, so the rendering paths' clamp never meets one.
    #[cfg(all(feature = "json", feature = "ast-serde"))]
    #[test]
    fn serde_decode_refuses_an_inverted_span() {
        assert_eq!(
            sonic_rs::from_str::<Span>(r#"{"file":0,"start":2,"end":5}"#)
                .expect("a well-formed span decodes"),
            Span::new(FileId::new(0), 2, 5)
        );
        let err = sonic_rs::from_str::<Span>(r#"{"file":0,"start":5,"end":2}"#)
            .expect_err("an inverted span refuses at the decode");
        assert!(
            err.to_string().contains("span start must not exceed end"),
            "{err}"
        );
    }

    /// The decode door's own conversion: the one route every decoded span
    /// takes, whatever format carries it.
    #[cfg(feature = "ast-serde")]
    #[test]
    fn span_wire_refuses_an_inverted_span() {
        let inverted = SpanWire {
            file: FileId::new(0),
            start: 5,
            end: 2,
        };
        assert!(Span::try_from(inverted).is_err());
        let well_formed = SpanWire {
            file: FileId::new(0),
            start: 2,
            end: 5,
        };
        assert_eq!(
            Span::try_from(well_formed).expect("a well-formed span decodes"),
            Span::new(FileId::new(0), 2, 5)
        );
    }

    #[test]
    fn file_ids_are_distinct() {
        let mut files = Files::new();
        let a = files.add_source("a.ds", "");
        let b = files.add_source("b.ds", "");
        assert_ne!(a, b);
        assert_eq!(files.name(a), "a.ds");
        assert_eq!(files.name(b), "b.ds");
    }

    #[test]
    fn set_source_keeps_ids_rebuilds_the_line_index_and_leaves_others() {
        let mut files = Files::new();
        let a = files.add_source("a.ds", "one\ntwo");
        let b = files.add_source("b.ds", "x\ny\n");
        files.set_source(a, "alpha\r\nbeta\ngamma");
        assert_eq!(files.name(a), "a.ds");
        assert_eq!(files.source(a), "alpha\r\nbeta\ngamma");
        assert_eq!(files.line_starts(a), &[0, 7, 12]);
        assert_eq!(files.line_count(a), 3);
        assert_eq!(files.location(a, 0), Location { line: 1, col: 1 });
        assert_eq!(files.line_span(a, 1), 0..5);
        assert_eq!(files.location(a, 12), Location { line: 3, col: 1 });
        // The untouched file keeps its own content and index.
        assert_eq!(files.source(b), "x\ny\n");
        assert_eq!(files.line_starts(b), &[0, 2, 4]);
        assert_eq!(files.location(b, 2), Location { line: 2, col: 1 });
    }

    #[test]
    fn set_source_swaps_to_empty_and_back() {
        let mut files = Files::new();
        let f = files.add_source("a.ds", "a\nb\n");
        files.set_source(f, "");
        assert_eq!(files.line_count(f), 1);
        assert_eq!(files.location(f, 0), Location { line: 1, col: 1 });
        assert_eq!(files.line_span(f, 1), 0..0);
        files.set_source(f, "aa\nbb\ncc");
        assert_eq!(files.line_starts(f), &[0, 3, 6]);
        assert_eq!(files.location(f, 6), Location { line: 3, col: 1 });
        assert_eq!(files.line_span(f, 3), 6..8);
    }

    #[test]
    #[should_panic(expected = "unknown FileId 7")]
    fn set_source_of_unknown_file_panics() {
        Files::new().set_source(FileId::new(7), "text");
    }

    /// A detached bundle answers the registry's own positions: the strip
    /// path resolves spans through [`FileSpans`] while a fresh render reads
    /// the registry, so the two spellings must agree at every offset —
    /// including the mid-character ones the byte fallback covers and the
    /// clamp past the end.
    #[test]
    fn file_spans_locations_agree_with_the_registry() {
        let mut files = Files::new();
        let source = "a\u{65e5}\r\nbb\n\nccc";
        let file = files.add_source("m.ds", source);
        let spans = files.file_spans(file);
        for offset in 0..=source_offset(source.len()) {
            assert_eq!(
                spans.location(offset),
                files.location(file, offset),
                "offset {offset} of {source:?}"
            );
        }
        let end = source_offset(source.len());
        assert_eq!(spans.location_clamped(u32::MAX), files.location(file, end));
    }
}
