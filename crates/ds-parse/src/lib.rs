//! Parser for DreamScript: lexer, pest grammar, and spanned AST.
//!
//! The surface is closed: bindings, `fn` declarations, traits and impls, one
//! fixed operator set. Custom operators, subscript slicing, vararg/spread,
//! `or`, `??` and `?.` have no spelling, so they do not parse.
//!
//! The public surface is one query, [`parse`], shaped for a memoized
//! compiler-as-query-library: it takes the source registry plus a file id and
//! returns either the [`Ast`] or the diagnostics. Invalid source never
//! panics: a lexical pre-scan guards nesting depth (recursive-descent stack
//! safety) and produces precise two-span diagnostics for the string and
//! bracket classes; remaining structural failures map onto the pest
//! furthest-failure position. The scan's stray closers are the one advisory
//! class: they travel beside the grammar's own refusals, position-ordered,
//! so the grammar's reading at the same byte keeps its place.
//!
//! # Script entry
//!
//! Module bodies are pure declarations; the one exception is the entry file
//! under script mode, whose top-level statements fold into one synthesized
//! `main` binding ([`parse_script`]). Library mode ([`parse`]) accepts the
//! same grammar and rejects top-level statements with a structured
//! diagnostic, so every non-entry path through the pipeline stays
//! pure-declaration. The `ds test` entry ([`parse_test_script`]) folds
//! under the same grammar into the `$`-prefixed [`TEST_ENTRY_MAIN`]
//! binding, a name no written namespace can spell, so composing the
//! package's own members beside the test never collides on the entry.
//!
//! # Newline sensitivity
//!
//! Statements are newline-terminated; there are no semicolons. A binary
//! operator must sit on the same line as its left operand, so `a +\nb`
//! continues while `a\n+ b` is two statements. Only `.`-continuation may
//! open on the next line (method chains); calls, indexes, and `?` must open
//! on the same line as their operand.
//!
//! # File structure
//!
//! A file is a `Vec` of `##`-separated [`Block`]s; a file without
//! separators is one block. Top-level definitions are order-independent
//! data; no ordering validation happens here.
//!
//! ```
//! use ds_diag::{ErrorCode, Files};
//! use ds_parse::parse;
//!
//! let mut files = Files::new();
//! let file = files.add_source("m.ds", "tag timeout\nconst one = 1_000i64\n");
//! let ast = parse(&files, file).expect("parses");
//! assert_eq!(ast.blocks.len(), 1);
//! assert_eq!(ast.blocks[0].items.len(), 2);
//!
//! let bad = files.add_source("bad.ds", "const x = \"open");
//! let diags = parse(&files, bad).expect_err("unterminated string");
//! assert_eq!(diags[0].code, ErrorCode::UnterminatedString);
//! assert_eq!(diags[0].labels.len(), 2);
//! ```

#![warn(missing_docs)]

mod arrowbudget;
mod ast;
mod callforms;
mod cond;
mod convert;
pub mod doc;
mod guardtail;
mod lexscan;
pub mod rebase;
mod worker;

use ds_diag::{Diagnostic, ErrorCode, FileId, Files, LabelStyle, Span};
use lexscan::Scanned;
use pest::{
    Parser,
    error::{ErrorVariant, InputLocation},
};

// The derive generates a public `Rule` enum plus a parser struct; their docs
// are the grammar file itself.
mod pest_gen {
    #![allow(missing_docs)]
    #[derive(pest_derive::Parser)]
    #[grammar = "grammar.pest"]
    pub(super) struct DsParser;
}
pub use ast::{
    AssignOp, Ast, Attribute, BinaryOp, BindName, Block, BlockExpr, CallArg, Delim, EnumCase,
    EnumDecl, EnumPayload, Expr, FieldDecl, FnDecl, Ident, ImplDecl, ImportDecl, ImportPath,
    ImportSel, Item, ItemKind, Literal, LocalDecl, MatchArm, Param, ParamMode, Path, Pattern,
    PlatformDecl, PlatformName, Stmt, StmtKind, StrPart, StructDecl, StructMember, TagDecl,
    TraitDecl, TraitMember, Trivia, TriviaKind, Type, TypeAliasDecl, TypeParam, TypeRef, UnaryOp,
    Vis,
};
pub use callforms::call_forms;
pub use cond::{ImportCond, import_cond};
pub(crate) use pest_gen::{DsParser, Rule};

/// The doc text one attached `///` trivia carries: the comment's bytes
/// minus the `///` marker and one leading space. The attachment rule
/// lives in the parse layer; this is the rendering half every consumer
/// (the `ds doc` dumper, the LSP hover) shares, so the strip spelling
/// exists once.
#[must_use]
pub fn doc_body<'a>(src: &'a str, trivia: &Trivia) -> &'a str {
    let text = src[trivia.span.start as usize..trivia.span.end as usize].trim_end();
    let body = text.strip_prefix("///").unwrap_or(text);
    body.strip_prefix(' ').unwrap_or(body)
}

/// Parses one registered source file into its blocks, or the syntax
/// diagnostics. Two-span diagnostics cover the pairs the record names
/// (unclosed interpolation holes, mismatched delimiters); raw-string hash
/// counting is exact via PUSH/POP, so it never mis-lexes.
///
/// The grammar and its conversion run on a worker thread that owns a 32 MiB
/// stack and is cached per caller thread, so the segment is paid once per
/// caller: pest's recursive descent costs roughly 12-30 KiB per bracket-nesting
/// level (the precedence chain is ~19 rules deep per level), and the
/// conversion pass that follows costs several times that per level, which a
/// default 1 MiB main-thread stack cannot host even for modestly nested
/// sources. The scanner's depth guard stays as a second line of defense.
///
/// # Panics
///
/// Never panics on invalid source; panics only if `file` was never registered
/// in `files` (an upstream contract violation, delegated to [`Files`]).
pub fn parse(files: &Files, file: FileId) -> Result<Ast, Vec<Diagnostic>> {
    parse_mode(files, file, EntryKind::Package)
}

/// The binder the test entry's fold synthesizes. `$` spells no
/// identifier (names are alphanumerics and underscores), so the name
/// lives outside every written namespace: a composed test's entry can
/// never collide with a package binding, the package's own `main`
/// included.
pub const TEST_ENTRY_MAIN: &str = "$test_main";

/// Whether a top-level binder names the synthesized test entry.
#[must_use]
pub fn is_test_entry_main(name: &str) -> bool {
    name == TEST_ENTRY_MAIN
}

/// The entry grammar one parse applies: a package member's
/// pure-declaration grammar, the script entry whose top-level statements
/// fold into the synthesized `main`, or the test entry whose statements
/// fold into the synthesized [`TEST_ENTRY_MAIN`] binder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// The member grammar: top-level statements are refusals.
    Package,
    /// The script entry: statements fold into the synthesized `main`.
    Script,
    /// The test entry: statements fold into [`TEST_ENTRY_MAIN`], outside
    /// the composed namespace's written names.
    TestScript,
}

impl EntryKind {
    /// Whether top-level statements collect for the synthesized entry
    /// instead of refusing.
    #[must_use]
    pub fn folds_statements(self) -> bool {
        matches!(self, Self::Script | Self::TestScript)
    }

    /// The binder the fold synthesizes under this mode; [`Self::Package`]
    /// folds nothing, so its answer is never read.
    #[must_use]
    pub fn entry_binder(self) -> &'static str {
        match self {
            Self::Package | Self::Script => "main",
            Self::TestScript => TEST_ENTRY_MAIN,
        }
    }
}

/// Parses one registered source file as a `ds test` entry: the script
/// grammar with the fold naming its synthesized binding
/// [`TEST_ENTRY_MAIN`] instead of `main`, so composing the package's own
/// members beside the test cannot collide on the entry.
pub fn parse_test_script(files: &Files, file: FileId) -> Result<Ast, Vec<Diagnostic>> {
    parse_mode(files, file, EntryKind::TestScript)
}

/// Parses one registered source file as the script entry: same grammar as
/// [`parse`], plus the script-mode fold — the entry file's top-level
/// statements (expression statements and non-function `const`/`var`
/// bindings) become the body of one synthesized `main` binding, so the
/// declarations beside them stay pure-declaration and every later pass
/// (resolve, check, lower) sees the same shape a written `fn main() -> ()
/// { ... }` produces. A file whose statements would collide with a
/// written `main` is a diagnostic. Everything else — imported files,
/// package members — must go through [`parse`], which rejects top-level
/// statements outright.
///
/// # Panics
///
/// Same contract as [`parse`].
pub fn parse_script(files: &Files, file: FileId) -> Result<Ast, Vec<Diagnostic>> {
    parse_mode(files, file, EntryKind::Script)
}

/// Shared body of the parse modes; the kind threads the entry grammar
/// and the fold's binder through to the conversion.
fn parse_mode(files: &Files, file: FileId, kind: EntryKind) -> Result<Ast, Vec<Diagnostic>> {
    let src = files.source(file);
    match lexscan::scan(file, src) {
        Scanned::Clean => worker::run(file, src, kind).map_err(position_ordered),
        Scanned::Fatal(diags) => Err(position_ordered(diags)),
        // Stray closers never end the pipeline: the grammar still reads the
        // file (the depth guard already vetted it, so the worker's stack
        // holds) and its own refusal at the same byte keeps its reading, so
        // a missing return type or body is named at its arrow instead of
        // hiding behind the stray closer. The position sort composes the
        // two passes' findings.
        Scanned::Strays(strays) => match worker::run(file, src, kind) {
            Ok(_) => Err(position_ordered(strays)),
            Err(mut grammar) => {
                grammar.extend(strays);
                Err(position_ordered(grammar))
            },
        },
    }
}

/// The one ordering decision every verb sees: the returned diagnostics are
/// sorted by the position of their focus span (the primary label, else the
/// first; labelless last), stable among equals. The lexical pre-scan
/// reports in scan order with the EOF-recovery class appended last
/// (unclosed delimiters travel below later-position errors), so the sort
/// is what keeps `ds check`, `ds run`, and `ds fmt` rendering one broken
/// file in one order; first-error-first falls out of the position order. A
/// stray closer the scan found travels this same sort beside the grammar's
/// own refusals, so one order covers both passes.
fn position_ordered(mut diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diags.sort_by_key(|diag| {
        diag.labels
            .iter()
            .find(|label| label.style == LabelStyle::Primary)
            .or_else(|| diag.labels.first())
            .map_or((u32::MAX, u32::MAX), |label| {
                (label.span.start, label.span.end)
            })
    });
    diags
}

fn run_grammar(file: FileId, src: &str, kind: EntryKind) -> Result<Ast, Vec<Diagnostic>> {
    match DsParser::parse(Rule::file, src) {
        Ok(pairs) => convert::convert(file, src, pairs, kind),
        Err(err) => Err({
            let fail_at = match err.location {
                InputLocation::Pos(p) => p,
                InputLocation::Span((_, e)) => e,
            };
            match guardtail::detect(file, src, fail_at, &err) {
                Some(d) => vec![d],
                None => vec![pest_error(file, src, err)],
            }
        }),
    }
}

/// The reserved word one failure position sits on: the identifier-shaped
/// token starting at `pos` exactly spelling one of the grammar's
/// keywords. A parse failure landing on such a word is the word refusing
/// the position, and the diagnostic names it instead of the generic
/// token list, whose expectations read as if the word were an identifier
/// the grammar missed.
fn reserved_at(src: &str, pos: usize) -> Option<&str> {
    let rest = src.get(pos..)?;
    let mut end = 0;
    for c in rest.chars() {
        let is_word = if end == 0 {
            c.is_ascii_alphabetic() || c == '_'
        } else {
            c.is_ascii_alphanumeric() || c == '_'
        };
        if !is_word {
            break;
        }
        end += c.len_utf8();
    }
    keyword_word(&rest[..end])
}

/// The keyword an identifier-shaped word spells: the grammar's `keyword`
/// rule is the one authority on the reserved vocabulary, so the pre-scan's
/// interpolation check and the parse's own refusal agree on it.
pub(crate) fn keyword_word(word: &str) -> Option<&str> {
    if word.is_empty() {
        return None;
    }
    DsParser::parse(Rule::keyword, word).ok().map(|_| word)
}

/// The whole identifier-shaped word sitting immediately before `pos` on
/// the same line (horizontal spacing between): the byte-neighbour word a
/// near-miss refusal can name. Across a newline the previous word is its
/// own statement, never a neighbour.
fn word_before(src: &str, pos: usize) -> Option<(usize, usize)> {
    let head = src.get(..pos)?;
    let mut chars = head.char_indices().rev().peekable();
    while matches!(chars.peek(), Some((_, ' ' | '\t'))) {
        chars.next();
    }
    let mut start = None;
    let mut len = 0usize;
    for (i, c) in chars {
        if c.is_ascii_alphanumeric() || c == '_' {
            start = Some(i);
            len += 1;
        } else {
            break;
        }
    }
    let start = start?;
    Some((start, start + len))
}

/// The whole word sitting immediately before `pos` on the same line
/// (horizontal spacing between), when that word is `let`. A failure
/// landing just after it is the Python/Rust binding spelling arriving
/// where the grammar takes a `const`/`var` binding or an ordinary
/// expression, so the diagnostic names the surface's own binding
/// spellings instead of the generic token list.
fn let_binding_before(src: &str, pos: usize) -> Option<(usize, usize)> {
    let (start, end) = word_before(src, pos)?;
    (&src[start..end] == "let").then_some((start, end))
}

/// The `for` flag slot's eaten binding name: `for comptime` sitting just
/// before the failure, across horizontal spacing. The flag never
/// backtracks once matched, so a loop binding spelled `comptime` is
/// consumed as the flag and the pattern position lands on the token
/// ahead; the refusal names the eaten name instead of framing that token
/// as the offender.
fn for_flag_before(src: &str, pos: usize) -> Option<(usize, usize)> {
    let (start, end) = word_before(src, pos)?;
    if &src[start..end] != "comptime" {
        return None;
    }
    let (head_start, head_end) = word_before(src, start)?;
    (&src[head_start..head_end] == "for").then_some((start, end))
}

/// The integer suffix spellings the grammar accepts; a literal takes one.
const INT_SUFFIXES: [&str; 12] = [
    "i128", "i64", "i32", "i16", "i8", "isize", "u128", "u64", "u32", "u16", "u8", "usize",
];

/// The float suffix spellings the grammar accepts.
const FLOAT_SUFFIXES: [&str; 2] = ["f64", "f32"];

/// The refusal a failure carries inside a token the grammar builds whole: a
/// radix literal whose digits are missing, a bad or doubled numeric suffix,
/// the fraction digit a trailing `.` owes, a character literal holding the
/// wrong number of characters, or a non-ASCII byte where a name belongs.
/// pest stops on the neighbour of the missing piece — the prefix's own
/// letter, the second suffix's first byte, the line break — and its
/// expectation list names postfixes, parameters, or patterns instead.
fn token_refusal(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    radix_digits(file, src, pos)
        .or_else(|| number_suffix(file, src, pos))
        .or_else(|| fraction_digit(file, src, pos))
        .or_else(|| char_body(file, src, pos))
        .or_else(|| non_ascii_ident(file, src, pos))
}

/// A radix prefix whose digits are missing (`0x`, `0o`, `0b`): the failure
/// sits on the prefix's own letter, and the literal owes the digit class
/// the prefix selects.
fn radix_digits(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let b = src.as_bytes();
    if pos < 2 || pos >= b.len() || b[pos - 1] != b'0' {
        return None;
    }
    // The zero must open the literal: in `10x` it closes a decimal one, and
    // the stray letter is a different refusal.
    if b[pos - 2].is_ascii_alphanumeric() || b[pos - 2] == b'_' {
        return None;
    }
    let digit = match b[pos] {
        b'x' | b'X' => "hex",
        b'o' | b'O' => "octal",
        b'b' | b'B' => "binary",
        _ => return None,
    };
    let prefix = &src[pos - 1..=pos];
    Some(
        Diagnostic::error(
            ErrorCode::UnexpectedToken,
            format!("`{prefix}` expects at least one {digit} digit"),
        )
        .with_primary(
            Span::from_offsets(file, pos - 1, pos + 1),
            "the prefix's digits are missing",
        )
        .with_note("a radix literal spells its digits between the prefix and its suffix"),
    )
}

/// A numeric literal's suffix: `1f` and `1i6` spell no suffix the grammar
/// knows, and `1i64u32` glues a second one onto a complete literal. Both
/// stop on the offending word's first byte.
fn number_suffix(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let b = src.as_bytes();
    // The suffix glues to the literal, with no space in between.
    let literal = whole_literal_before(src, pos)?;
    let mut end = pos;
    while end < b.len() && (b[end].is_ascii_alphanumeric() || b[end] == b'_') {
        end += 1;
    }
    let word = &src[pos..end];
    if FLOAT_SUFFIXES.contains(&word) || INT_SUFFIXES.contains(&word) {
        return Some(
            Diagnostic::error(
                ErrorCode::UnexpectedToken,
                format!("`{literal}` already carries a suffix: a number takes exactly one"),
            )
            .with_primary(Span::from_offsets(file, pos, end), "a second suffix"),
        );
    }
    // A suffix spelling is its radix letter and a width in digits: `i6` is
    // a typo, while `1foo` is an identifier glued to a number.
    let (head, width) = word.split_at_checked(1)?;
    if !matches!(head, "f" | "i" | "u") || !width.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let rule = if head == "f" {
        "a float suffix spells `f32` or `f64`"
    } else {
        "an integer suffix spells `i` or `u` and a width (`8`, `16`, `32`, `64`, `128`, `size`)"
    };
    Some(
        Diagnostic::error(ErrorCode::UnexpectedToken, format!("{rule}, not `{word}`"))
            .with_primary(Span::from_offsets(file, pos, end), "no such suffix"),
    )
}

/// The complete numeric literal ending exactly at `pos`, when the grammar
/// reads one there: the literal a glued-on suffix follows.
fn whole_literal_before(src: &str, pos: usize) -> Option<&str> {
    let b = src.as_bytes();
    let mut start = pos;
    while start > 0 && (b[start - 1].is_ascii_alphanumeric() || b[start - 1] == b'_') {
        start -= 1;
    }
    if start == pos {
        return None;
    }
    let literal = &src[start..pos];
    let reads = DsParser::parse(Rule::int_lit, literal).is_ok()
        || DsParser::parse(Rule::float_lit, literal).is_ok();
    reads.then_some(literal)
}

/// A number whose `.` ends the line: the dot opens a float fraction or a
/// field read, and neither follows it. pest reports the line break with a
/// span over the newline byte and the postfix vocabulary instead of the
/// fraction digit the literal owes.
fn fraction_digit(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let b = src.as_bytes();
    if pos < b.len() && b[pos] != b'\n' {
        return None;
    }
    let mut dot = pos;
    while dot > 0 && matches!(b[dot - 1], b' ' | b'\t') {
        dot -= 1;
    }
    if dot < 2 || b[dot - 1] != b'.' {
        return None;
    }
    let mut start = dot - 1;
    while start > 0 && (b[start - 1].is_ascii_digit() || b[start - 1] == b'_') {
        start -= 1;
    }
    if start == dot - 1 {
        return None;
    }
    let literal = &src[start..dot];
    Some(
        Diagnostic::error(
            ErrorCode::UnexpectedToken,
            format!("`{literal}` expects a fraction digit after its dot"),
        )
        .with_primary(
            Span::from_offsets(file, start, dot),
            "the fraction digit belongs here",
        )
        .with_note("a `.` after a number opens a float fraction, or a field read of a name"),
    )
}

/// A character literal holding the wrong number of characters: `''` holds
/// none and `'ab'` two, while the grammar takes exactly one. The failure
/// stops on the literal's first body position, one past its opening quote.
fn char_body(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let b = src.as_bytes();
    if pos == 0 || b[pos - 1] != b'\'' {
        return None;
    }
    let open = pos - 1;
    // Walk the body to its closing quote; an escape is one character.
    let mut count = 0;
    let mut close = pos;
    while close < b.len() {
        match b[close] {
            b'\\' => {
                count += 1;
                close += 2;
            },
            b'\'' => break,
            b'\n' => return None,
            _ => {
                count += 1;
                close += 1;
            },
        }
    }
    if b.get(close) != Some(&b'\'') {
        return None;
    }
    let byte = open >= 1 && b[open - 1] == b'b';
    let noun = if byte { "byte" } else { "character" };
    let literal = &src[open..=close];
    let holds = match count {
        0 => "none".to_owned(),
        n => format!("{n}"),
    };
    Some(
        Diagnostic::error(
            ErrorCode::UnexpectedToken,
            format!("a {noun} literal holds exactly one character"),
        )
        .with_primary(
            Span::from_offsets(file, open, close + 1),
            format!("`{literal}` holds {holds}"),
        ),
    )
}

/// A non-ASCII alphanumeric byte where a name belongs: `ident_start` and
/// `ident_cont` spell ASCII only, so pest names the enclosing rule (`a
/// pattern`, `a parameter`, `a name`) instead of the character outside the
/// identifier alphabet.
fn non_ascii_ident(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let ch = src[pos..].chars().next()?;
    if ch.is_ascii() || !ch.is_alphanumeric() {
        return None;
    }
    Some(
        Diagnostic::error(
            ErrorCode::UnexpectedToken,
            format!("identifiers spell ASCII letters, digits, and `_`; `{ch}` is none of them"),
        )
        .with_primary(
            Span::from_offsets(file, pos, pos + ch.len_utf8()),
            "outside the identifier alphabet",
        ),
    )
}

/// Where a dangling tail's continuation went missing: the line broke after
/// it, or the input ended there.
#[derive(Clone, Copy)]
enum Continuation {
    LineBreak,
    InputEnd,
}

impl Continuation {
    /// The tail half's promised place, phrased for a message.
    fn phrase(self) -> &'static str {
        match self {
            Continuation::LineBreak => "after the line break",
            Continuation::InputEnd => "before the input ends",
        }
    }
}

/// The dangling line-end token one failure position sits past: the control
/// keyword, operator, or arrow that ends the last line before `pos`, when
/// only whitespace separates the two. A control head cannot wrap to the next
/// line, and an operator's operand continuing over the break must start it,
/// so a failure at the next line's first token is the dangling tail's own
/// refusal: the diagnostic names the tail's bytes and what was still
/// expected, instead of the next line's token and a generic list. The same
/// holds for the input ending right after the tail, which owes its half just
/// as plainly. A candidate inside a line comment is not a tail, nor is one
/// with any other token between it and the failure, nor a field name the dot
/// selected.
fn dangling_tail(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let bytes = src.as_bytes();
    let mut end = pos.min(src.len());
    let mut crossed_line = false;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        crossed_line |= bytes[end - 1] == b'\n';
        end -= 1;
    }
    let continuation = match (crossed_line, pos >= src.len()) {
        (true, _) => Continuation::LineBreak,
        (false, true) => Continuation::InputEnd,
        (false, false) => return None,
    };
    if end == 0 {
        return None;
    }
    let ident_ish = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let op_byte = |c: u8| {
        matches!(
            c,
            b'+' | b'-'
                | b'*'
                | b'/'
                | b'%'
                | b'='
                | b'<'
                | b'>'
                | b'&'
                | b'|'
                | b'^'
                | b'.'
                | b'!'
        )
    };
    let mut start = end;
    let message;
    let mut note = None;
    if ident_ish(bytes[end - 1]) {
        while start > 0 && ident_ish(bytes[start - 1]) {
            start -= 1;
        }
        // `x.in` selects a field: the dot means the word is never a tail.
        if start > 0 && bytes[start - 1] == b'.' {
            return None;
        }
        let word = &src[start..end];
        let owed = match word {
            "while" | "if" => "its condition",
            "for" => "its loop pattern",
            "match" => "its scrutinee",
            "in" => "its right operand",
            "is" => "the tested type",
            _ => return None,
        };
        // The control heads take their half on the same line, the word
        // operators theirs past the break; at the input's own end both
        // promises are cut short instead.
        let place = match (continuation, matches!(word, "in" | "is")) {
            (Continuation::LineBreak, false) => "on the same line",
            (Continuation::LineBreak, true) => "after the line break",
            (Continuation::InputEnd, _) => "before the input ends",
        };
        message = format!("`{word}` expects {owed} {place}");
    } else {
        while start > 0 && op_byte(bytes[start - 1]) {
            start -= 1;
        }
        let op = &src[start..end];
        let phrase = continuation.phrase();
        let (spelled, continues) = match op {
            // Operators whose left side is already written: the right one
            // must follow, over the break if the line ended.
            "+" | "+%" | "*" | "*%" | "/" | "%" | "==" | "!=" | "<" | ">" | "<=" | ">=" | "<<"
            | ">>" | "&&" | "||" | "&" | "|" | "^" | ".." | "..=" | "=" | "+=" | "-=" | "*="
            | "/=" | "%=" | "<<=" | ">>=" => (
                format!("`{op}` expects its right operand {phrase}"),
                "a trailing operator continues onto the next line, which must open with its \
                 operand",
            ),
            // Minus and `!` are both the unary prefix and (for `-` and
            // `-%`) the wrapping binary forms, so the operand, not the
            // right operand, is what the break interrupted.
            "-" | "-%" | "!" => (
                format!("`{op}` expects its operand {phrase}"),
                "a trailing operator continues onto the next line, which must open with its \
                 operand",
            ),
            // `=>` reaches a lambda or match-arm body and `->` a return
            // type, both through `sp`: the body or type may open the next
            // line, so a failure there is the arrow's own missing half.
            "=>" => (
                format!("`=>` expects its body {phrase}"),
                "a trailing `=>` continues onto the next line, which must open with its body",
            ),
            "->" => (
                format!("`->` expects its type {phrase}"),
                "a trailing `->` continues onto the next line, which must open with its type",
            ),
            _ => return None,
        };
        message = spelled;
        // The next line's spelling is what an end-of-input tail never sees.
        note = match continuation {
            Continuation::LineBreak => Some(continues),
            Continuation::InputEnd => None,
        };
    }
    // The candidate must be real code: a `//` earlier in its line puts it
    // inside a line comment, which no failure past the line belongs to.
    let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
    if src[line_start..start].contains("//") {
        return None;
    }
    let token = &src[start..end];
    let ends = match continuation {
        Continuation::LineBreak => "ends the line",
        Continuation::InputEnd => "ends the input",
    };
    let mut diagnostic = Diagnostic::error(ErrorCode::UnexpectedToken, message).with_primary(
        Span::from_offsets(file, start, end),
        format!("`{token}` {ends}"),
    );
    if let Some(note) = note {
        diagnostic = diagnostic.with_note(note);
    }
    Some(diagnostic)
}

/// The braced body a head still owes at a failure position: a `match`
/// whose scrutinee ran into the next token without opening an arm list,
/// or an `enum`/`trait` declaration whose body never opens. pest reports
/// the token that could not serve the body, often a line below the head,
/// and its expectation list can hold only the spacing rules, so the
/// generic fallback would name no construct at all.
fn head_without_body(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    match_without_arms(file, src, pos).or_else(|| declaration_without_body(file, src, pos))
}

/// A `match` head whose scrutinee never opens its arm list: the keyword
/// sits on the failure's own line or the previous one, with no brace
/// between it and the failure. A completed match carries its braces on
/// that stretch, so only the missing-body shape reaches here.
fn match_without_arms(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let line_start = src[..pos].rfind('\n').map_or(0, |i| i + 1);
    let mut lines = vec![(line_start, &src[line_start..pos])];
    if let Some((start, end)) = previous_code_line(src, line_start) {
        lines.push((start, &src[start..end]));
    }
    for (base, line) in lines {
        let Some(at) = last_keyword_outside_literals(line, "match") else {
            continue;
        };
        let start = base + at;
        // A brace anywhere between the head and the failure means the
        // arm list already opened: this is a later refusal.
        let rest = &src[start + "match".len()..pos];
        if rest.contains('{') || rest.contains('}') {
            continue;
        }
        return Some(bodyless_diagnostic(
            file,
            src,
            pos,
            start,
            start + "match".len(),
            "`match` expects its braced arm list (`match x { pattern => body }`); the scrutinee \
             never opens one",
            "the `match` head",
        ));
    }
    None
}

/// An `enum` or `trait` head whose braced body never opens: the failure's
/// own line or the previous code line carries the declaration head and no
/// `{` follows it.
fn declaration_without_body(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let line_start = src[..pos].rfind('\n').map_or(0, |i| i + 1);
    let mut lines = vec![(line_start, &src[line_start..pos])];
    if let Some((start, end)) = previous_code_line(src, line_start) {
        lines.push((start, &src[start..end]));
    }
    for (base, line) in lines {
        if let Some(diagnostic) = bodyless_declaration_here(file, src, pos, base, line) {
            return Some(diagnostic);
        }
    }
    None
}

/// One candidate line's bodyless `enum`/`trait` head, if it carries one.
fn bodyless_declaration_here(
    file: FileId,
    src: &str,
    pos: usize,
    base: usize,
    line: &str,
) -> Option<Diagnostic> {
    let head = line.find("//").map_or(line, |comment| &line[..comment]);
    let trimmed = head.trim_start();
    let mut at = head.len() - trimmed.len();
    let mut head = trimmed;
    // A visibility prefix keeps the declaration where it is: `pub enum
    // tone` owes the same body as `enum tone`.
    if let Some(after) = head.strip_prefix("pub")
        && after
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
    {
        at += "pub".len();
        head = after;
        if head.starts_with("(pkg)") {
            at += "(pkg)".len();
            head = &head["(pkg)".len()..];
        }
        let skipped = head.len() - head.trim_start().len();
        at += skipped;
        head = head.trim_start();
    }
    let word = head
        .split(|c: char| c.is_whitespace())
        .next()
        .unwrap_or_default();
    let (noun, spelling) = match word {
        "enum" => ("case list", "enum name { case, case }"),
        "trait" => ("member list", "trait name { fn member(self) -> type }"),
        _ => return None,
    };
    let rest = &head[word.len()..];
    if !rest
        .trim_start()
        .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        || rest.contains('{')
    {
        return None;
    }
    let at = base + at;
    Some(bodyless_diagnostic(
        file,
        src,
        pos,
        at,
        at + word.len(),
        format!(
            "`{word}` expects its braced {noun} (`{spelling}`); the declaration never opens one"
        ),
        format!("the `{word}` head"),
    ))
}

/// The previous line before `from` that carries code: blank lines and
/// comment-only lines are skipped, since a bodyless head's owed body sits
/// past them.
fn previous_code_line(src: &str, from: usize) -> Option<(usize, usize)> {
    let mut end = from.checked_sub(1)?;
    loop {
        while end > 0 && src.as_bytes()[end - 1] == b'\n' {
            end -= 1;
        }
        if end == 0 {
            return None;
        }
        let start = src[..end].rfind('\n').map_or(0, |i| i + 1);
        let line = &src[start..end];
        let code = line.find("//").map_or(line, |comment| &line[..comment]);
        if !code.trim().is_empty() {
            return Some((start, end));
        }
        if start == 0 {
            return None;
        }
        end = start - 1;
    }
}

/// The last `word` on one line outside string, character, and line-comment
/// text. The scan steps bytes over text that may hold 3-byte U+FFFD
/// replacements (literals delimit on ASCII quotes, and a multibyte run never
/// contains ASCII), so the keyword check compares bytes: a `str` slice at a
/// byte-stepped index would panic mid-char.
fn last_keyword_outside_literals(line: &str, word: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut found = None;
    let mut in_string = false;
    let mut in_char = false;
    let mut i = 0;
    while i < bytes.len() {
        if in_string {
            match bytes[i] {
                b'\\' => i += 2,
                b'"' => {
                    in_string = false;
                    i += 1;
                },
                _ => i += 1,
            }
        } else if in_char {
            match bytes[i] {
                b'\\' => i += 2,
                b'\'' => {
                    in_char = false;
                    i += 1;
                },
                _ => i += 1,
            }
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break;
        } else if bytes[i] == b'"' {
            in_string = true;
            i += 1;
        } else if bytes[i] == b'\'' {
            in_char = true;
            i += 1;
        } else if bytes[i..].starts_with(word.as_bytes())
            && (i == 0 || !ident(bytes[i - 1]))
            && bytes.get(i + word.len()).is_none_or(|c| !ident(*c))
        {
            found = Some(i);
            i += word.len();
        } else {
            i += 1;
        }
    }
    found
}

/// The `fn(` head enclosing a failure position: the nearest unclosed
/// group scanning back over the same line — matched pairs skipped — is
/// a fn type's slot list when its head spells `fn`. Every other closer
/// (a brace, `;`, a newline) between ends the walk. The walk steps bytes
/// over text that may hold 3-byte U+FFFD replacements, so the head check
/// compares bytes too: a `str` slice at the byte-stepped index would panic
/// mid-char.
fn fn_slot_head(src: &str, pos: usize) -> Option<(usize, usize)> {
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    let mut i = pos;
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b'\n' | b';' | b'{' | b'}' => return None,
            b')' => depth += 1,
            b'(' => {
                if depth > 0 {
                    depth -= 1;
                    continue;
                }
                let mut j = i;
                while j > 0 && (bytes[j - 1] == b' ' || bytes[j - 1] == b'\t') {
                    j -= 1;
                }
                let head_sep = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
                if j >= 2 && &bytes[j - 2..j] == b"fn" && (j == 2 || !head_sep(bytes[j - 3])) {
                    return Some((j - 2, i + 1));
                }
                return None;
            },
            _ => {},
        }
    }
    None
}

/// The fn-type slot refusals named at their own tokens: the slot rule
/// admits a type or a `name: type` spelling alone, so a failure at a
/// mode keyword or a `=` default inside `fn(...)` is a binder face the
/// slot never reads — the diagnostic names it instead of the generic
/// token expectation.
fn fn_slot_vestige(file: FileId, src: &str, pos: usize) -> Option<Diagnostic> {
    let (head_start, head_end) = fn_slot_head(src, pos)?;
    let rest = src.get(pos..)?;
    let word_len = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .map(char::len_utf8)
        .sum::<usize>();
    let mode = |at: usize, len: usize| -> Option<(String, &'static str, usize)> {
        let word = &src[at..at + len];
        matches!(word, "mut" | "move" | "comptime").then(|| {
            (
                format!(
                    "a fn-type slot takes no `{word}` prefix: the slot never binds, so a \
                     parameter mode has nothing to modify"
                ),
                "the mode prefix",
                len,
            )
        })
    };
    // A mode word failing at the position itself (`mut` and `comptime`
    // are reserved, so nothing can open there); a default failing at its
    // own `=`; or a contextual `move` heading the failing slot — the
    // bare-ident reading swallows it and the failure lands later, so the
    // slot's head word names the vestige.
    let (message, label, span_len, span_start) = if let Some(found) = mode(pos, word_len) {
        (found.0, found.1, found.2, pos)
    } else if rest.starts_with('=') {
        (
            "a fn-type slot takes no default: slots are types, and no call site can omit one"
                .to_owned(),
            "the `=` default",
            1,
            pos,
        )
    } else {
        let between = &src[head_end..pos];
        let head = between.rfind(['(', ',', ':']).map_or(0, |i| i + 1);
        let slot_start = head
            + between[head..]
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .map(char::len_utf8)
                .sum::<usize>();
        let slot_len = src[head_end + slot_start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .map(char::len_utf8)
            .sum::<usize>();
        if pos <= head_end + slot_start {
            return None;
        }
        let found = mode(head_end + slot_start, slot_len)?;
        (found.0, found.1, found.2, head_end + slot_start)
    };
    Some(
        Diagnostic::error(ErrorCode::UnexpectedToken, message)
            .with_primary(
                Span::from_offsets(file, span_start, span_start + span_len),
                label,
            )
            .with_secondary(
                Span::from_offsets(file, head_start, head_end),
                "the fn type's slot list",
            ),
    )
}

/// One missing-body refusal at the head keyword, with the failure position
/// as the secondary label naming where the body never opened.
fn bodyless_diagnostic(
    file: FileId,
    src: &str,
    pos: usize,
    start: usize,
    end: usize,
    message: impl Into<String>,
    label: impl Into<String>,
) -> Diagnostic {
    let code = if pos >= src.len() { ErrorCode::UnexpectedEof } else { ErrorCode::UnexpectedToken };
    let place = if pos >= src.len() {
        "input ended before the body opened"
    } else {
        "the body never opens here"
    };
    Diagnostic::error(code, message)
        .with_primary(Span::from_offsets(file, start, end), label)
        .with_secondary(Span::from_offsets(file, pos, pos), place)
}

/// Maps a pest failure onto a single-span diagnostic at the furthest
/// position that failed to match.
fn pest_error(file: FileId, src: &str, err: pest::error::Error<Rule>) -> Diagnostic {
    let pos = match err.location {
        InputLocation::Pos(p) => p,
        InputLocation::Span((s, _)) => s,
    };
    let at_eof = pos >= src.len();
    let end = if at_eof { pos } else { pos + src[pos..].chars().next().map_or(1, char::len_utf8) };
    let code = if at_eof { ErrorCode::UnexpectedEof } else { ErrorCode::UnexpectedToken };
    let message = match err.variant {
        ErrorVariant::ParsingError { positives, .. } => {
            if let Some(tail) = dangling_tail(file, src, pos) {
                return tail;
            }
            if let Some(head) = head_without_body(file, src, pos) {
                return head;
            }
            if let Some(refusal) = fn_slot_vestige(file, src, pos) {
                return refusal;
            }
            if let Some(word) = reserved_at(src, pos) {
                if let Some((start, end)) = for_flag_before(src, pos) {
                    return Diagnostic::error(
                        ErrorCode::ReservedWord,
                        format!(
                            "`comptime` was consumed as the `for` flag; the loop binding before \
                             `{word}` needs a different name"
                        ),
                    )
                    .with_primary(
                        Span::from_offsets(file, start, end),
                        "consumed as the `for` flag",
                    )
                    .with_secondary(
                        Span::from_offsets(file, pos, pos + word.len()),
                        "the loop pattern is missing before here",
                    );
                }
                return Diagnostic::error(
                    ErrorCode::ReservedWord,
                    format!("`{word}` is a reserved word"),
                )
                .with_primary(
                    Span::from_offsets(file, pos, pos + word.len()),
                    "reserved word",
                )
                .with_note(
                    "reserved words head their own declaration forms; spell this position with a \
                     non-reserved identifier",
                );
            }
            if let Some((start, end)) = let_binding_before(src, pos) {
                return Diagnostic::error(
                    ErrorCode::UnexpectedToken,
                    "`let` starts no binding; bindings spell `const` or `var`",
                )
                .with_primary(
                    Span::from_offsets(file, start, end),
                    "`let` is not the binding spelling",
                );
            }
            if let Some(refusal) = token_refusal(file, src, pos) {
                return refusal;
            }
            // Positives repeat the same rule across the precedence chain's
            // attempts, so each phrase is kept once, in report order. The
            // comment rules never describe a way for the user to continue
            // the program — a comment is consumed as trivia and the real
            // token is still owed — so they drop out of the expectation
            // list.
            let mut expected: Vec<String> = Vec::new();
            for rule in positives {
                if is_trivia_rule(rule) {
                    continue;
                }
                let phrase = format_rule(rule);
                if !expected.iter().any(|seen| seen.as_str() == phrase) {
                    expected.push(phrase.to_owned());
                }
            }
            if expected.is_empty() {
                "invalid syntax".to_owned()
            } else if at_eof {
                format!(
                    "input ended while more syntax was expected: {}",
                    expected.join(", ")
                )
            } else {
                format!("unexpected token, expected one of: {}", expected.join(", "))
            }
        },
        ErrorVariant::CustomError { message } => message,
    };
    let label = if at_eof { "end of input" } else { "unexpected token" };
    // Offsets are u32 by the Files contract.
    #[allow(clippy::cast_possible_truncation)]
    let span = Span::new(file, pos as u32, end as u32);
    let mut diagnostic = Diagnostic::error(code, message).with_primary(span, label);
    if brace_map_colon(src, pos) {
        diagnostic = diagnostic.with_note(
            "the brace spells no map literal: build with `map[k, v]()` and fill pairs through "
                .to_owned()
                + "its `set` member",
        );
    }
    diagnostic
}

/// Whether a `:` failure sits inside a brace that carries an expression
/// ahead of it: the written shape of the refused map literal, the note
/// naming the constructor spelling that builds one. The brace walk runs
/// the scanner's own literal awareness, so a quote inside a char literal
/// or a raw-string body never hides a brace or routes the hint.
fn brace_map_colon(src: &str, pos: usize) -> bool {
    if src.as_bytes().get(pos) != Some(&b':') {
        return false;
    }
    let Some(brace) = lexscan::braces_outside_literals(src, pos).pop() else {
        return false;
    };
    src[brace + 1..pos].chars().any(|ch| !ch.is_whitespace())
}

/// Whether a rule names trivia rather than program text: the spacing
/// wrappers list the comment rules, so a furthest-failure positive can
/// name one even though no comment continues the program.
fn is_trivia_rule(rule: Rule) -> bool {
    matches!(
        rule,
        Rule::comment | Rule::line_comment | Rule::block_comment
    )
}

/// Human phrasing of one grammar rule for parse-error messages: the match
/// is exhaustive over the grammar's rules, so every rule a failure can
/// report maps to a user-facing phrase, and no internal variant name (or
/// placeholder word) reaches the user.
fn format_rule(rule: Rule) -> &'static str {
    match rule {
        // Trivia and sentinels: the comment phrases exist for match
        // totality only, never for an expectation list.
        Rule::line_comment | Rule::block_comment | Rule::comment => "a comment",
        Rule::EOI => "end of input",
        // Keywords and their control forms: their own spelling.
        Rule::kw_const => "`const`",
        Rule::kw_comptime => "`comptime`",
        Rule::kw_var => "`var`",
        Rule::kw_fn => "`fn`",
        Rule::kw_if | Rule::if_expr => "`if`",
        Rule::kw_else => "`else`",
        Rule::kw_match | Rule::match_expr => "`match`",
        Rule::kw_while | Rule::while_expr => "`while`",
        Rule::kw_for | Rule::for_expr | Rule::for_plain | Rule::for_paren => "`for`",
        Rule::kw_in => "`in`",
        Rule::kw_break | Rule::break_expr => "`break`",
        Rule::kw_continue | Rule::continue_expr => "`continue`",
        Rule::kw_return | Rule::return_expr => "`return`",
        Rule::kw_is | Rule::isin_tail | Rule::nos_isin_tail => "`is`",
        Rule::kw_struct => "`struct`",
        Rule::kw_enum => "`enum`",
        Rule::kw_tag => "`tag`",
        Rule::kw_type | Rule::type_kw => "`type`",
        Rule::kw_trait => "`trait`",
        Rule::kw_impl => "`impl`",
        Rule::kw_import => "`import`",
        Rule::kw_pub | Rule::vis => "`pub`",
        Rule::kw_extern => "`extern`",
        Rule::kw_mut => "`mut`",
        Rule::kw_nursery | Rule::nursery_expr => "`nursery`",
        Rule::kw_spawn | Rule::spawn_expr => "`spawn`",
        Rule::kw_defer | Rule::defer_expr => "`defer`",
        Rule::kw_true => "`true`",
        Rule::kw_false => "`false`",
        Rule::kw_platform => "`platform`",
        Rule::local_kw => "`const` or `var`",
        // Operators.
        Rule::assign_op
        | Rule::range_op
        | Rule::cmp_op
        | Rule::cmp_tail
        | Rule::nos_cmp_tail
        | Rule::shift_op
        | Rule::add_op
        | Rule::mul_op => "an operator",
        Rule::neg_op => "a unary operator",
        Rule::opt_mark => "`?`",
        // Expressions: the precedence chain collapses to one description.
        Rule::expr
        | Rule::expr_nos
        | Rule::assign_lvl
        | Rule::nos_assign
        | Rule::range_lvl
        | Rule::nos_range
        | Rule::logor_lvl
        | Rule::nos_logor
        | Rule::logand_lvl
        | Rule::nos_logand
        | Rule::isin_lvl
        | Rule::nos_isin
        | Rule::bitor_lvl
        | Rule::nos_bitor
        | Rule::bitxor_lvl
        | Rule::nos_bitxor
        | Rule::bitand_lvl
        | Rule::nos_bitand
        | Rule::cmp_lvl
        | Rule::nos_cmp
        | Rule::shift_lvl
        | Rule::nos_shift
        | Rule::add_lvl
        | Rule::nos_add
        | Rule::mul_lvl
        | Rule::nos_mul
        | Rule::unary_lvl
        | Rule::nos_unary
        | Rule::postfix_lvl
        | Rule::nos_postfix
        | Rule::primary
        | Rule::primary_nos
        | Rule::in_rhs
        | Rule::nos_in_rhs
        | Rule::pt_item
        | Rule::ctor_arg => "an expression",
        // Types, patterns, and the declaration vocabulary.
        Rule::type_expr
        | Rule::type_union
        | Rule::type_inter
        | Rule::type_diff
        | Rule::type_postfix
        | Rule::type_unary
        | Rule::type_atom
        | Rule::path_type
        | Rule::case_type
        | Rule::type_arg => "a type",
        Rule::fn_type => "a function type",
        Rule::ptr_type => "a pointer type",
        Rule::tuple_type => "a tuple type",
        Rule::type_args_bracket | Rule::type_args_angle | Rule::type_args => "type arguments",
        Rule::ret_ann => "a return type",
        Rule::neg_prefix => "`~`",
        Rule::pattern
        | Rule::pat_or
        | Rule::pat_wild
        | Rule::pat_ident
        | Rule::pat_neg
        | Rule::pat_literal
        | Rule::pat_head
        | Rule::pat_call
        | Rule::pat_struct
        | Rule::pat_field
        | Rule::tuple_pattern
        | Rule::local_pat
        | Rule::pat_single => "a pattern",
        Rule::ident | Rule::ident_start | Rule::ident_cont => "an identifier",
        Rule::path | Rule::path_atom | Rule::type_path | Rule::field_name => "a name",
        Rule::path_sep => "`::`",
        Rule::generics => "generic parameters",
        Rule::gparam => "a generic parameter",
        Rule::params | Rule::fn_params => "a parameter list",
        Rule::param
        // A fn type's slot list: the slot is a type positionally, so the
        // expectation names the type spelling the slot admits.
        | Rule::fn_param => "a parameter",
        Rule::param_mode => "a parameter mode",
        Rule::args => "call arguments",
        Rule::arg => "an argument",
        Rule::arm => "a match arm",
        Rule::arm_pat => "a match arm pattern",
        Rule::arm_list => "match arms",
        Rule::arm_body => "a match arm body",
        Rule::block_expr => "a block",
        Rule::stmt => "a statement",
        Rule::stmt_list => "statements",
        Rule::item | Rule::file_item | Rule::item_kind => "a declaration",
        Rule::attr => "an attribute",
        Rule::import_item => "an import",
        Rule::import_path => "an import path",
        Rule::import_select => "an import selection",
        Rule::sel_item => "a selection item",
        Rule::import_alias => "an import alias",
        Rule::import_cond => "an import condition",
        Rule::lambda | Rule::lambda_paren | Rule::lambda_bare => "a lambda",
        Rule::lambda_rhs => "a lambda body",
        Rule::case_tuple | Rule::case_struct | Rule::case_payload => "an enum case payload",
        Rule::impl_body => "an impl body",
        Rule::literal => "a literal",
        Rule::int_lit => "an integer literal",
        Rule::float_lit => "a float literal",
        Rule::string_lit | Rule::foreign_name => "a string literal",
        Rule::char_lit => "a character literal",
        Rule::byte_lit => "a byte literal",
        // Postfix and literal internals.
        Rule::postfix_op | Rule::nos_postfix_op => "a call, index, field access, or `?`",
        Rule::call_select => "an instance selection",
        Rule::keyed_field => "a keyed field read",
        Rule::numeric_member => "a numeric member",
        Rule::postfix_index => "an index",
        Rule::struct_lit => "a struct literal",
        Rule::list_lit => "a list literal",
        Rule::paren_tuple => "a parenthesized expression",
        Rule::pt_trail => "a trailing comma",
        Rule::arg_named => "a named argument",
        Rule::field_init => "a field initializer",
        Rule::map_apply | Rule::map_head => "a map type application",
        // Bindings.
        Rule::local => "a `const` or `var` binding",
        Rule::param_default => "a default value",
        Rule::for_body => "a loop body",
        Rule::guard => "a match guard",
        // Declarations and file structure.
        Rule::fn_item | Rule::fn_stmt => "a `fn` declaration",
        Rule::extern_fn_item => "an extern declaration",
        Rule::struct_item => "a struct declaration",
        Rule::enum_item => "an enum declaration",
        Rule::tag_item => "a tag declaration",
        Rule::type_item => "a type alias declaration",
        Rule::trait_item => "a trait declaration",
        Rule::impl_item => "an impl declaration",
        Rule::platform_item => "a platform declaration",
        Rule::super_list => "a list of types",
        Rule::struct_body => "a struct body",
        Rule::field_member | Rule::struct_member => "a field",
        Rule::deinit_member => "a `deinit` member",
        Rule::enum_case => "an enum case",
        Rule::case_default => "a `#[default]` annotation",
        Rule::member_list => "a member list",
        Rule::member_const => "a const member",
        Rule::member_sig | Rule::trait_member => "a member signature",
        Rule::assoc_type => "an associated type",
        Rule::impl_trait => "a trait path",
        Rule::impl_name => "an impl name",
        Rule::attr_args => "attribute arguments",
        Rule::attr_arg => "an attribute argument",
        Rule::provides_list => "a provides list",
        Rule::provides_cap => "a capability",
        Rule::file | Rule::file_blocks | Rule::file_block => "a top-level declaration",
        Rule::block_sep | Rule::sep_unit => "a `##` block separator",
        // Identifier and literal internals.
        Rule::keyword => "a keyword",
        Rule::digit | Rule::hex_digit | Rule::oct_digit => "a digit",
        Rule::int_suffix => "an integer suffix",
        Rule::fsuffix => "a float suffix",
        Rule::exp_part => "an exponent",
        Rule::radix_int
        | Rule::dec_int
        | Rule::float_rest
        | Rule::digits
        | Rule::bin_digits
        | Rule::hex_digits
        | Rule::oct_digits => "a number",
        Rule::esc => "an escape sequence",
        Rule::str_text | Rule::str_chunk => "string text",
        Rule::interp_simple | Rule::interp_brace => "an interpolation",
        Rule::raw_string | Rule::raw_hashed | Rule::raw_hash_body | Rule::raw_zero => {
            "a raw string literal"
        },
        Rule::char_single => "a character",
        // Silent rules the parser inlines: spacing and grouping wrappers
        // never surface in an expectation list, so these phrases exist
        // only to keep the match exhaustive over the grammar.
        Rule::h | Rule::sp | Rule::nl | Rule::nlreq | Rule::top_gap => "whitespace",
        Rule::arm_sep | Rule::decl_sep => "a separator",
        Rule::control => "a control expression",
        Rule::impl_member => "an impl member",
    }
}

#[cfg(test)]
mod scanner_lossy_tests {
    use super::*;

    /// The refusal scanners step byte indices over text that lossy
    /// conversion filled with 3-byte U+FFFD replacements: both scans must
    /// answer on such lines instead of slicing `str` mid-char.
    #[test]
    fn keyword_scan_survives_lossy_replacements() {
        // `##<U+FFFD>`: the scan crosses the replacement's continuation
        // bytes on the failure's own line and the line before it.
        let line = "##\u{FFFD}";
        assert_eq!(last_keyword_outside_literals(line, "match"), None);
        let line = "\u{FFFD}";
        assert_eq!(last_keyword_outside_literals(line, "match"), None);
        // The keyword itself still lands when it follows the replacement.
        let line = "\u{FFFD} match x";
        assert_eq!(last_keyword_outside_literals(line, "match"), Some(4));
    }

    #[test]
    fn fn_slot_head_survives_lossy_replacements() {
        // The space run before `(` stops on a continuation byte: the head
        // check must compare bytes, not slice the multibyte char.
        let src = "\u{FFFD} ( mut";
        assert_eq!(fn_slot_head(src, src.len()), None);
        // The `fn` head itself still lands past a walked-over replacement.
        let src = "fn (\u{FFFD} mut";
        assert_eq!(fn_slot_head(src, src.len()), Some((0, 4)));
    }
}
