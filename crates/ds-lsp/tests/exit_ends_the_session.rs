//! The exit lifecycle: after `shutdown` answers and the `exit`
//! notification lands, the server ends while the client still holds the
//! pipe open — a client that reuses or keeps the pipe sees a server
//! that answered its last request and then actually terminated, not
//! one parked on a stdin EOF that never comes.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, DuplexStream},
    time::timeout,
};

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

/// Reads messages until the request's answer arrives, discarding any
/// notification in between.
async fn expect(stream: &mut DuplexStream, id: u64) -> Value {
    loop {
        let message: Value =
            serde_json::from_str(&recv(stream).await).expect("the message is JSON");
        if message["id"] == id {
            return message;
        }
    }
}

/// The cycle ends the server over an open pipe: the handshake, the
/// shutdown answer, the exit notification, and then the server future
/// completes with the client's side of the duplex still held.
#[tokio::test]
async fn exit_ends_the_server_over_an_open_pipe() {
    timeout(Duration::from_secs(60), async {
        let (server, mut client) = tokio::io::duplex(16 << 10);
        let (stdin, stdout) = tokio::io::split(server);
        let handle = tokio::spawn(async move {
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
        expect(&mut client, 1).await;
        send(&mut client, &notification("initialized", &json!({}))).await;

        // The shutdown cycle: the request carries no params at all (a
        // params object is a protocol error).
        send(
            &mut client,
            r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#,
        )
        .await;
        let reply = expect(&mut client, 2).await;
        assert!(reply.get("error").is_none(), "{reply}");
        send(&mut client, &notification("exit", &json!({}))).await;

        // The pipe stays open; the server must still end.
        timeout(Duration::from_secs(15), handle)
            .await
            .expect("the server ends after exit without a stdin EOF")
            .expect("the server task joins");
    })
    .await
    .expect("the cycle finishes");
}
