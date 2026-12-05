//! The package-wide publish: every open document shares one namespace,
//! so an open or a close that moves a name's verdict republishes the
//! documents still open — a duplicate one of them introduced must not
//! outlive its cause as a stale marker.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, DuplexStream},
    time::timeout,
};
use tower_lsp::lsp_types::Url;

/// One document URI under the temp dir: the server syncs `file://`
/// documents only, the path need not exist, and concurrent lane gates
/// share the temp dir, so the stem carries the pid.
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

/// Reads one framed message off the stream.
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

/// The answer to one request id, every notification discarded.
async fn expect_id(stream: &mut DuplexStream, id: u64) -> Value {
    loop {
        let message: Value =
            serde_json::from_str(&recv(stream).await).expect("the message is JSON");
        if message["id"] == id {
            return message;
        }
    }
}

/// The next publish for `uri`, every other message (a request's answer,
/// another document's publish) discarded.
async fn published(stream: &mut DuplexStream, uri: &str) -> Value {
    loop {
        let message: Value =
            serde_json::from_str(&recv(stream).await).expect("the message is JSON");
        if message["method"] == "textDocument/publishDiagnostics" && message["params"]["uri"] == uri
        {
            return message["params"].clone();
        }
    }
}

/// The publish codes of one document's diagnostics.
fn codes(params: &Value) -> Vec<String> {
    params["diagnostics"]
        .as_array()
        .expect("the diagnostics are a list")
        .iter()
        .map(|diag| diag["code"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test]
async fn an_open_and_a_close_republish_the_other_open_documents() {
    timeout(Duration::from_secs(120), async {
        let a = document_uri("ds_lsp_package_publish_a");
        let b = document_uri("ds_lsp_package_publish_b");
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        tokio::spawn(async move {
            ds_lsp::serve(stdin, stdout)
                .await
                .expect("the server serves");
        });

        send(
            &mut client,
            &request(
                1,
                "initialize",
                &json!({"processId": null, "rootUri": null, "capabilities": {}}),
            ),
        )
        .await;
        assert!(expect_id(&mut client, 1).await.get("error").is_none());
        send(&mut client, &notification("initialized", &json!({}))).await;

        // The first document opens clean.
        send(
            &mut client,
            &notification(
                "textDocument/didOpen",
                &json!({"textDocument": {
                    "uri": a,
                    "languageId": "dreamscript",
                    "version": 1,
                    "text": "const one = 1\n",
                }}),
            ),
        )
        .await;
        let first = published(&mut client, &a).await;
        assert_eq!(first["version"], 1);
        assert!(codes(&first).is_empty(), "{first}");

        send(
            &mut client,
            &notification(
                "textDocument/didOpen",
                &json!({"textDocument": {
                    "uri": b,
                    "languageId": "dreamscript",
                    "version": 1,
                    "text": "const one = 2\n",
                }}),
            ),
        )
        .await;

        // The second document's own publish carries the duplicate, and
        // the first document (open, and now the other half of the
        // duplicate) is refreshed in the same event.
        let mut refreshed = None;
        let mut opened = None;
        for _ in 0..2 {
            let message = serde_json::from_str::<Value>(&recv(&mut client).await).expect("JSON");
            if message["method"] != "textDocument/publishDiagnostics" {
                continue;
            }
            let params = message["params"].clone();
            if params["uri"] == b {
                opened = Some(params);
            } else if params["uri"] == a {
                refreshed = Some(params);
            }
        }
        let opened = opened.expect("the opened document publishes");
        assert!(
            codes(&opened).iter().any(|code| code == "DS2005"),
            "the duplicate publishes in the second document: {opened}"
        );
        let refreshed = refreshed.expect("the first document republishes");
        assert!(
            codes(&refreshed).iter().any(|code| code == "DS2005"),
            "the duplicate publishes in the first document: {refreshed}"
        );

        // Closing the second document retires the duplicate: the first
        // document's markers clear without an edit of its own.
        send(
            &mut client,
            &notification(
                "textDocument/didClose",
                &json!({"textDocument": {"uri": b}}),
            ),
        )
        .await;
        published(&mut client, &b).await;
        let cleared = published(&mut client, &a).await;
        assert!(
            codes(&cleared).is_empty(),
            "the duplicate cleared: {cleared}"
        );

        send(&mut client, &request(2, "shutdown", &json!({}))).await;
        expect_id(&mut client, 2).await;
        send(&mut client, &notification("exit", &json!({}))).await;
    })
    .await
    .expect("the cycle finishes");
}

/// One document's republish after another document's event carries the
/// newest version that document reported, not the last version shipped:
/// a change still inside its debounce window has already applied, so the
/// diagnostics cover the newer text and their version field names it.
#[tokio::test]
async fn a_republish_carries_the_newest_reported_version() {
    timeout(Duration::from_secs(120), async {
        let a = document_uri("ds_lsp_republish_version_a");
        let b = document_uri("ds_lsp_republish_version_b");
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        tokio::spawn(async move {
            ds_lsp::serve(stdin, stdout)
                .await
                .expect("the server serves");
        });

        send(
            &mut client,
            &request(
                1,
                "initialize",
                &json!({"processId": null, "rootUri": null, "capabilities": {}}),
            ),
        )
        .await;
        assert!(expect_id(&mut client, 1).await.get("error").is_none());
        send(&mut client, &notification("initialized", &json!({}))).await;

        send(
            &mut client,
            &notification(
                "textDocument/didOpen",
                &json!({"textDocument": {
                    "uri": a,
                    "languageId": "dreamscript",
                    "version": 1,
                    "text": "const one = 1\n",
                }}),
            ),
        )
        .await;
        assert_eq!(published(&mut client, &a).await["version"], 1);

        // Opening the second document republishes the first at its own
        // last reported version: nothing changed, so the tag stays 1.
        send(
            &mut client,
            &notification(
                "textDocument/didOpen",
                &json!({"textDocument": {
                    "uri": b,
                    "languageId": "dreamscript",
                    "version": 1,
                    "text": "const two = 2\n",
                }}),
            ),
        )
        .await;
        let mut republished = None;
        for _ in 0..2 {
            let message = serde_json::from_str::<Value>(&recv(&mut client).await).expect("JSON");
            if message["method"] != "textDocument/publishDiagnostics" {
                continue;
            }
            let params = message["params"].clone();
            if params["uri"] == a {
                republished = Some(params);
            }
        }
        let republished = republished.expect("the first document republishes");
        assert_eq!(republished["version"], 1, "{republished}");

        // A change inside the debounce window applies at once; the close
        // of the second document then republishes the first, before its
        // own scheduled publish fires. The republish carries version 2.
        send(
            &mut client,
            &notification(
                "textDocument/didChange",
                &json!({
                    "textDocument": {"uri": a, "version": 2},
                    "contentChanges": [{
                        "text": "const uno = 1\n",
                    }],
                }),
            ),
        )
        .await;
        send(
            &mut client,
            &notification(
                "textDocument/didClose",
                &json!({"textDocument": {"uri": b}}),
            ),
        )
        .await;
        let refreshed = published(&mut client, &a).await;
        assert_eq!(
            refreshed["version"], 2,
            "the republish names the text it covers: {refreshed}"
        );

        send(&mut client, &request(2, "shutdown", &json!({}))).await;
        expect_id(&mut client, 2).await;
        send(&mut client, &notification("exit", &json!({}))).await;
    })
    .await
    .expect("the cycle finishes");
}
