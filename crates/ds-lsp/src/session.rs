//! The session state and the state commands: registering, replacing, and
//! editing an open document, resolving its file id and client URI, and
//! publishing its diagnostics. The feature answers live in the `features` sibling.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::Arc,
};

use ds_diag::FileId;
use ds_query::{
    CancelCheck, CheckedPackage, Db, PackageEffects, PackageId, PackageLinearity, ParseFile,
    PlatformCheck, PooledCheck, QueryError, ResolveOutput, Revision,
};
use rustc_hash::FxHashMap;
use tower_lsp::lsp_types as lsp;

use crate::{ImportProvider, LinkNamesProvider, Providers, SurfaceProvider, convert};

/// The linked package one root's answers read: the root's own
/// derive-expanded trees with the import surfaces' link pass run over
/// them, so a name one of the root's held documents imports resolves
/// exactly as a run of the same graph resolves it — diagnostics, hover,
/// definition, signature help, references, and rename read this one
/// resolution instead of the package-free query values. Another root's
/// documents join neither the trees nor the namespace: each session
/// root answers its own package context.
pub(super) struct Linking {
    /// The package namespace the link pass registered the linked members'
    /// exported definitions into.
    pub(super) resolved: ResolveOutput,
    /// The typed half over the same trees and namespace: the check bundle
    /// every feature's position answers slice.
    pub(super) analyzed: ds_check::Analyzed,
    /// The check-family diagnostics alone, the resolve half excluded (the
    /// same split [`ds_check::Analyzed::check_diags`] answers): the
    /// classes the diagnostics publish beside the resolve value's own.
    pub(super) check_diags: Vec<ds_diag::Diagnostic>,
    /// The import surfaces the link pass bound, empty on a graphless
    /// session.
    pub(super) imports: ds_check::ImportGraph,
    /// The affine, platform, pooled, and cancel placement classes over
    /// the same trees and resolution the resolve and check classes
    /// answer: one resolution per publish. The graphless session fills
    /// them from the query
    /// values (its one resolution); the linked session computes them
    /// over the linked bundle, never the query values' second one.
    pub(super) linear: Arc<[ds_diag::Diagnostic]>,
    /// The platform class over the session's resolution.
    pub(super) platform: Arc<[ds_diag::Diagnostic]>,
    /// The pooled class over the session's resolution.
    pub(super) pooled: Arc<[ds_diag::Diagnostic]>,
    /// The cancel placement class over the session's resolution: the
    /// script-entry refusals the check verb and compile seam report, so
    /// a publish answers the same gate.
    pub(super) cancel: Arc<[ds_diag::Diagnostic]>,
    /// The effects pass over the session's resolution: the per-span and
    /// per-definition rows the hover tier reads, the same resolution the
    /// classes above and the checked expressions answer. The graphless
    /// session fills it from the query values (its one resolution); the
    /// linked session computes it over the linked bundle — the platform
    /// class rides the same pass.
    pub(super) effects: Arc<ds_check::Effects>,
}

/// The documents the session holds at most, sized here alone: the
/// oldest registration evicts first, and a document evicted and
/// re-registered later starts a new file id (the table's own stability
/// promise runs only while the session holds it).
pub(super) const DOCS_CAP: usize = 512;

/// The package roots the linking cache holds at most, sized here
/// alone: a session's live folders stay a handful, and the least
/// recently served root rebuilds when they exceed it — the same
/// bounded discipline the document table runs.
pub(super) const LINKING_ROOTS_CAP: usize = 4;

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

/// The answer one registration rides: the URI spelling of the document
/// the session's cap evicted to seat it, when the cap met. The protocol
/// layer drops its own entry for that URI, so a document the session
/// dropped never stays open on the client's face.
pub(super) type Opened = Option<lsp::Url>;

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
    /// How many times the link pass has actually run (test
    /// introspection; cache hits are invisible here by design).
    pub(super) link_passes: usize,
    /// The embedder's linked-surface tier: the `.dsi` artifacts a run of
    /// the document's own package graph cached, consulted only after the
    /// session's own resolution tiers answer nothing (a signature line and
    /// its doc run never re-render from source alone).
    pub(super) linked: SurfaceProvider,
    /// The embedder's linked-member tier: the import surfaces the link
    /// pass binds a document's selections through.
    pub(super) imports: ImportProvider,
    /// The embedder's link-name tier: the package names the document's
    /// graph resolves, the import row's stem candidates.
    pub(super) link_names: LinkNamesProvider,
    /// The linked package per package root, stamped with the revision
    /// every entry was built at: the session's trees and the
    /// provider's memoized graph are the only inputs, so a real input
    /// change clears every held root and a request alone never
    /// rebuilds one. The live roots stay held — a session alternating
    /// folders answers each root from its own pass — and the least
    /// recently served root leaves when the roots meet
    /// [`LINKING_ROOTS_CAP`].
    linking_cache: FxHashMap<Option<PathBuf>, Arc<Linking>>,
    /// The linking roots' recency order, most recently served last:
    /// the eviction order when the held roots meet
    /// [`LINKING_ROOTS_CAP`].
    linking_order: VecDeque<Option<PathBuf>>,
    /// The revision the held linking entries were built at.
    linking_rev: Option<Revision>,
    /// The minted package context per package root: the session's
    /// package namespaces, one per held document's parent directory —
    /// the linking cache's own key. Each root's package holds the
    /// ambient beside every held document the root's member walk
    /// admits, so the root's tables are exactly what its own run
    /// composes, and another root's names never join them. Ids mint
    /// from 1 upward; the default 0 holds the ambient's own
    /// registration alone.
    packages: FxHashMap<Option<PathBuf>, PackageId>,
    /// The next package id a fresh root mints.
    next_package: u32,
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
        Self::with_providers(Providers::none())
    }

    /// [`Session::new`] over the embedder's providers.
    pub(super) fn with_providers(providers: Providers) -> Self {
        Self::with_ambient(providers, ds_stdlib::AMBIENT_SOURCE)
    }

    /// [`Session::with_providers`] over the embedder's `.dsi` surface
    /// tier alone: the import surfaces stay declarative.
    #[cfg(test)]
    pub(super) fn with_linked(linked: SurfaceProvider) -> Self {
        Self::with_ambient(Providers::over_surfaces(linked), ds_stdlib::AMBIENT_SOURCE)
    }

    /// A session over the shrunk ambient core: a declaring graph's
    /// registration shape, where the migrated `@std` members are not
    /// ambient members and stay unknown bare — the session runs no link
    /// pass, so an `@std` row's selection keeps its validation in the
    /// graph's compile alone. The auto-import tier's members' table
    /// serves the offers over this shape.
    #[cfg(test)]
    pub(super) fn over_core_ambient() -> Self {
        Self::with_ambient(Providers::none(), ds_stdlib::AMBIENT_CORE_SOURCE)
    }

    /// [`Session::with_linked`] beside a link-name tier: the completion
    /// tier's stem arm reads the names.
    #[cfg(test)]
    pub(super) fn with_linked_and_names(linked: SurfaceProvider, names: LinkNamesProvider) -> Self {
        Self::with_ambient(
            Providers::over_surfaces_and_names(linked, names),
            ds_stdlib::AMBIENT_SOURCE,
        )
    }

    /// [`Session::with_providers`] over a chosen ambient registration: the
    /// merged composition the production registration serves (the run
    /// path's implicit-resolution shape — every migrated name resolves
    /// bare), or the shrunk core a declaring graph's registration
    /// takes.
    fn with_ambient(providers: Providers, ambient_source: &str) -> Self {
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
            link_passes: 0,
            linked: providers.surfaces,
            imports: providers.imports,
            link_names: providers.link_names,
            linking_cache: FxHashMap::default(),
            linking_order: VecDeque::default(),
            linking_rev: None,
            packages: FxHashMap::default(),
            next_package: 1,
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

    /// The package context the document's answers read: its parent
    /// directory's minted id — the linking cache's own key. A file the
    /// document table never held (the ambient) answers the default
    /// package.
    pub(super) fn package_of(&self, file: FileId) -> PackageId {
        let root = self
            .path(file)
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        self.packages
            .get(&root)
            .copied()
            .unwrap_or_else(|| PackageId::new(0))
    }

    /// The minted id of one package root, creating the root's package
    /// context on first demand: the ambient joins, beside every held
    /// document the root's member walk admits — the composition a run
    /// of the root walks, so the root's tables hold its own members and
    /// never another root's names.
    fn package_for(&mut self, root: Option<&Path>) -> PackageId {
        let key = root.map(Path::to_path_buf);
        if let Some(&package) = self.packages.get(&key) {
            return package;
        }
        let package = PackageId::new(self.next_package);
        self.next_package += 1;
        self.db.add_member_in(package, self.ambient);
        let held: Vec<(FileId, PathBuf)> = self
            .by_file
            .iter()
            .map(|(&file, held)| (file, held.clone()))
            .collect();
        for (file, held) in held {
            if let Some(root) = root
                && walked_member(root, &held)
            {
                self.db.add_member_in(package, file);
            }
        }
        self.packages.insert(key, package);
        package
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
    /// the run's question about the same bytes; the answer names the
    /// document the cap evicted to seat this one, when the table already
    /// held [`DOCS_CAP`] documents.
    pub(super) fn open(
        &mut self,
        path: &Path,
        uri: lsp::Url,
        text: &str,
    ) -> Result<Opened, QueryError> {
        if let Some(doc) = self.docs.get_mut(path) {
            let file = doc.file;
            // A reopen may ship a different URI spelling; answers echo
            // the newest one. The registration rides the eviction
            // order's back (the most recent registration evicts last).
            doc.uri = uri;
            self.open_order.retain(|held| held != path);
            self.open_order.push_back(path.to_owned());
            self.db.set_file_content(file, text)?;
            return Ok(None);
        }
        let mut evicted = None;
        if self.docs.len() >= DOCS_CAP
            && let Some(oldest) = self.open_order.front().cloned()
            && let Some(doc) = self.docs.get(&oldest)
        {
            // The oldest registration retires like a close does: the
            // content empties in place so the file stops contributing
            // declarations as a package member (the file id stays
            // registered for a later reopen). The emptying runs before
            // the table's rows leave, so a failed emptying returns with
            // the registration whole instead of half removed. The
            // answer names the URI, since the protocol layer holds the
            // document open until it drops its own entry.
            let file = doc.file;
            let uri = doc.uri.clone();
            self.db.set_file_content(file, "")?;
            self.open_order.pop_front();
            self.docs.remove(&oldest);
            self.by_file.remove(&file);
            self.token_cache.remove(&file);
            evicted = Some(uri);
        }
        let name = path.to_string_lossy();
        let package = self.package_for(path.parent());
        let file = if reads_as_script(path) {
            self.db.add_entry_file_in(package, name, text)
        } else {
            self.db.add_file_in(package, name, text)
        };
        // The document joins every minted root whose member walk admits
        // its path: the composition grain the enclosing roots' link
        // passes read (a nested member resolves in the enclosing root's
        // pass exactly as a run of the package composes it). Its own
        // root's registration above already seated it there; the join
        // is a no-op in that package.
        for (root, &held) in &self.packages {
            if let Some(root) = root.as_deref()
                && walked_member(root, path)
            {
                self.db.add_member_in(held, file);
            }
        }
        self.docs.insert(path.to_owned(), Doc { file, uri });
        self.by_file.insert(file, path.to_owned());
        self.open_order.push_back(path.to_owned());
        Ok(evicted)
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

    /// The document's diagnostics: the parse, resolve-and-link, check,
    /// affine, platform, pooled, and cancel placement classes out of the
    /// document's own root's linked package (the query values of the
    /// root's package id on a graphless session, the same resolution),
    /// each class's set
    /// filtered to this file's labels (a linked member's own labels
    /// answer no document and drop out), sorted by range.
    pub(super) fn diagnostics(&mut self, file: FileId) -> Result<Vec<lsp::Diagnostic>, QueryError> {
        let parse = self.db.get::<ParseFile>(file)?;
        let linking = self.linking(file)?;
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
        let mut out = Vec::new();
        // the reserved package's module vocabulary: a `@std/<module>`
        // import segment naming no public module refuses at the import (a
        // bare session builds no import surfaces, so the link pass cannot
        // report it)
        let module_refusals = parse
            .ast
            .as_deref()
            .filter(|_| linking.imports.is_empty())
            .map_or_else(Vec::new, |ast| {
                ds_stdlib::std_module_refusals(std::slice::from_ref(ast))
            });
        for diag in parse
            .diagnostics
            .iter()
            .chain(linking.resolved.diags.iter())
            .chain(linking.check_diags.iter())
            .chain(linking.linear.iter())
            .chain(linking.platform.iter())
            .chain(linking.pooled.iter())
            .chain(linking.cancel.iter())
            .chain(module_refusals.iter())
        {
            if let Some(mapped) = convert::diagnostic(db.files(), *encoding, &uri_of, diag, file) {
                out.push(mapped);
            }
        }
        out.sort_by_key(|diag| (diag.range.start.line, diag.range.start.character));
        Ok(out)
    }

    /// The linked package every feature answer reads: the held documents'
    /// derive-expanded trees with the embedder's import surfaces bound
    /// through the link pass, cached per package root at the engine
    /// revision — the session's trees and the provider's memoized graph
    /// are the only inputs, so a request alone never rebuilds one, and
    /// a session alternating folders answers each root from its held
    /// pass. A session over no import surfaces (a bare server, a
    /// manifest-free document) answers the query values' own package,
    /// never a second resolve.
    // a linked package is a single-threaded collection; the Arc is the
    // session cache's shared-handle shape
    #[allow(clippy::arc_with_non_send_sync)]
    pub(super) fn linking(&mut self, file: FileId) -> Result<Arc<Linking>, QueryError> {
        // the composition root: the manifest's directory when one stands
        // beside the document — the manifest lives beside it, so this is
        // the file's parent either way — the key the member walk below
        // shares
        let root = self
            .path(file)
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let package = self.package_for(root.as_deref());
        let revision = self.db.revision();
        if self.linking_rev != Some(revision) {
            self.linking_rev = Some(revision);
            self.linking_cache.clear();
            self.linking_order.clear();
        }
        if let Some(linking) = self.linking_cache.get(&root) {
            self.linking_order.retain(|held| held != &root);
            self.linking_order.push_back(root);
            return Ok(Arc::clone(linking));
        }
        let imports = self.import_graph(file)?;
        let linking = Arc::new(if imports.is_empty() {
            Linking {
                resolved: self.db.get::<ds_query::Resolve>(package)?,
                analyzed: self.db.get::<ds_query::Analyzed>(package)?.analyzed,
                check_diags: self.db.get::<CheckedPackage>(package)?.diags.to_vec(),
                linear: self.db.get::<PackageLinearity>(package)?.diags.clone(),
                platform: self.db.get::<PlatformCheck>(package)?.diags.clone(),
                pooled: self.db.get::<PooledCheck>(package)?.diags.clone(),
                cancel: self.db.get::<CancelCheck>(package)?.diags.clone(),
                effects: self.db.get::<PackageEffects>(package)?.effects.clone(),
                imports,
            }
        } else {
            self.link(package, imports)?
        });
        // The import graph's provider may register display files
        // mid-build — a real input change — so the fresh stamp absorbs
        // it and every entry built before the change leaves.
        let built = self.db.revision();
        if self.linking_rev != Some(built) {
            self.linking_rev = Some(built);
            self.linking_cache.clear();
            self.linking_order.clear();
        }
        if self.linking_cache.len() >= LINKING_ROOTS_CAP
            && let Some(oldest) = self.linking_order.pop_front()
        {
            self.linking_cache.remove(&oldest);
        }
        self.linking_order.push_back(root.clone());
        self.linking_cache.insert(root, Arc::clone(&linking));
        Ok(linking)
    }

    /// Runs the link pass and the whole check over the session's
    /// derive-expanded trees: one collection, one link pass, one
    /// resolution family, and one bidirectional run, the same order a run
    /// of the document's own graph takes.
    #[allow(clippy::arc_with_non_send_sync)]
    fn link(
        &mut self,
        package: PackageId,
        imports: ds_check::ImportGraph,
    ) -> Result<Linking, QueryError> {
        self.link_passes += 1;
        let expanded = self.db.get::<ds_query::Expanded>(package)?;
        let (package, resolutions, diags) =
            ds_check::resolve_package_linked(&expanded.asts, &imports);
        let uses = Arc::new(ds_check::UseIndex::build(&resolutions));
        let mut all = expanded.diags.to_vec();
        all.extend(diags);
        let resolved = ResolveOutput {
            package: Arc::new(package),
            resolutions: resolutions.into(),
            uses,
            diags: all.into(),
        };
        let analyzed = ds_check::analyze_resolved(
            self.db.files(),
            expanded.asts.clone(),
            Arc::clone(&resolved.package),
            Arc::clone(&resolved.resolutions),
            resolved.diags.to_vec(),
            Arc::new(imports.artifacts().clone()),
        );
        // The classes outside the resolve-and-check family answer the
        // linked resolution too: the effects pass reads the surfaces'
        // carried rows (an import-bound member's world row colors its
        // callers), so the platform and pooled classes see what a run
        // of the graph sees, and the affine pass walks the linked
        // bundle's own tables. The query values' own answers would be a
        // second resolution inside one publish.
        let effects = Arc::new(ds_check::effects::effects_of_resolved(
            &expanded.asts[..],
            &resolved.package,
            &resolved.resolutions,
            &analyzed.checked.hole_show_dispatches,
            self.db.declared_rows(),
            // the same ambient table the database was built from (the
            // query context's own read of it)
            ds_stdlib::world_caps(),
        ));
        Ok(Linking {
            linear: linked_linearity(&analyzed, self.db.files()).diags.into(),
            platform: ds_check::check_platform(&expanded.asts[..], &effects).into(),
            pooled: ds_check::check_pooled_bodies(&analyzed, self.db.declared_rows()).into(),
            cancel: ds_check::check_cancel_placement(&analyzed).into(),
            check_diags: analyzed.check_diags().to_vec(),
            resolved,
            analyzed,
            effects,
            imports,
        })
    }

    /// The import surfaces the document's own package graph binds: the
    /// provider answers the unit's whole graph over the session's trees
    /// (the ambient's first, its merged reading what the `@std` band
    /// keys), and the members' spans rebase into a display band that
    /// re-uses each member's file id across rebuilds. The unit's member
    /// set is the run's own composition read over the held documents:
    /// every open document below the root the walk admits, so a nested
    /// member resolves in the root's link pass exactly as a run of the
    /// package composes it. The trees read the root's own package id —
    /// another root's members sit in their own packages and join
    /// neither these trees nor the graph.
    fn import_graph(&mut self, file: FileId) -> Result<ds_check::ImportGraph, QueryError> {
        let Some(path) = self.path(file).map(Path::to_path_buf) else {
            return Ok(ds_check::ImportGraph::new());
        };
        let root = path.parent().map(Path::to_path_buf);
        let package = self.package_for(root.as_deref());
        let expanded = self.db.get::<ds_query::Expanded>(package)?;
        let mut asts: Vec<Arc<ds_parse::Ast>> = Vec::new();
        if let Some(ambient) = expanded.asts.iter().find(|ast| ast.file == self.ambient) {
            asts.push(Arc::clone(ambient));
        }
        let mut held: Vec<(FileId, &Path)> = self
            .by_file
            .iter()
            .map(|(&file, held)| (file, held.as_path()))
            .filter(|(_, held)| match root.as_deref() {
                Some(root) => walked_member(root, held),
                None => held.parent().is_none(),
            })
            .collect();
        held.sort_unstable_by_key(|(file, _)| file.as_u32());
        for (file, _) in held {
            if let Some(ast) = expanded.asts.iter().find(|ast| ast.file == file) {
                asts.push(Arc::clone(ast));
            }
        }
        let provider = Arc::clone(&self.imports);
        let mut sink = DisplaySink { db: &mut self.db };
        Ok(provider(&path, &asts, &mut sink).unwrap_or_default())
    }
}

/// The display-file sink the import surfaces' spans rebase into: each
/// linked member registers once under its display name, so a rebuilt
/// surface addresses the same file ids.
struct DisplaySink<'a> {
    db: &'a mut Db,
}

impl ds_diag::LinkFiles for DisplaySink<'_> {
    fn link_source(&mut self, display: &str, text: &str) -> FileId {
        self.db.display_file(display, text)
    }

    fn link_name(&self, file: FileId) -> &str {
        self.db.files().name(file)
    }
}

/// The affine pass over a linked bundle: the same walk the query value
/// runs, the bundle's own tables under it. The merged ambient's prefix
/// parks the way the query value parks it — the first tree being the
/// merged ambient — so the walk never repeats the ambient's own rows
/// over the served park.
fn linked_linearity(analyzed: &ds_check::Analyzed, files: &ds_diag::Files) -> ds_check::Linearity {
    let ambient_files = usize::from(analyzed.asts.first().is_some_and(|ast| {
        ast.file == FileId::new(0)
            && ds_stdlib::AmbientShape::of(files.source(ast.file))
                == Some(ds_stdlib::AmbientShape::Merged)
    }));
    if ambient_files > 0 {
        ds_check::linearity_check_served(
            &analyzed.asts,
            &analyzed.package,
            &analyzed.resolutions,
            &analyzed.decls,
            &analyzed.checked,
            ambient_files,
            ds_stdlib::ambient_linearity(),
        )
    } else {
        ds_check::linearity_check(
            &analyzed.asts,
            &analyzed.package,
            &analyzed.resolutions,
            &analyzed.decls,
            &analyzed.checked,
        )
    }
}

/// Whether one held document sits in the package root's member set: a
/// run composes every source below the root, so the session's
/// composition admits every held document below it — a nested member
/// resolves in the root's link pass exactly as a run of the package
/// composes it. The walk's own refusals keep holding: a dot-prefixed
/// name is tooling debris at every depth, and the root's `tests/`
/// directory holds the independent `ds test` entries, so neither joins
/// the member set.
fn walked_member(root: &Path, held: &Path) -> bool {
    let Ok(relative) = held.strip_prefix(root) else {
        return false;
    };
    let mut dot = false;
    let mut first = None;
    for component in relative.components() {
        if component.as_os_str().to_string_lossy().starts_with('.') {
            dot = true;
        }
        first = first.or(Some(component));
    }
    if dot {
        return false;
    }
    first.is_none_or(|component| component.as_os_str() != "tests")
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
