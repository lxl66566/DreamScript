//! The shared leg for the LSP frame-guard fuzz target: the server reads a
//! JSON-RPC frame stream from an outside process, and the guard in front of
//! the pinned transport decides which frames reach the codec.
//!
//! The property over arbitrary client bytes:
//!
//! - total: no byte string answers a panic, and every session folds at its input's EOF instead of
//!   parking on a half-frame;
//! - every frame the session wrote back keeps the `Content-Length` framing and a JSON body, so a
//!   synthesized `-32700` reply never splices into a server frame;
//! - a `Content-Length` past the frame's extent refuses with the `-32700` class instead of
//!   overflowing it, a well-framed request round-trips its `id`, and a resync after a malformed
//!   frame answers the next good frame.
//!
//! Included by the cargo-fuzz target `fuzz_lsp_frame` and the nextest mirror
//! in `crates/ds-lsp/tests/fuzz_lsp_frame.rs`.

use std::time::Duration;

use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    runtime::Builder,
    time::timeout,
};

/// The in-process streams' pipe depth, the width the wire tests stage: wide
/// enough that a frame burst never blocks the session on its own pipes.
const PIPE_DEPTH: usize = 16 << 10;

/// The bound one session gets before it counts as a failure: a session folds
/// at its input's EOF, so a bound that elapses names a parked guard.
const SESSION_BUDGET: Duration = Duration::from_secs(60);

/// One `Content-Length` frame around `body`, the spelling a client sends.
#[allow(dead_code)]
pub fn frame(body: &[u8]) -> Vec<u8> {
    let mut framed = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    framed.extend_from_slice(body);
    framed
}

/// The property over arbitrary client bytes: the session folds at its
/// input's EOF without a panic, and every frame it wrote back keeps the
/// framing. Answers the decoded replies for the caller's own assertions.
pub fn exercise(data: &[u8]) -> Vec<Value> {
    let out = session(data).expect("a session over arbitrary bytes folds at its input's EOF");
    frames(&out).expect("every frame a session writes keeps its framing")
}

/// One session's whole output for the given input bytes: the input is
/// written as the client's stream, its write end closes, and the reply
/// stream is drained to EOF.
pub fn session(input: &[u8]) -> Result<Vec<u8>, String> {
    let runtime = Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("the session runtime builds: {err}"))?;
    runtime.block_on(async {
        timeout(SESSION_BUDGET, run(input))
            .await
            .unwrap_or_else(|_| Err("the session did not fold at its input's EOF".to_owned()))
    })
}

/// Runs one session over the input and drains its output.
async fn run(input: &[u8]) -> Result<Vec<u8>, String> {
    let (server, client) = tokio::io::duplex(PIPE_DEPTH);
    let (stdin, stdout) = tokio::io::split(server);
    let serving = tokio::spawn(async move { ds_lsp::serve(stdin, stdout).await });
    let (mut replies, mut client) = tokio::io::split(client);
    let write = async move {
        // The session drops its read end behind an exit notification, so a
        // late write refuses; that refusal is the session's own fold.
        let _ = client.write_all(input).await;
        let _ = client.shutdown().await;
    };
    let mut out = Vec::new();
    let ((), read) = tokio::join!(write, replies.read_to_end(&mut out));
    read.map_err(|err| format!("the session's output reads: {err}"))?;
    serving
        .await
        .map_err(|err| format!("the session panicked: {err}"))?
        .map_err(|err| format!("the session refused its streams: {err:#}"))?;
    Ok(out)
}

/// The decoded frames of a session's output, in write order. A stream that
/// breaks the framing is the guard's defect: both halves ship whole frames.
pub fn frames(out: &[u8]) -> Result<Vec<Value>, String> {
    let mut replies = Vec::new();
    let mut rest = out;
    while !rest.is_empty() {
        let boundary = rest
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .ok_or_else(|| format!("the output ends inside a header block: {rest:?}"))?;
        let head = std::str::from_utf8(&rest[..boundary])
            .map_err(|err| format!("a header block is not UTF-8: {err}"))?;
        let length: usize = head
            .split("\r\n")
            .find_map(|line| line.strip_prefix("Content-Length:"))
            .ok_or_else(|| format!("a header block names no length: {head:?}"))?
            .trim()
            .parse()
            .map_err(|err| format!("a Content-Length is not a byte count: {err}"))?;
        let start = boundary + 4;
        let end = start
            .checked_add(length)
            .ok_or_else(|| format!("a Content-Length overflows the output: {length}"))?;
        let body = rest
            .get(start..end)
            .ok_or_else(|| format!("the output ends inside a body of {length} bytes"))?;
        let body =
            std::str::from_utf8(body).map_err(|err| format!("a frame body is not UTF-8: {err}"))?;
        replies.push(
            serde_json::from_str(body)
                .map_err(|err| format!("a frame body is not JSON: {err}: {body:?}"))?,
        );
        rest = &rest[end..];
    }
    Ok(replies)
}
