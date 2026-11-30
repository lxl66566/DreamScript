//! The net face's connection half through `ds run` (the parked-connect
//! round): the CLI installs the platform's reactor, so a source's
//! `net_connect` and plain `http_get` ride the parked machines — the
//! raw socket's non-blocking connect and the staged exchange — instead
//! of blocking the drive; the `net_listener` face's `local_addr` op
//! reports a port-0 bind's live address. Hermetic: loopback ports,
//! peers on threads, no external network; a connect or bind racing the
//! parallel suite's port steals re-picks its port.

use std::{
    env, fs,
    io::{BufRead as _, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::Command,
    thread,
    time::Duration,
};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", test_cache());
    command
}

/// A private per-thread script-cache root: spawned runs never read or
/// write a real user cache directory, and the thread's exit removes it.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-net-connect-cache-")
}

/// The net_err match arms every fallible row of the sources below
/// spells (a bare fallible call cannot stand as a block's own answer).
const ERR_ARMS: &str = "    timeout => println(\"timeout\")\n    refused => \
                        println(\"refused\")\n    addr_in_use => println(\"addr in use\")\n    \
                        reset => println(\"reset\")\n    net_other { msg } => \
                        println(\"other\")\n    utf8_err => println(\"utf8\")\n";

/// A port with nothing bound on it: bind, note, drop.
fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
    listener.local_addr().expect("bound address").port()
}

/// A scheduled run's echo client: connect to the pre-bound peer, send a
/// line, answer the reply.
#[test]
fn a_scheduled_run_parks_its_connect_and_speaks_with_the_peer() {
    let dir = support::guarded_dir("ds-cli-net-connect-");
    let file = dir.join("echo_client.ds");
    for _ in 0..8 {
        let port = free_port();
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the peer rebinds");
        // the peer serves one connection: read the line it expects,
        // echo it back
        let peer = thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the peer accepts");
            sock.set_read_timeout(Some(Duration::from_secs(30)))
                .expect("timeout");
            let mut buf = [0; 4];
            let mut got = 0;
            while got < buf.len() {
                match sock.read(&mut buf[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got += n,
                }
            }
            sock.write_all(&buf[..got]).expect("the peer echoes");
            buf[..got].to_vec()
        });
        let arms = ERR_ARMS;
        fs::write(
            &file,
            format!(
                "fn main() -> int {{\n  const c = net_connect(\"127.0.0.1\", {port})\n  if c is \
                 net_err {{\n    println(\"connect failed\")\n    return 2\n  }}\n  send(c, \
                 \"ping\")\n  const r = recv(c, 64)\n  match r {{\n{arms}\n    text => \
                 println(\"got: ${{text}}\")\n  }}\n  0\n}}\n",
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        // a stolen port answers the connect's refusal before the peer
        // serves: re-pick and retry
        if stdout.contains("connect failed") {
            peer.join().expect("peer lands");
            continue;
        }
        assert!(
            out.status.success(),
            "status {:?} stdout {stdout} stderr {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.lines().any(|line| line == "got: ping"),
            "stdout {stdout:?}"
        );
        assert_eq!(
            peer.join().expect("peer lands"),
            b"ping",
            "the parked connection's send reached the peer"
        );
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port answered the connect");
}

/// A parked connect against a dead port answers the `refused` class
/// without halting — the machine's wake, not the deadline, drawing the
/// line, and the union's class arm naming it.
#[test]
fn a_parked_connect_to_a_dead_port_answers_the_refused_class() {
    let dir = support::guarded_dir("ds-cli-net-refused-");
    let file = dir.join("refused.ds");
    for _ in 0..8 {
        // bind, note, drop: the port answers connects with a reset
        let held = TcpListener::bind("127.0.0.1:0").expect("the held probe");
        let port = held.local_addr().expect("bound address").port();
        drop(held);
        fs::write(
            &file,
            format!(
                "fn main() -> int {{\n  const c = net_connect(\"127.0.0.1\", {port})\n  match c \
                 {{\n    refused => println(\"refused\")\n    timeout => println(\"timeout\")\n    \
                 addr_in_use => println(\"addr in use\")\n    reset => println(\"reset\")\n    \
                 net_other {{ msg }} => println(\"other: ${{msg}}\")\n    _ => \
                 println(\"connected\")\n  }}\n  0\n}}\n"
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            out.status.success(),
            "the refused connect never halts: status {:?} stdout {stdout}",
            out.status.code()
        );
        if stdout.lines().any(|line| line == "refused") {
            let _ = fs::remove_dir_all(&dir);
            return;
        }
        // a parallel suite member re-bound the port mid-flight: the
        // connect landed, so re-pick
    }
    panic!("no dead loopback port answered the refused class");
}

/// `timeout(net_connect(...))` composes over the connect's union
/// answer: the race's result carries the net classes beside the deadline
/// and the adopted handle member reaches the success arm live, so the
/// send/recv ride the connection the race delivered.
#[test]
fn the_race_composes_over_the_connects_union_answer() {
    let dir = support::guarded_dir("ds-cli-net-connect-race-");
    let file = dir.join("raced_connect.ds");
    for _ in 0..8 {
        let port = free_port();
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the peer rebinds");
        let peer = thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the peer accepts");
            sock.set_read_timeout(Some(Duration::from_secs(30)))
                .expect("timeout");
            let mut buf = [0; 4];
            let mut got = 0;
            while got < buf.len() {
                match sock.read(&mut buf[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got += n,
                }
            }
            sock.write_all(&buf[..got]).expect("the peer echoes");
            buf[..got].to_vec()
        });
        fs::write(
            &file,
            format!(
                r#"fn main() -> int {{
  const r = timeout(5000000000, () => {{
    const c = net_connect("127.0.0.1", {port})
    c
  }})
  match r {{
    timed_out => println("timed out")
    timeout => println("timeout")
    refused => println("refused")
    addr_in_use => println("addr in use")
    reset => println("reset")
    net_other {{ msg }} => println("other: ${{msg}}")
    h => {{
      send(h, "ping")
      const back = recv(h, 64)
      match back {{
        timeout => println("recv timeout")
        refused => println("recv refused")
        addr_in_use => println("recv addr in use")
        reset => println("recv reset")
        net_other {{ msg }} => println("recv other: ${{msg}}")
        utf8_err => println("recv utf8")
        text => println("got: ${{text}}")
      }}
    }}
  }}
  0
}}
"#
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if stdout.contains(&format!("net_connect 127.0.0.1:{port}:")) {
            peer.join().expect("peer lands");
            continue;
        }
        assert!(
            out.status.success(),
            "status {:?} stdout {stdout} stderr {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.lines().any(|line| line == "got: ping"),
            "the adopted handle served the exchange: stdout {stdout:?}"
        );
        assert_eq!(
            peer.join().expect("peer lands"),
            b"ping",
            "the raced connection's send reached the peer"
        );
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port answered the raced connect");
}

/// A scheduled plain fetch rides the parked exchange machine: the
/// staged connect, the request drain, and the response reads to the
/// local server's close — the body on stdout.
#[test]
fn a_scheduled_run_parks_its_plain_fetch() {
    let dir = support::guarded_dir("ds-cli-net-fetch-");
    let file = dir.join("fetch.ds");
    for _ in 0..8 {
        let port = free_port();
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the server rebinds");
        // the one-shot HTTP server: read the request to its blank line,
        // answer close-delimited (the drop the close the machine reads)
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the server accepts");
            sock.set_read_timeout(Some(Duration::from_secs(30)))
                .expect("timeout");
            let mut seen = vec![0; 1024];
            let mut got = 0;
            while got < seen.len() {
                match sock.read(&mut seen[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        got += n;
                        if seen[..got].windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    },
                }
            }
            sock.write_all(
                b"HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\nhello from the parked fetch",
            )
            .expect("the server writes");
        });
        fs::write(
            &file,
            format!(
                "fn main() -> int {{\n  const r = http_get(\"http://127.0.0.1:{port}/hello\")\n  \
                 if r is net_err {{\n    println(\"failed\")\n    return 1\n  }}\n  \
                 println(\"status ${{r.status}}\")\n  \
                 println(r.headers.get(\"content-type\").unwrap_or(\"none\"))\n  \
                 println(r.body)\n  0\n}}\n"
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if stdout.contains(&format!("http_get http://127.0.0.1:{port}")) {
            server.join().expect("server lands");
            continue;
        }
        assert!(
            out.status.success(),
            "status {:?} stdout {stdout} stderr {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let lines: Vec<&str> = stdout.lines().collect();
        assert!(
            lines.contains(&"status 200"),
            "the status line parses into the record: stdout {stdout:?}"
        );
        assert!(
            lines.contains(&"text/plain"),
            "the header map answers its name: stdout {stdout:?}"
        );
        assert!(
            lines.contains(&"hello from the parked fetch"),
            "stdout {stdout:?}"
        );
        server.join().expect("server lands");
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port served the fetch");
}

/// A non-2xx status is data, never a failure: the response answers with
/// the sent status and the body the close delivered, the program
/// exiting clean over the branch the caller owns.
#[test]
fn a_non_2xx_status_answers_as_data() {
    let dir = support::guarded_dir("ds-cli-net-fetch-404-");
    let file = dir.join("fetch_404.ds");
    for _ in 0..8 {
        let port = free_port();
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the server rebinds");
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the server accepts");
            sock.set_read_timeout(Some(Duration::from_secs(30)))
                .expect("timeout");
            let mut seen = vec![0; 1024];
            let mut got = 0;
            while got < seen.len() {
                match sock.read(&mut seen[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        got += n;
                        if seen[..got].windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    },
                }
            }
            sock.write_all(b"HTTP/1.0 404 Not Found\r\nContent-Length: 6\r\n\r\nmissed!!")
                .expect("the server writes");
        });
        fs::write(
            &file,
            format!(
                "fn main() -> int {{\n  const r = http_get(\"http://127.0.0.1:{port}/gone\")\n  \
                 if r is net_err {{\n    println(\"failed\")\n    return 1\n  }}\n  \
                 println(\"status ${{r.status}}\")\n  println(r.body)\n  0\n}}\n"
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if stdout.contains(&format!("http_get http://127.0.0.1:{port}")) {
            server.join().expect("server lands");
            continue;
        }
        assert!(
            out.status.success(),
            "status {:?} stdout {stdout} stderr {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let lines: Vec<&str> = stdout.lines().collect();
        assert!(
            lines.contains(&"status 404"),
            "the sent status is the payload: stdout {stdout:?}"
        );
        assert!(
            lines.contains(&"missed"),
            "the length frames the body over the close tail: stdout {stdout:?}"
        );
        server.join().expect("server lands");
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port served the 404");
}

/// A transport failure rides the err union member: a dead port's
/// connect refusal answers the `refused` class, the program exiting
/// clean through its own handling.
#[test]
fn a_dead_port_answers_the_refused_class() {
    let dir = support::guarded_dir("ds-cli-net-fetch-dead-");
    let file = dir.join("fetch_dead.ds");
    for _ in 0..8 {
        let port = free_port();
        fs::write(
            &file,
            format!(
                "fn main() -> int {{\n  const r = http_get(\"http://127.0.0.1:{port}/x\")\n  if r \
                 is net_err {{\n    println(\"failed\")\n    return 0\n  }}\n  println(\"got \
                 ${{r.status}}\")\n  1\n}}\n"
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if stdout.contains(&format!("http_get http://127.0.0.1:{port}")) {
            continue;
        }
        assert!(
            out.status.success(),
            "status {:?} stdout {stdout} stderr {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.lines().any(|line| line == "failed"),
            "the refusal is the err member: stdout {stdout:?}"
        );
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port stayed dead for the refusal");
}

/// A response past the 1 MiB cap refuses on the `net_other` floor with
/// its documented message, the program exiting clean through its own
/// handling.
#[test]
fn an_over_cap_response_answers_the_other_floor() {
    let dir = support::guarded_dir("ds-cli-net-fetch-cap-");
    let file = dir.join("fetch_cap.ds");
    for _ in 0..8 {
        let port = free_port();
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the server rebinds");
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the server accepts");
            sock.set_read_timeout(Some(Duration::from_secs(30)))
                .expect("timeout");
            let mut seen = vec![0; 1024];
            let mut got = 0;
            while got < seen.len() {
                match sock.read(&mut seen[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        got += n;
                        if seen[..got].windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    },
                }
            }
            let head = b"HTTP/1.0 200 OK\r\n\r\n";
            let _ = sock.write_all(head);
            let chunk = vec![b'x'; 64 * 1024];
            for _ in 0..20 {
                if sock.write_all(&chunk).is_err() {
                    break;
                }
            }
        });
        fs::write(
            &file,
            format!(
                "fn main() -> int {{\n  const r = http_get(\"http://127.0.0.1:{port}/big\")\n  if \
                 r is net_err {{\n    println(\"failed\")\n    return 0\n  }}\n  println(\"got \
                 ${{r.status}}\")\n  1\n}}\n"
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if stdout.contains(&format!("http_get http://127.0.0.1:{port}")) {
            server.join().expect("server lands");
            continue;
        }
        assert!(
            out.status.success(),
            "status {:?} stdout {stdout} stderr {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.lines().any(|line| line == "failed"),
            "the cap is a refusal the caller handles: stdout {stdout:?}"
        );
        server.join().expect("server lands");
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port served the over-cap body");
}

/// The binary face moves bytes as they stand: `send_bytes` stages the
/// payload (the 0xFF/0xFE tail invalid as text), `recv_bytes` answers
/// the echoed block whole, the string face unchanged beside them.
#[test]
fn the_binary_faces_round_trip_the_bytes_as_they_stand() {
    let dir = support::guarded_dir("ds-cli-net-binary-");
    let file = dir.join("binary.ds");
    for _ in 0..8 {
        let port = free_port();
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the peer rebinds");
        let peer = thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the peer accepts");
            sock.set_read_timeout(Some(Duration::from_secs(30)))
                .expect("timeout");
            let mut buf = [0; 4];
            let mut got = 0;
            while got < buf.len() {
                match sock.read(&mut buf[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got += n,
                }
            }
            sock.write_all(&buf[..got]).expect("the peer echoes");
            buf[..got].to_vec()
        });
        fs::write(
            &file,
            format!(
                "fn main() -> int {{\n  const c = net_connect(\"127.0.0.1\", {port})\n  if c \
                 is net_err {{\n    println(\"connect failed\")\n    return 2\n  }}\n  const \
                 payload = bytes_of([b'H', b'i', b'\\u{{ff}}', b'\\u{{fe}}'])\n  const sent = \
                 send_bytes(c, payload)\n  if sent is net_err {{\n    println(\"send \
                 failed\")\n    return 2\n  }}\n  const r = recv_bytes(c, 64)\n  if r is \
                 net_err {{\n    println(\"recv failed\")\n    return 2\n  }}\n  \
                 println(\"len ${{r.len()}}\")\n  println(\"${{r}}\")\n  0\n}}\n"
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if stdout.contains("connect failed") {
            peer.join().expect("peer lands");
            continue;
        }
        assert!(
            out.status.success(),
            "status {:?} stdout {stdout} stderr {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let lines: Vec<&str> = stdout.lines().collect();
        assert!(
            lines.contains(&"len 4"),
            "the echoed block answers whole: stdout {stdout:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("255, 254")),
            "the bytes render as they stand: stdout {stdout:?}"
        );
        assert_eq!(peer.join().expect("peer lands"), b"Hi\xff\xfe");
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port served the binary round trip");
}

/// The string recv on an invalid-UTF-8 payload answers the taxonomy's
/// own `utf8_err` tag — never a net class, never mangled text — the
/// match naming the class beside the net set.
#[test]
fn the_string_recv_answers_an_invalid_payload_the_utf8_class() {
    let dir = support::guarded_dir("ds-cli-net-utf8-");
    let file = dir.join("utf8.ds");
    for _ in 0..8 {
        let port = free_port();
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the peer rebinds");
        let peer = thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the peer accepts");
            sock.set_read_timeout(Some(Duration::from_secs(30)))
                .expect("timeout");
            let mut buf = [0; 4];
            let mut got = 0;
            while got < buf.len() {
                match sock.read(&mut buf[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got += n,
                }
            }
            sock.write_all(b"\xff\xfe\x00ok")
                .expect("the peer answers binary");
        });
        fs::write(
            &file,
            format!(
                "fn main() -> int {{\n  const c = net_connect(\"127.0.0.1\", {port})\n  if c is \
                 net_err {{\n    println(\"connect failed\")\n    return 2\n  }}\n  const s = \
                 send(c, \"ping\")\n  if s is net_err {{\n    println(\"send failed\")\n    \
                 return 2\n  }}\n  const r = recv(c, 64)\n  match r {{\n    timeout => \
                 println(\"timeout\")\n    refused => println(\"refused\")\n    addr_in_use => \
                 println(\"addr in use\")\n    reset => println(\"reset\")\n    net_other {{ msg \
                 }} => println(\"other\")\n    utf8_err => println(\"utf8\")\n    text => \
                 println(\"got: ${{text}}\")\n  }}\n  0\n}}\n"
            ),
        )
        .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if stdout.contains("connect failed") {
            peer.join().expect("peer lands");
            continue;
        }
        assert!(
            out.status.success(),
            "status {:?} stdout {stdout} stderr {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.lines().any(|line| line == "utf8"),
            "the invalid payload names the utf8 class: stdout {stdout:?}"
        );
        peer.join().expect("peer lands");
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port served the binary payload");
}

/// The port-0 bind's report: `local_addr` answers the bound address on
/// stdout, and the address is live — the test dials the reported port
/// and the program's parked accept serves it.
#[test]
fn a_port_zero_bind_reports_its_live_local_address() {
    let dir = support::guarded_dir("ds-cli-net-local-addr-");
    let file = dir.join("port_zero.ds");
    let arms = ERR_ARMS;
    fs::write(
        &file,
        format!(
            "fn main() -> int {{\n  const l = net_listen(\"127.0.0.1\", 0)\n  if l is net_err \
             {{\n    println(\"bind failed\")\n    return 2\n  }}\n  println(local_addr(l))\n  \
             const c = accept(l)\n  if c is net_err {{\n    println(\"accept failed\")\n    \
             return 2\n  }}\n  const r = recv(c, 64)\n  match r {{\n{arms}\n    text => {{\n      \
             send(c, \"echo: ${{text}}\")\n      println(\"server got: ${{text}}\")\n    }}\n  \
             }}\n  0\n}}\n",
        ),
    )
    .expect("source writes");
    // the run parks on its accept after printing the address, so the
    // address streams off the child's stdout (println's newline the
    // line-buffered flush point) and the dial happens mid-run
    let mut child = ds()
        .arg("run")
        .arg(&file)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("ds run spawns");
    let mut stdout_reader = std::io::BufReader::new(child.stdout.take().expect("piped stdout"));
    let mut reported = String::new();
    stdout_reader
        .read_line(&mut reported)
        .expect("the address line streams");
    let reported = reported.trim().to_owned();
    let port: u16 = reported
        .rsplit(':')
        .next()
        .unwrap_or_default()
        .parse()
        .unwrap_or_else(|_| panic!("the reported address renders host:port: {reported:?}"));
    assert!(
        port != 0,
        "a port-0 bind reports its bound port: {reported}"
    );
    let mut sock = TcpStream::connect(("127.0.0.1", port)).expect("the reported port dials");
    let mut echoed = vec![0; "echo: hi".len()];
    sock.write_all(b"hi").expect("the dialer sends");
    sock.set_read_timeout(Some(Duration::from_secs(30)))
        .expect("timeout");
    let mut got = 0;
    while got < echoed.len() {
        match sock.read(&mut echoed[got..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => got += n,
        }
    }
    echoed.truncate(got);
    assert_eq!(echoed, b"echo: hi", "the reported address served the dial");
    // the rest of the run's own words (the receipt line) and a clean exit
    let mut rest = String::new();
    stdout_reader
        .read_to_string(&mut rest)
        .expect("the rest streams");
    let out = child.wait_with_output().expect("the run lands");
    assert!(
        out.status.success(),
        "status {:?} rest {rest:?} stderr {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        rest.lines().any(|line| line == "server got: hi"),
        "the rest of stdout {rest:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}
