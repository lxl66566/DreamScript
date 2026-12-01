//! The net face's server half through `ds run` (the server surface
//! round): the CLI installs the platform's reactor, so a source's
//! accept parks on the bound listener instead of blocking the drive —
//! the single-thread executor waits on the reactor, the peer's late
//! connection wakes the parked accept, and the accepted connection
//! owns the `net_handle` face in full (send/recv over it, the closing
//! deinit at scope exit — no explicit close anywhere, the exit still
//! clean). Hermetic: a loopback port, a peer thread dialing late, no
//! external network; the port re-picks on an addr-in-use bind the
//! parallel suite can steal.

use std::{
    env, fs,
    io::{Read, Write},
    net::TcpStream,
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
    support::shared_dir("ds-cli-net-server-cache-")
}

/// The echo-server source: bind, accept (a park under the reactor), echo
/// the peer's line back, answer the receipt line. No explicit close:
/// the two deinits fire at `main`'s scope exit, a clean exit their pin.
/// The handle constructors answer their unions: each failure narrows
/// away with a printed line and a nonzero status, the success word the
/// linear handle the rest of the body uses.
fn source(port: u16) -> String {
    format!(
        r#"fn main() -> int {{
  const l = net_listen("127.0.0.1", {port})
  if l is net_err {{
    println("bind failed")
    return 2
  }}
  const c = accept(l)
  if c is net_err {{
    println("accept failed")
    return 2
  }}
  const r = recv(c, 64)
  match r {{
    timeout => println("timeout")
    refused => println("refused")
    addr_in_use => println("addr in use")
    reset => println("reset")
    net_other {{ msg }} => println("other")
    utf8_err => println("utf8")
    text => {{
      send(c, "echo: ${{text}}")
      println("server got: ${{text}}")
    }}
  }}
  0
}}
"#
    )
}

/// A port with nothing bound on it: bind, note, drop.
fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("loopback bind");
    listener.local_addr().expect("bound address").port()
}

/// The peer dials late (the program's accept parks first), sends its
/// line, and answers what the server echoed back.
fn late_peer(port: u16) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(250));
        for _ in 0..200 {
            if let Ok(mut sock) = TcpStream::connect(("127.0.0.1", port)) {
                sock.write_all(b"ping").expect("peer sends");
                let mut echoed = vec![0; 10];
                let mut got = 0;
                while got < echoed.len() {
                    match sock.read(&mut echoed[got..]) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got += n,
                    }
                }
                echoed.truncate(got);
                return echoed;
            }
            thread::sleep(Duration::from_millis(25));
        }
        Vec::new()
    })
}

/// A held port answers the `addr_in_use` class without halting: the
/// union's failure arm names the class, the run ends clean.
#[test]
fn a_held_port_answers_the_addr_in_use_class() {
    let held = std::net::TcpListener::bind("127.0.0.1:0").expect("the held probe");
    let port = held.local_addr().expect("bound address").port();
    let dir = support::guarded_dir("ds-cli-net-bind-");
    let file = dir.join("bind.ds");
    fs::write(
        &file,
        format!(
            "fn main() -> int {{\n  const r = net_listen(\"127.0.0.1\", {port})\n  \
             match r {{\n    addr_in_use => println(\"addr in use\")\n    timeout => \
             println(\"timeout\")\n    refused => println(\"refused\")\n    reset => \
             println(\"reset\")\n    net_other {{ msg }} => println(\"other: ${{msg}}\")\n    \
             l => println(\"bound ${{local_addr(l)}}\")\n  }}\n  0\n}}\n"
        ),
    )
    .expect("source writes");
    let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "the union answer never halts: status {:?} stdout {stdout}",
        out.status.code()
    );
    assert!(
        stdout.lines().any(|line| line == "addr in use"),
        "the bound port answers the class: stdout {stdout:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The unprovisioned upgrade answers its own net floor: the CLI host pins
/// no server identity (a server certificate is the host's own to pin), so
/// `accept_tls` answers the `net_other` class carrying the refusal
/// message, clean-exiting through a match arm.
#[test]
fn an_unprovisioned_accept_tls_answers_its_refusal() {
    let dir = support::guarded_dir("ds-cli-net-accept-tls-");
    fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("accept_tls.ds");
    fs::write(
        &file,
        r#"fn main() -> int {
  const l = net_listen("127.0.0.1", 0)
  if l is net_err {
    println("bind failed")
    return 2
  }
  const c = accept_tls(l)
  match c {
    net_other { msg } => println("other: ${msg}")
    timeout => println("timeout")
    refused => println("refused")
    addr_in_use => println("addr in use")
    reset => println("reset")
    _ => println("upgraded")
  }
  0
}
"#,
    )
    .expect("source writes");
    let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "the union answer never halts: status {:?} stdout {stdout}",
        out.status.code()
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.ends_with("tls refused: the host installed no server config")),
        "the unprovisioned upgrade answers its floor: stdout {stdout:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The closed listener's accept answers the unknown-listener floor: the
/// raw close seam (the deinit's own idempotent twin) closes the bound
/// listener before the accept reads it, and the union's floor arm answers
/// cleanly instead of halting.
#[test]
fn a_closed_listener_answers_the_net_floor() {
    let dir = support::guarded_dir("ds-cli-net-accept-");
    fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("accept.ds");
    fs::write(
        &file,
        r#"fn main() -> int {
  const l = net_listen("127.0.0.1", 0)
  if l is net_err {
    println("bind failed")
    return 2
  }
  net_listener_close(l.lid)
  const c = accept(l)
  match c {
    net_other { msg } => println("other: ${msg}")
    timeout => println("timeout")
    refused => println("refused")
    addr_in_use => println("addr in use")
    reset => println("reset")
    _ => println("accepted")
  }
  0
}
"#,
    )
    .expect("source writes");
    let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "the union answer never halts: status {:?} stdout {stdout}",
        out.status.code()
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.ends_with("net_accept 0: unknown listener 0")),
        "the closed listener answers its floor: stdout {stdout:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// An accept whose configured bound expires answers `timed_out`: the
/// race's deadline cuts the parked accept, whose answer union carries
/// the io taxonomy's deadline beside the net classes.
#[test]
fn an_expired_accept_bound_answers_the_timed_out_class() {
    let dir = support::guarded_dir("ds-cli-net-accept-bound-");
    fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("bound.ds");
    fs::write(
        &file,
        r#"fn main() -> int {
  const l = net_listen("127.0.0.1", 0)
  if l is net_err {
    println("bind failed")
    return 2
  }
  const lid = l.lid
  const r = timeout(50000000, () => {
    const c = net_accept(lid)
    c
  })
  match r {
    timed_out => println("timed out")
    timeout => println("timeout")
    refused => println("refused")
    addr_in_use => println("addr in use")
    reset => println("reset")
    net_other { msg } => println("other: ${msg}")
    _ => println("accepted")
  }
  0
}
"#,
    )
    .expect("source writes");
    // the bridge flag parks the accept wherever the platform ships no
    // readiness driver, so the race's deadline can cut it; beside a
    // driver the flag is inert
    let out = ds()
        .arg("run")
        .arg("--threadpool-bridge")
        .arg(&file)
        .output()
        .expect("ds run spawns");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "the deadline answer never halts: status {:?} stdout {stdout} stderr {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.lines().any(|line| line == "timed out"),
        "the expired accept answers the deadline: stdout {stdout:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_scheduled_run_parks_its_accept_and_serves_the_peer() {
    let dir = support::guarded_dir("ds-cli-net-server-");
    fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("echo_server.ds");
    for _ in 0..8 {
        let port = free_port();
        let peer = late_peer(port);
        fs::write(&file, source(port)).expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        // a stolen port answers the bind's class before the peer
        // dials: re-pick and retry
        if stdout.contains("bind failed") {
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
            stdout.lines().any(|line| line == "server got: ping"),
            "stdout {stdout:?}"
        );
        assert_eq!(
            peer.join().expect("peer lands"),
            b"echo: ping",
            "the accepted connection's send reaches the peer"
        );
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    panic!("no free loopback port answered the bind");
}
