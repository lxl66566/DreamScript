//! The source-level socket deadlines through `ds run`: the CLI installs
//! the platform's reactor, so `recv_deadline` on a silent peer answers
//! the net taxonomy's own timeout class within the bound the source
//! named (never the host's fixed 3s), a plain recv on the same
//! connection still lands the peer's write, a saturated peer cuts
//! `send_deadline`, and a quiet listener cuts `accept_deadline`.
//! Hermetic: loopback port-0 binds, a late-writing peer, no external
//! network.

use std::{
    env, fs,
    io::Write,
    net::TcpListener,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command
}

/// A private per-test script-cache root: spawned runs never read or
/// write a real user cache directory, and the caller's exit removes
/// it. The test's own tag keys the root — concurrent runs never share
/// a cache.
fn test_cache(tag: &str) -> PathBuf {
    support::shared_dir(&format!("ds-cli-net-deadline-{tag}-cache-"))
}

/// Runs the source through `ds run`, answering (stdout, whether the run
/// succeeded). The wall clock bounds the call: a deadline member that
/// only ever cut at the host's fixed 3s bound would blow past these.
fn run_source(tag: &str, name: &str, source: &str) -> (String, bool, String) {
    let dir = support::guarded_dir(&format!("ds-cli-net-deadline-{tag}-"));
    let file = dir.join(name);
    fs::write(&file, source).expect("source writes");
    let started = Instant::now();
    let mut command = ds();
    command.env("DS_CACHE", test_cache(tag));
    let out = command
        .arg("run")
        .arg(&file)
        .output()
        .expect("ds run spawns");
    let elapsed = started.elapsed();
    let _ = fs::remove_dir_all(&dir);
    assert!(
        elapsed < Duration::from_secs(10),
        "the run outran every deadline the source named: {elapsed:?}"
    );
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The silent peer: takes the run's connection, holds it quiet past the
/// source's deadline, then writes — the cut answers first, the plain
/// recv after.
fn silent_then_writer(listener: TcpListener) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let (mut sock, _) = listener.accept().expect("the run's connection");
        thread::sleep(Duration::from_millis(300));
        sock.write_all(b"from the peer").expect("peer writes");
        sock.flush().expect("peer flushes");
        // the connection stays open past the run's plain recv
        thread::sleep(Duration::from_millis(2000));
    })
}

/// `recv_deadline` on a silent peer answers `net_err::timeout` within
/// the bound, and a plain `recv` on the same connection still lands the
/// peer's late write.
#[test]
fn a_deadline_recv_cuts_a_silent_peer_and_a_plain_recv_still_lands() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
    let port = listener.local_addr().expect("local address").port();
    let peer = silent_then_writer(listener);
    let source = format!(
        r#"fn main() -> int {{
  const h = net_connect("127.0.0.1", {port})
  if h is net_err {{
    println("connect failed")
    return 2
  }}
  const cut = recv_deadline(h, 100_000_000, 256)
  match cut {{
    timeout => println("cut"),
    refused => println("recv refused"),
    addr_in_use => println("recv addr_in_use"),
    reset => println("recv reset"),
    net_other {{ msg }} => println("recv other ${{msg}}"),
    utf8_err => println("utf8"),
    text => println("early ${{text}}"),
  }}
  const back = recv(h, 256)
  match back {{
    timeout => println("recv lost"),
    refused => println("back refused"),
    addr_in_use => println("back addr_in_use"),
    reset => println("back reset"),
    net_other {{ msg }} => println("back other ${{msg}}"),
    utf8_err => println("recv utf8"),
    text => println("${{text}}"),
  }}
  0
}}
"#
    );
    let (stdout, ok, stderr) = run_source("recv", "recv_deadline.ds", &source);
    assert!(ok, "the run failed: {stdout} {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        lines.contains(&"cut"),
        "the deadline recv never answered the timeout class: {stdout:?}"
    );
    assert!(
        lines.contains(&"from the peer"),
        "the plain recv after the cut never landed the write: {stdout:?}"
    );
    assert!(
        !lines.iter().any(|line| line.starts_with("early ")),
        "the silent peer answered inside the deadline: {stdout:?}"
    );
    peer.join().expect("peer lands");
}

/// `send_deadline` on a saturated receiver answers the timeout class:
/// the peer never reads, the loopback buffers fill, the cut lands
/// within the bound the source named.
#[test]
fn a_send_deadline_cuts_on_a_saturated_receiver() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
    let port = listener.local_addr().expect("local address").port();
    // the peer accepts and never reads: the kernel buffers are the
    // only room the run's sends have
    let peer = thread::spawn(move || {
        let (_sock, _) = listener.accept().expect("the run's connection");
        thread::sleep(Duration::from_millis(3000));
    });
    let source = format!(
        r#"// the send loop over the narrowed handle: the loop body sees the
// helper's own parameter, never the caller's union
fn drain (h: net_handle) -> int {{
  const chunk = "x".pad_right(65536, 'x')
  var full = false
  var turns = 0
  while !full && turns < 1024 {{
    const r = send_deadline(h, 50_000_000, chunk)
    match r {{
      timeout => {{ full = true }}
      _ => {{ }}
    }}
    turns = turns + 1
  }}
  turns
}}

fn main() -> int {{
  const h = net_connect("127.0.0.1", {port})
  if h is net_err {{
    println("connect failed")
    return 2
  }}
  const turns = drain(h)
  if turns < 1024 {{
    println("saturated")
  }} else {{
    println("never filled")
  }}
  0
}}
"#
    );
    let (stdout, ok, stderr) = run_source("send", "send_deadline.ds", &source);
    assert!(ok, "the run failed: {stdout} {stderr}");
    assert!(
        stdout.lines().any(|line| line == "saturated"),
        "the saturated receiver never cut the send deadline: {stdout:?} {stderr}"
    );
    peer.join().expect("peer lands");
}

/// `accept_deadline` on a quiet listener answers the timeout class
/// within the bound: nobody dials, the wheel fires the wait.
#[test]
fn an_accept_deadline_cuts_on_a_quiet_listener() {
    let source = r#"fn main() -> int {
  const l = net_listen("127.0.0.1", 0)
  if l is net_err {
    println("bind failed")
    return 2
  }
  const c = accept_deadline(l, 100_000_000)
  match c {
    timeout => println("no one came"),
    refused => println("refused"),
    addr_in_use => println("addr in use"),
    reset => println("reset"),
    net_other { msg } => println("other ${msg}"),
    _ => println("accepted"),
  }
  0
}
"#
    .to_owned();
    let (stdout, ok, stderr) = run_source("accept", "accept_deadline.ds", &source);
    assert!(ok, "the run failed: {stdout} {stderr}");
    assert!(
        stdout.lines().any(|line| line == "no one came"),
        "the quiet listener never answered the timeout class: {stdout:?}"
    );
}
