//! The DreamScript language-server slice: a thin protocol layer over the
//! memoized query engine, with one dedicated thread owning the engine.
//!
//! # Model
//!
//! The query database is `!Send` (`Analyzed` bundles hold `Rc` declaration
//! tables, so engine values never cross threads), so the server is the
//! REPL's session shape with an editor instead of stdin: one worker
//! thread owns the query database for the server's life, with the stdlib ambient
//! registered as the package's first member, and the protocol layer talks
//! to it through `Send` commands and replies over an mpsc channel with
//! oneshot answer channels. Editing swaps a document's content in place
//! through `Files::set_source` (the per-keystroke path the registry is
//! built for); file ids are never reused, and a reopened document
//! re-registers its content onto its original id.
//!
//! # Capabilities of this slice
//!
//! Incremental synchronization over the position encoding the
//! handshake negotiates (UTF-8 — the house spans' native unit — when
//! the client offers it, UTF-16 the spec's default otherwise, UTF-32
//! accepted last; the worker retunes before any document opens, and
//! every fold names the negotiated unit; a change notification's
//! ranged edits splice into the held document through in-range
//! positions alone — a range past the document's lines or a line's
//! columns refuses loudly, a `window/showMessage` error naming the
//! claim, because a clamped splice desyncs the server's copy
//! permanently behind the client's back, while a rangeless change
//! replaces the whole text so full-text clients ride the same path and
//! the request positions keep the clamping fold, so a stale client's
//! question still answers),
//! diagnostics from the package-grain query
//! values (parse, resolve, check, linearity, platform classes) published
//! on open and on the trailing edge of a short debounce window after
//! change and save, hover over the checked expression types rendered
//! through the analysis universe with the enclosing definition's effect
//! row, go-to-definition through the resolution side table, completion of
//! the names visible at the position through the scope-index query
//! (ambient declarations first, then the package's, then the enclosing
//! local scopes innermost-first), the members of a dot receiver with a
//! checked type (fields, cases, inherent and trait members, UFCS
//! candidates), the type variables in scope inside a type position, the
//! fixed declaration and expression skeletons behind a typed keyword
//! prefix (the site — item level, an impl or trait member list, a body —
//! decided by probe parses of the source with the prefix replaced, so
//! every offered expansion parses where it lands), prefix ranking over
//! every completion answer, and auto-import offers behind an unresolved
//! typed prefix (the exported ambient members and the `@std` package's
//! own members whose names prefix-match, each item carrying the edit
//! that inserts or merges the `@std` import row the file needs; private
//! and `pub(pkg)` names never offered),
//! references through the
//! resolve value's
//! reverse-edge index (every use resolving to the same target across the
//! package, the declaration included when asked), rename and
//! prepare-rename as a plain identifier substitution over a definition,
//! local binder, or registered member and every use of it — a
//! dot-call's callee names its member through the checker's recorded
//! type-directed selection, and a member's edit set covers its own
//! declaration, each of its trait's impl members, its qualified
//! `Trait::f` uses, and every dot-call that selects it — document symbols
//! from the parse tree, whole-document formatting through `ds-fmt`,
//! on-type formatting
//! of the tightest declaration region the trigger names (a newline
//! inside a body, a closing `}`) through `ds-fmt`'s per-item seam, and
//! `textDocument/semanticTokens/full`: a whole-document token stream over
//! the lossless parse tree plus the analysis the engine holds (keywords
//! and operators where the tree or a verified gap spells them, comments
//! including `///` doc runs, string/char/byte and number literals, and
//! identifiers classified by resolution — locals by their scope-index
//! frame kind, package value names by their definition kind, type
//! positions through the walk's variable scopes, dot-call members by
//! tier, `self` as a keyword where it binds).
//!
//! # Honest boundaries
//!
//! * One package is all open documents (one shared namespace): a duplicate name across two open
//!   files is reported in both, which is correct package semantics, not a server defect.
//! * Script-mode files fail the library-mode parse (top-level statements are syntax errors); that
//!   stays honest until the loading round.
//! * Semantic tokens serve full documents only (no delta, no range); a document whose parse failed
//!   answers an empty stream. Punctuation is never emitted, and keywords and operators answer only
//!   where the tree or a verified source gap spells them — a gap a comment occupies answers
//!   nothing. A name the resolution side table records nothing for stays a plain identifier (an
//!   unresolved name, a bare field access, `none`, import spellings, attribute contents), and a
//!   bare field access is exactly that: member tokens answer dot-call positions alone. Char and
//!   byte literals fold into the string class; the only modifiers are `declaration` and the
//!   `readonly` of package-level const bindings (a local const/var distinction would need new
//!   tables on the use side); the walk reads the raw parse tree, so derive-synthesized trees (whose
//!   spans lie inside the attributed declaration) never emit.
//! * Completion answers members after a dot only when the checker's expression-type table answers
//!   the receiver (the tightest expression ending at the dot): a trailing dot on a document the
//!   parse refuses, a poisoned receiver, or a type narrowed to empty falls back to the ordinary
//!   scope answer and names no member. UFCS candidates match the first parameter's written head
//!   name against the receiver's atoms (no argument unification) — completion's tier is candidate
//!   generation and ranking over not-yet-written calls, never selection: which member a written
//!   call selects is the checker's recorded answer, and signature help and rename read it through
//!   the one shared seam. A ranged didChange whose bounds sit past the document refuses (never
//!   clamps): the server's copy and the client's have diverged, and the error surfaces over
//!   `window/showMessage`. Plain items carry label and kind only; a skeleton item adds its snippet
//!   insert text, answers behind a typed keyword prefix alone (never on the empty prefix, never at
//!   a member or type position), and only where its probe-decided site makes the expansion parse —
//!   a document broken beyond the prefix answers none. Auto-import serves a bare-name or type
//!   position behind an unresolved typed prefix alone (never at a member position, never on the
//!   empty prefix): the exported ambient members and the `@std` package's own members (the tree's
//!   sources, the same export gate) whose names prefix-match carry the edit that merges into a
//!   plain existing `@std` row or inserts a fresh one grouped with the file's imports — private and
//!   `pub(pkg)` names never offered. The production registration is the session composition (the
//!   run path's implicit-resolution shape), so the migrated faces are visible anyway and their edit
//!   is the forward-compatible spelling, while the data-shaped members join the answer as their own
//!   items the way a core-shaped registration (a declaring graph's) serves them — the session runs
//!   no link pass, so a data-shaped member's row keeps its validation in the graph's compile.
//! * Rename is a plain identifier substitution over the target's declaration and the uses the
//!   resolution table recorded — no formatting, and no comment or string awareness (comments and
//!   strings sit outside every recorded span by construction). A derive's synthesized occurrences
//!   never edit: the mint allocates its spans inside the attributed declaration's own bytes, and a
//!   recorded position inside that range carrying none of the declaration's written identifier and
//!   type spans is minted source (the guarantee `written_use_spans` exposes), dropped from rename
//!   and references alike; every emitted rename edit is asserted to slice the old name whole. A
//!   member's edit set covers its own declaration, each of its trait's impl members, its qualified
//!   `Trait::f` uses, and every dot-call whose checker-recorded type-directed selection names it (a
//!   receiverless member through the type-keyed tier included); a dot-call whose selection is not
//!   recorded failed its own check — an ambiguous candidate set even type-direction cannot settle,
//!   a receiver no member accepts — and refuses, as does renaming the member it would need. Extern
//!   names refuse (they are platform link spellings), and so does any edit reaching the ambient
//!   stdlib (no open document carries it — including a trait member an ambient impl implements);
//!   references of an ambient name answer only the open documents' uses. A name a dependency
//!   package exports renames through the linked surface's served declaring facts: the declaring
//!   declaration and the declaring package's own uses under their member file paths, the import
//!   rows' selections, and the import-bound uses the checker's link pass records over the session's
//!   own trees (one served entry per binding row), every served span verified against the very text
//!   it edits. The tiers the analysis does not record (a re-export's dependents, a module alias's
//!   qualified uses, the type and binding tiers), a second package binding the same spelling, and
//!   any drifted or unaddressable member keep the refusal naming the declaring package — the
//!   rendered names alone (the hover's tier) still refuse, as does any edit reaching the ambient
//!   stdlib.
//! * On-type formatting reformats the tightest declaration region the trigger names — the
//!   declaration enclosing a typed newline or the one a typed `}` just closed — through `ds-fmt`'s
//!   zero-option canonical form: the client's tab-size and insert-spaces options are unaccepted, a
//!   poisoned parse answers nothing (broken code never reformats its neighbors), and one trimmed
//!   edit covers the changed middle of the region alone, never the whole document.
//! * `.dsi` hover serves three tiers: the checked type of the expression at the position, the `pub`
//!   package declaration's signature line with its `///` doc run when the position names one, and —
//!   for a word the open members' imports select that the session's package-free resolution left
//!   unknown — the linked tier's line with its doc run from the embedder's surface provider, both
//!   read off the `.dsi` artifact a run of the same package graph cached beside the dep's compiled
//!   module (the ambient path answers through the ambient's own parse, never the provider). The
//!   hovered document's own import rows answer first, another open member's only behind them, so a
//!   name two members import from different packages keeps the hovered file's binding.
//! * Ambient stdlib names resolve (the ambient registers first), but the ambient file has no client
//!   URI, so definitions pointing into it answer none.
//! * Change and save notifications defer their diagnostics publish through a short trailing
//!   debounce window, so the memoized queries recompute at most once per window; the edits
//!   themselves apply immediately, so a request mid-window answers the client's current text. Save
//!   notifications carry no content (the synced text is authoritative), and a change for a document
//!   never opened syncs nothing (the protocol orders `didOpen` first).

#![warn(missing_docs)]

mod autoimport;
mod completion;
mod convert;
mod features;
mod server;
mod session;
mod signature;
mod tokens;
mod walk;

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::mpsc,
};

use anyhow::Result;
use ds_check::{Analyzed, DefId as PackageDef, MethodId};
use ds_diag::{FileId, Span};
use session::*;
use tokio::sync::oneshot;
use tower_lsp::{LspService, Server, lsp_types as lsp};

/// The hover answer the worker ships back: the rendered type (with the
/// enclosing definition's effect row) and the covered source range.
struct HoverAnswer {
    /// The markdown contents of the hover popup.
    contents: String,
    /// The source range the answer covers.
    range: lsp::Range,
}

/// One served use of a linked export inside its declaring package: the
/// member file's path and the occurrence's byte span in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedUse {
    /// The member file's path, as the provider addresses it on disk.
    pub path: PathBuf,
    /// The occurrence's start byte offset in the member's own text.
    pub start: u32,
    /// The occurrence's end byte offset in the member's own text.
    pub end: u32,
}

/// One exported name's declaring fact the provider serves: the member
/// file the declaration lives at with the name's byte span in its own
/// text, the export tier, and every use the declaring package's own
/// members record. The provider owns the facts' freshness (its
/// resolution memo re-resolves behind the consumed inputs' fingerprint),
/// and the session verifies each span it can read before it edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedDeclaration {
    /// The declaring member file's path, as the provider addresses it
    /// on disk.
    pub path: PathBuf,
    /// The name occurrence's start byte offset in the member's text.
    pub start: u32,
    /// The name occurrence's end byte offset in the member's text.
    pub end: u32,
    /// The export tier the declaration carries.
    pub kind: LinkedKind,
    /// Every use the declaring package's own members record, the edit
    /// set's declaring-side half. The provider serves the complete set
    /// or none of it: the session can verify each span but never
    /// discover a missed one.
    pub uses: Vec<LinkedUse>,
}

/// The export tier of one served declaration: the value tiers ride a
/// cross-package rename, the extern and type tiers keep their refusals
/// (a platform link spelling; occurrence tiers the session's analysis
/// does not record).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkedKind {
    /// A plain function.
    Fn,
    /// A bodiless `extern` declaration: a platform link spelling.
    Extern,
    /// A const or var binding.
    Binding,
    /// A type-namespace declaration.
    Type,
}

/// One linked package's served `.dsi` surface: each exported name with
/// its signature line, the rendering a run of the same package graph
/// cached beside the dep's compiled module. The embedder builds this
/// from the written artifact; the server only reads it.
#[derive(Debug, Clone)]
pub struct LinkedSurface {
    /// Each exported definition's `.dsi` signature line, keyed by name.
    pub signatures: std::collections::HashMap<String, String>,
    /// Each exported definition's `///` doc run, keyed by name — the
    /// cached `.dsi`'s doc rows passed through. A name with no run
    /// answers no doc, exactly as the artifact records.
    pub docs: std::collections::HashMap<String, Vec<String>>,
    /// Each exported definition's declaring fact, keyed by name — the
    /// member file paths and spans beside the declaring package's own
    /// uses the cross-package rename's edit set needs. A surface that
    /// serves no declarations keeps the rename's refusal: the rendered
    /// names alone cannot prove an edit set.
    pub declarations: std::collections::HashMap<String, LinkedDeclaration>,
}

/// The embedder's linked-surface provider: one document's path and one
/// import's link name to the surface that name serves, `None` when
/// nothing serves it (no manifest beside the document, no resolved
/// graph, no cached compile). The call must not re-enter the session.
pub type SurfaceProvider =
    std::sync::Arc<dyn Fn(&Path, &str) -> Option<std::sync::Arc<LinkedSurface>> + Send + Sync>;

/// The provider that serves nothing: the bare server's linked tier.
fn no_surface() -> SurfaceProvider {
    std::sync::Arc::new(|_doc: &Path, _link: &str| None)
}

/// The reply channel of one worker command.
type Reply<T> = oneshot::Sender<Result<T, String>>;

/// One command for the engine's worker thread, with the oneshot the
/// answer goes back through.
enum Request {
    /// A document opened: register it (or re-register a reopened id)
    /// under the client's own URI spelling.
    Open {
        path: PathBuf,
        uri: lsp::Url,
        text: String,
        reply: Reply<FileId>,
    },
    /// A document's whole content replaced (did_close ships the empty
    /// close text).
    Set {
        path: PathBuf,
        text: String,
        reply: Reply<()>,
    },
    /// A document's didChange content array: each change in array order,
    /// a ranged one spliced into the held text through the LSP UTF-16
    /// position columns, a rangeless one replacing it whole.
    Edit {
        path: PathBuf,
        changes: Vec<lsp::TextDocumentContentChangeEvent>,
        reply: Reply<()>,
    },
    /// The document's diagnostics.
    Diagnostics {
        path: PathBuf,
        reply: Reply<Vec<lsp::Diagnostic>>,
    },
    /// Hover at one LSP position.
    Hover {
        path: PathBuf,
        line: u32,
        character: u32,
        reply: Reply<Option<HoverAnswer>>,
    },
    /// Definition locations at one LSP position.
    Definition {
        path: PathBuf,
        line: u32,
        character: u32,
        reply: Reply<Vec<lsp::Location>>,
    },
    /// The completion items at one LSP position.
    Completion {
        path: PathBuf,
        line: u32,
        character: u32,
        reply: Reply<Vec<lsp::CompletionItem>>,
    },
    /// The references at one LSP position.
    References {
        path: PathBuf,
        line: u32,
        character: u32,
        include_declaration: bool,
        reply: Reply<Vec<lsp::Location>>,
    },
    /// Prepare-rename at one LSP position.
    PrepareRename {
        path: PathBuf,
        line: u32,
        character: u32,
        reply: Reply<RenameAnswer>,
    },
    /// Rename at one LSP position.
    Rename {
        path: PathBuf,
        line: u32,
        character: u32,
        new_name: String,
        reply: Reply<RenameAnswer>,
    },
    /// The document's top-level symbols.
    Symbols {
        path: PathBuf,
        reply: Reply<Vec<lsp::DocumentSymbol>>,
    },
    /// The document's canonical-format edits.
    Format {
        path: PathBuf,
        reply: Reply<Option<Vec<lsp::TextEdit>>>,
    },
    /// The on-type format edits at one position after one trigger
    /// character.
    OnTypeFormat {
        path: PathBuf,
        line: u32,
        character: u32,
        ch: String,
        reply: Reply<Option<Vec<lsp::TextEdit>>>,
    },
    /// The document's whole-file semantic token stream.
    Tokens {
        path: PathBuf,
        reply: Reply<Vec<lsp::SemanticToken>>,
    },
    /// The signature help the position's call answers.
    SignatureHelp {
        path: PathBuf,
        line: u32,
        character: u32,
        reply: Reply<Option<lsp::SignatureHelp>>,
    },
    /// The position encoding the handshake negotiated: set once, before
    /// any document opens, so every later fold speaks one unit.
    Negotiate {
        encoding: convert::Encoding,
        reply: Reply<()>,
    },
    /// The worker drops the database and answers; the thread then exits.
    Shutdown { reply: Reply<()> },
}

/// The resolved target at one position: what references answer and
/// rename edits or refuses.
#[derive(Debug)]
enum Target {
    /// A package-level definition.
    Def(PackageDef),
    /// A local binder: its introducing span.
    Local(Span),
    /// A registered method (a trait member or an inherent impl fn).
    Method(MethodId),
    /// A dot-call's method candidates: the checker's type-directed
    /// selection recorded none for the call, so it names no single
    /// member.
    Methods(Vec<MethodId>),
}

/// One rename-family answer: the payload, or a refusal the protocol
/// layer answers as an invalid-params error with its message (kept out
/// of the command error channel, which is internal failures only).
#[derive(Debug)]
enum RenameAnswer {
    /// Prepare-rename: the name's range and current spelling.
    Prepare(lsp::Range, String),
    /// Rename: the edit set.
    Edit(lsp::WorkspaceEdit),
    /// A refusal carrying its message.
    Refused(String),
}

/// The member a dot-call's callee names: the checker's recorded
/// type-directed selection at the callee's use span, else the candidate
/// union it declined to settle (the call failed its own check). One
/// policy for every consumer — the protocol layer never re-decides a
/// selection the checker already answered, so a new selection rule
/// lands here alone.
#[derive(Debug)]
pub(crate) enum MemberSelection {
    /// The checker's pick.
    Selected(MethodId),
    /// No pick: every candidate the call's name had, the failure face
    /// the rename refuses and the signature help renders whole.
    Union(Vec<MethodId>),
}

/// The checker's answer for one dot-call: its recorded selection at the
/// callee's use span when the type-directed pass settled, the candidate
/// union when it did not.
pub(crate) fn member_selection(
    analyzed: &Analyzed,
    use_span: Span,
    candidates: &[MethodId],
) -> MemberSelection {
    match analyzed.checked.method_selections.get(&use_span) {
        Some(&method) => MemberSelection::Selected(method),
        None => MemberSelection::Union(candidates.to_vec()),
    }
}

/// Spawns the engine's worker thread and returns its command channel.
///
/// The thread owns the query database for its whole life: engine values
/// hold `Rc` tables and never cross threads, and the protocol layer
/// holds only the `Send` channel. The stack is generous (16 MiB) for the
/// checker's recursive walks, mirroring the parse seam's own
/// dedicated-stack arrangement.
fn spawn_worker(linked: SurfaceProvider) -> mpsc::Sender<Request> {
    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || worker(&rx, linked))
        .expect("the engine worker thread spawns");
    tx
}

/// The worker loop: one session, one command at a time, replies through
/// each command's oneshot. Engine errors and panics become reply
/// strings, never thread deaths; `shutdown` drops the session (so its
/// database dies before the reply lands) and ends the thread.
fn worker(rx: &mpsc::Receiver<Request>, linked: SurfaceProvider) {
    let mut session = Some(Session::with_linked(linked));
    while let Ok(request) = rx.recv() {
        if let Request::Shutdown { reply } = request {
            session.take();
            reply.send(Ok(())).ok();
            return;
        }
        handle(
            request,
            session.as_mut().expect("shutdown is the last command"),
        );
    }
}

/// Runs one command body, answering an internal error when the engine
/// panics: the worker must outlive any command bug, so the session's
/// database keeps serving later commands.
fn guarded<T>(body: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(body))
        .unwrap_or_else(|_| Err("internal error: the command panicked".to_owned()))
}

/// Answers one non-shutdown command against the session. Each body runs
/// behind [`guarded`] with its reply channel held outside the guard, so
/// a panic answers an internal error and the worker keeps serving.
fn handle(request: Request, session: &mut Session) {
    match request {
        Request::Open {
            path,
            uri,
            text,
            reply,
        } => {
            let answer = guarded(move || {
                session
                    .open(&path, uri, &text)
                    .map_err(|error| error.to_string())
            });
            reply.send(answer).ok();
        },
        Request::Set { path, text, reply } => {
            let answer =
                guarded(move || session.set(&path, &text).map_err(|error| error.to_string()));
            reply.send(answer).ok();
        },
        Request::Edit {
            path,
            changes,
            reply,
        } => {
            let answer = guarded(move || session.edit(&path, &changes));
            reply.send(answer).ok();
        },
        Request::Diagnostics { path, reply } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || Ok(Vec::new()),
                    |file| session.diagnostics(file).map_err(|error| error.to_string()),
                )
            });
            reply.send(answer).ok();
        },
        Request::Hover {
            path,
            line,
            character,
            reply,
        } => {
            let answer = guarded(move || {
                session.file(&path).map_or(Ok(None), |file| {
                    session
                        .hover(&path, file, line, character)
                        .map_err(|error| error.to_string())
                })
            });
            reply.send(answer).ok();
        },
        Request::Definition {
            path,
            line,
            character,
            reply,
        } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || Ok(Vec::new()),
                    |file| {
                        session
                            .definition(file, line, character)
                            .map_err(|error| error.to_string())
                    },
                )
            });
            reply.send(answer).ok();
        },
        Request::Completion {
            path,
            line,
            character,
            reply,
        } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || Ok(Vec::new()),
                    |file| {
                        session
                            .completion(file, line, character)
                            .map_err(|error| error.to_string())
                    },
                )
            });
            reply.send(answer).ok();
        },
        Request::References {
            path,
            line,
            character,
            include_declaration,
            reply,
        } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || Ok(Vec::new()),
                    |file| {
                        session
                            .references(file, line, character, include_declaration)
                            .map_err(|error| error.to_string())
                    },
                )
            });
            reply.send(answer).ok();
        },
        Request::PrepareRename {
            path,
            line,
            character,
            reply,
        } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || {
                        Ok(RenameAnswer::Refused(
                            "no open document carries the position".to_owned(),
                        ))
                    },
                    |file| {
                        session
                            .prepare_rename(file, line, character)
                            .map_err(|error| error.to_string())
                    },
                )
            });
            reply.send(answer).ok();
        },
        Request::Rename {
            path,
            line,
            character,
            new_name,
            reply,
        } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || {
                        Ok(RenameAnswer::Refused(
                            "no open document carries the position".to_owned(),
                        ))
                    },
                    |file| {
                        session
                            .rename(file, line, character, &new_name)
                            .map_err(|error| error.to_string())
                    },
                )
            });
            reply.send(answer).ok();
        },
        Request::Symbols { path, reply } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || Ok(Vec::new()),
                    |file| session.symbols(file).map_err(|error| error.to_string()),
                )
            });
            reply.send(answer).ok();
        },
        Request::Format { path, reply } => {
            let answer = guarded(move || {
                session.file(&path).map_or(Ok(None), |file| {
                    session.format(file).map_err(|error| error.to_string())
                })
            });
            reply.send(answer).ok();
        },
        Request::OnTypeFormat {
            path,
            line,
            character,
            ch,
            reply,
        } => {
            let answer = guarded(move || {
                session.file(&path).map_or(Ok(None), |file| {
                    session
                        .on_type_format(file, line, character, &ch)
                        .map_err(|error| error.to_string())
                })
            });
            reply.send(answer).ok();
        },
        Request::Tokens { path, reply } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || Ok(Vec::new()),
                    |file| {
                        session
                            .semantic_tokens(file)
                            .map_err(|error| error.to_string())
                    },
                )
            });
            reply.send(answer).ok();
        },
        Request::SignatureHelp {
            path,
            line,
            character,
            reply,
        } => {
            let answer = guarded(move || {
                session.file(&path).map_or(Ok(None), |file| {
                    session
                        .signature_help(file, line, character)
                        .map_err(|error| error.to_string())
                })
            });
            reply.send(answer).ok();
        },
        Request::Negotiate { encoding, reply } => {
            let answer = guarded(move || {
                session.negotiate(encoding);
                Ok(())
            });
            reply.send(answer).ok();
        },
        Request::Shutdown { .. } => unreachable!("shutdown is handled in the loop"),
    }
}

/// Serves the language-server protocol over the given streams until the
/// client shuts the server down or disconnects.
///
/// The streams are the CLI's stdin/stdout and the tests' in-process
/// duplex pair; one engine worker thread backs the server.
///
/// # Errors
///
/// Stream failures only; the engine's diagnostics are published as data.
pub async fn serve<I, O>(stdin: I, stdout: O) -> Result<()>
where
    I: tokio::io::AsyncRead + Unpin,
    O: tokio::io::AsyncWrite + Unpin,
{
    serve_with(stdin, stdout, no_surface()).await
}

/// [`serve`] over the embedder's linked-surface provider: the CLI hands
/// the provider that serves the `.dsi` artifacts a run of the edited
/// package's graph cached, so hover over an import-bound name answers
/// its signature line.
///
/// # Errors
///
/// Stream failures only; the engine's diagnostics are published as data.
pub async fn serve_with<I, O>(stdin: I, stdout: O, linked: SurfaceProvider) -> Result<()>
where
    I: tokio::io::AsyncRead + Unpin,
    O: tokio::io::AsyncWrite + Unpin,
{
    let (service, socket) = LspService::new(move |client| server::Backend::spawn(client, linked));
    Server::new(stdin, stdout, socket).serve(service).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(session: &mut Session, path: &str, text: &str) -> FileId {
        let uri = lsp::Url::parse("file:///tmp/ds_lsp_session.ds").expect("the test URI parses");
        session
            .open(Path::new(path), uri, text)
            .expect("the document opens")
    }

    /// The ambient is the package's first member: stdlib names resolve
    /// in every document, and its own diagnostics carry no label in the
    /// documents, so nothing ambient publishes anywhere.
    #[test]
    fn ambient_resolves_and_stays_filtered() {
        let mut session = Session::new();
        // `hex` lives on the int's member tier; a document calling it
        // through the dot spelling checks clean through the ambient.
        let file = open(
            &mut session,
            "a.ds",
            "const n = 255\nconst text: string = n.hex()\n",
        );
        let diags = session.diagnostics(file).expect("the pass runs");
        assert!(diags.is_empty(), "{diags:?}");
    }

    /// The retired pooled spellings publish the unknown-dot refusal in
    /// the editor like the other classes: the surface answers its
    /// diagnostic in the document.
    #[test]
    fn a_retired_pooled_spelling_publishes_in_the_document() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "pooled.ds",
            "fn main() -> list[int] {\n  const xs = [1, 2]\n  xs.par_map((x: int) => x * 2)\n}\n",
        );
        let diags = session.diagnostics(file).expect("the pass runs");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(diags[0].message.contains("no name"), "{}", diags[0].message);
    }

    /// Two open documents share one package namespace, so a duplicate
    /// name is reported in both (correct package semantics, not a defect).
    #[test]
    fn duplicate_across_documents_reports_in_both() {
        let mut session = Session::new();
        let a = open(&mut session, "a.ds", "const one = 1\n");
        let b = open(&mut session, "b.ds", "const one = 2\n");
        let da = session.diagnostics(a).expect("the pass runs");
        let db = session.diagnostics(b).expect("the pass runs");
        assert_eq!(da.len(), 1, "the first file owns its duplicate: {da:?}");
        assert_eq!(db.len(), 1, "the second file owns its duplicate: {db:?}");
        assert!(da[0].message.contains("one"), "{}", da[0].message);
    }

    /// File ids are never reused: closing empties the content and
    /// reopening restores the same id, so the package keeps its shape.
    #[test]
    fn close_and_reopen_keeps_the_file_id() {
        let mut session = Session::new();
        let a = open(&mut session, "a.ds", "const one = 1\n");
        session.set(Path::new("a.ds"), "").expect("the close runs");
        let again = open(&mut session, "a.ds", "const one = 2\n");
        assert_eq!(a, again);
    }

    /// One ranged change splices into the held document and a rangeless
    /// change replaces the whole text, so diagnostics track the edit.
    #[test]
    fn incremental_edits_move_the_diagnostics() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const one: string = \"hi\"\n");
        assert!(
            session.diagnostics(file).expect("the pass runs").is_empty(),
            "the source opens clean"
        );
        let edit = |line, start, end, text: &str| lsp::TextDocumentContentChangeEvent {
            range: Some(lsp::Range::new(
                lsp::Position::new(line, start),
                lsp::Position::new(line, end),
            )),
            range_length: None,
            text: text.to_owned(),
        };
        // `string` sits at columns 12..18: replacing it with `int`
        // mismatches the string initializer.
        session
            .edit(Path::new("a.ds"), &[edit(0, 11, 17, "int")])
            .expect("the edit applies");
        let diags = session.diagnostics(file).expect("the pass runs");
        assert_eq!(diags.len(), 1, "{diags:?}");
        // An inverted range is refused instead of spliced.
        assert!(
            session
                .edit(Path::new("a.ds"), &[edit(0, 5, 2, "x")])
                .is_err(),
            "an inverted range is refused"
        );
        // A rangeless change replaces the whole text (the full-text
        // client's path) and the mismatch clears.
        session
            .edit(Path::new("a.ds"), &[lsp::TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: "const one: string = \"hi\"\n".to_owned(),
            }])
            .expect("the change applies");
        assert!(
            session.diagnostics(file).expect("the pass runs").is_empty(),
            "the rangeless change replaced the whole text"
        );
    }

    /// The content array applies in order: an insertion shifts what a
    /// later change's range addresses.
    #[test]
    fn the_change_array_applies_in_order() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const one: string = \"hi\"\n");
        let edit = |line, start, end, text: &str| lsp::TextDocumentContentChangeEvent {
            range: Some(lsp::Range::new(
                lsp::Position::new(line, start),
                lsp::Position::new(line, end),
            )),
            range_length: None,
            text: text.to_owned(),
        };
        // First the annotation breaks on line 0, then a leading comment
        // line shifts the mismatch down: each range addresses the text
        // as it stands when its change applies.
        session
            .edit(Path::new("a.ds"), &[
                edit(0, 11, 17, "int"),
                edit(0, 0, 0, "// lead\n"),
            ])
            .expect("the edits apply");
        let diags = session.diagnostics(file).expect("the pass runs");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].range.start.line, 1);
    }

    /// A multibyte document edits through UTF-16 columns: an insert
    /// before an astral character never lands inside its bytes, and the
    /// character's own two-column range deletes it whole.
    #[test]
    fn incremental_edits_count_utf16_columns() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const flag: string = \"\u{1f680}\"\n");
        let edit = |line, start, end, text: &str| lsp::TextDocumentContentChangeEvent {
            range: Some(lsp::Range::new(
                lsp::Position::new(line, start),
                lsp::Position::new(line, end),
            )),
            range_length: None,
            text: text.to_owned(),
        };
        // The literal opens at column 21, so the rocket occupies UTF-16
        // columns 22..24: an insert at 22 lands before it, and slicing
        // inside its bytes would fail the parse outright.
        session
            .edit(Path::new("a.ds"), &[edit(0, 22, 22, "x")])
            .expect("the insert applies");
        assert!(
            session.diagnostics(file).expect("the pass runs").is_empty(),
            "the string literal stays whole"
        );
        // The insert moved the rocket to columns 23..25, so its own
        // two-column range deletes it whole and leaves a clean literal.
        session
            .edit(Path::new("a.ds"), &[edit(0, 23, 25, "")])
            .expect("the delete applies");
        assert!(
            session.diagnostics(file).expect("the pass runs").is_empty(),
            "the rocket deleted whole leaves a clean literal"
        );
    }

    /// A change for a document never opened syncs nothing (the protocol
    /// orders `didOpen` first).
    #[test]
    fn edits_for_never_opened_documents_sync_nothing() {
        let mut session = Session::new();
        session
            .edit(Path::new("b.ds"), &[lsp::TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: "const one = 1\n".to_owned(),
            }])
            .expect("a change before any open syncs nothing");
    }

    /// Hover answers the checked type at the position, rendered through
    /// the analysis universe, with the definition's effect row.
    #[test]
    fn hover_answers_the_checked_type() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const msg: string = \"hi\"\n");
        // The position sits inside the string literal (chars 21..25),
        // whose checked type is the ambient's `string`.
        let answer = session
            .hover(Path::new("a.ds"), file, 0, 22)
            .expect("the pass runs")
            .expect("the string literal covers the position");
        assert!(answer.contents.contains("string"), "{}", answer.contents);
        assert!(answer.contents.contains("~ pure"), "{}", answer.contents);
    }

    /// Hovering an ambient name answers its `.dsi` signature spelling —
    /// the line `ds info` prints for the declaration — ahead of the
    /// checked-expression answer.
    #[test]
    fn hover_answers_the_dsi_signature_of_an_ambient_name() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "const n = 255\nconst text: string = n.hex()\n",
        );
        // `hex` sits at chars 23..26 of the second line; the cursor lands
        // on its `e`.
        let answer = session
            .hover(Path::new("a.ds"), file, 1, 24)
            .expect("the pass runs")
            .expect("the call covers the position");
        assert!(
            answer.contents.contains("fn hex(self) -> string"),
            "{}",
            answer.contents
        );
        // The checked-expression answer still follows the signature.
        assert!(answer.contents.contains("string"), "{}", answer.contents);
    }

    /// Hovering a use of another user document's `pub` declaration
    /// answers its signature spelling; the defining document stays
    /// unopened, so the declaration's own parse still serves the line.
    #[test]
    fn hover_answers_the_dsi_signature_across_documents() {
        let mut session = Session::new();
        open(
            &mut session,
            "lib.ds",
            "pub fn open_api(mut xs: list[int]) -> int | none {\n  first(xs)\n}\n",
        );
        let user = open(
            &mut session,
            "main.ds",
            "fn main() -> int | none {\n  open_api([1])\n}\n",
        );
        // `open_api` sits at line 1 chars 2..10; the cursor lands on its `p`.
        let answer = session
            .hover(Path::new("main.ds"), user, 1, 5)
            .expect("the pass runs")
            .expect("the call covers the position");
        assert!(
            answer
                .contents
                .contains("pub fn open_api(mut xs: list[int]) -> int | none"),
            "{}",
            answer.contents
        );
    }

    /// Hovering a `pub` declaration carrying a `///` doc run answers
    /// the run's lines after the signature spelling, before the checked
    /// type.
    #[test]
    fn hover_answers_the_doc_run_of_a_pub_declaration() {
        let mut session = Session::new();
        open(
            &mut session,
            "lib.ds",
            "/// Doubles the word.\n/// The second line of the run.\npub fn twice(x: int) -> int \
             { x + x }\n",
        );
        let user = open(&mut session, "main.ds", "const four: int = twice(2)\n");
        // `twice` sits at chars 21..26; the cursor lands on its `w`.
        let answer = session
            .hover(Path::new("main.ds"), user, 0, 22)
            .expect("the pass runs")
            .expect("the call covers the position");
        assert!(
            answer.contents.contains("pub fn twice(x: int) -> int"),
            "{}",
            answer.contents
        );
        assert!(
            answer
                .contents
                .contains("Doubles the word.\nThe second line of the run."),
            "the doc run renders between the signature and the type: {}",
            answer.contents
        );
        assert!(answer.contents.contains("int"), "{}", answer.contents);
    }

    /// Hovering a member call selects the member's own declaration: an
    /// impl function's signature and `///` doc run answer the hover.
    #[test]
    fn hover_answers_the_doc_run_of_a_member() {
        let mut session = Session::new();
        open(
            &mut session,
            "lib.ds",
            concat!(
                "pub struct point { x: int, y: int }\n",
                "impl point {\n",
                "  /// The squared distance from the origin.\n",
                "  fn norm2(self) -> int { self.x * self.x + self.y * self.y }\n",
                "}\n",
            ),
        );
        let user = open(
            &mut session,
            "main.ds",
            "fn f(p: point) -> int { p.norm2() }\n",
        );
        // `norm2` sits at chars 27..32; the cursor lands on its `o`.
        let answer = session
            .hover(Path::new("main.ds"), user, 0, 29)
            .expect("the pass runs")
            .expect("the member call covers the position");
        assert!(
            answer.contents.contains("fn norm2(self) -> int"),
            "{}",
            answer.contents
        );
        assert!(
            answer
                .contents
                .contains("The squared distance from the origin."),
            "the member's doc run renders: {}",
            answer.contents
        );
        assert!(answer.contents.contains("int"), "{}", answer.contents);
    }

    /// Hovering a use of an `@std` member answers the member's
    /// signature and `///` doc run — the swept source's own text, served
    /// through the session's ambient parse.
    #[test]
    fn hover_answers_the_doc_of_a_std_member() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "fn f(xs: list[int]) -> int { xs.len() }\n",
        );
        // `len` sits at chars 32..35; the cursor lands on its `e`.
        let answer = session
            .hover(Path::new("a.ds"), file, 0, 33)
            .expect("the pass runs")
            .expect("the member call covers the position");
        assert!(
            answer.contents.contains("fn len(self) -> int"),
            "{}",
            answer.contents
        );
        assert!(
            answer.contents.contains("The element count."),
            "the @std member's doc run serves hover: {}",
            answer.contents
        );
    }

    /// Hovering a use of an `@std` free declaration answers the
    /// declaration's signature and `///` doc run.
    #[test]
    fn hover_answers_the_doc_of_a_std_declaration() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const t = read_file(\"a\")\n");
        // `read_file` sits at chars 10..19; the cursor lands on its `a`.
        let answer = session
            .hover(Path::new("a.ds"), file, 0, 12)
            .expect("the pass runs")
            .expect("the call covers the position");
        assert!(
            answer
                .contents
                .contains("pub extern fn read_file(path: string) -> string | io_err"),
            "{}",
            answer.contents
        );
        assert!(
            answer
                .contents
                .contains("One file's whole text, or its io failure."),
            "the @std declaration's doc run serves hover: {}",
            answer.contents
        );
    }

    /// A non-exported declaration has no `.dsi` line: hovering a use of
    /// it answers the checked expression alone, never a guessed surface
    /// (`pub(pkg)` and private names stay out of the .dsi).
    #[test]
    fn hover_stays_honest_for_non_exported_declarations() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "fn hidden() -> int {\n  7\n}\n\nfn main() -> int {\n  hidden()\n}\n",
        );
        // `hidden` in main's body sits at line 5 chars 2..8; the cursor
        // lands on its `i`.
        let answer = session
            .hover(Path::new("a.ds"), file, 5, 4)
            .expect("the pass runs")
            .expect("the call covers the position");
        assert!(
            !answer.contents.contains("pub "),
            "a private fn renders no .dsi line: {}",
            answer.contents
        );
        assert!(answer.contents.contains("int"), "{}", answer.contents);
    }

    /// One linked surface the provider tier serves: the `@lib` fixture's
    /// exported `pick`, spelled as its cached `.dsi` renders it.
    fn lib_surface() -> std::sync::Arc<LinkedSurface> {
        std::sync::Arc::new(LinkedSurface {
            signatures: std::collections::HashMap::from([(
                "pick".to_owned(),
                "pub fn pick(n: int) -> int".to_owned(),
            )]),
            docs: std::collections::HashMap::from([("pick".to_owned(), vec![
                "The identity: the number back, unchanged.".to_owned(),
            ])]),
            declarations: std::collections::HashMap::new(),
        })
    }

    fn linking_session() -> Session {
        Session::with_linked(std::sync::Arc::new(|doc: &Path, link: &str| {
            (link == "@lib" && doc.file_name().is_some_and(|name| name == "main.ds"))
                .then(lib_surface)
        }))
    }

    /// Hovering a name an import selects — a use the session's
    /// package-free resolution leaves unknown — answers the linked
    /// tier's `.dsi` line from the embedder's provider, at the use and
    /// at the selection itself alike.
    #[test]
    fn hover_answers_a_linked_names_signature() {
        let mut session = linking_session();
        let file = open(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nfn main() -> int {\n  pick(3)\n}\n",
        );
        // `pick` in the body sits at line 3 chars 2..6; the cursor lands
        // on its `i`.
        let answer = session
            .hover(Path::new("main.ds"), file, 3, 4)
            .expect("the pass runs")
            .expect("the linked tier answers");
        assert!(
            answer.contents.contains("pub fn pick(n: int) -> int"),
            "{}",
            answer.contents
        );
        assert!(
            answer
                .contents
                .contains("The identity: the number back, unchanged."),
            "the artifact's doc run answers beside the line: {}",
            answer.contents
        );
        // the selection in the import row answers the same line
        let answer = session
            .hover(Path::new("main.ds"), file, 0, 15)
            .expect("the pass runs")
            .expect("the selection answers");
        assert!(
            answer.contents.contains("pub fn pick(n: int) -> int"),
            "{}",
            answer.contents
        );
    }

    /// The linked tier never displaces the session's own answers: an
    /// ambient name resolves through the ambient's parse and keeps its
    /// own `.dsi` line even when a provider offers a bogus one for the
    /// same name, and a word no import selects answers nothing.
    #[test]
    fn the_linked_tier_never_displaces_resolution() {
        let mut session = Session::with_linked(std::sync::Arc::new(|_doc, link| {
            (link == "@std").then(|| {
                std::sync::Arc::new(LinkedSurface {
                    signatures: std::collections::HashMap::from([(
                        "str".to_owned(),
                        "pub fn str(s: bogus) -> bogus".to_owned(),
                    )]),
                    docs: std::collections::HashMap::new(),
                    declarations: std::collections::HashMap::new(),
                })
            })
        }));
        let file = open(&mut session, "a.ds", "const text: string = str(1)\n");
        let answer = session
            .hover(Path::new("a.ds"), file, 0, 22)
            .expect("the pass runs")
            .expect("the ambient name answers");
        assert!(
            answer
                .contents
                .contains("pub extern fn str[t](v: t) -> string"),
            "the ambient path answers through the ambient's own parse: {}",
            answer.contents
        );
        assert!(
            !answer.contents.contains("bogus"),
            "the provider never displaces a resolved name: {}",
            answer.contents
        );
        // a word no import selects answers no `.dsi` line: an unresolved
        // name's hover keeps whatever checked-expression answer covers it
        // (here the enclosing body's annotated type) and never a
        // provider's guess
        let file = open(&mut session, "c.ds", "fn main() -> int {\n  nowhere\n}\n");
        let answer = session
            .hover(Path::new("c.ds"), file, 1, 4)
            .expect("the pass runs");
        if let Some(answer) = answer {
            assert!(
                !answer.contents.contains("pub "),
                "an unknown name no import selects renders no surface line: {}",
                answer.contents
            );
        }
    }

    /// Two open members importing one name from different packages: the
    /// hovered document's own import is the binder the checker would
    /// resolve, whichever member was opened first.
    #[test]
    fn the_hovered_documents_own_import_binds_the_linked_name() {
        let mut session = Session::with_linked(std::sync::Arc::new(|_doc, link| {
            let line = match link {
                "@first" => "pub fn pick(n: int) -> int",
                "@second" => "pub fn pick(s: string) -> string",
                _ => return None,
            };
            Some(std::sync::Arc::new(LinkedSurface {
                signatures: std::collections::HashMap::from([("pick".to_owned(), line.to_owned())]),
                docs: std::collections::HashMap::new(),
                declarations: std::collections::HashMap::new(),
            }))
        }));
        // The other member opens first, binding `pick` elsewhere: the
        // hovered document's own row still answers its own package.
        let _ = open(&mut session, "other.ds", "import @first (pick)\n");
        let file = open(
            &mut session,
            "main.ds",
            "import @second (pick)\n\nfn main() -> int {\n  pick(\"a\")\n}\n",
        );
        let answer = session
            .hover(Path::new("main.ds"), file, 3, 4)
            .expect("the pass runs")
            .expect("the linked tier answers");
        assert!(
            answer.contents.contains("pub fn pick(s: string) -> string"),
            "the document's own import binds the name: {}",
            answer.contents
        );
    }

    /// Completion answers the names visible at the position: the
    /// ambient's declarations, the package's others, then the local
    /// scopes innermost-first, with shadowing.
    #[test]
    fn completion_answers_the_visible_names() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            concat!(
                "const top = 1\n",
                "fn add(n: int) -> int {\n",
                "  const m = n + top\n",
                "  m + n\n",
                "}\n",
            ),
        );
        let items = session.completion(file, 3, 5).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        let idx = |name: &str| {
            labels
                .iter()
                .position(|got| *got == name)
                .unwrap_or_else(|| panic!("`{name}` answers: {labels:?}"))
        };
        // An ambient spelling answers ahead of the document's own
        // declarations (the ambient registers as the first member).
        assert!(idx("println") < idx("top"), "{labels:?}");
        assert!(idx("top") < idx("add"), "{labels:?}");
        // Locals come last, innermost-first: the block binding ahead of
        // the enclosing parameter.
        assert!(idx("add") < idx("m"), "{labels:?}");
        assert!(idx("m") < idx("n"), "{labels:?}");
        // Kinds answer too: the parameter and the block binding are
        // variables, the top-level binding a constant.
        assert_eq!(
            items[idx("n")].kind,
            Some(tower_lsp::lsp_types::CompletionItemKind::VARIABLE)
        );
        assert_eq!(
            items[idx("top")].kind,
            Some(tower_lsp::lsp_types::CompletionItemKind::CONSTANT)
        );
    }

    /// A local shadows the package value declaration of its name: one
    /// item answers, the local's.
    #[test]
    fn completion_drops_shadowed_names() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "const same = 1\nfn f(same: int) -> int { same }\n",
        );
        let items = session
            .completion(file, 1, 25)
            .expect("the pass runs")
            .into_iter()
            .filter(|item| item.label == "same")
            .collect::<Vec<_>>();
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(
            items[0].kind,
            Some(tower_lsp::lsp_types::CompletionItemKind::VARIABLE)
        );
    }

    /// The document table holds [`session::DOCS_CAP`] registrations at
    /// most: the oldest evicts first, its file id's answers (the path,
    /// the URI) leaving with it, and a re-registration of the evicted
    /// path starts a new file id.
    #[test]
    fn the_document_table_stays_bounded() {
        let mut session = Session::new();
        let first = open(&mut session, "d0000.ds", "const zero = 0\n");
        for i in 1..=DOCS_CAP {
            open(&mut session, &format!("d{i:04}.ds"), "const one = 1\n");
        }
        assert!(
            session.file(Path::new("d0000.ds")).is_none(),
            "the oldest registration left the table"
        );
        assert!(session.uri(first).is_none(), "its answers left with it");
        // The last registration stands, and the evicted path re-opens
        // onto a new file id.
        let last = format!("d{DOCS_CAP:04}.ds");
        assert!(session.file(Path::new(&last)).is_some());
        let again = open(&mut session, "d0000.ds", "const zero = 0\n");
        assert_ne!(again, first, "a fresh registration mints a new id");
        assert_eq!(session.file(Path::new("d0000.ds")), Some(again));
    }

    /// A member position answers the receiver's members: the struct's
    /// fields, the inherent impl's member fns, and the UFCS free fns
    /// whose first parameter takes the receiver's type.
    #[test]
    fn completion_answers_members_of_a_struct_receiver() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            concat!(
                "struct point { x: int, y: int }\n",
                "impl point {\n",
                "  fn norm(self) -> int {\n",
                "    self.x\n",
                "  }\n",
                "}\n",
                "fn pick(p: point) -> int {\n",
                "  p.x\n",
                "}\n",
            ),
        );
        // The cursor sits between the dot and the member of `p.x`.
        let items = session.completion(file, 7, 4).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        // Fields first (declaration order), then the inherent member, then
        // the UFCS candidate (`p.pick()` feeds `pick`'s first parameter).
        assert_eq!(labels, ["x", "y", "norm", "pick"], "{items:?}");
        assert_eq!(items[0].kind, Some(lsp::CompletionItemKind::FIELD));
        assert_eq!(items[2].kind, Some(lsp::CompletionItemKind::METHOD));
        assert_eq!(items[3].kind, Some(lsp::CompletionItemKind::FUNCTION));
    }

    /// The member answer rides the parse tree's own candidate spans:
    /// at every dot-bearing offset of a receiver chain mixing calls,
    /// fields, and parens, the tree's reading and the table's own scan
    /// answer the same receiver — and a compound chain names the
    /// chain's head, so the members are the head type's.
    #[test]
    fn member_positions_answer_the_same_through_tree_and_scan() {
        let source = concat!(
            "struct pt { v: int, w: int }\n",
            "struct wrap { inner: pt }\n",
            "fn lift(p: pt) -> pt { p }\n",
            "fn pick(w: wrap) -> int {\n",
            "  const inner = lift(w.inner)\n",
            "  (inner).v + w.inner.v\n",
            "}\n",
        );
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", source);
        let analyzed = session
            .db
            .get::<ds_query::Analyzed>(ds_query::PackageId::new(0))
            .expect("the package analyzes")
            .analyzed;
        let ast = session
            .db
            .get::<ds_query::ParseFile>(file)
            .expect("the parse answers")
            .ast;
        let render =
            |val: Option<ds_check::Val>| val.map(|val| analyzed.decls.universe.render(val.ty));
        let mut checked = 0;
        let mut line_start = 0usize;
        for line in source.lines() {
            for (byte, ch) in line.char_indices() {
                let end = byte + ch.len_utf8();
                if !line[..end].ends_with('.') {
                    continue;
                }
                let dot = u32::try_from(line_start + end).expect("an offset fits u32");
                let through_tree = render(completion::receiver_val(
                    &analyzed,
                    ast.as_deref(),
                    file,
                    dot,
                ));
                let through_scan = render(completion::receiver_val(&analyzed, None, file, dot));
                assert_eq!(
                    through_tree, through_scan,
                    "the tree and the scan disagree at offset {dot}"
                );
                checked += 1;
            }
            line_start += line.len() + 1;
        }
        assert!(checked >= 3, "the chain carries its dots: {checked}");
        // The parenthesized receiver `(inner).` names the wrapped value's
        // type, so its members are `pt`'s own; the chain receiver
        // `w.inner.` answers the same.
        let items = session.completion(file, 5, 10).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["v", "w", "lift"], "{items:?}");
        let items = session.completion(file, 5, 23).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["v", "w", "lift"], "{items:?}");
    }

    /// A `self` receiver inside an inherent impl answers the impl's own
    /// target members: the fields and the impl's fns.
    #[test]
    fn completion_answers_a_self_receiver_inside_an_inherent_impl() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            concat!(
                "struct point { x: int, y: int }\n",
                "impl point {\n",
                "  fn norm(self) -> int {\n",
                "    self.x\n",
                "  }\n",
                "}\n",
            ),
        );
        // The cursor sits between the dot and the member of `self.x`.
        let items = session.completion(file, 3, 9).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["x", "y", "norm"], "{items:?}");
        assert_eq!(items[0].kind, Some(lsp::CompletionItemKind::FIELD));
        assert_eq!(items[2].kind, Some(lsp::CompletionItemKind::METHOD));
    }

    /// A primitive receiver answers the ambient surface: trait members
    /// through the solved instances, the inherent `default` member, and
    /// the UFCS extern fns taking the primitive.
    #[test]
    fn completion_answers_ufcs_and_trait_candidates_of_a_string_receiver() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "fn clean(s: string) -> string {\n  s.pan\n}\n",
        );
        // The cursor sits between the dot and the typed prefix of
        // `s.pan`.
        let items = session.completion(file, 1, 6).expect("the pass runs");
        let kind = |name: &str| {
            items
                .iter()
                .find(|item| item.label == name)
                .map(|item| item.kind)
        };
        assert_eq!(
            kind("panic"),
            Some(Some(lsp::CompletionItemKind::FUNCTION)),
            "the UFCS extern fn answers as a function: {items:?}"
        );
        assert_eq!(
            kind("show"),
            Some(Some(lsp::CompletionItemKind::METHOD)),
            "the ambient `show` impl answers as a method: {items:?}"
        );
        assert_eq!(
            kind("default"),
            Some(Some(lsp::CompletionItemKind::METHOD)),
            "the ambient inherent member answers: {items:?}"
        );
    }

    /// A type position answers the in-scope type variables ahead of the
    /// visible type names, and never the value names; `Self` answers
    /// inside an impl.
    #[test]
    fn completion_answers_type_variables_in_type_positions() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            concat!(
                "fn first[t](v: t) -> t? {\n",
                "  none\n",
                "}\n",
                "struct point { x: int }\n",
                "impl point {\n",
                "  fn twin(self) -> Self {\n",
                "    self\n",
                "  }\n",
                "}\n",
            ),
        );
        // The cursor sits inside the return annotation's `t` of `t?`.
        let items = session.completion(file, 0, 22).expect("the pass runs");
        assert_eq!(items[0].label, "t", "{items:?}");
        assert_eq!(items[0].kind, Some(lsp::CompletionItemKind::TYPE_PARAMETER));
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        // Type names answer; the value names of the package never do.
        for name in ["string", "int", "list", "point"] {
            assert!(labels.contains(&name), "`{name}` answers: {labels:?}");
        }
        for name in ["first", "join"] {
            assert!(!labels.contains(&name), "`{name}` stays out: {labels:?}");
        }
        // The cursor sits inside the `Self` return of the impl member:
        // `Self` is a type variable in scope there.
        let items = session.completion(file, 5, 21).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert!(labels.contains(&"Self"), "{labels:?}");
        let self_item = items
            .iter()
            .find(|item| item.label == "Self")
            .expect("pinned");
        assert_eq!(
            self_item.kind,
            Some(lsp::CompletionItemKind::TYPE_PARAMETER)
        );
    }

    /// Every answer ranks by the typed prefix: exact prefix first, then
    /// word-boundary matches, then substrings, then the rest.
    #[test]
    fn completion_ranks_by_the_typed_prefix() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            concat!(
                "const my_print = 1\n",
                "const extra = 2\n",
                "const other = 3\n",
                "fn probe() -> int {\n",
                "  print\n",
                "}\n",
            ),
        );
        // The cursor sits right after the typed prefix `print`.
        let items = session.completion(file, 4, 7).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        let idx = |name: &str| {
            labels
                .iter()
                .position(|got| *got == name)
                .unwrap_or_else(|| panic!("`{name}` answers: {labels:?}"))
        };
        // The ambient's `print` and `println` carry the exact prefix —
        // the two ranking ahead of the word-boundary match in either
        // order (their relative order follows the ambient's declaration
        // order, which a composed-tail migration moves); the
        // underscore-boundary match follows that; the non-matching rest
        // answers last.
        assert!(idx("print") < idx("my_print"), "{labels:?}");
        assert!(idx("println") < idx("my_print"), "{labels:?}");
        assert!(idx("my_print") < idx("extra"), "{labels:?}");
        assert!(idx("extra") < idx("other"), "{labels:?}");
    }

    /// A member position with no checked receiver falls back to the
    /// ordinary scope answer and never guesses members: an unresolved
    /// receiver, and a trailing dot the parse refuses, both answer scope
    /// names without panicking.
    #[test]
    fn completion_falls_back_honestly_without_a_checked_receiver() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const broken = missing.x\n");
        // The cursor sits between the dot and the member of `missing.x`;
        // the receiver has no checked type, so the scope answer serves.
        let items = session.completion(file, 0, 22).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert!(
            labels.contains(&"println"),
            "an ambient name answers: {labels:?}"
        );
        assert!(
            labels.contains(&"broken"),
            "the package name answers: {labels:?}"
        );
        // A trailing dot refuses the parse: the whole file answers through
        // the degraded path, and the position still answers scope names.
        let tail = open(&mut session, "b.ds", "const tail = \"hi\".\n");
        let items = session.completion(tail, 0, 18).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert!(
            labels.contains(&"println"),
            "an ambient name answers: {labels:?}"
        );
    }

    /// The fixed skeletons answer behind a typed keyword prefix at the
    /// site the probe parses name: the declaration spellings at item
    /// level, the expression skeletons inside a body, the fn skeleton
    /// alone inside an impl or trait member list — each carrying its
    /// expansion in snippet format.
    #[test]
    fn snippets_answer_at_the_probe_decided_site() {
        fn snippet<'a>(
            items: &'a [lsp::CompletionItem],
            label: &str,
        ) -> Option<&'a lsp::CompletionItem> {
            items.iter().find(|item| {
                item.label == label && item.kind == Some(lsp::CompletionItemKind::SNIPPET)
            })
        }
        let mut session = Session::new();
        // Top level after `st`: the struct skeleton, never a body's
        // expression skeletons.
        let item = open(&mut session, "a.ds", "const one = 1\nst\n");
        let items = session.completion(item, 1, 2).expect("the pass runs");
        let skeleton = snippet(&items, "struct").expect("the struct skeleton answers");
        assert!(
            skeleton
                .insert_text
                .as_deref()
                .is_some_and(|text| text.starts_with("struct ${1:name}"))
        );
        assert_eq!(
            skeleton.insert_text_format,
            Some(lsp::InsertTextFormat::SNIPPET)
        );
        assert!(
            snippet(&items, "if").is_none(),
            "a body skeleton stays out: {items:?}"
        );
        assert!(snippet(&items, "spawn").is_none(), "{items:?}");
        // Inside a fn body after `if`: the expression skeleton, never an
        // item-level declaration.
        let body = open(&mut session, "b.ds", "fn probe() {\n  if\n}\n");
        let items = session.completion(body, 1, 4).expect("the pass runs");
        let skeleton = snippet(&items, "if").expect("the if skeleton answers");
        assert!(
            skeleton
                .insert_text
                .as_deref()
                .is_some_and(|text| text.starts_with("if ${1:cond}"))
        );
        assert!(snippet(&items, "struct").is_none(), "{items:?}");
        // Inside an impl member list after `fn`: the fn skeleton alone.
        let member = open(&mut session, "c.ds", "impl point {\n  fn\n}\n");
        let items = session.completion(member, 1, 4).expect("the pass runs");
        let skeleton = snippet(&items, "fn").expect("the member fn skeleton answers");
        assert!(
            skeleton
                .insert_text
                .as_deref()
                .is_some_and(|text| text.starts_with("fn ${1:name}"))
        );
        assert!(snippet(&items, "struct").is_none(), "{items:?}");
        assert!(snippet(&items, "if").is_none(), "{items:?}");
    }

    /// The skeletons ride the ranked scope answer — behind every
    /// same-prefix name match — and nothing snippet-shaped answers on an
    /// empty prefix.
    #[test]
    fn snippets_rank_behind_prefix_matches_and_skip_the_empty_prefix() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "const spree = 1\nfn probe() {\n  sp\n}\n",
        );
        // The cursor sits right after the typed prefix `sp`.
        let items = session.completion(file, 2, 4).expect("the pass runs");
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        let idx = |name: &str| {
            labels
                .iter()
                .position(|got| *got == name)
                .unwrap_or_else(|| panic!("`{name}` answers: {labels:?}"))
        };
        assert!(
            idx("spree") < idx("spawn"),
            "the name match outranks the skeleton: {labels:?}"
        );
        assert!(
            idx("spawn") < idx("probe"),
            "the skeleton still outranks the non-matching rest: {labels:?}"
        );
        // The same position before any typed character (the cursor behind
        // the word start) answers no snippet at all.
        let items = session.completion(file, 2, 2).expect("the pass runs");
        assert!(
            items
                .iter()
                .all(|item| item.kind != Some(lsp::CompletionItemKind::SNIPPET)),
            "{items:?}"
        );
    }

    /// No skeleton answers where the server serves a position-specific
    /// answer instead of the scope list: a member position (the checked
    /// receiver's members, and the honest scope fallback behind an
    /// unchecked dot alike) and a type position.
    #[test]
    fn snippets_stay_out_of_member_and_type_positions() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            concat!(
                "struct point { x: int, y: int }\n",
                "fn pick(p: point) -> int {\n",
                "  p.x\n",
                "}\n",
                "fn first[t](v: t) -> t? {\n",
                "  none\n",
                "}\n",
            ),
        );
        let no_snippets = |items: &[lsp::CompletionItem]| {
            assert!(
                items
                    .iter()
                    .all(|item| item.kind != Some(lsp::CompletionItemKind::SNIPPET)),
                "{items:?}"
            );
        };
        // The checked member position of `p.x`.
        no_snippets(&session.completion(file, 2, 4).expect("the pass runs"));
        // The type position inside the `t?` return annotation.
        no_snippets(&session.completion(file, 4, 22).expect("the pass runs"));
        // The unchecked-dot fallback: a member position no receiver
        // answers, however keyword-shaped the typed prefix.
        let broken = open(&mut session, "b.ds", "const broken = missing.fn\n");
        no_snippets(&session.completion(broken, 0, 24).expect("the pass runs"));
    }

    /// The auto-import tier offers the exported ambient members behind an
    /// unresolved typed prefix: each prefix-matching item carries the edit
    /// that opens the document with the `@std` import row, and accepting
    /// the offer leaves a document that checks clean. A private ambient
    /// name — the scope answer still lists it — never carries an edit.
    #[test]
    fn auto_import_offers_the_exported_ambient_members() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "fn probe() -> json | parse_err {\n  parse\n}\n",
        );
        // The cursor sits right after the typed prefix `parse` on line 1.
        let items = session.completion(file, 1, 7).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "parse_json")
            .expect("the exported ambient member answers");
        let edits = item
            .additional_text_edits
            .as_ref()
            .expect("the offer imports");
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(
            edits[0].range,
            lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 0))
        );
        assert_eq!(edits[0].new_text, "import @std (parse_json)\n\n");
        // Accepting the offer — the client inserts the name and applies
        // the edit — parses and validates clean: the row selects a `pub`
        // ambient member.
        let accepted = "import @std (parse_json)\n\nfn probe() -> json | parse_err {\n  \
                        parse_json(\"{}\")\n}\n";
        session
            .set(Path::new("a.ds"), accepted)
            .expect("the accept applies");
        assert!(
            session.diagnostics(file).expect("the pass runs").is_empty(),
            "the imported document checks clean"
        );
        // The private ambient helper never carries an edit: the tier's
        // gate is the checker's own export predicate.
        let file = open(&mut session, "b.ds", "fn probe() -> int {\n  json_w\n}\n");
        let items = session.completion(file, 1, 8).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "json_ws")
            .expect("the scope answer still lists the private name");
        assert!(
            item.additional_text_edits.is_none(),
            "a private name never imports: {item:?}"
        );
    }

    /// The offer merges into a plain existing `@std` row instead of
    /// duplicating it: the edit appends the name to the row's selection,
    /// and the accepted document validates clean.
    #[test]
    fn auto_import_merges_into_a_plain_std_row() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "import @std/io (println)\nconst j = parse\n",
        );
        // The cursor sits right after the typed prefix on line 1.
        let items = session.completion(file, 1, 15).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "parse_json")
            .expect("the exported ambient member answers");
        let edits = item
            .additional_text_edits
            .as_ref()
            .expect("the offer imports");
        assert_eq!(
            edits[0].range,
            lsp::Range::new(lsp::Position::new(0, 23), lsp::Position::new(0, 23)),
            "the edit anchors after the row's last selection"
        );
        assert_eq!(edits[0].new_text, ", parse_json");
        let accepted = "import @std/io (println, parse_json)\nconst j = parse_json(\"{}\")\n";
        session
            .set(Path::new("a.ds"), accepted)
            .expect("the accept applies");
        assert!(
            session.diagnostics(file).expect("the pass runs").is_empty(),
            "the merged row checks clean"
        );
    }

    /// The tier stays off behind a resolved prefix (the typed prefix
    /// names a visible name), an empty prefix, a member position, and a
    /// row that already selects the name: the offers serve unknown bare
    /// names alone.
    #[test]
    fn auto_import_stays_off_behind_resolved_positions() {
        let mut session = Session::new();
        // The file's row already selects `parse_json`: the item answers
        // plain, nothing to import.
        let file = open(
            &mut session,
            "a.ds",
            "import @std (parse_json)\n\nfn probe() -> string {\n  parse\n}\n",
        );
        let items = session.completion(file, 3, 7).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "parse_json")
            .expect("the name answers");
        assert!(
            item.additional_text_edits.is_none(),
            "an already-imported name carries no edit: {item:?}"
        );
        // A resolved prefix: the typed prefix spells the visible
        // `parse_json` itself.
        let file = open(&mut session, "b.ds", "const j = parse_json\n");
        let items = session.completion(file, 0, 20).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "parse_json")
            .expect("the name answers");
        assert!(
            item.additional_text_edits.is_none(),
            "a resolved prefix carries no edit: {item:?}"
        );
        // An empty prefix (the cursor before the word) attaches nothing.
        let file = open(&mut session, "c.ds", "const text: string = nope\n");
        let items = session.completion(file, 0, 21).expect("the pass runs");
        assert!(
            items
                .iter()
                .all(|item| item.additional_text_edits.is_none()),
            "{items:?}"
        );
        // A member position never takes the tier — the unchecked-dot
        // fallback included: importing a name serves no dot.
        let file = open(&mut session, "d.ds", "const broken = missing.par\n");
        let items = session.completion(file, 0, 24).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "parse_json")
            .expect("the scope answer serves the fallback");
        assert!(
            item.additional_text_edits.is_none(),
            "a member position carries no edit: {item:?}"
        );
    }

    /// A type position takes the tier over the type namespace alone: the
    /// prefix-matching exported type carries the import edit, and no
    /// value-namespace item does.
    #[test]
    fn auto_import_serves_type_positions() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "fn probe(x: file_han) -> int {\n  1\n}\n",
        );
        // The cursor sits right after `file_han` in the parameter's type.
        let items = session.completion(file, 0, 20).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "file_handle")
            .expect("the ambient type answers");
        let edits = item
            .additional_text_edits
            .as_ref()
            .expect("the offer imports");
        assert_eq!(edits[0].new_text, "import @std (file_handle)\n\n");
        assert!(
            items.iter().all(|item| {
                item.additional_text_edits.is_none() || item.label == "file_handle"
            }),
            "only the type's own item carries the edit: {items:?}"
        );
    }

    /// The session registration (the production shape, the run path's
    /// implicit resolution) resolves the migrated faces bare: a prefix
    /// spelling a face names a visible name, so nothing imports, and a
    /// hover over the bare use answers the ambient's own line. The
    /// data-shaped members stay link-bound — the tier's members' table
    /// serves their offers as their own items, and the session runs no
    /// link pass, so an accepted row's validation stays in the graph's
    /// compile (never asserted clean here). A row selecting a face
    /// validates against the session namespace all the same.
    #[test]
    fn auto_import_serves_the_session_registration_like_the_run_path() {
        let mut session = Session::new();
        // A bare face use resolves with no import row: the implicit
        // resolution `ds run` serves, answered at the hover position.
        let file = open(
            &mut session,
            "a.ds",
            "fn label(s: string) -> string {\n  s.trim().to_upper()\n}\n",
        );
        // The cursor sits over the `s.trim()` call (line 1), whose
        // checked type the face's own composition answers.
        let hover = session
            .hover(Path::new("a.ds"), file, 1, 5)
            .expect("the hover pass runs")
            .expect("the bare face use answers");
        assert!(
            hover.contents.contains("string"),
            "the hover answers the face-composed type"
        );
        // A prefix spelling a face exactly names a visible name: the
        // scope answer lists it and nothing imports (the tier fires
        // behind an unresolved prefix alone).
        let file = open(
            &mut session,
            "b.ds",
            "fn shout() -> string {\n  str(1)\n}\n",
        );
        // The cursor sits right after the exact spelling `str`.
        let items = session.completion(file, 1, 5).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "str")
            .expect("the face is visible under the session registration");
        assert!(
            item.additional_text_edits.is_none(),
            "a resolved prefix carries no edit: {item:?}"
        );
        // A row selecting a face still validates: the session namespace
        // carries the face, so the forward-compatible spelling checks
        // clean exactly as the run path's graph-linked row would.
        let file = open(
            &mut session,
            "c.ds",
            "import @std (parse_json)\n\nfn port(t: string) -> int | parse_err {\n               \
             json_as_int(parse_json(t)?)\n}\n",
        );
        assert!(
            session.diagnostics(file).expect("the pass runs").is_empty(),
            "the face's row validates against the session namespace"
        );
        // The data-shaped members stay link-bound: the tier offers them
        // as their own items behind a typed prefix, the edit the import
        // row a declaring graph's link pass binds.
        let file = open(
            &mut session,
            "d.ds",
            "fn probe_urls() -> list[string] {\n  url\n}\n",
        );
        let items = session.completion(file, 1, 5).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "urls")
            .expect("the members' table offers the link-bound name");
        assert_eq!(
            item.additional_text_edits
                .as_ref()
                .expect("the offer imports")[0]
                .new_text,
            "import @std (urls)\n\n"
        );
    }

    /// The core-shaped registration (a declaring graph's ambient) carries
    /// none of the migrated members: the tier's members' table serves
    /// their offers there, each member joining the answer as its own item
    /// behind any prefix it matches — an exact spelling included, since
    /// the name stays unknown bare over the core. The ambient's own
    /// members keep their offers, a row that already selects a member
    /// answers none, and the session runs no link pass, so the row's own
    /// validation stays in the graph's compile (never asserted clean
    /// here).
    #[test]
    fn auto_import_offers_the_std_members_over_the_core_ambient() {
        let mut session = Session::over_core_ambient();
        // The exact spelling is the widening's own case: over the core
        // `row` is unknown bare, so the tier fires and offers the member.
        let file = open(&mut session, "a.ds", "fn probe(x: row) -> int {\n  1\n}\n");
        // The cursor sits right after `row` in the parameter's type.
        let items = session.completion(file, 0, 15).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "row")
            .expect("the members' table offers the unknown name");
        let edits = item
            .additional_text_edits
            .as_ref()
            .expect("the offer imports");
        assert_eq!(edits[0].new_text, "import @std (row)\n\n");
        // The member's own kind rides the item: an alias renders through
        // the protocol's struct kind.
        assert_eq!(item.kind, Some(lsp::CompletionItemKind::STRUCT));
        // The value-namespace member joins at a bare-name position the
        // same way, its fresh row opening the document.
        let file = open(
            &mut session,
            "b.ds",
            "fn probe() -> list[string] {\n  url\n}\n",
        );
        let items = session.completion(file, 1, 5).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "urls")
            .expect("the value member offers");
        let edits = item
            .additional_text_edits
            .as_ref()
            .expect("the offer imports");
        assert_eq!(
            edits[0].range,
            lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 0))
        );
        assert_eq!(edits[0].new_text, "import @std (urls)\n\n");
        // A row that already selects the member answers no edit: the
        // file imports it, the graph's link pass owning the binding.
        let file = open(
            &mut session,
            "c.ds",
            "import @std (row)\n\nfn probe(x: row) -> int {\n  1\n}\n",
        );
        let items = session.completion(file, 2, 15).expect("the pass runs");
        assert!(
            items.iter().all(|item| item.label != "row"),
            "an already-selected member offers nothing: {items:?}"
        );
        // The json face's members ride the composed half.
        let file = open(
            &mut session,
            "f.ds",
            "fn probe() -> string {\n  parse_js(\"[]\")\n}\n",
        );
        let items = session.completion(file, 1, 10).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "parse_json")
            .expect("the json face's member offers");
        assert_eq!(
            item.additional_text_edits
                .as_ref()
                .expect("the offer imports")[0]
                .new_text,
            "import @std (parse_json)\n\n"
        );
        // The ambient's own members keep their offers over the core: the
        // composed set's ambient half. `unwrap_or` is the representative
        // — the core option face's own seam, still core-owned and
        // importable after the collection seam's member migration.
        let file = open(
            &mut session,
            "d.ds",
            "fn probe() -> int {\n  unwrap_o(3)\n}\n",
        );
        let items = session.completion(file, 1, 10).expect("the pass runs");
        let item = items
            .iter()
            .find(|item| item.label == "unwrap_or")
            .expect("the ambient member answers");
        assert_eq!(
            item.additional_text_edits
                .as_ref()
                .expect("the offer imports")[0]
                .new_text,
            "import @std (unwrap_or)\n\n"
        );
    }

    /// Definition follows the resolution side table to the defining name
    /// occurrence, as a location in the same document.
    #[test]
    fn definition_answers_the_defining_name() {
        let mut session = Session::new();
        // An absolute path: the client's file:// URIs always decode to
        // absolute on-disk paths, and the definition answer needs the
        // reverse mapping.
        let path =
            std::env::temp_dir().join(format!("ds_lsp_definition-{}.ds", std::process::id()));
        let uri = lsp::Url::from_file_path(&path).expect("an absolute path has a URI");
        let file = session
            .open(
                &path,
                uri.clone(),
                "fn greet(name: string) -> string { name }\nconst shout = greet(\"hi\")\n",
            )
            .expect("the document opens");
        // Position inside the `greet` use of the second line.
        let locations = session.definition(file, 1, 16).expect("the pass runs");
        assert_eq!(locations.len(), 1, "{locations:?}");
        // The defining `greet` sits on line 1 (0-based 0) at chars 3..9
        // of the same document.
        assert_eq!(locations[0].uri, uri);
        assert_eq!(locations[0].range.start.line, 0);
        assert_eq!(locations[0].range.start.character, 3);
        assert_eq!(locations[0].range.end.character, 8);
    }

    /// Opens one document under its own URI spelling, so answers
    /// distinguish files.
    fn open_uri(session: &mut Session, path: &str, text: &str) -> (FileId, lsp::Url) {
        let uri = lsp::Url::parse(&format!("file:///tmp/{path}")).expect("the test URI parses");
        let file = session
            .open(Path::new(path), uri.clone(), text)
            .expect("the document opens");
        (file, uri)
    }

    /// References answer every use resolving to the same target across
    /// documents, plus the declaration when asked, and never another
    /// scope's same-named target.
    #[test]
    fn references_answer_across_documents_and_skip_same_named_targets() {
        let mut session = Session::new();
        let (_a, uri_a) = open_uri(
            &mut session,
            "a.ds",
            "const base = 1\nfn uses() -> int { base }\n",
        );
        let (b, uri_b) = open_uri(
            &mut session,
            "b.ds",
            "const copy = base\nfn shadows(base: int) -> int { base }\n",
        );
        // The position sits on b's use of a's definition.
        let locations = session.references(b, 0, 14, true).expect("the pass runs");
        let got: Vec<(lsp::Url, lsp::Position)> = locations
            .iter()
            .map(|location| (location.uri.clone(), location.range.start))
            .collect();
        assert_eq!(
            got,
            vec![
                (uri_a.clone(), lsp::Position::new(0, 6)),
                (uri_a.clone(), lsp::Position::new(1, 19)),
                (uri_b.clone(), lsp::Position::new(0, 13)),
            ],
            "the declaration and both uses answer, sorted by file"
        );
        // Without the declaration only the uses answer.
        let locations = session.references(b, 0, 14, false).expect("the pass runs");
        assert_eq!(locations.len(), 2, "{locations:?}");
        // References on the parameter answer the binder and its body use
        // alone, both inside b, never the package definition's uses.
        let locations = session.references(b, 1, 13, true).expect("the pass runs");
        assert!(
            locations.iter().all(|location| location.uri == uri_b),
            "the parameter's references stay in its own file: {locations:?}"
        );
        let got: Vec<lsp::Position> = locations
            .iter()
            .map(|location| location.range.start)
            .collect();
        assert_eq!(
            got,
            vec![lsp::Position::new(1, 11), lsp::Position::new(1, 31)],
            "the binder and its own use only"
        );
    }

    /// Rename answers a plain identifier substitution over the
    /// declaration and every use, across documents, from both the
    /// declaration and a use.
    #[test]
    fn rename_edits_the_declaration_and_every_use() {
        let mut session = Session::new();
        let (a, uri_a) = open_uri(
            &mut session,
            "a.ds",
            "const base = 1\nfn uses() -> int { base }\n",
        );
        let (b, uri_b) = open_uri(&mut session, "b.ds", "const copy = base\n");
        // Prepare from the declaration answers its range and spelling.
        match session.prepare_rename(a, 0, 8).expect("the pass runs") {
            RenameAnswer::Prepare(range, name) => {
                assert_eq!(name, "base");
                assert_eq!(
                    range,
                    lsp::Range::new(lsp::Position::new(0, 6), lsp::Position::new(0, 10))
                );
            },
            other => panic!("the declaration prepares: {other:?}"),
        }
        // Rename from the use in b answers the same edit set.
        match session
            .rename(b, 0, 14, "foundation")
            .expect("the pass runs")
        {
            RenameAnswer::Edit(edit) => {
                let changes = edit.changes.expect("the edit carries changes");
                let a_edits = &changes[&uri_a];
                assert_eq!(a_edits.len(), 2, "{a_edits:?}");
                assert_eq!(
                    a_edits[0].range,
                    lsp::Range::new(lsp::Position::new(0, 6), lsp::Position::new(0, 10))
                );
                assert_eq!(
                    a_edits[1].range,
                    lsp::Range::new(lsp::Position::new(1, 19), lsp::Position::new(1, 23))
                );
                assert_eq!(a_edits[0].new_text, "foundation");
                let b_edits = &changes[&uri_b];
                assert_eq!(b_edits.len(), 1, "{b_edits:?}");
                assert_eq!(
                    b_edits[0].range,
                    lsp::Range::new(lsp::Position::new(0, 13), lsp::Position::new(0, 17))
                );
            },
            other => panic!("the use renames: {other:?}"),
        }
    }

    /// Rename of a local answers the binder and its uses, including
    /// every or-pattern alternative of the binder's scope.
    #[test]
    fn rename_edits_a_local_binder_and_its_uses() {
        let mut session = Session::new();
        let (a, uri_a) = open_uri(
            &mut session,
            "a.ds",
            "fn pick(v: int) -> int {\n  match v { a | a => a }\n}\n",
        );
        for (line, character) in [(1, 12), (1, 21)] {
            match session
                .rename(a, line, character, "both")
                .expect("the pass runs")
            {
                RenameAnswer::Edit(edit) => {
                    let edits = &edit.changes.expect("the edit carries changes")[&uri_a];
                    // Both alternatives bind one name, so all three
                    // occurrences edit from either the binder or the use:
                    // the two binders and the body use.
                    assert_eq!(edits.len(), 3, "{edits:?}");
                    let starts: Vec<lsp::Position> =
                        edits.iter().map(|edit| edit.range.start).collect();
                    assert_eq!(starts, vec![
                        lsp::Position::new(1, 12),
                        lsp::Position::new(1, 16),
                        lsp::Position::new(1, 21),
                    ]);
                },
                other => panic!("the binder and the use rename alike: {other:?}"),
            }
        }
    }

    /// Rename of a registered member covers its own declaration, every
    /// impl of its trait, its qualified `Trait::f` use, and the dot-call
    /// sites the checker's type-directed selection names — across
    /// documents, from the declaration and the call site alike.
    #[test]
    fn rename_edits_a_member_declaration_impls_and_call_sites() {
        let mut session = Session::new();
        let (a, uri_a) = open_uri(
            &mut session,
            "a.ds",
            concat!(
                "trait pretty {\n",
                "  fn show(self) -> string { \"pretty\" }\n",
                "}\n",
                "struct dot { v: int }\n",
            ),
        );
        let (b, uri_b) = open_uri(
            &mut session,
            "b.ds",
            concat!(
                "impl pretty for dot {\n",
                "  fn show(self) -> string { \"dot\" }\n",
                "}\n",
                "fn render(d: dot) -> string {\n",
                "  pretty::show(d)\n",
                "}\n",
                "fn call(d: dot) -> string {\n",
                "  d.show()\n",
                "}\n",
            ),
        );
        // Prepare at the dot-call names the callee and its spelling.
        match session.prepare_rename(b, 7, 6).expect("the pass runs") {
            RenameAnswer::Prepare(range, name) => {
                assert_eq!(name, "show");
                assert_eq!(
                    range,
                    lsp::Range::new(lsp::Position::new(7, 4), lsp::Position::new(7, 8))
                );
            },
            other => panic!("a selected dot-call prepares: {other:?}"),
        }
        for (file, line, character) in [(b, 7, 6), (b, 4, 10), (a, 1, 6), (b, 1, 6)] {
            match session
                .rename(file, line, character, "display")
                .expect("the pass runs")
            {
                RenameAnswer::Edit(edit) => {
                    let changes = edit.changes.expect("the edit carries changes");
                    let a_edits = &changes[&uri_a];
                    assert_eq!(a_edits.len(), 1, "{a_edits:?}");
                    assert_eq!(
                        a_edits[0].range,
                        lsp::Range::new(lsp::Position::new(1, 5), lsp::Position::new(1, 9)),
                        "the trait member declaration renames"
                    );
                    let b_edits = &changes[&uri_b];
                    assert_eq!(b_edits.len(), 3, "{b_edits:?}");
                    assert_eq!(
                        b_edits[0].range,
                        lsp::Range::new(lsp::Position::new(1, 5), lsp::Position::new(1, 9)),
                        "the impl's member renames"
                    );
                    assert_eq!(
                        b_edits[1].range,
                        lsp::Range::new(lsp::Position::new(4, 10), lsp::Position::new(4, 14)),
                        "the qualified use renames"
                    );
                    assert_eq!(
                        b_edits[2].range,
                        lsp::Range::new(lsp::Position::new(7, 4), lsp::Position::new(7, 8)),
                        "the dot-call renames"
                    );
                    assert_eq!(a_edits[0].new_text, "display");
                },
                other => panic!("every member occurrence renames from {other:?}"),
            }
        }
        // References at the dot-call answer the same set, the declaration
        // side included when asked: the trait member, the impl member, the
        // qualified use, and the call site.
        let locations = session.references(b, 7, 6, true).expect("the pass runs");
        let got: Vec<(lsp::Url, lsp::Position)> = locations
            .iter()
            .map(|location| (location.uri.clone(), location.range.start))
            .collect();
        assert_eq!(
            got,
            vec![
                (uri_a.clone(), lsp::Position::new(1, 5)),
                (uri_b.clone(), lsp::Position::new(1, 5)),
                (uri_b.clone(), lsp::Position::new(4, 10)),
                (uri_b.clone(), lsp::Position::new(7, 4)),
            ],
            "the declaration side, the qualified use, and the call site answer"
        );
        let locations = session.references(b, 7, 6, false).expect("the pass runs");
        assert_eq!(locations.len(), 2, "{locations:?}");
    }

    /// Rename of a receiverless inherent member covers its declaration
    /// and its type-keyed call site (the bare type name as the
    /// receiver), from either side.
    #[test]
    fn rename_edits_a_receiverless_member_and_its_type_keyed_call() {
        let mut session = Session::new();
        let (a, uri_a) = open_uri(
            &mut session,
            "a.ds",
            concat!(
                "struct point { x: int }\n",
                "impl point {\n",
                "  fn origin_x() -> int { 0 }\n",
                "}\n",
                "const fixed = point.origin_x()\n",
            ),
        );
        for (line, character) in [(2, 6), (4, 22)] {
            match session
                .rename(a, line, character, "x0")
                .expect("the pass runs")
            {
                RenameAnswer::Edit(edit) => {
                    let edits = &edit.changes.expect("the edit carries changes")[&uri_a];
                    assert_eq!(edits.len(), 2, "{edits:?}");
                    let starts: Vec<lsp::Position> =
                        edits.iter().map(|edit| edit.range.start).collect();
                    assert_eq!(
                        starts,
                        vec![lsp::Position::new(2, 5), lsp::Position::new(4, 20)],
                        "the declaration and the type-keyed call edit alike"
                    );
                },
                other => panic!("the receiverless member renames: {other:?}"),
            }
        }
    }

    /// Rename over a `#[derive(show)]` type edits only the written
    /// occurrences: the derive's synthesized impl mints its name uses
    /// inside the attributed declaration's own bytes, and every recorded
    /// position carrying none of the declaration's written spans drops —
    /// the attribute's bytes stay, and every emitted edit slices the old
    /// name whole.
    #[test]
    fn rename_over_a_derived_type_never_edits_the_attribute() {
        let mut session = Session::new();
        let src = concat!(
            "#[derive(show)]\n",
            "struct pt { v: int }\n",
            "\n",
            "fn main() -> string {\n",
            "  const p: pt = pt { v: 1 }\n",
            "  p.show()\n",
            "}\n",
        );
        let (a, uri_a) = open_uri(&mut session, "a.ds", src);
        match session.rename(a, 1, 8, "point").expect("the pass runs") {
            RenameAnswer::Edit(edit) => {
                let edits = &edit.changes.expect("the edit carries changes")[&uri_a];
                assert_eq!(edits.len(), 3, "{edits:?}");
                let starts: Vec<lsp::Position> =
                    edits.iter().map(|edit| edit.range.start).collect();
                assert_eq!(
                    starts,
                    vec![
                        lsp::Position::new(1, 7),
                        lsp::Position::new(4, 11),
                        lsp::Position::new(4, 16),
                    ],
                    "the declaration and the two written uses edit, the attribute's bytes never"
                );
                // every edit slices the old name out of the very source
                // the client applies it to
                let lines: Vec<&str> = src.split('\n').collect();
                for edit in edits {
                    assert_eq!(edit.range.start.line, edit.range.end.line, "{edits:?}");
                    let line = lines[edit.range.start.line as usize];
                    assert_eq!(
                        &line[edit.range.start.character as usize
                            ..edit.range.end.character as usize],
                        "pt",
                        "{edits:?}"
                    );
                }
                // applying the set bottom-up renames the written
                // occurrences and leaves `#[derive(show)]` alone
                let line_start = |text: &str, line: u32| -> usize {
                    text.split('\n')
                        .take(line as usize)
                        .map(|l| l.len() + 1)
                        .sum()
                };
                let mut applied = src.to_owned();
                for edit in edits.iter().rev() {
                    let start = line_start(&applied, edit.range.start.line)
                        + edit.range.start.character as usize;
                    let end = line_start(&applied, edit.range.end.line)
                        + edit.range.end.character as usize;
                    applied.replace_range(start..end, &edit.new_text);
                }
                assert_eq!(
                    applied,
                    concat!(
                        "#[derive(show)]\n",
                        "struct point { v: int }\n",
                        "\n",
                        "fn main() -> string {\n",
                        "  const p: point = point { v: 1 }\n",
                        "  p.show()\n",
                        "}\n",
                    )
                );
            },
            other => panic!("the derived type renames: {other:?}"),
        }
        // references answer the same written set, and a cursor inside the
        // attribute names nothing: the minted use at those bytes is
        // synthesized source
        let locations = session.references(a, 1, 8, true).expect("the pass runs");
        assert_eq!(locations.len(), 3, "{locations:?}");
        assert!(
            locations
                .iter()
                .all(|location| location.range.start.line != 0),
            "no reference lands in the attribute: {locations:?}"
        );
        match session.prepare_rename(a, 0, 7).expect("the pass runs") {
            RenameAnswer::Refused(_) => {},
            other => panic!("the attribute's bytes name nothing: {other:?}"),
        }
    }

    /// Rename refuses honestly: positions on no name, ambient names,
    /// extern names, ambient members, ambiguous dot-calls, and
    /// non-identifiers.
    #[test]
    fn rename_refusals_answer_honestly() {
        let mut session = Session::new();
        let (a, _uri) = open_uri(
            &mut session,
            "a.ds",
            concat!(
                "const big = max(1, 2)\n",
                "extern fn foreign(x: int) -> int\n",
                "const text: string = \"hi\"\n",
                "const shown = text.show()\n",
                "trait a { fn f(self) -> int { 1 } }\n",
                "trait b { fn f(self) -> int { 2 } }\n",
                "tag unit\n",
                "impl a for unit { fn f(self) -> int { 1 } }\n",
                "impl b for unit { fn f(self) -> int { 2 } }\n",
                "const v = unit\n",
                "const n = v.f()\n",
            ),
        );
        // A position on the `const` keyword names nothing.
        match session.prepare_rename(a, 0, 2).expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("names no definition or use"), "{message}");
            },
            other => panic!("a keyword position refuses: {other:?}"),
        }
        // The ambient's `max` names a stdlib definition: no open
        // document can edit it, and both rename requests refuse with
        // the same message.
        match session.prepare_rename(a, 0, 12).expect("the pass runs") {
            RenameAnswer::Refused(message) => assert!(message.contains("ambient"), "{message}"),
            other => panic!("an ambient name refuses: {other:?}"),
        }
        match session.rename(a, 0, 12, "renamed").expect("the pass runs") {
            RenameAnswer::Refused(message) => assert!(message.contains("ambient"), "{message}"),
            other => panic!("an ambient name refuses the rename: {other:?}"),
        }
        // An extern's own declaration position refuses: extern names are
        // platform link spellings.
        match session.rename(a, 1, 12, "renamed").expect("the pass runs") {
            RenameAnswer::Refused(message) => assert!(message.contains("extern"), "{message}"),
            other => panic!("an extern name refuses: {other:?}"),
        }
        // A trait member of the ambient (selected at the dot-call
        // through the checker's own instance solve) lives in the stdlib
        // source: no open document can edit it, and both requests refuse.
        match session.prepare_rename(a, 3, 20).expect("the pass runs") {
            RenameAnswer::Refused(message) => assert!(message.contains("ambient"), "{message}"),
            other => panic!("an ambient member refuses: {other:?}"),
        }
        match session.rename(a, 3, 20, "renamed").expect("the pass runs") {
            RenameAnswer::Refused(message) => assert!(message.contains("ambient"), "{message}"),
            other => panic!("an ambient member refuses the rename: {other:?}"),
        }
        // A dot-call whose candidate set even type-direction cannot
        // settle (two traits claiming the same member name for one
        // receiver) failed its own check, so it names no member.
        match session.rename(a, 10, 12, "renamed").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("did not settle"), "{message}");
            },
            other => panic!("an ambiguous dot-call refuses: {other:?}"),
        }
        // A fresh name must be a fresh identifier.
        match session.rename(a, 0, 8, "bad name").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("not a fresh identifier"), "{message}");
            },
            other => panic!("a malformed name refuses: {other:?}"),
        }
        match session.rename(a, 0, 8, "match").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("not a fresh identifier"), "{message}");
            },
            other => panic!("a keyword name refuses: {other:?}"),
        }
    }

    /// A name a dependency package exports refuses the rename, naming
    /// the declaring package: that package's own files are no open
    /// documents and the dependents referencing the name carry no loaded
    /// analysis, so the cross-package edit set is not derivable.
    #[test]
    fn rename_refuses_a_dependency_export_naming_its_package() {
        let mut session = linking_session();
        let (file, uri) = open_uri(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nconst base = 1\nfn uses() -> int {\n  base + pick(3)\n}\n",
        );
        // The selection, the use, and the position just past the name
        // refuse alike, both requests carrying the same message.
        for (line, character) in [(0, 15), (4, 10), (4, 13)] {
            match session
                .prepare_rename(file, line, character)
                .expect("the pass runs")
            {
                RenameAnswer::Refused(message) => {
                    assert!(message.contains("@lib"), "{message}");
                    assert!(message.contains("cross-package"), "{message}");
                },
                other => panic!("the dependency's export refuses: {other:?}"),
            }
            match session
                .rename(file, line, character, "take")
                .expect("the pass runs")
            {
                RenameAnswer::Refused(message) => {
                    assert!(message.contains("@lib"), "{message}");
                    assert!(message.contains("cross-package"), "{message}");
                },
                other => panic!("the dependency's export refuses the rename: {other:?}"),
            }
        }
        // A name the session resolves beside the import keeps the
        // single-package answer: the local binding and its own use edit
        // alone.
        match session
            .rename(file, 2, 8, "foundation")
            .expect("the pass runs")
        {
            RenameAnswer::Edit(edit) => {
                let changes = edit.changes.expect("the edit carries changes");
                assert_eq!(changes.len(), 1, "{changes:?}");
                let edits = &changes[&uri];
                assert_eq!(edits.len(), 2, "{edits:?}");
                assert_eq!(edits[0].range.start, lsp::Position::new(2, 6));
                assert_eq!(edits[1].range.start, lsp::Position::new(4, 2));
            },
            other => panic!("a local name renames: {other:?}"),
        }
    }

    /// A word only another open member's import selects serves hover
    /// through the cross-document fallback, and rename answers the same
    /// resolution: the cross-package refusal naming the declaring package,
    /// never the "names no definition or use" refusal.
    #[test]
    fn rename_refuses_a_name_bound_by_another_members_import() {
        let mut session = linking_session();
        // The selection sits in the other member alone: the hovered
        // document's own import rows select nothing.
        let _ = open(&mut session, "other.ds", "import @lib (pick)\n");
        let (file, _uri) = open_uri(
            &mut session,
            "main.ds",
            "fn uses() -> int {\n  pick(3)\n}\n",
        );
        // The use sits at line 1 chars 2..6; the cursor lands on its `i`.
        match session.prepare_rename(file, 1, 4).expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("@lib"), "{message}");
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("the other member's import names the package: {other:?}"),
        }
        match session.rename(file, 1, 4, "take").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("@lib"), "{message}");
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("the cross-package edit refuses: {other:?}"),
        }
    }

    /// One session over a provider serving `pick`'s declaring fact: the
    /// declaring member at `path` with the served uses beside it.
    fn declared_session(path: PathBuf, uses: Vec<LinkedUse>) -> Session {
        Session::with_linked(std::sync::Arc::new(move |_doc: &Path, link: &str| {
            let path = path.clone();
            let uses = uses.clone();
            (link == "@lib").then(move || {
                std::sync::Arc::new(LinkedSurface {
                    signatures: std::collections::HashMap::from([(
                        "pick".to_owned(),
                        "pub fn pick(n: int) -> int".to_owned(),
                    )]),
                    docs: std::collections::HashMap::new(),
                    declarations: std::collections::HashMap::from([(
                        "pick".to_owned(),
                        LinkedDeclaration {
                            path,
                            start: 7,
                            end: 11,
                            kind: LinkedKind::Fn,
                            uses,
                        },
                    )]),
                })
            })
        }))
    }

    /// The full cross-package edit set: the declaring declaration's
    /// member (a path no open document carries), the declaring package's
    /// own use in a second member, the import row's selection, and the
    /// import-bound use in the open document — one substitution over all
    /// of them, the declaring members read from disk and every served
    /// span verified against its text. Prepare answers the word's own
    /// range and spelling at the same position.
    #[test]
    fn rename_serves_a_dependency_exports_full_edit_set() {
        let dir = std::env::temp_dir().join(format!("ds_lsp_rename_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the fixture directory creates");
        let lib = dir.join("lib.ds");
        let util = dir.join("util.ds");
        std::fs::write(&lib, "pub fn pick(n: int) -> int { n }\n")
            .expect("the declaring member writes");
        std::fs::write(&util, "pub fn use_pick() -> int {\n  pick(1)\n}\n")
            .expect("the using member writes");
        let mut session = declared_session(lib.clone(), vec![LinkedUse {
            path: util.clone(),
            start: 29,
            end: 33,
        }]);
        let (file, uri) = open_uri(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nconst base = 1\nfn uses() -> int {\n  base + pick(3)\n}\n",
        );
        match session.prepare_rename(file, 4, 10).expect("the pass runs") {
            RenameAnswer::Prepare(range, name) => {
                assert_eq!(range.start, lsp::Position::new(4, 9));
                assert_eq!(range.end, lsp::Position::new(4, 13));
                assert_eq!(name, "pick");
            },
            other => panic!("the served name prepares: {other:?}"),
        }
        match session.rename(file, 4, 10, "take").expect("the pass runs") {
            RenameAnswer::Edit(edit) => {
                let changes = edit.changes.expect("the edit carries changes");
                assert_eq!(changes.len(), 3, "{changes:?}");
                let lib_uri = lsp::Url::from_file_path(&lib).expect("the member URI parses");
                let lib_edits = &changes[&lib_uri];
                assert_eq!(lib_edits.len(), 1, "{lib_edits:?}");
                assert_eq!(lib_edits[0].range.start, lsp::Position::new(0, 7));
                assert_eq!(lib_edits[0].range.end, lsp::Position::new(0, 11));
                let util_uri = lsp::Url::from_file_path(&util).expect("the member URI parses");
                let util_edits = &changes[&util_uri];
                assert_eq!(util_edits.len(), 1, "{util_edits:?}");
                assert_eq!(util_edits[0].range.start, lsp::Position::new(1, 2));
                assert_eq!(util_edits[0].range.end, lsp::Position::new(1, 6));
                let main_edits = &changes[&uri];
                assert_eq!(main_edits.len(), 2, "{main_edits:?}");
                assert_eq!(main_edits[0].range.start, lsp::Position::new(0, 13));
                assert_eq!(main_edits[1].range.start, lsp::Position::new(4, 9));
            },
            other => panic!("the full set renames: {other:?}"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The declaring member open as its own document: the declaration
    /// binds through the package namespace, so the use position renames
    /// through the ordinary single-package set, while the selection
    /// position — which no session resolution names — rides the
    /// cross-package pass and edits the selection row beside the
    /// declaration and the use.
    #[test]
    fn rename_serves_the_selection_when_the_declaring_member_is_open() {
        let dir = std::env::temp_dir().join(format!("ds_lsp_rename_sel_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the fixture directory creates");
        let lib = dir.join("lib.ds");
        std::fs::write(&lib, "pub fn pick(n: int) -> int { n }\n")
            .expect("the declaring member writes");
        let mut session = declared_session(lib.clone(), Vec::new());
        let lib_uri = lsp::Url::from_file_path(&lib).expect("the member URI parses");
        session
            .open(&lib, lib_uri.clone(), "pub fn pick(n: int) -> int { n }\n")
            .expect("the declaring member opens");
        let (file, uri) = open_uri(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nconst base = 1\nfn uses() -> int {\n  base + pick(3)\n}\n",
        );
        // the use renames through the ordinary flow: the declaration and
        // the use alone, the selection row untouched
        match session.rename(file, 4, 10, "take").expect("the pass runs") {
            RenameAnswer::Edit(edit) => {
                let changes = edit.changes.expect("the edit carries changes");
                assert_eq!(changes.len(), 2, "{changes:?}");
                assert_eq!(changes[&lib_uri].len(), 1, "{changes:?}");
                assert_eq!(changes[&uri].len(), 1, "{changes:?}");
            },
            other => panic!("the open declaration renames in place: {other:?}"),
        }
        // the selection rides the cross-package pass: the declaration,
        // the selection, and the use the link pass proves
        match session.rename(file, 0, 14, "take").expect("the pass runs") {
            RenameAnswer::Edit(edit) => {
                let changes = edit.changes.expect("the edit carries changes");
                assert_eq!(changes.len(), 2, "{changes:?}");
                assert_eq!(changes[&lib_uri].len(), 1, "{changes:?}");
                let main_edits = &changes[&uri];
                assert_eq!(main_edits.len(), 2, "{main_edits:?}");
                assert_eq!(main_edits[0].range.start, lsp::Position::new(0, 13));
                assert_eq!(main_edits[1].range.start, lsp::Position::new(4, 9));
            },
            other => panic!("the selection renames across: {other:?}"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Two packages binding the same spelling across the open documents:
    /// the rows name different declarations, and the rename keeps its
    /// refusal naming the position's own binding rather than guessing.
    #[test]
    fn rename_refuses_when_two_packages_bind_the_same_spelling() {
        let mut session = Session::with_linked(std::sync::Arc::new(|_doc: &Path, link: &str| {
            let line = match link {
                "@lib" => "pub fn pick(n: int) -> int",
                "@other" => "pub fn pick(s: string) -> string",
                _ => return None,
            };
            Some(std::sync::Arc::new(LinkedSurface {
                signatures: std::collections::HashMap::from([("pick".to_owned(), line.to_owned())]),
                docs: std::collections::HashMap::new(),
                declarations: std::collections::HashMap::from([(
                    "pick".to_owned(),
                    LinkedDeclaration {
                        path: PathBuf::from("/tmp/ds_lsp_ambiguous.ds"),
                        start: 7,
                        end: 11,
                        kind: LinkedKind::Fn,
                        uses: Vec::new(),
                    },
                )]),
            }))
        }));
        let _ = open(&mut session, "other.ds", "import @other (pick)\n");
        let (file, _uri) = open_uri(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
        );
        match session.rename(file, 3, 4, "take").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("@lib"), "{message}");
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("two bindings refuse: {other:?}"),
        }
    }

    /// A served declaration whose tier the session's analysis does not
    /// record keeps the refusal — the type and binding tiers' occurrences
    /// ride no value use table — and an extern declaration refuses with
    /// the extern reason, both requests alike.
    #[test]
    fn rename_keeps_the_refusal_for_unserved_declaration_tiers() {
        let make = |kind| {
            Session::with_linked(std::sync::Arc::new(move |_doc: &Path, link: &str| {
                (link == "@lib").then(move || {
                    std::sync::Arc::new(LinkedSurface {
                        signatures: std::collections::HashMap::from([(
                            "pick".to_owned(),
                            "pub fn pick(n: int) -> int".to_owned(),
                        )]),
                        docs: std::collections::HashMap::new(),
                        declarations: std::collections::HashMap::from([(
                            "pick".to_owned(),
                            LinkedDeclaration {
                                path: PathBuf::from("/tmp/ds_lsp_unserved.ds"),
                                start: 7,
                                end: 11,
                                kind,
                                uses: Vec::new(),
                            },
                        )]),
                    })
                })
            }))
        };
        for kind in [LinkedKind::Type, LinkedKind::Binding] {
            let mut session = make(kind);
            let (file, _uri) = open_uri(
                &mut session,
                "main.ds",
                "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
            );
            match session.rename(file, 3, 4, "take").expect("the pass runs") {
                RenameAnswer::Refused(message) => {
                    assert!(message.contains("cross-package"), "{message}");
                },
                other => panic!("tier {kind:?} keeps the refusal: {other:?}"),
            }
            match session.prepare_rename(file, 3, 4).expect("the pass runs") {
                RenameAnswer::Refused(message) => {
                    assert!(message.contains("cross-package"), "{message}");
                },
                other => panic!("tier {kind:?} keeps the prepare refusal: {other:?}"),
            }
        }
        let mut session = make(LinkedKind::Extern);
        let (file, _uri) = open_uri(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
        );
        match session.rename(file, 3, 4, "take").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("extern"), "{message}");
            },
            other => panic!("an extern declaration refuses: {other:?}"),
        }
    }

    /// A served span the member's own text refuses — a drifted declaring
    /// member, or an unreadable one carrying a served use — keeps the
    /// refusal: the session edits only what it proved.
    #[test]
    fn rename_keeps_the_refusal_when_a_served_span_refuses_its_text() {
        let dir = std::env::temp_dir().join(format!("ds_lsp_drift_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the fixture directory creates");
        let drifted = dir.join("lib.ds");
        std::fs::write(&drifted, "pub fn grab(n: int) -> int { n }\n")
            .expect("the drifted member writes");
        // the served span 7..11 names `grab` in the drifted text
        let mut session = declared_session(drifted, Vec::new());
        let (file, _uri) = open_uri(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
        );
        match session.rename(file, 3, 4, "take").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("a drifted member refuses: {other:?}"),
        }
        drop(session);
        // the unreadable member: a served use whose path reads nothing
        // refuses the whole set, its declaring member proved and served
        let good = dir.join("good.ds");
        std::fs::write(&good, "pub fn pick(n: int) -> int { n }\n")
            .expect("the proving member writes");
        let mut session = declared_session(good, vec![LinkedUse {
            path: dir.join("absent.ds"),
            start: 7,
            end: 11,
        }]);
        let (file, _uri) = open_uri(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
        );
        match session.rename(file, 3, 4, "take").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("an unreadable member refuses: {other:?}"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The panic harness answers an internal error instead of unwinding,
    /// so a panicking command cannot kill the worker thread.
    #[test]
    fn a_panicking_command_answers_an_internal_error() {
        let answer = guarded(|| -> Result<(), String> { panic!("an engine bug") });
        assert_eq!(answer.unwrap_err(), "internal error: the command panicked");
    }

    /// Positions past every bound answer instead of panicking: the clamp
    /// covers the hover, definition, and completion seams alike.
    #[test]
    fn extreme_positions_answer_instead_of_panicking() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const one = 1\n");
        assert!(
            session
                .hover(Path::new("a.ds"), file, u32::MAX, u32::MAX)
                .is_ok(),
            "hover survives a u32::MAX position"
        );
        assert!(
            session.definition(file, u32::MAX, u32::MAX).is_ok(),
            "definition survives a u32::MAX position"
        );
        assert!(
            session.completion(file, u32::MAX, u32::MAX).is_ok(),
            "completion survives a u32::MAX position"
        );
        assert!(
            session.references(file, u32::MAX, u32::MAX, true).is_ok(),
            "references survive a u32::MAX position"
        );
        assert!(
            session.prepare_rename(file, u32::MAX, u32::MAX).is_ok(),
            "prepare-rename survives a u32::MAX position"
        );
        assert!(
            session.rename(file, u32::MAX, u32::MAX, "x").is_ok(),
            "rename survives a u32::MAX position"
        );
        assert!(
            session
                .on_type_format(file, u32::MAX, u32::MAX, "\n")
                .is_ok(),
            "on-type formatting survives a u32::MAX position"
        );
    }

    /// Applies one edit list to the document's source.
    fn apply(session: &Session, file: FileId, edits: &[lsp::TextEdit]) -> String {
        let files = session.db.files();
        let mut out = files.source(file).to_owned();
        for edit in edits.iter().rev() {
            let start =
                convert::offset(files, file, edit.range.start, convert::Encoding::Utf16) as usize;
            let end =
                convert::offset(files, file, edit.range.end, convert::Encoding::Utf16) as usize;
            out.replace_range(start..end, &edit.new_text);
        }
        out
    }

    /// A newline typed inside a declaration body formats the enclosing
    /// declaration: the body's mis-indentation repairs through one edit
    /// whose range starts past the shared header — never a
    /// whole-document edit — and applying it yields the canonical form.
    #[test]
    fn on_type_newline_formats_the_enclosing_declaration() {
        let mut session = Session::new();
        let source = "fn area(width: int) -> int {\nconst s = width\ns\n}\n";
        let file = open(&mut session, "a.ds", source);
        // Enter typed at the end of the first body line: the cursor
        // opens the next line inside the body.
        let edits = session
            .on_type_format(file, 2, 0, "\n")
            .expect("the pass runs")
            .expect("the parse is clean");
        assert_eq!(edits.len(), 1, "{edits:?}");
        // The shared header stays out of the edit: it starts on the
        // first body line, not at the document start.
        assert_eq!(edits[0].range.start.line, 1, "{edits:?}");
        assert_eq!(edits[0].range.start.character, 0, "{edits:?}");
        assert_eq!(
            apply(&session, file, &edits),
            "fn area(width: int) -> int {\n  const s = width\n  s\n}\n"
        );
    }

    /// A `}` closing a declaration formats that declaration alone: the
    /// header's spacing and the body's indent repair, and a
    /// mis-formatted neighbor stays untouched (the region discipline).
    #[test]
    fn on_type_brace_formats_the_closed_declaration() {
        let mut session = Session::new();
        let source = "const  one=1\nfn  greet( name:string ) ->string{\n\"hi\"\n}";
        let file = open(&mut session, "a.ds", source);
        // The typed `}` closes the fn; the cursor sits right behind it.
        let edits = session
            .on_type_format(file, 3, 1, "}")
            .expect("the pass runs")
            .expect("the parse is clean");
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(
            apply(&session, file, &edits),
            "const  one=1\nfn greet(name: string) -> string {\n  \"hi\"\n}",
            "the closed declaration repairs, the neighbor keeps its own form"
        );
    }

    /// A region already carrying the canonical form answers no edits,
    /// not an identity edit; so do an unregistered trigger character and
    /// a newline in the whitespace between declarations (no region names
    /// the position).
    #[test]
    fn on_type_answers_no_edits_when_nothing_changes() {
        let mut session = Session::new();
        let file = open(
            &mut session,
            "a.ds",
            "fn area(width: int) -> int {\n  const s = width\n  s\n}\n",
        );
        let edits = session
            .on_type_format(file, 2, 0, "\n")
            .expect("the pass runs")
            .expect("the parse is clean");
        assert!(edits.is_empty(), "an already-canonical region: {edits:?}");
        let edits = session
            .on_type_format(file, 2, 0, ";")
            .expect("the pass runs")
            .expect("the parse is clean");
        assert!(edits.is_empty(), "an unregistered trigger: {edits:?}");
        let other = open(&mut session, "b.ds", "const one = 1\n\n\nconst two = 2\n");
        let edits = session
            .on_type_format(other, 2, 0, "\n")
            .expect("the pass runs")
            .expect("the parse is clean");
        assert!(
            edits.is_empty(),
            "a gap position names no region: {edits:?}"
        );
    }

    /// A poisoned parse answers no edits: broken code never reformats
    /// the valid declarations around it (the whole-document formatter
    /// refuses the same tree).
    #[test]
    fn on_type_poisoned_parse_answers_no_edits() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const one = 1\nconst broken = ,\n");
        match session.on_type_format(file, 1, 15, "\n") {
            Ok(None) => {},
            other => panic!("a poisoned parse answers no edits: {other:?}"),
        }
    }

    /// A duplicate within one document publishes both the primary range
    /// and the earlier definition as a related location under the
    /// document's own URI.
    #[test]
    fn a_same_file_duplicate_publishes_both_ranges() {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", "const one = 1\nconst one = 2\n");
        let diags = session.diagnostics(file).expect("the pass runs");
        assert_eq!(diags.len(), 1, "{diags:?}");
        let related = diags[0]
            .related_information
            .as_ref()
            .expect("the first definition rides as a related location");
        assert_eq!(related.len(), 1, "{related:?}");
        assert_eq!(related[0].location.range.start.line, 0);
        assert_eq!(related[0].location.range.start.character, 6);
        assert_eq!(related[0].location.range.end.character, 9);
    }

    /// Answers echo the client's own URI spelling: a spelling the decoded
    /// path cannot reproduce (explicit percent-encoding the path
    /// round-trip never emits) still comes back verbatim.
    #[test]
    fn answers_echo_the_client_uri_verbatim() {
        let mut session = Session::new();
        let path = std::env::temp_dir().join(format!("ds+lsp-{}.ds", std::process::id()));
        let uri = lsp::Url::from_file_path(&path).expect("an absolute path has a URI");
        let spelled = lsp::Url::parse(&uri.as_str().replace('+', "%2B"))
            .expect("the percent-encoded spelling parses");
        assert_ne!(
            spelled.as_str(),
            uri.as_str(),
            "the test needs a spelling the path round-trip cannot reproduce"
        );
        let file = session
            .open(
                &spelled.to_file_path().expect("the spelling decodes"),
                spelled.clone(),
                "const one = 1\nconst two = one\n",
            )
            .expect("the document opens");
        let locations = session.definition(file, 1, 13).expect("the pass runs");
        assert_eq!(locations.len(), 1, "{locations:?}");
        assert_eq!(locations[0].uri, spelled);
    }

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
            .set(Path::new("a.ds"), "const one = 1\n")
            .expect("the no-op change runs");
        let third = session.semantic_tokens(file).expect("the pass runs");
        assert_eq!(third, first);
        assert_eq!(session.token_walks, 1, "an unchanged revision still hits");
        // An edit with new text bumps the revision: the cached stream is
        // stale and the next request walks the edited document.
        session
            .set(Path::new("a.ds"), "const one = 2\nconst two = one\n")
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
}
