//! The `--threadpool-bridge` flag through the `ds` binary: the CLI hosts
//! claim the bridge's door on a host where `platform_default()` answers
//! no driver, and where a driver answers the reactor keeps the door and
//! the flag is ignored. This dev host (Linux) carries the epoll driver,
//! so the pins here are the accepted-and-inert rows — the flag parses on
//! `ds run`/`ds repl`/`ds dev`/`ds test` and changes nothing the reactor
//! owns; the
//! driverless rows pin at the door's own seam beside `ds-vm`'s bridge
//! tests. Hermetic: a loopback port, a late-dialing peer, no external
//! network.

use std::{
    env, fs,
    io::{Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Command, Stdio},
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
    support::shared_dir("ds-cli-bridge-cache-")
}

/// The echo server over one accept: bind, accept (a park under the
/// reactor), echo the peer's line, print the receipt, exit 0.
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

/// The flag runs the echo server end-to-end and answers the same bytes
/// `ds run` without it answers: accepted on this driver-bearing host,
/// inert beside the reactor that owns the door.
#[test]
fn the_flag_runs_inert_beside_the_driver() {
    let dir = support::guarded_dir("ds-cli-bridge-run-");
    let run = |flag: bool| {
        let port = free_port();
        let file = dir.join("bridge_echo.ds");
        fs::write(&file, source(port)).expect("source writes");
        let mut command = ds();
        command.arg("run").arg(&file);
        if flag {
            command.arg("--threadpool-bridge");
        }
        let peer = late_peer(port);
        let out = command.output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            out.status.success(),
            "the run exits clean: status {:?} stdout {stdout}",
            out.status.code()
        );
        assert_eq!(
            peer.join().expect("the peer lands"),
            b"echo: ping".to_vec(),
            "the echo round trip landed"
        );
        assert!(
            stdout.lines().any(|line| line == "server got: ping"),
            "the receipt prints: stdout {stdout:?}"
        );
        stdout
    };
    let plain = run(false);
    let flagged = run(true);
    assert_eq!(
        plain, flagged,
        "the flag changes nothing where a driver stands"
    );
}

/// The repl takes the flag: the session starts and evaluates a line, the
/// door install behind it never refusing.
#[test]
fn the_repl_takes_the_flag() {
    let mut child = ds()
        .arg("repl")
        .arg("--threadpool-bridge")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary spawns");
    child
        .stdin
        .as_mut()
        .expect("stdin pipes")
        .write_all(b"1 + 1\n")
        .expect("the input writes");
    let out = child.wait_with_output().expect("the session drains");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success(),
        "the session exits cleanly: {stdout}{stderr}"
    );
    assert!(
        stderr.contains("DreamScript repl"),
        "the banner rides stderr: {stderr}"
    );
    assert!(stdout.contains("2\n: int"), "the line answers: {stdout}");
}

/// The dev host takes the flag: without `--hot` the entry runs once and
/// the command exits.
#[test]
fn the_dev_takes_the_flag() {
    let dir = support::guarded_dir("ds-cli-bridge-dev-");
    let file = dir.join("dev_flag.ds");
    fs::write(
        &file,
        "fn main() -> int {\n  println(\"flag dev\")\n  0\n}\n",
    )
    .expect("source writes");
    let out = ds()
        .arg("dev")
        .arg("--threadpool-bridge")
        .arg(&file)
        .output()
        .expect("ds dev spawns");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "the run exits clean: stdout {stdout}");
    assert!(
        stdout.contains("flag dev"),
        "the entry ran: stdout {stdout:?}"
    );
}

/// The test runner takes the flag: the runner parses the scheduler asks,
/// and the per-test re-entry it spawns takes the forwarded asks too — a
/// child that refused a flag would fail the run here.
#[test]
fn the_test_runner_takes_the_flag() {
    let dir = support::guarded_dir("ds-cli-bridge-test-");
    fs::create_dir_all(dir.join("tests")).expect("tests/ writes");
    fs::write(
        dir.join("tests/bridge_flag.ds"),
        "fn main() -> int {\n  println(\"flag test\")\n  0\n}\n",
    )
    .expect("source writes");
    let out = ds()
        .arg("test")
        .arg("--threadpool-bridge")
        .arg("--multithread-executor")
        .arg("--par")
        .arg(&dir)
        .output()
        .expect("ds test spawns");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "the run exits clean: stdout {stdout}");
    assert!(
        stdout.contains("test bridge_flag.ds ... ok"),
        "the test ran: stdout {stdout:?}"
    );
    assert!(
        stdout.contains("test result: ok"),
        "the summary closes: {stdout:?}"
    );
}
