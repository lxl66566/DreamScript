//! The reading-parity pins over the protocol surface: an open
//! document's published diagnostics answer the reading the file's own
//! run takes — the manifest-beside signal `ds run` keys — so a bare
//! overlap file (a top-level `const` beside a fn that reads it)
//! publishes the fold's DS2004 exactly where the entry run refuses,
//! and the same bytes beside a `ds.pkg` keep the package reading where
//! the fn reads the const clean.

use std::{path::Path, time::Duration};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, DuplexStream},
    time::timeout,
};

/// The document URI, spelled from a real path: the server syncs `file://`
/// documents only, and the path need not exist on disk (the server never
/// reads behind a URI) except where a test stages a manifest beside it.
/// The pid suffix keeps concurrent lane gates off each other's temp
/// paths, the spelling the handshake pin took.
fn document_uri(stem: &str) -> String {
    let path = std::env::temp_dir().join(format!("{stem}-{}.ds", std::process::id()));
    lsp_types_url(&path)
}

fn lsp_types_url(path: &Path) -> String {
    tower_lsp::lsp_types::Url::from_file_path(path)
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

/// Reads messages until the opened document's diagnostics publish.
async fn published(stream: &mut DuplexStream, uri: &str) -> Value {
    loop {
        let message: Value =
            serde_json::from_str(&recv(stream).await).expect("the message is JSON");
        if message["method"] == "textDocument/publishDiagnostics" && message["params"]["uri"] == uri
        {
            return message["params"]["diagnostics"].clone();
        }
    }
}

/// The whole session for one document: handshake, didOpen, the published
/// diagnostics. The merged ambient is the production registration, so a
/// bare use resolves and the pins read the file's own reading alone.
async fn diagnostics_for(uri: &str, text: &str) -> Value {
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
    let reply = expect_id(&mut client, 1).await;
    assert_eq!(
        reply["result"]["capabilities"]["hoverProvider"], true,
        "{reply}"
    );
    send(&mut client, &notification("initialized", &json!({}))).await;
    send(
        &mut client,
        &notification(
            "textDocument/didOpen",
            &json!({"textDocument": {
                "uri": uri,
                "languageId": "dreamscript",
                "version": 1,
                "text": text,
            }}),
        ),
    )
    .await;
    published(&mut client, uri).await
}

/// Reads messages until the one request id's answer arrives.
async fn expect_id(stream: &mut DuplexStream, id: u64) -> Value {
    loop {
        let message: Value =
            serde_json::from_str(&recv(stream).await).expect("the message is JSON");
        if message["id"] == id {
            return message;
        }
    }
}

/// The overlap spelling: both readings parse, and the entry reading —
/// a bare file's — hides the const inside the synthesized `main`, so
/// the fn's use of it is the DS2004 the entry run refuses. The editor
/// publishes the same verdict.
#[tokio::test]
async fn a_bare_overlap_file_publishes_the_run_s_refusal() {
    timeout(Duration::from_secs(120), async {
        let uri = document_uri("ds_lsp_reading_bare");
        let diags = diagnostics_for(&uri, "const a = 1\nfn f() { a }\n").await;
        let list = diags.as_array().expect("the diagnostics are a list");
        assert!(
            list.iter().any(|diag| diag["code"] == "DS2004"),
            "the fold's unknown name publishes like the run's: {diags}"
        );
    })
    .await
    .expect("the session answers");
}

/// The same bytes beside a `ds.pkg` keep the package reading: the const
/// stays a declaration the fn reads, and the publish carries no
/// diagnostics — the package check's own clean answer.
#[tokio::test]
async fn a_manifest_beside_the_file_keeps_the_package_reading() {
    timeout(Duration::from_secs(120), async {
        let dir = std::env::temp_dir().join(format!("ds_lsp_reading_pkg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the package dir creates");
        std::fs::write(
            dir.join("ds.pkg"),
            "name = \"lsp_pkg\"\nversion = \"0.1.0\"\n",
        )
        .expect("the manifest writes");
        let main = dir.join("main.ds");
        std::fs::write(&main, "const a = 1\nfn f() { a }\n").expect("the member source writes");
        let uri = lsp_types_url(&main);
        let diags = diagnostics_for(&uri, "const a = 1\nfn f() { a }\n").await;
        let list = diags.as_array().expect("the diagnostics are a list");
        assert!(
            list.iter().all(|diag| diag["code"] != "DS2004"),
            "the package reading keeps the const a declaration: {diags}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    })
    .await
    .expect("the session answers");
}
