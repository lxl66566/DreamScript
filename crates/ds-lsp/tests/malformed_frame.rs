//! The frame-decode wire: a malformed frame (a non-JSON body, a body
//! with invalid UTF-8, a broken header block) answers the JSON-RPC
//! `-32700` parse error and the session stays alive — the next request
//! still answers, and the shutdown cycle still completes.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, DuplexStream},
    time::timeout,
};
use tower_lsp::lsp_types::Url;

/// The document every request addresses, spelled from a real temp-dir
/// path: the server syncs `file://` documents only, and `Url::to_file_path`
/// refuses a Unix path spelling on Windows, so a hardcoded `file:///tmp/...`
/// never opens there and the session hangs waiting for its diagnostics.
/// The path need not exist on disk (the server never reads behind a URI),
/// and concurrent lane gates share the temp dir, so the probe stem takes
/// the same pid suffix the other wire tests took.
fn document_uri(stem: &str) -> String {
    let path = std::env::temp_dir().join(format!("{stem}-{}.ds", std::process::id()));
    Url::from_file_path(path)
        .expect("the temp path carries a file URI")
        .to_string()
}

fn request(id: u64, method: &str, params: &Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

fn notification(method: &str, params: &Value) -> String {
    json!({"jsonrpc": "2.0", "method": method, "params": params}).to_string()
}

async fn send(stream: &mut DuplexStream, body: &str) {
    let framed = format!("Content-Length: {}\r\n\r\n{body}", body.len());
    stream
        .write_all(framed.as_bytes())
        .await
        .expect("the client writes");
}

/// Writes one raw frame: the header spells the byte length, the body is
/// written verbatim — bytes the UTF-8 decoder refuses included.
async fn send_raw(stream: &mut DuplexStream, body: &[u8]) {
    let framed = format!("Content-Length: {}\r\n\r\n", body.len());
    stream
        .write_all(framed.as_bytes())
        .await
        .expect("the client writes the header");
    stream
        .write_all(body)
        .await
        .expect("the client writes the body");
}

async fn recv(stream: &mut DuplexStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        stream
            .read_exact(&mut byte)
            .await
            .expect("the server writes");
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let head = String::from_utf8_lossy(&head);
    let length: usize = head
        .lines()
        .find_map(|line| line.strip_prefix("Content-Length:"))
        .and_then(|value| value.trim().parse().ok())
        .expect("the server frames its messages");
    let mut body = vec![0u8; length];
    stream
        .read_exact(&mut body)
        .await
        .expect("the body follows the headers");
    String::from_utf8(body).expect("the body is UTF-8")
}

/// Which reply to wait for: the answer to one request id, the next
/// notification of one method, or the `-32700` parse error.
enum Wanted {
    Id(u64),
    Method(&'static str),
    ParseError,
}

/// Reads messages until the wanted one arrives, discarding the others
/// (a notification may interleave with a pending request's answer).
async fn expect(stream: &mut DuplexStream, wanted: Wanted) -> Value {
    loop {
        let message: Value =
            serde_json::from_str(&recv(stream).await).expect("the message is JSON");
        let matched = match wanted {
            Wanted::Id(id) => message["id"] == id,
            Wanted::Method(method) => message["method"] == method,
            Wanted::ParseError => message["error"]["code"] == -32700,
        };
        if matched {
            return message;
        }
    }
}

/// The handshake the malformed-frame cases ride: initialize, initialized,
/// and one clean document open whose publish proves the session's state.
async fn handshake(client: &mut DuplexStream, uri: &str) {
    send(
        client,
        &request(
            1,
            "initialize",
            &json!({"processId": null, "rootUri": null, "capabilities": {}}),
        ),
    )
    .await;
    let reply = expect(client, Wanted::Id(1)).await;
    assert_eq!(
        reply["result"]["capabilities"]["textDocumentSync"]["change"],
        2
    );
    send(client, &notification("initialized", &json!({}))).await;

    let source = "const msg: string = \"hi\"\n";
    send(
        client,
        &notification(
            "textDocument/didOpen",
            &json!({"textDocument": {
                "uri": uri,
                "languageId": "dreamscript",
                "version": 1,
                "text": source,
            }}),
        ),
    )
    .await;
    let published = expect(client, Wanted::Method("textDocument/publishDiagnostics")).await;
    assert_eq!(published["params"]["uri"], uri);
}

/// The proof the session survived: the held document still answers its
/// checked type, and the shutdown cycle completes.
async fn the_session_still_answers(client: &mut DuplexStream, uri: &str) {
    send(
        client,
        &request(
            2,
            "textDocument/hover",
            &json!({"textDocument": {"uri": uri}, "position": {"line": 0, "character": 22}}),
        ),
    )
    .await;
    let reply = expect(client, Wanted::Id(2)).await;
    assert!(
        reply["result"]["contents"]["value"]
            .as_str()
            .is_some_and(|v| v.contains("string")),
        "{reply}"
    );

    send(client, r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#).await;
    let reply = expect(client, Wanted::Id(3)).await;
    assert!(reply.get("error").is_none(), "{reply}");
    send(client, &notification("exit", &json!({}))).await;
}

/// A non-JSON body answers `-32700` and the session lives: the next
/// request answers and the shutdown cycle completes.
#[tokio::test]
async fn a_non_json_body_answers_parse_error_and_the_session_lives() {
    timeout(Duration::from_secs(120), async {
        let uri = document_uri("ds_lsp_badframe");
        let uri = uri.as_str();
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        tokio::spawn(async move {
            ds_lsp::serve(stdin, stdout)
                .await
                .expect("the server serves");
        });

        handshake(&mut client, uri).await;

        send(&mut client, "{not json").await;
        let reply = expect(&mut client, Wanted::ParseError).await;
        assert_eq!(reply["id"], Value::Null, "{reply}");

        the_session_still_answers(&mut client, uri).await;
    })
    .await
    .expect("the cycle finishes");
}

/// A body whose bytes the UTF-8 decoder refuses (a raw unpaired
/// surrogate) answers `-32700` and the session lives.
#[tokio::test]
async fn an_invalid_utf8_body_answers_parse_error_and_the_session_lives() {
    timeout(Duration::from_secs(120), async {
        let uri = document_uri("ds_lsp_badutf8");
        let uri = uri.as_str();
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        tokio::spawn(async move {
            ds_lsp::serve(stdin, stdout)
                .await
                .expect("the server serves");
        });

        handshake(&mut client, uri).await;

        // The body: a JSON object holding the surrogatepass bytes of
        // U+D800 — an encoding no conformant client sends, but the
        // wire accepts any bytes the header counts.
        let mut body = b"{\"text\": \"".to_vec();
        body.extend_from_slice(&[0xed, 0xa0, 0x80]);
        body.extend_from_slice(b"\"}");
        send_raw(&mut client, &body).await;
        let reply = expect(&mut client, Wanted::ParseError).await;
        assert_eq!(reply["id"], Value::Null, "{reply}");

        the_session_still_answers(&mut client, uri).await;
    })
    .await
    .expect("the cycle finishes");
}

/// A JSON body whose text escapes an unpaired surrogate (valid frame
/// bytes, invalid JSON string) answers `-32700` and the session lives.
#[tokio::test]
async fn a_lone_surrogate_escape_answers_parse_error_and_the_session_lives() {
    timeout(Duration::from_secs(120), async {
        let uri = document_uri("ds_lsp_surrogate");
        let uri = uri.as_str();
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        tokio::spawn(async move {
            ds_lsp::serve(stdin, stdout)
                .await
                .expect("the server serves");
        });

        handshake(&mut client, uri).await;

        send(&mut client, "{\"text\": \"\\ud800\"}").await;
        let reply = expect(&mut client, Wanted::ParseError).await;
        assert_eq!(reply["id"], Value::Null, "{reply}");

        the_session_still_answers(&mut client, uri).await;
    })
    .await
    .expect("the cycle finishes");
}

/// A header block with no `Content-Length` refuses, the `-32700` reply
/// lands, and the guard resyncs to the next real frame: the following
/// hover answers, so one broken header never poisons the stream.
#[tokio::test]
async fn a_broken_header_block_refuses_and_the_stream_resyncs() {
    timeout(Duration::from_secs(120), async {
        let uri = document_uri("ds_lsp_badheader");
        let uri = uri.as_str();
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        tokio::spawn(async move {
            ds_lsp::serve(stdin, stdout)
                .await
                .expect("the server serves");
        });

        handshake(&mut client, uri).await;

        // A complete header block that names no length, followed
        // immediately by a well-formed frame: the resync must drop
        // exactly the garbage and land on the frame's header.
        client
            .write_all(b"X-Tracing: garbage\r\n\r\n")
            .await
            .expect("the client writes the garbage");
        send(
            &mut client,
            &request(
                2,
                "textDocument/hover",
                &json!({"textDocument": {"uri": uri}, "position": {"line": 0, "character": 22}}),
            ),
        )
        .await;
        let reply = expect(&mut client, Wanted::ParseError).await;
        assert_eq!(reply["id"], Value::Null, "{reply}");
        let reply = expect(&mut client, Wanted::Id(2)).await;
        assert!(
            reply["result"]["contents"]["value"]
                .as_str()
                .is_some_and(|v| v.contains("string")),
            "{reply}"
        );

        send(
            &mut client,
            r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#,
        )
        .await;
        let reply = expect(&mut client, Wanted::Id(3)).await;
        assert!(reply.get("error").is_none(), "{reply}");
        send(&mut client, &notification("exit", &json!({}))).await;
    })
    .await
    .expect("the cycle finishes");
}

/// A JSON-RPC body the protocol's message shape refuses (a `jsonrpc`
/// version the protocol never spelled) answers `-32700`, while the
/// neighboring valid frames ride the same stream untouched.
#[tokio::test]
async fn a_wrong_jsonrpc_version_refuses_and_the_neighbors_survive() {
    timeout(Duration::from_secs(120), async {
        let uri = document_uri("ds_lsp_badversion");
        let uri = uri.as_str();
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        tokio::spawn(async move {
            ds_lsp::serve(stdin, stdout)
                .await
                .expect("the server serves");
        });

        handshake(&mut client, uri).await;

        send(
            &mut client,
            r#"{"jsonrpc":"1.0","id":9,"method":"shutdown"}"#,
        )
        .await;
        let reply = expect(&mut client, Wanted::ParseError).await;
        assert_eq!(reply["id"], Value::Null, "{reply}");

        the_session_still_answers(&mut client, uri).await;
    })
    .await
    .expect("the cycle finishes");
}

/// A `Content-Length` no byte count can hold (a header block plus a body
/// past the machine's address space) names no frame that can ever
/// complete: it answers `-32700` and the session lives, instead of
/// overflowing the frame's extent.
#[tokio::test]
async fn an_unrepresentable_content_length_answers_parse_error_and_the_session_lives() {
    timeout(Duration::from_secs(120), async {
        let uri = document_uri("ds_lsp_badlength");
        let uri = uri.as_str();
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        tokio::spawn(async move {
            ds_lsp::serve(stdin, stdout)
                .await
                .expect("the server serves");
        });

        handshake(&mut client, uri).await;

        // The largest length the platform's own parser accepts: the
        // header block's extent plus it fits no `usize`.
        let header = format!("Content-Length: {}\r\n\r\n", usize::MAX);
        client
            .write_all(header.as_bytes())
            .await
            .expect("the client writes the header");
        let reply = expect(&mut client, Wanted::ParseError).await;
        assert_eq!(reply["id"], Value::Null, "{reply}");

        the_session_still_answers(&mut client, uri).await;
    })
    .await
    .expect("the cycle finishes");
}
