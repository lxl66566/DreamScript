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
/// header map (names lowercased), and the body decoded per its
/// framing — the declared content-length read exact, the chunked
/// coding's size lines consumed and the pieces joined (the server's
/// own framing: lowercase hex, no extensions, no trailers).
struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
    chunked: bool,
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
    let mut length: Option<usize> = None;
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
            length = value.parse().ok();
        }
        headers.push((name, value));
    }
    let chunked = headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value.eq_ignore_ascii_case("chunked"));
    let mut body = Vec::new();
    if chunked {
        loop {
            let size = read_line(stream);
            let size =
                usize::from_str_radix(size.trim(), 16).expect("the chunk size line spells hex");
            if size == 0 {
                break;
            }
            let mut piece = vec![0; size];
            stream
                .read_exact(&mut piece)
                .expect("the chunk piece reads");
            body.extend_from_slice(&piece);
            let mut crlf = [0; 2];
            stream
                .read_exact(&mut crlf)
                .expect("the chunk's CRLF reads");
        }
        // the trailer section: the server writes none, the blank line
        // closing it
        let mut byte = [0; 1];
        let mut trailer = Vec::new();
        while !trailer.ends_with(b"\r\n") {
            match stream.read(&mut byte) {
                Ok(0) | Err(_) => break,
                Ok(_) => trailer.push(byte[0]),
            }
        }
    } else if let Some(length) = length {
        body.resize(length, 0);
        if length > 0 {
            stream.read_exact(&mut body).expect("the body reads");
        }
    }
    Reply {
        status,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
        chunked,
    }
}

/// One CRLF-terminated line read byte-wise off the stream.
fn read_line(stream: &mut std::net::TcpStream) -> String {
    let mut line = Vec::new();
    let mut byte = [0; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                line.push(byte[0]);
                if line.ends_with(b"\r\n") {
                    break;
                }
            },
        }
    }
    String::from_utf8_lossy(&line)
        .trim_end_matches('\r')
        .trim_end_matches('\n')
        .to_owned()
}

/// Whether curl rides on the host: the curl pins speak the wire
/// through the real client when the binary exists and skip quietly
/// when it does not — the raw socket pins carry the framing coverage.
fn curl_available() -> bool {
    Command::new("curl")
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .is_ok_and(|out| out.status.success())
}

/// One curl drive over the paths off the fixture's loopback base, the
/// extra args staged ahead of the URLs; the pin fails over a failed
/// transfer.
fn curl(base: &str, extra: &[&str], paths: &[&str]) -> std::process::Output {
    let mut args: Vec<String> = extra.iter().copied().map(str::to_owned).collect();
    for path in paths {
        args.push(format!("{base}{path}"));
    }
    let out = Command::new("curl")
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("curl spawns");
    assert!(
        out.status.success(),
        "the transfer answers: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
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
    assert!(
        reply.chunked,
        "the undecorated body rides the chunked default"
    );
    assert_eq!(reply.header("transfer-encoding"), Some("chunked"));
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

/// The router's first slice face: the table answers in order, the
/// segment param captures, the query drops, the 405 and the exact
/// segment count each pin the ruling.
#[test]
fn http_the_router_answers_the_table_in_order() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/hello"));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "hello");
    assert!(server.alive());
}

/// The segment param: the `:text` capture percent-decodes into the
/// handler's params map, the query string dropped from the path
/// before the segments match.
#[test]
fn http_the_router_captures_the_segment_param_and_drops_the_query() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/echo/a%20b?q=x"));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "a b");
    assert!(server.alive());
}

/// A path a pattern matches but the method does not: the router
/// answers 405, the path-matched-method-not ruling.
#[test]
fn http_a_method_mismatch_on_a_known_path_answers_405() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/len"));
    assert_eq!(reply.status, 405);
    assert_eq!(reply.body, "method not allowed");
    assert!(server.alive());
}

/// Segment counts match exactly: a trailing slash is one more
/// (empty) segment, never folded away.
#[test]
fn http_a_trailing_slash_is_a_segment_and_answers_404() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/hello/"));
    assert_eq!(reply.status, 404);
    assert_eq!(reply.body, "not found");
    assert!(server.alive());
}

/// The chunked default through a real client: the 10000-char body
/// rides three chunked pieces and curl reassembles it intact.
#[test]
fn http_curl_reads_the_chunked_body_across_pieces() {
    if !curl_available() {
        eprintln!("curl missing: the pin skips");
        return;
    }
    let mut server = spawn_server();
    let out = curl(
        &format!("http://127.0.0.1:{}", server.port),
        &["-s", "--max-time", "10"],
        &["/big"],
    );
    let body = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(body.chars().count(), 10000, "the whole body reassembles");
    assert!(
        body.starts_with("head"),
        "the first piece leads the body: {:?}",
        body.get(..8).unwrap_or(&body)
    );
    assert!(
        body.ends_with("tail"),
        "the last piece closes the body: {:?}",
        body.get(body.len().saturating_sub(8)..).unwrap_or(&body)
    );
    assert!(server.alive());
}

/// Keep-alive across the chunked default through a real client: one
/// connection serves both transfers, curl reporting the reuse on the
/// second.
#[test]
fn http_curl_reuses_the_connection_across_the_chunked_response() {
    if !curl_available() {
        eprintln!("curl missing: the pin skips");
        return;
    }
    let mut server = spawn_server();
    let out = curl(
        &format!("http://127.0.0.1:{}", server.port),
        &["-s", "-v", "--max-time", "10"],
        &["/hello", "/echo/x"],
    );
    let body = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(body, "hellox", "both bodies arrive in order");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        // the wording moves between curl majors: 8.x "Reusing", older "Re-using"
        stderr.contains("eusing existing"),
        "the second transfer reuses the connection: {stderr}"
    );
    assert!(server.alive());
}

/// The identity shape through a real client: the handler's declared
/// content-length rides verbatim and no transfer-encoding follows.
#[test]
fn http_curl_reads_the_identity_content_length_response() {
    if !curl_available() {
        eprintln!("curl missing: the pin skips");
        return;
    }
    let mut server = spawn_server();
    let out = curl(
        &format!("http://127.0.0.1:{}", server.port),
        &["-s", "-D", "-", "-o", "/dev/null", "--max-time", "10"],
        &["/fixed"],
    );
    let headers = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    assert!(
        headers.contains("content-length: 5"),
        "the declared count rides: {headers}"
    );
    assert!(
        !headers.contains("transfer-encoding"),
        "no chunked framing over the declared count: {headers}"
    );
    assert!(server.alive());
}

/// The explicit content-length keeps the identity shape on the raw
/// wire: the header rides verbatim, the body unframed, and the
/// connection keeps answering across the response.
#[test]
fn http_the_explicit_content_length_keeps_the_identity_framing() {
    let mut server = spawn_server();
    let mut stream = dial(server.port);
    let reply = round_trip(&mut stream, &get("/fixed"));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "fixed");
    assert!(!reply.chunked);
    assert_eq!(reply.header("content-length"), Some("5"));
    let second = round_trip(&mut stream, &get("/hello"));
    assert_eq!(second.body, "hello");
    assert!(second.chunked, "keep-alive survives the identity round");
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
