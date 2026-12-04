//! The engine worker: the command protocol (the Request enum and its
//! reply channels), the loop that owns the session (and its query
//! database) for the server whole life, and the guarded dispatch
//! behind every non-shutdown command. Engine values hold Rc tables and
//! never cross threads; the protocol layer holds only the Send channel.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::mpsc,
};

use ds_check::{Analyzed, DefId as PackageDef, MethodId};
use ds_diag::Span;
use tokio::sync::oneshot;
use tower_lsp::lsp_types as lsp;

use crate::{
    Providers, convert,
    session::{Opened, Session},
};

/// The hover answer the worker ships back: the rendered type (with the
/// enclosing definition's effect row) and the covered source range.
pub(crate) struct HoverAnswer {
    /// The markdown contents of the hover popup.
    pub(crate) contents: String,
    /// The source range the answer covers.
    pub(crate) range: lsp::Range,
}

/// The reply channel of one worker command.
type Reply<T> = oneshot::Sender<Result<T, String>>;

/// One command for the engine's worker thread, with the oneshot the
/// answer goes back through.
pub(crate) enum Request {
    /// A document opened: register it (or re-register a reopened id)
    /// under the client's own URI spelling. The answer names the
    /// document the session's cap evicted to seat it, so the protocol
    /// layer can drop the entry it still holds for that URI.
    Open {
        path: PathBuf,
        uri: lsp::Url,
        text: String,
        reply: Reply<Opened>,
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
    /// The document's folding ranges.
    Folding {
        path: PathBuf,
        reply: Reply<Vec<lsp::FoldingRange>>,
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
pub(crate) enum Target {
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
pub(crate) enum RenameAnswer {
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
pub(crate) fn spawn_worker(providers: Providers) -> mpsc::Sender<Request> {
    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || worker(&rx, providers))
        .expect("the engine worker thread spawns");
    tx
}

/// The worker loop: one session, one command at a time, replies through
/// each command's oneshot. Engine errors and panics become reply
/// strings, never thread deaths; `shutdown` drops the session (so its
/// database dies before the reply lands) and ends the thread.
fn worker(rx: &mpsc::Receiver<Request>, providers: Providers) {
    let mut session = Some(Session::with_providers(providers));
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
pub(crate) fn guarded<T>(body: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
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
        Request::Folding { path, reply } => {
            let answer = guarded(move || {
                session.file(&path).map_or_else(
                    || Ok(Vec::new()),
                    |file| session.folding(file).map_err(|error| error.to_string()),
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
