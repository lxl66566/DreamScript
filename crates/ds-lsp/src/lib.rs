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
//! diagnostics from the linked package the session answers over — the
//! derive-expanded trees with the embedder's import surfaces bound
//! through the link pass, the same resolution a run of the document's
//! graph takes, so a dependency-imported name is no unknown-name class —
//! beside the parse, linearity, platform, and pooled classes, published
//! on open and on the trailing edge of a short debounce window after
//! change and save, hover over the checked expression types rendered
//! through the analysis universe with the enclosing definition's effect
//! row, go-to-definition through the resolution side table, completion of
//! the names visible at the position through the scope-index query
//! (ambient declarations first, then the package's, then the enclosing
//! local scopes innermost-first), the members of a dot receiver with a
//! checked type (fields, cases, inherent and trait members, UFCS
//! candidates), the type variables in scope inside a type position, the
//! import-row slots an `import` line spells (the link-name stem offering
//! the graph's package names beside the reserved `@std`, the reserved
//! stem's module segment offering the module table, and a selection list
//! offering the linked package's export names with their `.dsi` typing —
//! each slot decided by the row's own bytes confirmed by probe parses,
//! so no row slot ever answers the file's value or type scope), the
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
//! linked package's
//! reverse-edge index (every use resolving to the same target across the
//! package, the declaration included when asked; a linked member's own
//! declaration answers no open document), rename and
//! prepare-rename as a plain identifier substitution over a definition,
//! local binder, or registered member and every use of it — a
//! dot-call's callee names its member through the checker's recorded
//! type-directed selection, and a member's edit set covers its own
//! declaration, each of its trait's impl members, its qualified
//! `Trait::f` uses, and every dot-call that selects it — document symbols
//! from the parse tree, folding ranges over the parse tree's braced
//! bodies, braced member lists, and `##` separator sections,
//! whole-document formatting through `ds-fmt`,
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
//! * One package context per workspace root: the documents a root's member walk admits are one
//!   shared namespace, so a duplicate name across two of them is reported in both, which is correct
//!   package semantics, not a server defect; documents of different roots answer their own roots'
//!   tables and never each other's names (a root's diagnostics stay its own). An open, a close, or
//!   a change therefore republishes the open documents' diagnostics — the same root's verdicts a
//!   name's arrival or departure moves, the other roots' re-shipped unchanged — each through its
//!   own gate at the newest version the document reported, the change's fanout riding the same
//!   debounce window the edited document's own publish rides.
//! * A malformed frame (a non-JSON body, invalid UTF-8 in a frame, a broken header block, a
//!   `Content-Length` no byte count can hold) answers the JSON-RPC `-32700` parse error and the
//!   session stays alive; the frame guard's body check mirrors the pinned tower-lsp message shape,
//!   so a frame the codec would refuse never reaches it (the pinned transport ends the session at
//!   the first decode failure).
//! * Script-mode files fail the library-mode parse (top-level statements are syntax errors); that
//!   stays honest until the loading round.
//! * Folding ranges answer whole lines only (no character bounds), and a range answers only where
//!   it spans more than one line; a document whose parse failed answers none.
//! * Semantic tokens serve full documents only (no delta, no range); a document whose parse failed
//!   answers an empty stream. Punctuation is never emitted, and keywords and operators answer only
//!   where the tree or a verified gap spells them — a gap a comment occupies answers nothing. A
//!   name the resolution side table records nothing for stays a plain identifier (an unresolved
//!   name, a bare field access, `none`, import spellings, attribute contents), and a bare field
//!   access is exactly that: member tokens answer dot-call positions alone. Char and byte literals
//!   fold into the string class; the only modifiers are `declaration` and the `readonly` of
//!   package-level const bindings (a local const/var distinction would need new tables on the use
//!   side); the walk reads the raw parse tree, so derive-synthesized trees (whose spans lie inside
//!   the attributed declaration) never emit.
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
//!   no link pass, so a data-shaped member's row keeps its validation in the graph's compile. The
//!   import-row tier reads one line's bytes (the row head `import` leading the cursor's line), so a
//!   row whose selection list opens on a later line keeps the ordinary scope answer; a selection
//!   list offers only what a served surface carries (the reserved `@std` stem falls back to the
//!   merged ambient's exported members, an unserved package's list answers empty), and row slots
//!   the vocabulary table does not name — the alias and condition positions, a `(` with no path
//!   before it — keep the ordinary scope answer.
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
mod folding;
mod frame;
mod server;
mod session;
mod signature;
mod tokens;
mod walk;
mod worker;

use std::path::{Path, PathBuf};

use anyhow::Result;
use ds_check::ImportGraph;
use session::*;
use tower_lsp::{LspService, Server};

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

/// The embedder's link-name provider: one document's path to the package
/// names its graph resolves — the manifest's `[deps]` the row stem
/// offers beside the reserved `@std`. Empty when nothing resolves (no
/// manifest beside the document, an unresolvable graph). The call must
/// not re-enter the session.
pub type LinkNamesProvider = std::sync::Arc<dyn Fn(&Path) -> Vec<String> + Send + Sync>;

/// The embedder's linked-member provider: one document's path, the trees
/// of the unit the session holds (its own text state, unsaved edits
/// included), and the registry seam the surfaces' spans rebase into;
/// `None` when nothing links (no manifest beside the document, an
/// unresolvable graph). The answer is the unit's whole import surface
/// graph, keyed by the import declarations' spans in `asts` — the graph
/// the session's link pass binds every selection through, so a
/// dependency-imported name resolves exactly as a run of the same graph
/// resolves it. The call must not re-enter the session.
pub type ImportProvider = std::sync::Arc<
    dyn Fn(
            &Path,
            &[std::sync::Arc<ds_parse::Ast>],
            &mut dyn ds_diag::LinkFiles,
        ) -> Option<ImportGraph>
        + Send
        + Sync,
>;

/// The provider that serves nothing: the bare server's `.dsi` tier.
fn no_surface() -> SurfaceProvider {
    std::sync::Arc::new(|_doc: &Path, _link: &str| None)
}

/// The provider that serves nothing: the bare server's import tier.
fn no_imports() -> ImportProvider {
    std::sync::Arc::new(
        |_doc: &Path,
         _asts: &[std::sync::Arc<ds_parse::Ast>],
         _files: &mut dyn ds_diag::LinkFiles| None,
    )
}

/// The provider that serves nothing: the bare server's link-name tier.
fn no_link_names() -> LinkNamesProvider {
    std::sync::Arc::new(|_doc: &Path| Vec::new())
}

/// The embedder tiers one session serves from: the `.dsi` surfaces the
/// hover's linked tier answers, the link names the import row's stem
/// offers, and the member surfaces the session's link pass binds the
/// import selections through.
#[derive(Clone)]
pub struct Providers {
    /// The `.dsi` surface tier.
    pub surfaces: SurfaceProvider,
    /// The linked-member tier.
    pub imports: ImportProvider,
    /// The link-name tier.
    pub link_names: LinkNamesProvider,
}

impl Providers {
    /// The bare server's tiers: nothing linked.
    #[must_use]
    pub fn none() -> Self {
        Self {
            surfaces: no_surface(),
            imports: no_imports(),
            link_names: no_link_names(),
        }
    }

    /// A session over the `.dsi` tier alone: the import surfaces stay
    /// declarative, so an import-selected name stays unknown.
    #[must_use]
    pub fn over_surfaces(surfaces: SurfaceProvider) -> Self {
        Self {
            surfaces,
            imports: no_imports(),
            link_names: no_link_names(),
        }
    }

    /// The `.dsi` tier beside a link-name tier, the import surfaces
    /// staying declarative: the tests' linked-session shape, where the
    /// completion tier's stem arm reads the names and its selection arm
    /// reads the served facts.
    #[cfg(test)]
    #[must_use]
    pub fn over_surfaces_and_names(surfaces: SurfaceProvider, names: LinkNamesProvider) -> Self {
        Self {
            surfaces,
            imports: no_imports(),
            link_names: names,
        }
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
    serve_with(stdin, stdout, Providers::none()).await
}

/// [`serve`] over the embedder's providers: the CLI hands the `.dsi`
/// surfaces a run of the edited package's graph cached and the member
/// surfaces its link pass binds, so a dependency-imported name answers
/// its signature line and resolves like the run's own compile.
///
/// The streams pass through the frame guard (`frame::reads`,
/// `frame::writes`) before they reach tower-lsp's transport: a
/// malformed frame — a non-JSON body, invalid UTF-8, a broken header
/// block — answers the JSON-RPC `-32700` parse error and the session
/// lives, where the pinned transport alone would answer once and fold.
/// The guard also folds the session at the `exit` notification — it
/// drops the server's read end behind the forwarded frame, because the
/// pinned transport's read loop would otherwise park until the client
/// EOFs its stdin.
///
/// # Errors
///
/// Stream failures only; the engine's diagnostics are published as data.
pub async fn serve_with<I, O>(stdin: I, stdout: O, providers: Providers) -> Result<()>
where
    I: tokio::io::AsyncRead + Unpin,
    O: tokio::io::AsyncWrite + Unpin,
{
    let (service, socket) =
        LspService::new(move |client| server::Backend::spawn(client, providers));
    let (to_server, server_input) = tokio::io::duplex(frame::pipe_depth());
    let (server_output, from_server) = tokio::io::duplex(frame::pipe_depth());
    let (errors, parse_errors) = frame::channels();
    let read_guard = frame::reads(stdin, to_server, errors);
    let write_guard = frame::writes(from_server, parse_errors, stdout);
    let serve = Server::new(server_input, server_output, socket).serve(service);
    tokio::join!(read_guard, write_guard, serve);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
