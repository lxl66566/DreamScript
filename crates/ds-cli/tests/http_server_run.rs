//! The @std http face's smoke pins through `ds run`: the fixture
//! server binds port 0 (the bound address on stdout, so the parallel
//! suite never collides), and every pin speaks raw HTTP/1.1 over a
//! loopback socket — the same wire traffic a curl drive sends, hermetic
//! and deterministic, no external client binary. The pins cover the
//! first slice's re-verify plan: the keep-alive sequence on one
//! connection, the percent-decoded echo, the Content-Length body
//! count, the 404, and eight parallel connections; the zero-length read
//! (the peer's end of file) pins the terminal answer the read loop
//! must never recurse on. Each pin kills its server child by exact pid
//! and waits on it.

use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

mod support;

/// One raw HTTP response read off the socket: the status code, the
/// header map (names lowercased), and the content-length body.
struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    /// The first header value carrying the name, none over a miss.
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The server child's face: the child the drop kills by exact pid.
struct Server {
    child: Child,
    port: u16,
}

impl Server {
    /// Whether the server child still runs: the zero-length read pins
    /// read it after their sockets closed, so a trap that killed the
    /// process fails the pin.
    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Spawns the fixture server over a private cache root and reads its
/// bound address, inside a bounded wait so a wedged child fails the
/// pin instead of hanging it.
fn spawn_server() -> Server {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ds"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("DS_CACHE", support::shared_dir("ds-cli-http-cache-"))
        .arg("run")
        .arg("tests/fixtures/http_server.ds")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the ds binary spawns the fixture server");
    let stdout = child.stdout.take().expect("the server's stdout pipes");
    let mut lines = BufReader::new(stdout).lines();
    let bound = lines.next().expect("the server prints its bound address");
    let bound = bound.expect("the bound-address line reads");
    let port = bound
        .strip_prefix("listening on 127.0.0.1:")
        .and_then(|port| port.parse::<u16>().ok())
        .expect("the bound address spells the host:port report");
    Server { child, port }
}

/// Dials the server, inside a bounded retry so a slow bind never
/// flakes the pin.
fn dial(port: u16) -> std::net::TcpStream {
    for _ in 0..200 {
        if let Ok(stream) = std::net::TcpStream::connect(("127.0.0.1", port)) {
            return stream;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("the server never answered the dial");
}

/// Writes the request and reads one response: the status line, the
/// headers up to the blank line, then exactly the content-length body.
fn round_trip(stream: &mut std::net::TcpStream, request: &str) -> Reply {
    stream
        .write_all(request.as_bytes())
        .expect("the request writes");
    let mut raw = Vec::new();
    let mut byte = [0; 1];
    while !raw.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(0) | Err(_) => break,
            Ok(_) => raw.push(byte[0]),
        }
    }
    let head = String::from_utf8_lossy(&raw).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .expect("the status line spells the code");
    let mut headers = Vec::new();
    let mut length = 0;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim().to_owned();
        if name == "content-length" {
            length = value.parse().expect("content-length spells a count");
        }
        headers.push((name, value));
    }
    let mut body = vec![0; length];
    if length > 0 {
        stream.read_exact(&mut body).expect("the body reads");
    }
    Reply {
        status,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

/// One GET request's wire text, keep-alive by default.
fn get(target: &str) -> String {
    format!("GET {target} HTTP/1.1\r\nHost: ds\r\n\r\n")
}

/// Spawns the pool-stop fixture the way [`spawn_server`] spawns the
/// smoke one, answering the child untouched (the pin reads its exit).
fn spawn_pool_stop() -> Child {
    Command::new(env!("CARGO_BIN_EXE_ds"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("DS_CACHE", support::shared_dir("ds-cli-http-cache-"))
        .arg("run")
        .arg("tests/fixtures/http_pool_stop.ds")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the ds binary spawns the pool fixture")
}

/// The worker-pool stop: one answered round, then the fixture's
/// bounded accept window expires, the pool owner closes the rendezvous
/// channel, the parked workers wake with an element or the `none`
/// miss and stop, and the nursery joins — the process exits 0 on its
/// own with `stopped` printed, never a hung pool blocking the join.
#[test]
fn http_the_worker_pool_stops_when_the_owner_closes_the_channel() {
    let mut child = spawn_pool_stop();
    let stdout = child
        .stdout
        .take()
        .expect("the pool fixture's stdout pipes");
    let mut lines = BufReader::new(stdout).lines();
    let bound = lines.next().expect("the bound-address line reads");
    let bound = bound.expect("the bound address spells");
    let port = bound
        .strip_prefix("listening on 127.0.0.1:")
        .and_then(|port| port.parse::<u16>().ok())
        .expect("the pool fixture's bound address");
    // the pool's worker answers a raw line over the accepted socket,
    // the rendezvous hand-off's own proof
    let mut stream = dial(port);
    stream.write_all(b"hi\n").expect("the probe writes");
    let mut raw = Vec::new();
    let mut byte = [0; 1];
    while raw.last() != Some(&b'\n') {
        match stream.read(&mut byte) {
            Ok(0) | Err(_) => break,
            Ok(_) => raw.push(byte[0]),
        }
    }
    assert_eq!(
        String::from_utf8_lossy(&raw),
        "pool ok\n",
        "the accepted connection crossed the pool and answered"
    );
    // the accept window (300ms) expires with no client behind it; the
    // bounded wait gives the join six seconds before the pin fails
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut tail = String::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "the pool never joined: {tail}");
        if let Some(status) = child.try_wait().expect("the child's status reads") {
            assert!(status.success(), "the pool stopped clean: {status} {tail}");
            break;
        }
        thread::sleep(Duration::from_millis(50));
        if let Some(line) = lines.by_ref().next() {
            tail.push_str(&line.expect("the line reads"));
            tail.push('\n');
        }
    }
    assert!(
        tail.contains("stopped"),
        "the join answered after the workers stopped: {tail}"
    );
}

/// The plain hello round: the 200 body, the content-length header, and
/// the keep-alive connection header the HTTP/1.1 default carries.
#[test]
fn http_hello_answers_over_the_landed_face() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/hello"));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "hello");
    assert_eq!(reply.header("content-length"), Some("5"));
    assert_eq!(reply.header("connection"), Some("keep-alive"));
    assert!(server.alive(), "the server runs behind the answered round");
}

/// Two requests on one connection: both answer over the one stream,
/// and the second's `Connection: close` header ends the stream after
/// its body.
#[test]
fn http_keepalive_answers_a_sequence_on_one_connection() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let first = round_trip(&mut stream, &get("/hello"));
    assert_eq!(first.body, "hello");
    assert_eq!(first.header("connection"), Some("keep-alive"));
    let second = round_trip(
        &mut stream,
        "GET /echo/second HTTP/1.1\r\nHost: ds\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(second.body, "second");
    assert_eq!(second.header("connection"), Some("close"));
    let mut tail = [0; 8];
    let read = stream
        .read(&mut tail)
        .expect("the closed stream reads its end");
    assert_eq!(read, 0, "the connection ends after the close answer");
    assert!(server.alive(), "the server runs behind the closed round");
}

/// The percent-decoded echo: the target's escapes decode before the
/// handler reads them.
#[test]
fn http_percent_echo_decodes_the_target() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/echo/a%20b%21c"));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "a b!c");
    assert!(server.alive());
}

/// The Content-Length body: the POST body's byte count reaches the
/// handler as bytes, including the bytes the head's read already
/// carried.
#[test]
fn http_post_counts_the_content_length_body() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(
        &mut stream,
        "POST /len HTTP/1.1\r\nHost: ds\r\nContent-Length: 10\r\n\r\n0123456789",
    );
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "10");
    assert!(server.alive());
}

/// The unknown target answers 404 with the reason phrase.
#[test]
fn http_unknown_target_answers_404() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/nope"));
    assert_eq!(reply.status, 404);
    assert_eq!(reply.body, "not found");
    assert!(server.alive());
}

/// Eight connections in parallel, each answering its request over the
/// keep-alive default.
#[test]
fn http_eight_parallel_connections_all_answer() {
    let mut server = spawn_server();
    let port = server.port;
    let peers: Vec<_> = (0..8)
        .map(|i| {
            thread::spawn(move || {
                let mut stream = dial(port);
                let reply = round_trip(&mut stream, &get(&format!("/echo/peer{i}")));
                (reply.status, reply.body)
            })
        })
        .collect();
    for (i, peer) in peers.into_iter().enumerate() {
        let (status, body) = peer.join().expect("the peer joins");
        assert_eq!(status, 200, "peer {i} answers");
        assert_eq!(body, format!("peer{i}"));
    }
    assert!(server.alive());
}

/// The peer's end of file is terminal: a connection that closes
/// without a request ends its worker's read loop without recursing,
/// and the server keeps answering the next connection.
#[test]
fn http_a_zero_length_read_ends_the_connection_and_the_server_answers() {
    let mut server = spawn_server();
    let gone = dial(server.port);
    drop(gone);
    let mut half = dial(server.port);
    half.write_all(b"GET /hel")
        .expect("the partial head writes");
    drop(half);
    thread::sleep(Duration::from_millis(100));
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/hello"));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "hello");
    assert!(server.alive(), "the zero-length reads answered terminal");
}
