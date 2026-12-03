//! The session state and the state commands: registering, replacing, and
//! editing an open document, resolving its file id and client URI, and
//! publishing its diagnostics. The feature answers live in the `features` sibling.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

use ds_diag::FileId;
use ds_query::{
    CheckedPackage, Db, PackageId, PackageLinearity, ParseFile, PlatformCheck, PooledCheck,
    QueryError, Resolve, Revision,
};
use rustc_hash::FxHashMap;
use tower_lsp::lsp_types as lsp;

use crate::{SurfaceProvider, convert};

/// The documents the session holds at most, sized here alone: the
/// oldest registration evicts first, and a document evicted and
/// re-registered later starts a new file id (the table's own stability
/// promise runs only while the session holds it).
pub(super) const DOCS_CAP: usize = 512;

/// One open (or once-opened) document: its file id and the client's own
/// URI spelling, which answers echo verbatim instead of re-synthesizing
/// a URI from the decoded path (a path that is not valid UTF-8 cannot
/// round-trip through one).
pub(super) struct Doc {
    /// The registry file id, stable across close/reopen cycles.
    pub(super) file: FileId,
    /// The URI spelling the client shipped at the last open.
    uri: lsp::Url,
}

/// The worker-thread state: the query database, the open-document
/// table, and the per-file semantic-token cache. Everything runs on the
/// worker thread; values never leave it except through the `Send` reply
/// payloads.
pub(super) struct Session {
    pub(super) db: Db,
    /// Each document the server has ever opened, keyed by its decoded
    /// on-disk path; a close/reopen cycle reuses the entry.
    pub(super) docs: FxHashMap<PathBuf, Doc>,
    /// The ambient's file id: its declarations answer first in
    /// completion, wherever the session registered it.
    pub(super) ambient: FileId,
    /// The registration order of the held documents, oldest first: the
    /// eviction order when the table meets [`DOCS_CAP`].
    open_order: VecDeque<PathBuf>,
    /// The registered path of each held file id, the document table's
    /// reverse: the path and URI answers read one entry instead of
    /// scanning the table (every diagnostic label's lookup included).
    by_file: FxHashMap<FileId, PathBuf>,
    /// The last computed semantic-token stream per file, stamped with
    /// the engine revision it was computed at. The revision is the
    /// queries' own invalidation clock — bumped by every real input
    /// change (an edit with new text, a registration) and nothing else —
    /// so an unchanged revision answers from the cache and any change
    /// invalidates every entry. The grain is honest, not conservative:
    /// the stream reads the package-grain resolve and analysis queries,
    /// so another document's edit can move this one's stream.
    pub(super) token_cache: FxHashMap<FileId, (Revision, Vec<lsp::SemanticToken>)>,
    /// How many times the token walk has actually run (test
    /// introspection; cache hits are invisible here by design).
    pub(super) token_walks: usize,
    /// The embedder's linked-surface tier: the `.dsi` artifacts a run of
    /// the document's own package graph cached, consulted only after the
    /// session's own resolution tiers answer nothing (the session
    /// carries no package graph, so an import-bound def resolves
    /// nothing).
    pub(super) linked: SurfaceProvider,
    /// The position encoding the handshake negotiated: the column unit
    /// every client position speaks, folded at the protocol boundary
    /// alone. The worker starts on the protocol's default (UTF-16) and
    /// the initialize handler retunes it before any document opens.
    pub(super) encoding: convert::Encoding,
}

impl Session {
    /// A session with the stdlib ambient registered as the package's
    /// first member: stdlib names resolve in every document, and
    /// the ambient's file id never gains a client URI. The registration
    /// is the merged composition — the one shape every front end
    /// serves, the run path's included — so a bare use of any migrated
    /// @std name answers hover and completion exactly as `ds run`
    /// resolves it.
    #[cfg(test)]
    pub(super) fn new() -> Self {
        Self::with_linked(crate::no_surface())
    }

    /// [`Session::new`] over the embedder's linked-surface provider.
    pub(super) fn with_linked(linked: SurfaceProvider) -> Self {
        Self::with_ambient(linked, ds_stdlib::AMBIENT_SOURCE)
    }

    /// A session over the shrunk ambient core: a declaring graph's
    /// registration shape, where the migrated `@std` members are not
    /// ambient members and stay unknown bare — the session runs no link
    /// pass, so an `@std` row's selection keeps its validation in the
    /// graph's compile alone. The auto-import tier's members' table
    /// serves the offers over this shape.
    #[cfg(test)]
    pub(super) fn over_core_ambient() -> Self {
        Self::with_ambient(crate::no_surface(), ds_stdlib::AMBIENT_CORE_SOURCE)
    }

    /// [`Session::with_linked`] over a chosen ambient registration: the
    /// merged composition the production registration serves (the run
    /// path's implicit-resolution shape — every migrated name resolves
    /// bare), or the shrunk core a declaring graph's registration
    /// takes.
    fn with_ambient(linked: SurfaceProvider, ambient_source: &str) -> Self {
        let mut db = Db::with_declared_rows(ds_stdlib::declared_rows().clone())
            .with_world_caps(ds_stdlib::world_caps().clone());
        let ambient = db.add_file(ds_stdlib::AMBIENT_FILE, ambient_source);
        Self {
            db,
            docs: FxHashMap::default(),
            ambient,
            open_order: VecDeque::default(),
            by_file: FxHashMap::default(),
            token_cache: FxHashMap::default(),
            token_walks: 0,
            linked,
            encoding: convert::Encoding::default(),
        }
    }

    /// Retunes the position encoding the handshake negotiated. The
    /// protocol orders `initialize` before every other message, so no
    /// document or position has moved yet.
    pub(super) fn negotiate(&mut self, encoding: convert::Encoding) {
        self.encoding = encoding;
    }

    /// The file id of an open (or once-opened) document.
    pub(super) fn file(&self, path: &Path) -> Option<FileId> {
        self.docs.get(path).map(|doc| doc.file)
    }

    /// The on-disk path of one file id, when the document was ever
    /// opened (the ambient answers none).
    pub(super) fn path(&self, file: FileId) -> Option<&Path> {
        self.by_file.get(&file).map(PathBuf::as_path)
    }

    /// The client URI of one file id, when the document was ever opened
    /// (the ambient answers none, so definitions into it stay honest).
    pub(super) fn uri(&self, file: FileId) -> Option<lsp::Url> {
        self.by_file
            .get(&file)
            .and_then(|path| self.docs.get(path))
            .map(|doc| doc.uri.clone())
    }

    /// Registers a document (or restores a reopened one onto its
    /// original file id). The registry name is the path's lossy spelling
    /// (it only renders inside diagnostics); the exact path and the
    /// client's URI live in the document table. The registration states
    /// the reading the document's own run takes, so the queries answer
    /// the run's question about the same bytes.
    pub(super) fn open(
        &mut self,
        path: &Path,
        uri: lsp::Url,
        text: &str,
    ) -> Result<FileId, QueryError> {
        if let Some(doc) = self.docs.get_mut(path) {
            let file = doc.file;
            // A reopen may ship a different URI spelling; answers echo
            // the newest one. The registration rides the eviction
            // order's back (the most recent registration evicts last).
            doc.uri = uri;
            self.open_order.retain(|held| held != path);
            self.open_order.push_back(path.to_owned());
            self.db.set_file_content(file, text)?;
            return Ok(file);
        }
        if self.docs.len() >= DOCS_CAP
            && let Some(evicted) = self.open_order.pop_front()
            && let Some(doc) = self.docs.remove(&evicted)
        {
            // The oldest registration leaves, its file id's answers
            // (the path and URI lookups, the token stream) with it.
            self.by_file.remove(&doc.file);
            self.token_cache.remove(&doc.file);
        }
        let name = path.to_string_lossy();
        let file = if reads_as_script(path) {
            self.db.add_entry_file(name, text)
        } else {
            self.db.add_file(name, text)
        };
        self.docs.insert(path.to_owned(), Doc { file, uri });
        self.by_file.insert(file, path.to_owned());
        self.open_order.push_back(path.to_owned());
        Ok(file)
    }

    /// Replaces a document's content; a change for a document never
    /// opened syncs nothing (the protocol orders `didOpen` first).
    pub(super) fn set(&mut self, path: &Path, text: &str) -> Result<(), QueryError> {
        if let Some(file) = self.docs.get(path).map(|doc| doc.file) {
            return self.db.set_file_content(file, text);
        }
        Ok(())
    }

    /// Applies a didChange content array to the document: each change
    /// in array order — a range-bearing one splices into the held text
    /// through the LSP UTF-16 position columns, a rangeless one
    /// replaces the whole content (full-text clients ride the same
    /// command). A change for a document never opened syncs nothing
    /// (the protocol orders `didOpen` first).
    pub(super) fn edit(
        &mut self,
        path: &Path,
        changes: &[lsp::TextDocumentContentChangeEvent],
    ) -> Result<(), String> {
        let Some(file) = self.docs.get(path).map(|doc| doc.file) else {
            return Ok(());
        };
        for change in changes {
            let new_text = match change.range {
                // The registry already indexes the text the range
                // addresses (the previous edit's own result), so the
                // offsets fold against it and no second line index is
                // built per change.
                Some(range) => {
                    let (start, end) =
                        convert::change_bounds(self.db.files(), file, range, self.encoding)?;
                    convert::splice(self.db.files().source(file), start, end, &change.text)
                },
                None => change.text.clone(),
            };
            self.db
                .set_file_content(file, &new_text)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// The document's diagnostics: the parse, resolve, check, linearity,
    /// platform, and pooled classes out of the package-grain query values,
    /// each class's set filtered to this file's labels (the ambient's
    /// diagnostics carry no label here and drop out), sorted by range.
    pub(super) fn diagnostics(&mut self, file: FileId) -> Result<Vec<lsp::Diagnostic>, QueryError> {
        let Self {
            db,
            docs,
            by_file,
            encoding,
            ..
        } = self;
        let uri_of = |file: FileId| -> Option<lsp::Url> {
            by_file
                .get(&file)
                .and_then(|path| docs.get(path))
                .map(|doc| doc.uri.clone())
        };
        let parse = db.get::<ParseFile>(file)?;
        let resolved = db.get::<Resolve>(PackageId::new(0))?;
        let checked = db.get::<CheckedPackage>(PackageId::new(0))?;
        let linear = db.get::<PackageLinearity>(PackageId::new(0))?;
        let platform = db.get::<PlatformCheck>(PackageId::new(0))?;
        let pooled = db.get::<PooledCheck>(PackageId::new(0))?;
        let mut out = Vec::new();
        // the reserved package's module vocabulary: a `@std/<module>`
        // import segment naming no public module refuses at the import
        let module_refusals = parse.ast.as_deref().map_or_else(Vec::new, |ast| {
            ds_stdlib::std_module_refusals(std::slice::from_ref(ast))
        });
        for diag in parse
            .diagnostics
            .iter()
            .chain(resolved.diags.iter())
            .chain(checked.diags.iter())
            .chain(linear.diags.iter())
            .chain(platform.diags.iter())
            .chain(pooled.diags.iter())
            .chain(module_refusals.iter())
        {
            if let Some(mapped) = convert::diagnostic(db.files(), *encoding, &uri_of, diag, file) {
                out.push(mapped);
            }
        }
        out.sort_by_key(|diag| (diag.range.start.line, diag.range.start.character));
        Ok(out)
    }
}

/// The reading the document's own run takes, keyed on the same
/// manifest-beside signal every verb keys — a `ds.pkg` beside the file
/// reads the package grammar, a bare file is the script entry — so the
/// editor's diagnostics, hover, and completion answer the run's question
/// about the same bytes. The probe mirrors the CLI's: the file's parent
/// directory holds the manifest, or a parentless path probes the current
/// directory.
fn reads_as_script(path: &Path) -> bool {
    let manifest = match path.parent() {
        Some(parent) => parent.join(ds_pkg::MANIFEST_FILE),
        None => PathBuf::from(ds_pkg::MANIFEST_FILE),
    };
    !manifest.is_file()
}
