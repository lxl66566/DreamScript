//! The package-wide publish over an edit: every open document of one
//! workspace root shares its package's namespace, so a change that moves
//! a name's verdict republishes the documents still open — a duplicate
//! an edit retires must not survive as the other document's stale
//! marker.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, DuplexStream},
    time::timeout,
};
use tower_lsp::lsp_types::Url;

/// One member document under a staged `ds.pkg`: the manifest keeps the
/// registration off the entry-script reading (a script synthesizes
/// `main`, and two script entries duplicate it regardless of the edit).
/// Both documents ride one package root — the per-root package grain
/// keeps separate roots' names apart, so the shared-namespace fanout
/// this suite pins needs both files inside the one root.
fn document(file: &str) -> Url {
    let dir = std::env::temp_dir().join(format!("ds_lsp_edit_fanout-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the staged directory creates");
    std::fs::write(
        dir.join("ds.pkg"),
        "name = \"probe\"\nversion = \"0.1.0\"\n",
    )
    .expect("the manifest writes");
    Url::from_file_path(dir.join(file)).expect("the temp path carries a file URI")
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

async fn expect_id(stream: &mut DuplexStream, id: u64) -> Value {
    loop {
        let message: Value =
            serde_json::from_str(&recv(stream).await).expect("the message is JSON");
        if message["id"] == id {
            return message;
        }
    }
}

/// The next publish for `uri` within `secs`, every other message dropped.
async fn published_within(stream: &mut DuplexStream, uri: &Url, secs: u64) -> Option<Value> {
    timeout(Duration::from_secs(secs), async {
        loop {
            let message: Value =
                serde_json::from_str(&recv(stream).await).expect("the message is JSON");
            if message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["uri"] == uri.as_str()
            {
                return message["params"].clone();
            }
        }
    })
    .await
    .ok()
}

fn codes(params: &Value) -> Vec<String> {
    params["diagnostics"]
        .as_array()
        .map(|diags| {
            diags
                .iter()
                .filter_map(|diag| diag["code"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// An edit retires the duplicate two open documents report: the edited
/// document clears through its own debounced publish, and the other one
/// re-clears through the same window's fanout — its marker never
/// outlives the edit that moved the verdict.
#[tokio::test]
async fn an_edit_republishes_the_documents_still_open() {
    timeout(Duration::from_secs(120), async {
        let a = document("main.ds");
        let b = document("other.ds");
        let (server, mut client) = tokio::io::duplex(64 << 10);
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
        let first = published_within(&mut client, &a, 30)
            .await
            .expect("a publishes");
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
        let opened_b = published_within(&mut client, &b, 30)
            .await
            .expect("b publishes");
        assert!(
            codes(&opened_b).iter().any(|code| code == "DS2005"),
            "the duplicate publishes in b: {opened_b}"
        );
        let refreshed_a = published_within(&mut client, &a, 5)
            .await
            .expect("a republishes");
        assert!(
            codes(&refreshed_a).iter().any(|code| code == "DS2005"),
            "the duplicate publishes in a: {refreshed_a}"
        );

        // b's edit renames the duplicate away: b's debounced publish clears
        // b's marker, and a re-clears through the same window's fanout.
        send(
            &mut client,
            &notification(
                "textDocument/didChange",
                &json!({"textDocument": {"uri": b, "version": 2},
                        "contentChanges": [{"text": "const uno = 2\n"}]}),
            ),
        )
        .await;
        let cleared_b = published_within(&mut client, &b, 5)
            .await
            .expect("b republishes");
        assert!(
            codes(&cleared_b).is_empty(),
            "b's own publish clears: {cleared_b}"
        );
        let cleared_a = published_within(&mut client, &a, 5)
            .await
            .expect("a republishes");
        assert!(
            codes(&cleared_a).is_empty(),
            "a's stale duplicate re-clears: {cleared_a}"
        );

        send(&mut client, &request(2, "shutdown", &json!({}))).await;
        expect_id(&mut client, 2).await;
        send(&mut client, &notification("exit", &json!({}))).await;
    })
    .await
    .expect("the cycle finishes");
}

/// A duplicate didOpen on an open document re-anchors the publish gate:
/// the open notification states the client's version numbering afresh,
/// so a reopen whose counter starts behind the last shipped tag ships
/// its own publish and the next change's publish — the gate never
/// strands the document behind a stale tag it would otherwise freeze
/// under until the client's versions climbed past it.
#[tokio::test]
async fn a_duplicate_open_re_anchors_the_publish_gate() {
    timeout(Duration::from_secs(120), async {
        let a = document("gate_main.ds");
        let (server, mut client) = tokio::io::duplex(64 << 10);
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

        // The first open anchors the numbering high: its publish ships.
        send(
            &mut client,
            &notification(
                "textDocument/didOpen",
                &json!({"textDocument": {
                    "uri": a,
                    "languageId": "dreamscript",
                    "version": 5,
                    "text": "const one = 1\n",
                }}),
            ),
        )
        .await;
        let first = published_within(&mut client, &a, 30)
            .await
            .expect("a publishes");
        assert_eq!(first["version"], 5, "{first}");

        // The duplicate open restarts the numbering behind the shipped
        // tag: the re-anchor ships at the new counter instead of
        // dropping, and the gate stands on the new numbering from here.
        send(
            &mut client,
            &notification(
                "textDocument/didOpen",
                &json!({"textDocument": {
                    "uri": a,
                    "languageId": "dreamscript",
                    "version": 1,
                    "text": "const uno = 1\n",
                }}),
            ),
        )
        .await;
        let reanchored = published_within(&mut client, &a, 30)
            .await
            .expect("the duplicate open publishes");
        assert_eq!(
            reanchored["version"], 1,
            "the re-anchored open's publish ships: {reanchored}"
        );

        // The new numbering climbs: the change's debounced publish
        // ships at 2, where a gate stuck on the stale tag 5 would drop
        // it and every publish after until the counter caught up.
        send(
            &mut client,
            &notification(
                "textDocument/didChange",
                &json!({"textDocument": {"uri": a, "version": 2},
                        "contentChanges": [{"text": "const uno = 2\n"}]}),
            ),
        )
        .await;
        let changed = published_within(&mut client, &a, 5)
            .await
            .expect("the re-anchored numbering publishes");
        assert_eq!(
            changed["version"], 2,
            "the gate stands on the new numbering: {changed}"
        );

        send(&mut client, &request(2, "shutdown", &json!({}))).await;
        expect_id(&mut client, 2).await;
        send(&mut client, &notification("exit", &json!({}))).await;
    })
    .await
    .expect("the cycle finishes");
}
