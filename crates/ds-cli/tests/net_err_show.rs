//! The net_err show face end to end through the `ds` binary: the
//! derived `show` over the enum's one written head renders the
//! failure class legibly, so an `is net_err` narrowing interpolates
//! and prints the class (`refused` from a dead port, `timeout` from a
//! silent peer's cut deadline) without the five-arm match every
//! fallible row otherwise demands. Hermetic: loopback peers, no
//! external network.

use std::{env, fs, net::TcpListener, path::PathBuf, process::Command, thread, time::Duration};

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
    support::shared_dir("ds-cli-net-err-show-cache-")
}

/// The connect-and-render source: the `is net_err` narrowing holds the
/// failure's own spelling, interpolation and the `show` member each
/// rendering it.
const RENDER_SOURCE: &str = r#"fn main() -> int {{
  const h = net_connect("127.0.0.1", {port})
  if h is net_err {{
    println("connect failed: $h")
    println(h.show())
    return 0
  }}
  const cut = recv_deadline(h, 50_000_000, 64)
  if cut is net_err {{
    println("recv failed: $cut")
    println(cut.show())
    return 0
  }}
  println("the silent peer answered inside the deadline")
  1
}}
"#;

/// A connect against a dead port answers the `refused` class rendered
/// legibly — the two renderings agreeing.
#[test]
fn stdfurn_net_err_show_renders_refused_legibly() {
    let dir = support::guarded_dir("ds-cli-net-err-show-refused-");
    let file = dir.join("refused_render.ds");
    for _ in 0..8 {
        // bind, note, drop: the port answers connects with a reset
        let held = TcpListener::bind("127.0.0.1:0").expect("the held probe");
        let port = held.local_addr().expect("bound address").port();
        drop(held);
        fs::write(&file, RENDER_SOURCE.replace("{port}", &port.to_string()))
            .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "the refused connect never halts: status {:?} stdout {stdout}",
            out.status.code()
        );
        let lines: Vec<&str> = stdout.lines().collect();
        if lines.contains(&"connect failed: refused") && lines.contains(&"refused") {
            let _ = fs::remove_dir_all(&dir);
            return;
        }
        // a parallel suite member re-bound the port mid-flight: the
        // connect landed, so re-pick
    }
    panic!("no dead loopback port answered the refused class");
}

/// A deadline cut on a silent connected peer answers the `timeout`
/// class rendered legibly — the narrowing holding over the recv's
/// wider union.
#[test]
fn stdfurn_net_err_show_renders_timeout_legibly() {
    let dir = support::guarded_dir("ds-cli-net-err-show-timeout-");
    let file = dir.join("timeout_render.ds");
    for _ in 0..8 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let port = listener.local_addr().expect("bound address").port();
        // the silent peer: takes the run's connection, holds it quiet
        // past the source's deadline
        let peer = thread::spawn(move || {
            let (sock, _) = listener.accept().expect("the run's connection");
            thread::sleep(Duration::from_millis(500));
            drop(sock);
        });
        fs::write(&file, RENDER_SOURCE.replace("{port}", &port.to_string()))
            .expect("source writes");
        let out = ds().arg("run").arg(&file).output().expect("ds run spawns");
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "the cut never halts: status {:?} stdout {stdout}",
            out.status.code()
        );
        let lines: Vec<&str> = stdout.lines().collect();
        if lines.contains(&"recv failed: timeout") && lines.contains(&"timeout") {
            peer.join().expect("peer lands");
            let _ = fs::remove_dir_all(&dir);
            return;
        }
        peer.join().expect("peer lands");
        // the connect never landed: re-pick
    }
    panic!("no silent loopback peer answered the timeout class");
}
