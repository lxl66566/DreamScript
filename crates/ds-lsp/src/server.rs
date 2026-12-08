//! The protocol layer: a thin translation between JSON-RPC and commands
//! for the engine's worker thread. The handler holds only the command
//! channel and the client handle (both `Send + Sync`); every engine
//! value stays on the worker.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use rustc_hash::{FxHashMap, FxHashSet};
use tokio::sync::{Mutex as AsyncMutex, oneshot};
use tower_lsp::{
    Client, LanguageServer, jsonrpc,
    lsp_types::{
        self as lsp, CompletionOptions, CompletionParams, CompletionResponse,
        DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
        DidSaveTextDocumentParams, DocumentFormattingParams, DocumentOnTypeFormattingOptions,
        DocumentOnTypeFormattingParams, DocumentSymbolParams, DocumentSymbolResponse,
        FoldingRangeParams, FoldingRangeProviderCapability, GotoDefinitionParams,
        GotoDefinitionResponse, Hover, HoverContents, HoverParams, HoverProviderCapability,
        InitializeParams, InitializeResult, InitializedParams, MarkupContent, MarkupKind, OneOf,
        PrepareRenameResponse, ReferenceParams, RenameOptions, RenameParams,
        SemanticTokensFullOptions, SemanticTokensLegend, SemanticTokensOptions,
        SemanticTokensParams, SemanticTokensResult, SemanticTokensServerCapabilities,
        ServerCapabilities, ServerInfo, SignatureHelp, SignatureHelpOptions, SignatureHelpParams,
        TextDocumentPositionParams, TextDocumentSyncCapability, TextDocumentSyncKind,
        TextDocumentSyncOptions, TextDocumentSyncSaveOptions, WorkDoneProgressOptions,
        WorkspaceEdit,
    },
};

use crate::{
    convert,
    worker::{RenameAnswer, Request, spawn_worker},
};

/// The trailing window coalescing rapid change and save notifications:
/// the memoized queries recompute at most once per window. Editor
/// typing bursts run far under it, so the publish lands one window
/// after the last notification.
const DEBOUNCE: Duration = Duration::from_millis(200);

/// One document's server-side state: the lock ordering concurrent
/// change notifications for the document, the publish gate with its
/// debounce generation, and the open that registered the entry.
#[derive(Default)]
struct DocState {
    /// Held across one document's change application, so concurrent
    /// didChange notifications apply their edits in arrival order, and
    /// across a close, so an edit lands either ahead of the installed
    /// clear or not at all.
    changes: AsyncMutex<()>,
    /// The publish gate plus the debounce generation counting every
    /// scheduled publish: only the newest schedule survives its window.
    publish: AsyncMutex<Publish>,
    /// The order stamp of the newest open that registered this entry: a
    /// close evicts the entry only while no later open claimed it.
    opened: AtomicU64,
}

/// The publish gate of one document: the last version tag shipped to
/// the client (a publish tagged older than it drops, so the client's
/// markers stay monotonic), the newest version tag the document
/// reported (a republish carries it: the diagnostics pull the current
/// text, and the protocol's version field names the text they describe),
/// and the debounce generation. Version tags are positions on the
/// protocol's i32 ring, so "newer" and "older" read the ring's forward
/// distance, never the flat order. An open re-anchors both tags: the
/// numbering its notification names starts fresh.
#[derive(Default)]
struct Publish {
    last: Option<i32>,
    reported: Option<i32>,
    generation: u64,
}

impl Publish {
    /// Notes one publish request's version tag: the newest tag the
    /// document reported wins (the ring's forward distance reading, so a
    /// counter that wrapped past i32::MAX still moves forward), and an
    /// untagged request (a save, a close) names no version and keeps the
    /// held one.
    fn note_reported(&mut self, version: Option<i32>) {
        if let Some(version) = version {
            self.reported = Some(self.reported.map_or(version, |held| {
                if newer(held, version) { version } else { held }
            }));
        }
    }
}

/// The language server: one command channel into the engine's worker
/// thread plus the client handle.
pub(crate) struct Backend {
    client: Client,
    tx: mpsc::Sender<Request>,
    /// The per-document state of the open documents alone: the open
    /// registers an entry, a close evicts it once its own publish has
    /// answered and ended the document's scheduled timers, and a
    /// change or save for a document nobody opened finds none (so a
    /// client racing its own close grows nothing). The open/close
    /// republish walks this table.
    docs: Mutex<FxHashMap<lsp::Url, Arc<DocState>>>,
    /// The documents the session's document cap dropped while the client
    /// still holds them open: the next change for one is refused by name
    /// instead of folding into silence, and the entry leaves with that
    /// refusal, with the document's close, or with its reopen.
    retired: Mutex<FxHashSet<lsp::Url>>,
    /// Orders the open and close transitions: each notification stamps
    /// itself before its worker command goes out (the worker's FIFO
    /// applies them in the same order), so the table lets the later
    /// notification own the entry however the handlers interleave.
    next_stamp: AtomicU64,
}

impl Backend {
    /// Builds the handler behind a freshly spawned engine worker, the
    /// embedder's linked-surface provider riding the worker's session.
    pub(crate) fn spawn(client: Client, providers: crate::Providers) -> Self {
        Self {
            client,
            tx: spawn_worker(providers),
            docs: Mutex::new(FxHashMap::default()),
            retired: Mutex::new(FxHashSet::default()),
            next_stamp: AtomicU64::new(0),
        }
    }

    /// The document's state entry, when the document is open.
    fn state(&self, uri: &lsp::Url) -> Option<Arc<DocState>> {
        self.docs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(uri)
            .cloned()
    }

    /// The next open or close transition's order stamp.
    fn stamp(&self) -> u64 {
        self.next_stamp.fetch_add(1, Ordering::Relaxed)
    }

    /// Registers the open document's entry before its worker command goes
    /// out, so a close racing the open always finds the entry to evict;
    /// the stamp keeps a close stamped ahead of this open from evicting
    /// it. A held entry keeps its locks and timers (a duplicate open
    /// reuses them); the version anchor re-anchors at the open's own
    /// publish.
    fn register(&self, uri: &lsp::Url, stamp: u64) {
        self.retired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(uri);
        let mut docs = self.docs.lock().unwrap_or_else(PoisonError::into_inner);
        docs.entry(uri.clone())
            .or_default()
            .opened
            .store(stamp, Ordering::Relaxed);
    }

    /// Runs the close path for the document the session's document cap
    /// evicted to seat a registration: its entry publishes the empty set
    /// (clearing the client's markers and ending the document's scheduled
    /// timers) and then leaves the table, while the caller's republish
    /// fanout covers the documents still open. The retirement holds the
    /// document's change section for its whole run, the ordering a
    /// close's eviction takes: an edit already past its re-check
    /// completes before the eviction lands, and an edit queued behind
    /// the retirement re-checks the table and finds the entry gone.
    /// The eviction stays recorded, so the next change shipped for the
    /// URI is refused by name.
    async fn retire(&self, uri: &lsp::Url, stamp: u64) {
        let state = self.state(uri);
        let changes = match &state {
            Some(state) => Some(state.changes.lock().await),
            None => None,
        };
        self.publish_now(uri, None).await;
        self.evict(uri, stamp);
        self.retired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(uri.clone());
        drop(changes);
    }

    /// Refuses a change the client shipped for a document the session's
    /// cap evicted: one warning naming the document, then the URI is
    /// forgotten, so a client that keeps typing against the dropped copy
    /// is told once instead of every keystroke.
    async fn refuse_retired(&self, uri: &lsp::Url) {
        let retired = self
            .retired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(uri);
        if retired {
            self.client
                .show_message(lsp::MessageType::WARNING, retired_refusal(uri))
                .await;
        }
    }

    /// Sends one command to the worker and awaits its reply. The worker
    /// outlives every single command (only `shutdown` ends it), so a
    /// dropped channel is a server bug, not a client-visible state.
    async fn call<T, F>(&self, make: F) -> jsonrpc::Result<T>
    where
        T: Send + 'static,
        F: FnOnce(oneshot::Sender<Result<T, String>>) -> Request,
    {
        call_tx(&self.tx, make).await
    }

    /// The decoded on-disk path of one document URI: this server syncs
    /// `file://` documents only, so anything else is logged and ignored.
    /// The exact `PathBuf` (never a lossy string) keys the document
    /// table, so paths that are not valid UTF-8 keep round-tripping.
    fn path_of(uri: &lsp::Url) -> Option<PathBuf> {
        uri.to_file_path().ok()
    }

    /// Logs a rejected or unopenable document and returns.
    async fn reject(&self, what: &str, uri: &lsp::Url) {
        self.client
            .log_message(
                lsp::MessageType::WARNING,
                format!("{what} refused: {uri} is not an open file:// document"),
            )
            .await;
    }

    /// Publishes the document's diagnostics now, superseding any
    /// scheduled publish (the generation bump retires its timer). A
    /// close and the cap's retirement ride this path: both are
    /// once-per-event notifications, and both clear.
    async fn publish_now(&self, uri: &lsp::Url, version: Option<i32>) {
        let Some(state) = self.state(uri) else {
            return;
        };
        let mut gate = state.publish.lock().await;
        gate.generation += 1;
        gate.note_reported(version);
        ship(&self.client, &self.tx, &mut gate, uri, version).await;
    }

    /// Publishes the opened document's diagnostics through a
    /// re-anchored gate. An open states the client's content and
    /// version numbering afresh, so the reset and the publish hold one
    /// gate lock and no behind-tag can slip between them: a duplicate
    /// open on a held entry whose new numbering starts behind the last
    /// shipped tag would otherwise drop every publish for the document
    /// until the client's versions climbed past the stale tag (the
    /// gate drops the behind-tags, the reported one never lowers).
    /// The entry itself — its locks, its in-flight debounce timers —
    /// is reused as before, and the generation stays monotonic so the
    /// bump retires exactly those timers.
    async fn publish_open(&self, uri: &lsp::Url, version: Option<i32>) {
        let Some(state) = self.state(uri) else {
            return;
        };
        let mut gate = state.publish.lock().await;
        gate.generation += 1;
        gate.last = None;
        gate.reported = None;
        gate.note_reported(version);
        ship(&self.client, &self.tx, &mut gate, uri, version).await;
    }

    /// Republishes the diagnostics of every open document but `skip`: each
    /// root's open documents are one package namespace, so an open or a
    /// close moves the verdicts of the same root's documents still open (a
    /// name two of them declare reports in both) and a marker must not
    /// outlive the event that caused it; the other roots' documents
    /// re-ship their unchanged verdicts. Each publish rides its own gate at the newest
    /// version the document reported — the diagnostics pull the current
    /// text, which that tag names, so a change still inside its debounce
    /// window is not re-tagged with the last version shipped — and the
    /// generation bump ends a scheduled publish the same text would
    /// re-ship.
    async fn republish_open(&self, skip: &lsp::Url) {
        let open: Vec<(lsp::Url, Arc<DocState>)> = {
            let docs = self.docs.lock().unwrap_or_else(PoisonError::into_inner);
            docs.iter()
                .filter(|(uri, _)| *uri != skip)
                .map(|(uri, state)| (uri.clone(), Arc::clone(state)))
                .collect()
        };
        for (uri, state) in open {
            let mut gate = state.publish.lock().await;
            gate.generation += 1;
            let version = gate.reported;
            ship(&self.client, &self.tx, &mut gate, &uri, version).await;
        }
    }

    /// Schedules the document's diagnostics publish at the trailing
    /// edge of the debounce window: every change or save notification
    /// bumps the generation, so only the newest notification's timer
    /// fires and a typing burst pulls the memoized queries once. The
    /// edits themselves already applied — notifications defer the
    /// diagnostics pull alone — so a request arriving mid-window
    /// answers the client's current text.
    async fn schedule_publish(&self, uri: &lsp::Url, version: Option<i32>) {
        let Some(state) = self.state(uri) else {
            return;
        };
        let generation = {
            let mut gate = state.publish.lock().await;
            gate.generation += 1;
            gate.note_reported(version);
            gate.generation
        };
        self.spawn_publish(state, uri.clone(), generation, version);
    }

    /// Schedules the debounced republish of every open document but the
    /// changed one: an edit moves the shared namespace's verdicts exactly
    /// as an open or a close does — a duplicate the edit retires is one
    /// the other document still reports — so the other documents' markers
    /// re-clear through the same debounce window, each through its own
    /// gate at its newest reported version. The window keeps a typing
    /// burst at one fanout, and a timer a later open or close outranks
    /// dies on the generation the way every schedule does.
    async fn schedule_republish(&self, changed: &lsp::Url) {
        let open: Vec<(lsp::Url, Arc<DocState>)> = {
            let docs = self.docs.lock().unwrap_or_else(PoisonError::into_inner);
            docs.iter()
                .filter(|(uri, _)| *uri != changed)
                .map(|(uri, state)| (uri.clone(), Arc::clone(state)))
                .collect()
        };
        for (uri, state) in open {
            let (generation, version) = {
                let mut gate = state.publish.lock().await;
                gate.generation += 1;
                (gate.generation, gate.reported)
            };
            self.spawn_publish(state, uri, generation, version);
        }
    }

    /// Arms one debounced publish for a document whose gate already took
    /// its stamp: only the newest schedule fires, and it ships the
    /// version its own notification carried.
    fn spawn_publish(
        &self,
        state: Arc<DocState>,
        uri: lsp::Url,
        generation: u64,
        version: Option<i32>,
    ) {
        let client = self.client.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(DEBOUNCE).await;
            let mut gate = state.publish.lock().await;
            // A newer notification rescheduled this document's publish.
            if gate.generation != generation {
                return;
            }
            ship(&client, &tx, &mut gate, &uri, version).await;
        });
    }

    /// Drops the document's state entry: the table is the open document
    /// set, so a closed entry never stays behind. An in-flight change or
    /// publish section cannot be waited out (nothing would retry the
    /// drop) and need not be: both hold `Arc` clones that outlive the
    /// map's row, and the close's own publish already bumped the gate
    /// past every scheduled timer. `stamp` is the close's order stamp: a
    /// later open's entry stays, since its stamp runs ahead of it.
    fn evict(&self, uri: &lsp::Url, stamp: u64) {
        let mut docs = self.docs.lock().unwrap_or_else(PoisonError::into_inner);
        if docs
            .get(uri)
            .is_some_and(|state| state.opened.load(Ordering::Relaxed) <= stamp)
        {
            docs.remove(uri);
        }
    }
}

/// Sends one command to the worker and awaits its reply. The worker
/// outlives every single command (only `shutdown` ends it), so a
/// dropped channel is a server bug, not a client-visible state.
async fn call_tx<T, F>(tx: &mpsc::Sender<Request>, make: F) -> jsonrpc::Result<T>
where
    T: Send + 'static,
    F: FnOnce(oneshot::Sender<Result<T, String>>) -> Request,
{
    let (reply, rx) = oneshot::channel();
    tx.send(make(reply))
        .map_err(|_| internal("the engine worker stopped"))?;
    match rx.await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(message)) => Err(internal(&message)),
        Err(_) => Err(internal("the engine worker dropped a reply")),
    }
}

/// Pulls the document's diagnostics from the worker and publishes them
/// (publishing an empty set clears the client's old markers, which is
/// also the close story) through the held gate: a publish tagged older
/// than the last shipped one is dropped (the worker's FIFO keeps the
/// diagnostic content right; the gate keeps the client's markers
/// monotonic).
async fn ship(
    client: &Client,
    tx: &mpsc::Sender<Request>,
    gate: &mut Publish,
    uri: &lsp::Url,
    version: Option<i32>,
) {
    let Some(path) = Backend::path_of(uri) else {
        client
            .log_message(
                lsp::MessageType::WARNING,
                format!("publishing refused: {uri} is not an open file:// document"),
            )
            .await;
        return;
    };
    if !publishable(gate.last, version) {
        return;
    }
    match call_tx(tx, |reply| Request::Diagnostics { path, reply }).await {
        Ok(diags) => {
            client
                .publish_diagnostics(uri.clone(), diags, version)
                .await;
            // A close's untagged publish resets the gate, so a reopen's
            // version numbering starts fresh.
            gate.last = version;
        },
        Err(error) => {
            client
                .log_message(
                    lsp::MessageType::ERROR,
                    format!("diagnostics failed: {error}"),
                )
                .await;
        },
    }
}

/// The refusal one change for a document the session's document cap
/// evicted carries: it names the document, so the user knows which copy
/// the server dropped and how to seat it again.
fn retired_refusal(uri: &lsp::Url) -> String {
    format!(
        "the change was refused: {uri} was retired when the session met its document cap; reopen \
         the file to keep editing"
    )
}

/// Whether one publish may go out given the document's last published
/// version: a version-tagged publish at or after the last shipped one
/// goes out while an older tag is dropped, and an untagged publish (the
/// close's clear, a save's refresh) always goes out.
fn publishable(last: Option<i32>, version: Option<i32>) -> bool {
    match (last, version) {
        (Some(last), Some(version)) => at_or_newer(last, version),
        _ => true,
    }
}

/// Whether `version` is strictly newer than `held` on the protocol's
/// version ring: the spec lets a document's counter wrap past `i32::MAX`,
/// so the answer is the forward distance (the wrapping subtraction's
/// sign), never the flat order. A tag exactly half the ring away reads
/// as not newer — the one position the ring cannot order.
fn newer(held: i32, version: i32) -> bool {
    version.wrapping_sub(held) > 0
}

/// Whether `version` is `last` itself or newer on the protocol's version
/// ring: the ring's "at or after", the comparison the gate drops older
/// tags by.
fn at_or_newer(last: i32, version: i32) -> bool {
    version.wrapping_sub(last) >= 0
}

/// A JSON-RPC internal error carrying `message` (the stock constructor
/// would report only the generic description).
fn internal(message: &str) -> jsonrpc::Error {
    let mut error = jsonrpc::Error::internal_error();
    error.message = message.to_owned().into();
    error
}

#[tower_lsp::async_trait]
impl LanguageServer for Backend {
    async fn initialize(&self, params: InitializeParams) -> jsonrpc::Result<InitializeResult> {
        // The position encoding negotiates per the spec: the house spans
        // are byte offsets, so UTF-8 is the native pick when the client
        // offers it, UTF-16 the next (the protocol's own default), and
        // UTF-32 the last. Nothing offered keeps the default — and the
        // negotiated unit retunes the worker before any document opens.
        let offered = params
            .capabilities
            .general
            .and_then(|general| general.position_encodings)
            .unwrap_or_default();
        let encoding = [
            convert::Encoding::Utf8,
            convert::Encoding::Utf16,
            convert::Encoding::Utf32,
        ]
        .into_iter()
        .find(|encoding| {
            offered
                .iter()
                .any(|kind| convert::Encoding::from_lsp(kind) == Some(*encoding))
        })
        .unwrap_or_default();
        self.call(|reply| Request::Negotiate { encoding, reply })
            .await?;
        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                position_encoding: Some(encoding.to_lsp()),
                // Incremental sync: a change notification's ranged edits
                // splice into the held document, a rangeless change
                // replaces it whole, and save notifications ride the
                // debounced publish.
                text_document_sync: Some(TextDocumentSyncCapability::Options(
                    TextDocumentSyncOptions {
                        open_close: Some(true),
                        change: Some(TextDocumentSyncKind::INCREMENTAL),
                        save: Some(TextDocumentSyncSaveOptions::Supported(true)),
                        ..TextDocumentSyncOptions::default()
                    },
                )),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                definition_provider: Some(OneOf::Left(true)),
                references_provider: Some(OneOf::Left(true)),
                // Prepare-rename first: the client learns the refusals
                // (an extern name, a member, the ambient) before it
                // sends the rename.
                rename_provider: Some(OneOf::Right(RenameOptions {
                    prepare_provider: Some(true),
                    work_done_progress_options: WorkDoneProgressOptions::default(),
                })),
                // The dot triggers the member surface; every other
                // request rides the client's own word-typing trigger.
                completion_provider: Some(CompletionOptions {
                    trigger_characters: Some(vec![".".to_owned()]),
                    ..CompletionOptions::default()
                }),
                // An argument's opening paren and each comma re-show the
                // call's face: the signature moves as the cursor moves.
                signature_help_provider: Some(SignatureHelpOptions {
                    trigger_characters: Some(vec!["(".to_owned(), ",".to_owned()]),
                    retrigger_characters: Some(vec![",".to_owned()]),
                    work_done_progress_options: WorkDoneProgressOptions::default(),
                }),
                document_symbol_provider: Some(OneOf::Left(true)),
                // Whole lines only: the server answers the line span each
                // body, member list, and separator section covers.
                folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true)),
                document_formatting_provider: Some(OneOf::Left(true)),
                // A newline inside a body formats the enclosing
                // declaration; a `}` formats the declaration it closed.
                document_on_type_formatting_provider: Some(DocumentOnTypeFormattingOptions {
                    first_trigger_character: "\n".to_owned(),
                    more_trigger_character: Some(vec!["}".to_owned()]),
                }),
                // Whole-document tokens only: no delta, no range this
                // slice (memoization is the latency story).
                semantic_tokens_provider: Some(
                    SemanticTokensServerCapabilities::SemanticTokensOptions(
                        SemanticTokensOptions {
                            legend: SemanticTokensLegend {
                                token_types: crate::tokens::legend(),
                                token_modifiers: crate::tokens::modifier_legend(),
                            },
                            range: Some(false),
                            full: Some(SemanticTokensFullOptions::Bool(true)),
                            work_done_progress_options: WorkDoneProgressOptions::default(),
                        },
                    ),
                ),
                ..ServerCapabilities::default()
            },
            server_info: Some(ServerInfo {
                name: "ds".to_owned(),
                version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            }),
        })
    }

    async fn initialized(&self, _params: InitializedParams) {}

    async fn shutdown(&self) -> jsonrpc::Result<()> {
        self.call(|reply| Request::Shutdown { reply }).await
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let doc = params.text_document;
        let Some(path) = Self::path_of(&doc.uri) else {
            self.reject("opening", &doc.uri).await;
            return;
        };
        let uri = doc.uri.clone();
        // The entry registers before the worker command goes out: a close
        // racing this open then always finds it to evict, and its stamp
        // keeps a close stamped earlier from evicting it.
        let stamp = self.stamp();
        self.register(&doc.uri, stamp);
        let opened = self.call(move |reply| Request::Open {
            path,
            uri,
            text: doc.text,
            reply,
        });
        let Ok(opened) = opened.await else {
            self.evict(&doc.uri, stamp);
            return;
        };
        // The session seats this registration by evicting its oldest
        // document: that document's entry leaves the client's face too,
        // before the republish below covers what stays open.
        if let Some(evicted) = opened {
            self.retire(&evicted, stamp).await;
        }
        // The document is open from here on: its entry is what a change
        // or save finds, and what the next open or close republishes.
        self.publish_open(&doc.uri, Some(doc.version)).await;
        self.republish_open(&doc.uri).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let doc = params.text_document;
        let Some(path) = Self::path_of(&doc.uri) else {
            self.reject("changing", &doc.uri).await;
            return;
        };
        if params.content_changes.is_empty() {
            return;
        }
        let uri = doc.uri.clone();
        // The change lock keeps concurrent notifications for one
        // document in arrival order, so a client's ordered edits apply
        // in order. A document with no entry is not open, and the check
        // runs again behind the lock: a close holds the lock across its
        // eviction, so an edit queued behind one lands no content in the
        // closed file. The session's document cap evicts a document the
        // same way, and an edit for one of those is refused by name: it
        // would splice against a text the worker does not hold.
        let Some(state) = self.state(&uri) else {
            self.refuse_retired(&uri).await;
            return;
        };
        let changes = state.changes.lock().await;
        if self.state(&uri).is_none() {
            return;
        }
        let edited = self.call(move |reply| Request::Edit {
            path,
            changes: params.content_changes,
            reply,
        });
        // A refused change is the client's own claim about the shared
        // document gone wrong (a range past the text it believes we
        // hold); silence would leave the copies desynced behind the
        // user's back, so the refusal surfaces on the client's face.
        if let Err(error) = edited.await {
            self.client
                .show_message(
                    lsp::MessageType::ERROR,
                    format!("the change was refused: {error}"),
                )
                .await;
        }
        drop(changes);
        self.schedule_publish(&uri, Some(doc.version)).await;
        // The edit moved the shared namespace's verdicts: the documents
        // still open re-clear through the same debounce window.
        self.schedule_republish(&uri).await;
    }

    async fn did_save(&self, params: DidSaveTextDocumentParams) {
        let uri = params.text_document.uri;
        if Self::path_of(&uri).is_none() {
            self.reject("saving", &uri).await;
            return;
        }
        // The synced content is already current (this server owns the
        // incremental splices, so a client shipping text anyway is
        // ignored): a save asks for one fresh diagnostics publish.
        self.schedule_publish(&uri, None).await;
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri;
        let Some(path) = Self::path_of(&uri) else {
            self.reject("closing", &uri).await;
            return;
        };
        let stamp = self.stamp();
        // A close states the client is done with the document, so a
        // retirement it never heard of stays unspoken.
        self.retired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&uri);
        // The change lock orders the close against an in-flight edit: the
        // edit applies before the content empties, and an edit queued
        // behind the close re-checks the table and finds the entry gone.
        let state = self.state(&uri);
        let changes = match &state {
            Some(state) => Some(state.changes.lock().await),
            None => None,
        };
        // The content empties in place; the file id stays for a reopen.
        let closed = self.call(move |reply| Request::Set {
            path,
            text: String::new(),
            reply,
        });
        let emptied = closed.await.is_ok();
        if emptied {
            // The clear publishes through the entry's own gate — retiring
            // every scheduled timer for the document — and then the entry
            // leaves the table.
            self.publish_now(&uri, None).await;
            self.evict(&uri, stamp);
        }
        drop(changes);
        if emptied {
            // The documents still open republish, since the closed
            // document's names leave the shared namespace.
            self.republish_open(&uri).await;
        }
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> jsonrpc::Result<Option<GotoDefinitionResponse>> {
        let doc = params.text_document_position_params.text_document;
        let pos = params.text_document_position_params.position;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        let locations = self
            .call(move |reply| Request::Definition {
                path,
                line: pos.line,
                character: pos.character,
                reply,
            })
            .await?;
        Ok(Some(GotoDefinitionResponse::Array(locations)))
    }

    async fn hover(&self, params: HoverParams) -> jsonrpc::Result<Option<Hover>> {
        let doc = params.text_document_position_params.text_document;
        let pos = params.text_document_position_params.position;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        let answer = self
            .call(move |reply| Request::Hover {
                path,
                line: pos.line,
                character: pos.character,
                reply,
            })
            .await?;
        Ok(answer.map(|hover| Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: hover.contents,
            }),
            range: Some(hover.range),
        }))
    }

    async fn completion(
        &self,
        params: CompletionParams,
    ) -> jsonrpc::Result<Option<CompletionResponse>> {
        let doc = params.text_document_position.text_document;
        let pos = params.text_document_position.position;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        let items = self
            .call(move |reply| Request::Completion {
                path,
                line: pos.line,
                character: pos.character,
                reply,
            })
            .await?;
        Ok(Some(CompletionResponse::Array(items)))
    }

    async fn signature_help(
        &self,
        params: SignatureHelpParams,
    ) -> jsonrpc::Result<Option<SignatureHelp>> {
        let doc = params.text_document_position_params.text_document;
        let pos = params.text_document_position_params.position;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        self.call(move |reply| Request::SignatureHelp {
            path,
            line: pos.line,
            character: pos.character,
            reply,
        })
        .await
    }

    async fn references(
        &self,
        params: ReferenceParams,
    ) -> jsonrpc::Result<Option<Vec<lsp::Location>>> {
        let doc = params.text_document_position.text_document;
        let pos = params.text_document_position.position;
        let include_declaration = params.context.include_declaration;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        let locations = self
            .call(move |reply| Request::References {
                path,
                line: pos.line,
                character: pos.character,
                include_declaration,
                reply,
            })
            .await?;
        Ok(Some(locations))
    }

    async fn prepare_rename(
        &self,
        params: TextDocumentPositionParams,
    ) -> jsonrpc::Result<Option<PrepareRenameResponse>> {
        let doc = params.text_document;
        let pos = params.position;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        match self
            .call(move |reply| Request::PrepareRename {
                path,
                line: pos.line,
                character: pos.character,
                reply,
            })
            .await?
        {
            RenameAnswer::Prepare(range, placeholder) => {
                Ok(Some(PrepareRenameResponse::RangeWithPlaceholder {
                    range,
                    placeholder,
                }))
            },
            RenameAnswer::Refused(message) => Err(jsonrpc::Error::invalid_params(message)),
            // Rename answers an edit; prepare never does.
            RenameAnswer::Edit(_) => unreachable!("prepare-rename never answers an edit"),
        }
    }

    async fn rename(&self, params: RenameParams) -> jsonrpc::Result<Option<WorkspaceEdit>> {
        let doc = params.text_document_position.text_document;
        let pos = params.text_document_position.position;
        let new_name = params.new_name;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        match self
            .call(move |reply| Request::Rename {
                path,
                line: pos.line,
                character: pos.character,
                new_name,
                reply,
            })
            .await?
        {
            RenameAnswer::Edit(edit) => Ok(Some(edit)),
            RenameAnswer::Refused(message) => Err(jsonrpc::Error::invalid_params(message)),
            // Prepare answers a range; rename never does.
            RenameAnswer::Prepare(..) => unreachable!("rename never answers a prepare range"),
        }
    }

    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> jsonrpc::Result<Option<DocumentSymbolResponse>> {
        let doc = params.text_document;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        let symbols = self
            .call(move |reply| Request::Symbols { path, reply })
            .await?;
        Ok((!symbols.is_empty()).then_some(DocumentSymbolResponse::Nested(symbols)))
    }

    async fn folding_range(
        &self,
        params: FoldingRangeParams,
    ) -> jsonrpc::Result<Option<Vec<lsp::FoldingRange>>> {
        let doc = params.text_document;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        let ranges = self
            .call(move |reply| Request::Folding { path, reply })
            .await?;
        Ok(Some(ranges))
    }

    async fn formatting(
        &self,
        params: DocumentFormattingParams,
    ) -> jsonrpc::Result<Option<Vec<lsp::TextEdit>>> {
        let doc = params.text_document;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        self.call(move |reply| Request::Format { path, reply })
            .await
    }

    /// The format options ride through unaccepted: `ds-fmt` is
    /// zero-option, so the client's tab size and insert-spaces never
    /// change the canonical form.
    async fn on_type_formatting(
        &self,
        params: DocumentOnTypeFormattingParams,
    ) -> jsonrpc::Result<Option<Vec<lsp::TextEdit>>> {
        let doc = params.text_document_position.text_document;
        let pos = params.text_document_position.position;
        let ch = params.ch;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        self.call(move |reply| Request::OnTypeFormat {
            path,
            line: pos.line,
            character: pos.character,
            ch,
            reply,
        })
        .await
    }

    async fn semantic_tokens_full(
        &self,
        params: SemanticTokensParams,
    ) -> jsonrpc::Result<Option<SemanticTokensResult>> {
        let doc = params.text_document;
        let Some(path) = Self::path_of(&doc.uri) else {
            return Ok(None);
        };
        let data = self
            .call(move |reply| Request::Tokens { path, reply })
            .await?;
        Ok(Some(SemanticTokensResult::Tokens(lsp::SemanticTokens {
            result_id: None,
            data,
        })))
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::PoisonError, time::Duration};

    use futures::StreamExt;
    use tower_lsp::{
        LanguageServer, LspService,
        lsp_types::{
            self as lsp, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
            DidOpenTextDocumentParams, DidSaveTextDocumentParams, TextDocumentContentChangeEvent,
            TextDocumentIdentifier, TextDocumentItem, VersionedTextDocumentIdentifier,
        },
    };

    use super::{Backend, DEBOUNCE, Publish, publishable, retired_refusal};
    use crate::{Providers, session::DOCS_CAP};

    /// The version gate drops only older-tagged publishes; a close's
    /// untagged publish always clears.
    #[test]
    fn the_publish_gate_drops_older_versions_only() {
        assert!(!publishable(Some(3), Some(2)), "an older tag is dropped");
        assert!(publishable(Some(3), Some(3)), "an equal tag goes out");
        assert!(publishable(Some(3), Some(4)), "a newer tag goes out");
        assert!(publishable(Some(3), None), "a close always clears");
        assert!(publishable(None, Some(1)), "a first publish goes out");
    }

    /// The reported version only moves forward: an untagged request (a
    /// save, a close) keeps it, and a stale tag never lowers it — the
    /// republish a later open or close rides would be dropped by the
    /// gate if it did.
    #[test]
    fn the_reported_version_only_moves_forward() {
        let mut gate = Publish::default();
        gate.note_reported(None);
        assert_eq!(gate.reported, None);
        gate.note_reported(Some(2));
        assert_eq!(gate.reported, Some(2));
        gate.note_reported(None);
        assert_eq!(gate.reported, Some(2));
        gate.note_reported(Some(1));
        assert_eq!(gate.reported, Some(2), "a stale tag never lowers it");
        gate.note_reported(Some(3));
        assert_eq!(gate.reported, Some(3));
    }

    /// The version ring reads across the wrap: the spec lets a document's
    /// counter wrap past i32::MAX, so a tag past the wrap is newer than
    /// one just under it — neither the gate nor the reported tag may
    /// freeze on the flat order's comparison, or every change after the
    /// wrap would read as stale for the document's whole session.
    #[test]
    fn the_version_ring_reads_across_the_wrap() {
        assert!(
            publishable(Some(i32::MAX), Some(i32::MIN)),
            "the wrapped tag ships past the last pre-wrap one"
        );
        assert!(
            !publishable(Some(i32::MIN), Some(i32::MAX)),
            "the pre-wrap tag is stale across the wrap"
        );
        let mut gate = Publish::default();
        gate.note_reported(Some(i32::MAX - 1));
        gate.note_reported(Some(i32::MAX));
        assert_eq!(gate.reported, Some(i32::MAX));
        gate.note_reported(Some(i32::MIN));
        assert_eq!(
            gate.reported,
            Some(i32::MIN),
            "the wrapped tag moves the reported one forward"
        );
        gate.note_reported(Some(i32::MAX));
        assert_eq!(
            gate.reported,
            Some(i32::MIN),
            "the pre-wrap tag never lowers the reported one across the wrap"
        );
    }

    /// One file:// URI under the system temp dir: the server syncs
    /// file:// documents only, and `Url::from_file_path`'s spelling is
    /// the exact key the table holds.
    fn document_uri(stem: &str) -> tower_lsp::lsp_types::Url {
        let path = std::env::temp_dir().join(format!("{stem}-{}.ds", std::process::id()));
        tower_lsp::lsp_types::Url::from_file_path(path).expect("the temp path carries a file URI")
    }

    /// The client socket drained into a discard task: the socket's
    /// queue holds one message, so an undrained publish parks the
    /// next one.
    fn drain(socket: tower_lsp::ClientSocket) {
        let (mut publishes, _answers) = socket.split();
        tokio::spawn(async move { while publishes.next().await.is_some() {} });
    }

    /// Seats one registration on the client face and in the worker's
    /// session directly: a fill that shipped the cap's worth of
    /// notifications would pay a full publish fanout over the growing
    /// document set per seat.
    async fn seat(backend: &Backend, uri: lsp::Url, text: String) {
        let path = Backend::path_of(&uri).expect("the staged path decodes");
        let registered = uri.clone();
        backend
            .call(move |reply| crate::worker::Request::Open {
                path,
                uri,
                text,
                reply,
            })
            .await
            .expect("the session seats the registration");
        backend.register(&registered, backend.stamp());
    }

    fn did_open(uri: tower_lsp::lsp_types::Url, text: &str) -> DidOpenTextDocumentParams {
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri,
                language_id: "dreamscript".to_owned(),
                version: 1,
                text: text.to_owned(),
            },
        }
    }

    fn did_close(uri: tower_lsp::lsp_types::Url) -> DidCloseTextDocumentParams {
        DidCloseTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
        }
    }

    /// The table's entry count.
    fn held(backend: &Backend) -> usize {
        backend
            .docs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// A close leaves the table: the entry serves no message after its
    /// own clear published, the reopen re-inserts and publishes through
    /// a fresh gate, and the retired timer of an earlier change leaves
    /// the table empty too.
    #[tokio::test]
    async fn a_closed_document_leaves_the_state_table() {
        let (service, socket) = LspService::new(|client| Backend::spawn(client, Providers::none()));
        drain(socket);
        let backend = service.inner();
        {
            let uri = document_uri("ds_lsp_evict");
            backend
                .did_open(did_open(uri.clone(), "const msg: string = \"hi\"\n"))
                .await;
            assert_eq!(held(backend), 1, "the open holds its entry");

            // A change schedules a timer the close must retire.
            backend
                .did_change(DidChangeTextDocumentParams {
                    text_document: VersionedTextDocumentIdentifier {
                        uri: uri.clone(),
                        version: 2,
                    },
                    content_changes: vec![TextDocumentContentChangeEvent {
                        range: None,
                        range_length: None,
                        text: "const msg: string = \"no\"\n".to_owned(),
                    }],
                })
                .await;
            backend.did_close(did_close(uri.clone())).await;
            assert_eq!(held(backend), 0, "the close evicts despite the timer");

            // The timer's window passes: nothing resurrects the entry.
            tokio::time::sleep(DEBOUNCE + Duration::from_millis(100)).await;
            assert_eq!(held(backend), 0, "the retired timer re-inserts nothing");

            // A reopen re-inserts trivially and publishes again.
            backend
                .did_open(did_open(uri, "const msg: string = \"hi\"\n"))
                .await;
            assert_eq!(held(backend), 1, "the reopen holds a fresh entry");
        }
    }

    /// An in-flight change section holds no entry back: the eviction
    /// retires the row without waiting the section out (the section's
    /// `Arc` clone keeps the locks alive), so a close racing an edit
    /// leaves no entry for a session-lifetime fanout to walk.
    #[tokio::test]
    async fn an_in_flight_change_section_does_not_hold_the_entry() {
        let (service, socket) = LspService::new(|client| Backend::spawn(client, Providers::none()));
        drain(socket);
        let backend = service.inner();
        {
            let uri = document_uri("ds_lsp_evict_busy");
            backend
                .did_open(did_open(uri.clone(), "const a = 1\n"))
                .await;
            let state = backend.state(&uri).expect("the open registers the entry");
            let changes = state.changes.lock().await;
            // The close waits the held section out; the release runs
            // after one yield, so the close parks on the lock at least
            // once and the eviction lands once it frees.
            let closer = backend.did_close(did_close(uri));
            let release = async {
                tokio::task::yield_now().await;
                drop(changes);
            };
            futures::join!(closer, release);
            assert_eq!(held(backend), 0, "the closed entry leaves the table");
        }
    }

    /// A close racing an open leaves the entry to the later notification:
    /// the close's eviction cannot drop a reopen stamped after it, and a
    /// close stamped after an open evicts the row the open registered.
    #[tokio::test]
    async fn a_close_racing_an_open_leaves_the_later_notification_the_entry() {
        let (service, socket) = LspService::new(|client| Backend::spawn(client, Providers::none()));
        drain(socket);
        let backend = service.inner();
        {
            let uri = document_uri("ds_lsp_evict_race");
            let text = "const a = 1\n";
            // The open registers on its first poll and then awaits its
            // reply; the close runs whole behind it, so the eviction lands
            // before the open's publish but after its registration.
            let mut opened = Box::pin(backend.did_open(did_open(uri.clone(), text)));
            assert!(
                futures::poll!(opened.as_mut()).is_pending(),
                "the open awaits its worker reply"
            );
            backend.did_close(did_close(uri.clone())).await;
            opened.await;
            assert_eq!(held(backend), 0, "the later close evicts the open's row");
            futures::join!(
                backend.did_close(did_close(uri.clone())),
                backend.did_open(did_open(uri.clone(), text)),
            );
            assert_eq!(held(backend), 1, "the later open keeps its row");
        }
    }

    /// A change for a document that is not open lands nothing: the
    /// close empties the file's content in place, and an edit behind it
    /// must not re-seat the closed file as a package member (a later
    /// document declaring the same name stays alone).
    #[tokio::test]
    async fn a_change_behind_the_close_applies_nothing() {
        let (service, socket) = LspService::new(|client| Backend::spawn(client, Providers::none()));
        drain(socket);
        let backend = service.inner();
        {
            let uri = document_uri("ds_lsp_evict_change");
            backend
                .did_open(did_open(uri.clone(), "const dup = 1\n"))
                .await;
            backend.did_close(did_close(uri.clone())).await;
            backend
                .did_change(DidChangeTextDocumentParams {
                    text_document: VersionedTextDocumentIdentifier {
                        uri: uri.clone(),
                        version: 2,
                    },
                    content_changes: vec![TextDocumentContentChangeEvent {
                        range: None,
                        range_length: None,
                        text: "const dup = 2\n".to_owned(),
                    }],
                })
                .await;
            let other = document_uri("ds_lsp_evict_change_other");
            backend
                .did_open(did_open(other.clone(), "const dup = 3\n"))
                .await;
            let path = Backend::path_of(&other).expect("the temp path decodes");
            let diags = backend
                .call(|reply| crate::worker::Request::Diagnostics { path, reply })
                .await
                .expect("the diagnostics answer");
            assert!(
                diags.is_empty(),
                "the closed file stays no member: {diags:?}"
            );
        }
    }

    /// An edit queued behind the close lands nothing too: the close holds
    /// the change lock across its eviction, so the queued edit's own
    /// check finds the row gone. The later document's clean diagnostics
    /// witness the closed file contributing no name.
    #[tokio::test]
    async fn an_edit_queued_behind_the_close_applies_nothing() {
        let (service, socket) = LspService::new(|client| Backend::spawn(client, Providers::none()));
        drain(socket);
        let backend = service.inner();
        {
            let uri = document_uri("ds_lsp_evict_queued");
            backend
                .did_open(did_open(uri.clone(), "const dup = 1\n"))
                .await;
            let state = backend.state(&uri).expect("the open registers the entry");
            let changes = state.changes.lock().await;
            // The close queues first, the edit behind it: the close owns
            // the lock (tokio's mutex is fair) and evicts before the
            // edit's check runs.
            let closer = backend.did_close(did_close(uri.clone()));
            let queued = backend.did_change(DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier {
                    uri: uri.clone(),
                    version: 2,
                },
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: "const dup = 2\n".to_owned(),
                }],
            });
            let release = async {
                tokio::task::yield_now().await;
                drop(changes);
            };
            futures::join!(closer, queued, release);
            let other = document_uri("ds_lsp_evict_queued_other");
            backend
                .did_open(did_open(other.clone(), "const dup = 3\n"))
                .await;
            let path = Backend::path_of(&other).expect("the temp path decodes");
            let diags = backend
                .call(|reply| crate::worker::Request::Diagnostics { path, reply })
                .await
                .expect("the diagnostics answer");
            assert!(
                diags.is_empty(),
                "the closed file stays no member: {diags:?}"
            );
        }
    }

    /// A change or a save for a document nobody opened keeps no entry:
    /// the table holds the open documents alone, and a client racing its
    /// own close grows it with nothing.
    #[tokio::test]
    async fn a_notification_for_an_unopened_document_holds_no_entry() {
        let (service, socket) = LspService::new(|client| Backend::spawn(client, Providers::none()));
        drain(socket);
        let backend = service.inner();
        {
            let uri = document_uri("ds_lsp_unopened");
            backend
                .did_change(DidChangeTextDocumentParams {
                    text_document: VersionedTextDocumentIdentifier {
                        uri: uri.clone(),
                        version: 2,
                    },
                    content_changes: vec![TextDocumentContentChangeEvent {
                        range: None,
                        range_length: None,
                        text: "const a = 1\n".to_owned(),
                    }],
                })
                .await;
            assert_eq!(held(backend), 0, "a change registers no document");
            backend
                .did_save(DidSaveTextDocumentParams {
                    text_document: TextDocumentIdentifier { uri },
                    text: None,
                })
                .await;
            assert_eq!(held(backend), 0, "a save registers no document");
        }
    }

    /// The cap's retirement holds the evicted document's change section:
    /// an in-flight edit that already passed its re-check finishes its
    /// worker round-trip before the eviction lands, and the entry stays
    /// whole until the section frees (a failed emptying never leaves a
    /// row emptied halfway, so the retirement waits the section out).
    #[tokio::test]
    async fn the_cap_retirement_waits_out_an_in_flight_edit() {
        let (service, socket) = LspService::new(|client| Backend::spawn(client, Providers::none()));
        drain(socket);
        let backend = service.inner();
        {
            let uri = document_uri("ds_lsp_cap_busy");
            backend
                .did_open(did_open(uri.clone(), "const a = 1\n"))
                .await;
            let state = backend.state(&uri).expect("the open registers the entry");
            let changes = state.changes.lock().await;
            let mut retire = Box::pin(backend.retire(&uri, backend.stamp()));
            // The retirement parks on the held section: the bounded wait
            // ends without the eviction landing.
            let parked = tokio::time::timeout(Duration::from_millis(200), retire.as_mut()).await;
            assert!(parked.is_err(), "the retirement waits the held section out");
            assert!(
                backend.state(&uri).is_some(),
                "the entry stays while the section is held"
            );
            drop(changes);
            retire.await;
            assert!(
                backend.state(&uri).is_none(),
                "the release lets the retirement evict the entry"
            );
            assert!(
                backend
                    .retired
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&uri),
                "the retirement is recorded for the next change"
            );
        }
    }

    /// The open past the session's document cap evicts the oldest
    /// document on the client's face too: its markers clear, its state
    /// entry leaves the table, and the next change the client ships for
    /// it is refused by name instead of splicing against a text the
    /// worker does not hold.
    #[tokio::test]
    async fn an_open_past_the_cap_retires_the_oldest_document_on_the_client_face() {
        let (service, socket) = LspService::new(|client| Backend::spawn(client, Providers::none()));
        drain(socket);
        let backend = service.inner();
        {
            let evicted = document_uri("ds_lsp_cap_oldest");
            // The oldest registration is the one the cap evicts.
            let mut uris = vec![evicted.clone()];
            for i in 1..DOCS_CAP {
                uris.push(document_uri(&format!("ds_lsp_cap_{i}")));
            }
            for (index, uri) in uris.iter().enumerate() {
                seat(backend, uri.clone(), format!("const held{index} = 1\n")).await;
            }
            assert_eq!(held(backend), DOCS_CAP, "the table fills to the cap");
            let state = backend
                .state(&evicted)
                .expect("the evicted document holds an entry");
            // The registration shipped through the client meets the cap:
            // the reply names the oldest document, its entry's own gate
            // carries the clear, and the entry leaves the open set.
            backend
                .did_open(did_open(
                    document_uri("ds_lsp_cap_fresh"),
                    "const fresh = 1\n",
                ))
                .await;
            assert_eq!(
                held(backend),
                DOCS_CAP,
                "the cap seats the new registration and retires the oldest"
            );
            assert!(
                backend.state(&evicted).is_none(),
                "the retired document leaves the open set"
            );
            assert_eq!(
                state.publish.lock().await.generation,
                1,
                "the clear shipped through the retired entry's own gate"
            );
            // The retirement stays recorded, so the next change the
            // client ships for the document is refused by name instead of
            // splicing against a text the worker dropped.
            assert!(
                backend
                    .retired
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&evicted),
                "the retirement is recorded for the next change"
            );
            backend
                .did_change(DidChangeTextDocumentParams {
                    text_document: VersionedTextDocumentIdentifier {
                        uri: evicted.clone(),
                        version: 2,
                    },
                    content_changes: vec![TextDocumentContentChangeEvent {
                        range: Some(lsp::Range::new(
                            lsp::Position::new(0, 6),
                            lsp::Position::new(0, 12),
                        )),
                        range_length: None,
                        text: "newest".to_owned(),
                    }],
                })
                .await;
            assert_eq!(held(backend), DOCS_CAP, "the refusal seats no document");
            let refusal = retired_refusal(&evicted);
            assert!(
                refusal.contains(evicted.as_str()) && refusal.contains("retired"),
                "the refusal names the retired document: {refusal}"
            );
            assert!(
                !backend
                    .retired
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&evicted),
                "the refusal is delivered once and the retirement forgotten"
            );
            // A reopen seats the document again: the cap evicts the
            // next oldest document to make room.
            backend
                .did_open(did_open(evicted.clone(), "const again = 1\n"))
                .await;
            assert_eq!(
                held(backend),
                DOCS_CAP,
                "the reopen retires the next oldest and seats the evicted document"
            );
            assert!(
                backend.state(&evicted).is_some(),
                "the reopen seats the document again"
            );
        }
    }
}
