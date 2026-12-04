//! The protocol layer: a thin translation between JSON-RPC and commands
//! for the engine's worker thread. The handler holds only the command
//! channel and the client handle (both `Send + Sync`); every engine
//! value stays on the worker.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::Duration,
};

use rustc_hash::FxHashMap;
use tokio::sync::{Mutex as AsyncMutex, oneshot};
use tower_lsp::{
    Client, LanguageServer, jsonrpc,
    lsp_types::{
        self as lsp, CompletionOptions, CompletionParams, CompletionResponse,
        DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
        DidSaveTextDocumentParams, DocumentFormattingParams, DocumentOnTypeFormattingOptions,
        DocumentOnTypeFormattingParams, DocumentSymbolParams, DocumentSymbolResponse,
        GotoDefinitionParams, GotoDefinitionResponse, Hover, HoverContents, HoverParams,
        HoverProviderCapability, InitializeParams, InitializeResult, InitializedParams,
        MarkupContent, MarkupKind, OneOf, PrepareRenameResponse, ReferenceParams, RenameOptions,
        RenameParams, SemanticTokensFullOptions, SemanticTokensLegend, SemanticTokensOptions,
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
/// change notifications for the document, and the publish gate with
/// its debounce generation.
#[derive(Default)]
struct DocState {
    /// Held across one document's change application, so concurrent
    /// didChange notifications apply their edits in arrival order.
    changes: AsyncMutex<()>,
    /// The publish gate plus the debounce generation counting every
    /// scheduled publish: only the newest schedule survives its window.
    publish: AsyncMutex<Publish>,
}

/// The publish gate of one document: the last version tag shipped to
/// the client (a publish tagged older than it drops, so the client's
/// markers stay monotonic) and the debounce generation.
#[derive(Default)]
struct Publish {
    last: Option<i32>,
    generation: u64,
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
}

impl Backend {
    /// Builds the handler behind a freshly spawned engine worker, the
    /// embedder's linked-surface provider riding the worker's session.
    pub(crate) fn spawn(client: Client, providers: crate::Providers) -> Self {
        Self {
            client,
            tx: spawn_worker(providers),
            docs: Mutex::new(FxHashMap::default()),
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

    /// The document's state entry, registering the open document's when
    /// the table holds none (a reopen starts a fresh gate).
    fn register(&self, uri: &lsp::Url) -> Arc<DocState> {
        let mut docs = self.docs.lock().unwrap_or_else(PoisonError::into_inner);
        docs.entry(uri.clone())
            .or_insert_with(|| Arc::new(DocState::default()))
            .clone()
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
    /// scheduled publish (the generation bump retires its timer). Open
    /// and close ride this path: both are once-per-event notifications.
    async fn publish_now(&self, uri: &lsp::Url, version: Option<i32>) {
        let Some(state) = self.state(uri) else {
            return;
        };
        let mut gate = state.publish.lock().await;
        gate.generation += 1;
        ship(&self.client, &self.tx, &mut gate, uri, version).await;
    }

    /// Republishes the diagnostics of every open document but `skip`: all
    /// open documents are one package namespace, so an open or a close
    /// moves the verdicts of the documents still open (a name two of them
    /// declare reports in both) and a marker must not outlive the event
    /// that caused it. Each publish rides its own gate at the version last
    /// shipped — the shipped content is the current text either way — and
    /// the generation bump ends a scheduled publish the same text would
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
            let version = gate.last;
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
            gate.generation
        };
        let client = self.client.clone();
        let tx = self.tx.clone();
        let uri = uri.clone();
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

    /// Drops the document's state entry: an open-and-closed URI used to
    /// hold its `DocState` — both locks — for the session's whole life.
    /// Both locks free says no in-flight publish or change still reads
    /// the entry, and the close's own publish has already retired every
    /// scheduled timer (their captured generations fell behind the
    /// bump), so the entry serves no later message; a reopen re-inserts
    /// through `state`.
    fn evict(&self, uri: &lsp::Url) {
        let state = {
            let docs = self.docs.lock().unwrap_or_else(PoisonError::into_inner);
            docs.get(uri).cloned()
        };
        let Some(state) = state else {
            return;
        };
        if state.changes.try_lock().is_err() || state.publish.try_lock().is_err() {
            return;
        }
        self.docs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(uri);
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

/// Whether one publish may go out given the document's last published
/// version: a version-tagged publish at or after the last shipped one
/// goes out while an older tag is dropped, and an untagged publish (the
/// close's clear, a save's refresh) always goes out.
fn publishable(last: Option<i32>, version: Option<i32>) -> bool {
    match (last, version) {
        (Some(last), Some(version)) => version >= last,
        _ => true,
    }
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
        let opened = self.call(move |reply| Request::Open {
            path,
            uri,
            text: doc.text,
            reply,
        });
        if opened.await.is_err() {
            return;
        }
        // The document is open from here on: its entry is what a change
        // or save finds, and what the next open or close republishes.
        self.register(&doc.uri);
        self.publish_now(&doc.uri, Some(doc.version)).await;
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
        // in order.
        let state = self.state(&uri);
        let changes = match &state {
            Some(state) => Some(state.changes.lock().await),
            None => None,
        };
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
        // The content empties in place; the file id stays for a reopen.
        let closed = self.call(move |reply| Request::Set {
            path,
            text: String::new(),
            reply,
        });
        if closed.await.is_err() {
            return;
        }
        // The clear publishes through the entry's own gate — retiring
        // every scheduled timer for the document — and then the entry
        // leaves the table; the documents still open republish, since the
        // closed document's names leave the shared namespace.
        self.publish_now(&uri, None).await;
        self.evict(&uri);
        self.republish_open(&uri).await;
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
            DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
            DidSaveTextDocumentParams, TextDocumentContentChangeEvent, TextDocumentIdentifier,
            TextDocumentItem, VersionedTextDocumentIdentifier,
        },
    };

    use super::{Backend, DEBOUNCE, publishable};
    use crate::Providers;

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

    /// An entry with a change section in flight keeps its place: the
    /// eviction refuses to drop a document whose locks are not both
    /// free.
    #[tokio::test]
    async fn eviction_skips_an_in_flight_section() {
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
            backend.did_close(did_close(uri)).await;
            assert_eq!(held(backend), 1, "the held change lock keeps the entry");
            drop(changes);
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
}
