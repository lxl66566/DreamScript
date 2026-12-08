//! The frame guard in front of the pinned tower-lsp transport: a
//! malformed frame — a non-JSON body, a body with invalid UTF-8, a
//! broken header block — answers the JSON-RPC `-32700` parse error and
//! the session lives, instead of ending with a clean exit and no
//! reply.
//!
//! The seam: tower-lsp 0.20 does answer `-32700` on a decode failure,
//! but its read loop runs over tokio-util's `FramedRead`, which ends
//! the stream the moment a decoder errors — so the reply lands once
//! and then the transport folds, every open document's session state
//! with it. The crate's error path was written for an older
//! tokio-util that recovered in place, and the current community
//! releases keep the same shape, so the fix cannot be a version bump.
//!
//! The same read loop also parks the session's end: the transport
//! leaves only when its input EOFs, and its `Exited` state (set by the
//! `exit` notification) is read only by the `poll_ready` of the *next*
//! message, which never comes while the client holds the pipe open.
//! The guard already decodes every body, so it reads the request's
//! method and `id` off the exit notification and, behind the forwarded
//! frame, drops the server's read end — the loop sees an EOF right
//! behind the exit and the session folds, the same shape a client that
//! closes the child's stdin produces.
//!
//! The guard takes the streams before `Server::new` does. Its read
//! half parses every frame with the same rules the pinned codec
//! applies — `httparse` headers capped at two, the same
//! `Content-Length` and `Content-Type` semantics, then UTF-8 and a
//! JSON-RPC message check over the body — and forwards the decodable
//! frames verbatim; the codec thus never sees a frame it would
//! refuse. An undecodable frame is swallowed and its `-32700` reply,
//! built from tower-lsp's own `Response::from_error`, is handed to
//! the write half, which interleaves it with the server's real output
//! at frame boundaries. A `Content-Length` the header block's own
//! extent cannot be added to names no frame the process could ever
//! hold, so it refuses instead of overflowing the frame's extent (the
//! pinned codec alone would wait for bytes no client sends). Resync
//! after a refused header block scans ahead for the next
//! `Content-Length`, the way the pinned codec's own recovery did when
//! it still recovered.
//!
//! The body check mirrors the pinned crate's JSON-RPC message shape,
//! which is crate-private: a response object (`jsonrpc: "2.0"`, an
//! `id`, a `result` or an `error` object) or a request object
//! (`jsonrpc: "2.0"`, optional `method`, `params`, `id`), reusing the
//! crate's public `Id` and `Error` types so the field rules cannot
//! drift. A tower-lsp upgrade that changes the message shape must
//! re-check this mirror alongside the rest of the guard.

use bytes::{Buf, BytesMut};
use httparse::{EMPTY_HEADER, Header, Status};
use serde::{
    Deserialize,
    de::{self, Deserializer},
};
use serde_json::Value;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream},
    sync::mpsc,
};
use tower_lsp::jsonrpc::{Error, Id, Response};

/// The depth of the two pipes the guard sits behind: wide enough that
/// a burst of small frames never blocks the guard's own progress.
const PIPE_DEPTH: usize = 16 << 10;

/// The queue of synthesized parse-error replies: bounded, so a client
/// that floods malformed frames without reading replies backpressures
/// the guard instead of ballooning memory.
const PARSE_ERROR_QUEUE: usize = 64;

/// The scan-ahead marker the resync looks for: the start of the next
/// frame's header block.
const NEXT_FRAME: &[u8] = b"Content-Length";

/// The header block's terminator.
const BOUNDARY: &[u8] = b"\r\n\r\n";

/// The stretch the guard buffers before it gives up on the bytes: no
/// conformant frame names no boundary past four mebibytes, and the cap
/// sits on the buffer's growth itself, so a flood of garbage —
/// boundary-less or block-shaped — ends by policy instead of growing
/// without bound.
const GARBAGE_CAP: usize = 4 << 20;

/// The two ends of the guard: the read half needs a queue to hand
/// synthesized replies to the write half.
pub(super) fn channels() -> (mpsc::Sender<Vec<u8>>, mpsc::Receiver<Vec<u8>>) {
    mpsc::channel(PARSE_ERROR_QUEUE)
}

/// The pipe depths for the guard's two half-duplex pipes.
pub(super) const fn pipe_depth() -> usize {
    PIPE_DEPTH
}

/// Reads the session's input, forwards every decodable frame verbatim
/// to the server's read end, and answers each undecodable stretch with
/// one `-32700` reply before resyncing. Ends when the input EOFs,
/// which EOFs the server's read end and ends the session the same way
/// an unguarded one did — and right behind a forwarded exit
/// notification, whose own drop of the read end folds the session
/// without one.
pub(super) async fn reads<I>(
    mut input: I,
    mut to_server: DuplexStream,
    errors: mpsc::Sender<Vec<u8>>,
) where
    I: AsyncRead + Unpin,
{
    let mut buf = BytesMut::with_capacity(PIPE_DEPTH);
    // Whether the current garbage stretch already got its reply: one
    // answer per stretch, never a flood while the bytes alone cannot
    // name the next frame's start.
    let mut answered = false;
    loop {
        match step(&buf) {
            Step::Frame { len, exit } => {
                let frame = buf.split_to(len).freeze();
                if to_server.write_all(&frame).await.is_err() {
                    return;
                }
                if exit {
                    // The exit notification is the session's last
                    // message: the server has read it, the dropped end
                    // EOFs its loop, and the transport folds instead of
                    // parking on the client's open pipe.
                    return;
                }
                answered = false;
                continue;
            },
            Step::Bad { resync } => {
                if !answered {
                    if errors.send(parse_error_frame()).await.is_err() {
                        return;
                    }
                    answered = true;
                }
                if resync > 0 {
                    buf.advance(resync);
                    answered = false;
                    continue;
                }
            },
            Step::Wait => {},
        }
        // The buffer-growth path: the arms that keep buffering — a
        // boundary-less stretch, or a refusal whose bytes name no way
        // forward — share the cap here, so a flood of blocks that
        // complete but name no length ends by policy like the
        // boundary-less one instead of growing without bound.
        if garbage(&buf) {
            buf.clear();
            answered = false;
            if errors.send(parse_error_frame()).await.is_err() {
                return;
            }
        }
        if fill(&mut buf, &mut input).await.is_none() {
            return;
        }
    }
}

/// Reads more input into the buffer; `None` at EOF, which ends the
/// session cleanly whatever partial bytes remain (a truncated tail
/// never names a frame, and the client that sent it is gone).
async fn fill(buf: &mut BytesMut, input: &mut (impl AsyncRead + Unpin)) -> Option<()> {
    match input.read_buf(buf).await {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(()),
    }
}

/// The next thing the buffer names: a decodable frame of `len` bytes,
/// an undecodable stretch whose first `resync` bytes are dropped (zero
/// while the bytes alone cannot name the next frame's start), or a
/// need for more bytes.
enum Step {
    /// A decodable frame: its whole length, and whether its body is
    /// the exit notification that ends the session once forwarded.
    Frame {
        len: usize,
        exit: bool,
    },
    Bad {
        resync: usize,
    },
    Wait,
}

/// Classifies the buffer's first frame with the pinned codec's rules.
fn step(buf: &[u8]) -> Step {
    let mut headers = [EMPTY_HEADER; 2];
    let (headers_len, headers) = match httparse::parse_headers(buf, &mut headers) {
        Err(_) => {
            // A syntactically broken header block cannot be trusted to
            // name its own extent: drop through its first empty-line
            // boundary, which always makes progress once one exists.
            return Step::Bad {
                resync: first_boundary(buf),
            }
        },
        Ok(Status::Partial) => return Step::Wait,
        Ok(Status::Complete(output)) => output,
    };
    match decode_headers(headers) {
        None => {
            // The pinned codec leaves a refused block in place when no
            // header names `Content-Length` and scans ahead from the
            // block's start; every other refusal resyncs from the
            // block's end.
            let start = if headers.iter().any(|header| header.name == "Content-Length") {
                headers_len
            } else {
                0
            };
            Step::Bad {
                resync: resync_point(buf, start),
            }
        },
        Some(content_len) => {
            // A `Content-Length` no byte count can hold names a frame that
            // can never complete: it refuses like any other undecodable
            // block instead of overflowing the frame's extent.
            let Some(total) = headers_len.checked_add(content_len) else {
                return Step::Bad {
                    resync: headers_len,
                };
            };
            if buf.len() < total {
                return Step::Wait;
            }
            let body = &buf[headers_len..total];
            // A zero-length frame rides through: the pinned codec
            // drops it silently, answering nothing.
            if body.is_empty() {
                return Step::Frame {
                    len: total,
                    exit: false,
                };
            }
            match std::str::from_utf8(body)
                .ok()
                .and_then(|text| serde_json::from_str::<Body>(text).ok())
            {
                Some(body) => Step::Frame {
                    len: total,
                    exit: is_exit(&body),
                },
                None => Step::Bad { resync: total },
            }
        },
    }
}

/// Whether the decoded body is the `exit` notification: the method
/// spelled and no id carried, exactly the shape the protocol orders
/// last. tower-lsp does the exit's own state work off the forwarded
/// frame; the guard's part is the EOF its read loop needs.
fn is_exit(body: &Body) -> bool {
    matches!(
        body,
        Body::Request(RequestShape {
            method: Some(method),
            id: None,
            ..
        }) if method.as_str() == "exit"
    )
}

/// The header block's content length, or `None` when the block breaks
/// the pinned codec's header rules: a `Content-Length` that is not
/// UTF-8 or not a byte count, a `Content-Type` whose charset is not
/// UTF-8, or no `Content-Length` at all. Headers the guard does not
/// name are ignored, exactly as the codec warns and ignores them.
fn decode_headers(headers: &[Header<'_>]) -> Option<usize> {
    let mut content_len = None;
    for header in headers {
        match header.name {
            "Content-Length" => {
                let spelled = std::str::from_utf8(header.value).ok()?;
                content_len = Some(spelled.parse().ok()?);
            },
            "Content-Type" => {
                let spelled = std::str::from_utf8(header.value).ok()?;
                let charset = spelled
                    .split(';')
                    .skip(1)
                    .map(str::trim)
                    .find_map(|param| param.strip_prefix("charset="));
                match charset {
                    Some("utf-8" | "utf8") => {},
                    _ => return None,
                }
            },
            _ => {},
        }
    }
    content_len
}

/// Where the buffer's first header-block boundary ends, or zero while
/// none exists yet.
fn first_boundary(buf: &[u8]) -> usize {
    buf.windows(BOUNDARY.len())
        .position(|window| window == BOUNDARY)
        .map_or(0, |at| at + BOUNDARY.len())
}

/// Where the next frame can start after a refusal: the first
/// `Content-Length` at or past `start`, or zero while none is in the
/// buffer yet.
fn resync_point(buf: &[u8], start: usize) -> usize {
    start
        + buf[start..]
            .windows(NEXT_FRAME.len())
            .position(|window| window == NEXT_FRAME)
            .unwrap_or(0)
}

/// Whether a buffered stretch is past the cap and its bytes alone
/// cannot name the next frame's start: the one cap decision every arm
/// that keeps buffering reads, so the stretch ends by policy whichever
/// arm appended the bytes.
fn garbage(buf: &[u8]) -> bool {
    buf.len() > GARBAGE_CAP && resync_point(buf, 0) == 0
}

/// The bytes of the `-32700` parse-error reply, framed the way the
/// server writes every message: the JSON-RPC envelope spells `id`
/// null, the answer to a frame whose request could not be read.
fn parse_error_frame() -> Vec<u8> {
    let reply = Response::from_error(Id::Null, Error::parse_error());
    let body = serde_json::to_string(&reply).expect("the parse error serializes");
    format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

/// Reads the server's output and the synthesized replies, writing both
/// to the session's output, one flushed chunk per frame; the two
/// interleave at frame boundaries, which the protocol's framing makes
/// safe. Ends when the server's output does, after draining the queue.
pub(super) async fn writes<O>(
    mut from_server: DuplexStream,
    mut errors: mpsc::Receiver<Vec<u8>>,
    mut output: O,
) where
    O: AsyncWrite + Unpin,
{
    let mut buf = BytesMut::with_capacity(PIPE_DEPTH);
    let mut queue_open = true;
    loop {
        tokio::select! {
            read = from_server.read_buf(&mut buf) => match read {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if !ship(&mut output, &buf.split()).await {
                        return;
                    }
                }
            },
            reply = errors.recv(), if queue_open => match reply {
                Some(frame) => {
                    if !ship(&mut output, &frame).await {
                        return;
                    }
                }
                None => queue_open = false,
            },
        }
    }
    while let Ok(frame) = errors.try_recv() {
        if !ship(&mut output, &frame).await {
            return;
        }
    }
}

/// Writes one chunk to the session's output and flushes it. The CLI's
/// stdout is line-buffered, so a frame body — the CRLF header block is
/// the last newline in the message — waits in that buffer until
/// something flushes it; a client waiting for the body of the reply it
/// asked for would wait for the whole session. Per-chunk flushing also
/// keeps a synthesized parse error behind the server bytes already
/// written.
async fn ship(output: &mut (impl AsyncWrite + Unpin), chunk: &[u8]) -> bool {
    output.write_all(chunk).await.is_ok() && output.flush().await.is_ok()
}

/// The JSON-RPC body a frame must carry to decode, mirroring the
/// pinned crate's message shape: a response object first, a request
/// object second, the same order and field rules its untagged enum
/// applies.
///
/// The fields' serde rules are the whole point; only the exit check
/// reads values — the request's method and `id` — the rest stay
/// unread by design.
#[allow(dead_code)]
#[derive(Deserialize)]
#[serde(untagged)]
enum Body {
    /// A response: the version, a `result` or an `error` object, and
    /// the request's `id`.
    Response(ResponseShape),
    /// A request or notification: the version, an optional string
    /// `method`, and optional `params` and `id`.
    Request(RequestShape),
}

/// The response half of the mirror. The `error` object reuses the
/// pinned crate's own type, so its strict field rules (an integer
/// code, a string message, no unknown fields) hold identically.
#[allow(dead_code)]
#[derive(Deserialize)]
struct ResponseShape {
    #[serde(rename = "jsonrpc", deserialize_with = "jsonrpc_version")]
    version: (),
    #[serde(flatten)]
    kind: Kind,
    id: Id,
}

/// The success-or-failure half of a response: exactly one of the two
/// members must be present.
#[allow(dead_code)]
#[derive(Deserialize)]
#[serde(untagged)]
enum Kind {
    /// A success: the `result` member, any JSON value including null.
    Ok { result: Value },
    /// A failure: the pinned crate's own error object.
    Err { error: Error },
}

/// The request half of the mirror.
#[allow(dead_code)]
#[derive(Deserialize)]
struct RequestShape {
    #[serde(rename = "jsonrpc", deserialize_with = "jsonrpc_version")]
    version: (),
    /// A string when present; `null` refuses, exactly as the pinned
    /// crate's borrowed-string method field does.
    #[serde(default, deserialize_with = "present")]
    method: Option<String>,
    /// Any JSON value when present.
    #[serde(default)]
    params: Option<Value>,
    #[serde(default)]
    id: Option<Id>,
}

/// Deserializes the field's own type and keeps it: a present `null`
/// fails rather than reading as absent, which is the distinction the
/// plain `Option` default loses.
fn present<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Accepts only the JSON-RPC version the protocol spells.
fn jsonrpc_version<'de, D>(deserializer: D) -> Result<(), D::Error>
where
    D: Deserializer<'de>,
{
    let spelled = String::deserialize(deserializer)?;
    if spelled == "2.0" {
        Ok(())
    } else {
        Err(de::Error::custom("expected JSON-RPC version \"2.0\""))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io,
        pin::Pin,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        task::{Context, Poll},
        time::Duration,
    };

    use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, duplex};

    use super::{GARBAGE_CAP, NEXT_FRAME, channels, garbage, pipe_depth, writes};

    /// The session's sink under test: the bytes pass through to the
    /// reader while every flush the guard issues is counted.
    struct CountingSink {
        inner: DuplexStream,
        flushes: Arc<AtomicUsize>,
    }

    impl AsyncWrite for CountingSink {
        fn poll_write(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            let this = self.get_mut();
            Pin::new(&mut this.inner).poll_write(cx, buf)
        }

        fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            let this = self.get_mut();
            this.flushes.fetch_add(1, Ordering::SeqCst);
            Pin::new(&mut this.inner).poll_flush(cx)
        }

        fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            let this = self.get_mut();
            Pin::new(&mut this.inner).poll_shutdown(cx)
        }
    }

    /// A frame leaves through a flush before the session ends: the CLI's
    /// stdout is line-buffered, so a reply body written without one waits
    /// in that buffer while the client waits for the body it asked for.
    #[tokio::test]
    async fn every_frame_leaves_through_a_flush() {
        let (mut server, from_server) = duplex(pipe_depth());
        let (sink, mut reader) = duplex(pipe_depth());
        let flushes = Arc::new(AtomicUsize::new(0));
        let (errors, parse_errors) = channels();
        drop(errors);
        let guard = tokio::spawn(writes(from_server, parse_errors, CountingSink {
            inner: sink,
            flushes: Arc::clone(&flushes),
        }));
        let frame = b"Content-Length: 2\r\n\r\n{}";
        server.write_all(frame).await.expect("the server writes");
        let mut got = vec![0; frame.len()];
        tokio::time::timeout(Duration::from_secs(5), reader.read_exact(&mut got))
            .await
            .expect("the frame lands without the session ending")
            .expect("the frame reads");
        assert_eq!(got, frame);
        assert_eq!(
            flushes.load(Ordering::SeqCst),
            1,
            "the frame is flushed out instead of held for the session's end"
        );
        drop(server);
        guard.await.expect("the guard ends with the session");
    }

    /// The factored cap decision the read loop shares: complete header
    /// blocks that name no `Content-Length` are past-the-cap garbage
    /// like any other stretch — boundaries on the blocks do not excuse
    /// the growth.
    #[test]
    fn a_header_block_flood_past_the_cap_is_garbage() {
        let block = b"X: y\r\n\r\n";
        let mut buf = Vec::new();
        while buf.len() <= GARBAGE_CAP {
            buf.extend_from_slice(block);
        }
        assert!(garbage(&buf));
    }

    /// The boundary-less stretch the cap answered before the decision
    /// was shared.
    #[test]
    fn a_boundaryless_stretch_past_the_cap_is_garbage() {
        let buf = vec![b'a'; GARBAGE_CAP + 1];
        assert!(garbage(&buf));
    }

    /// Under the cap the stretch keeps buffering whatever its shape.
    #[test]
    fn a_stretch_under_the_cap_is_not_garbage() {
        let blocks = b"X: y\r\n\r\n".repeat(GARBAGE_CAP / 8);
        assert_eq!(blocks.len(), GARBAGE_CAP);
        assert!(!garbage(&blocks));
        let boundaryless = vec![b'a'; GARBAGE_CAP];
        assert!(!garbage(&boundaryless));
    }

    /// Past the cap but naming where the next frame can start: the
    /// bytes name their own way out, so the decision keeps the buffer.
    #[test]
    fn a_stretch_naming_a_frame_start_is_not_garbage() {
        let mut buf = vec![b'a'; GARBAGE_CAP + 1];
        buf.extend_from_slice(NEXT_FRAME);
        assert!(!garbage(&buf));
    }
}
