//! The `ds lsp` argv contract, pinned from the binary's own face: the bare
//! subcommand serves the protocol over stdin and stdout and exits cleanly
//! when the client disconnects (end of input after an `initialize`), while
//! the `--stdio` spelling the language client would append to a transport-
//! naming description is refused as an unexpected argument. The editor
//! ships a description that names no transport exactly so the appended
//! argv is `ds lsp` alone; these two pins hold both sides of that pair
//! across any client or CLI change that would drift them apart.

use std::{
    env,
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// The wait bound for a serve or a refusal: generous against a cold
/// cache, small enough that a wedged process fails loudly instead of
/// hanging the suite.
const WAIT: Duration = Duration::from_secs(120);

/// The `ds` binary, run from the crate directory the way a client would.
fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command
}

/// One `initialize` request framed the way the protocol's transport
/// carries it: a `Content-Length` header block, then the JSON body.
fn initialize_request() -> String {
    let body = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","#,
        r#""params":{"processId":null,"capabilities":{},"rootUri":null}}"#,
    );
    format!("Content-Length: {}\r\n\r\n{}", body.len(), body)
}

/// Detaches one reader over an output pipe, so a talkative child cannot
/// wedge on a full pipe while the wait polls; the text lands when the
/// pipe closes.
fn drain<R: Read + Send + 'static>(pipe: R) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        let mut pipe = pipe;
        let _ = pipe.read_to_string(&mut text);
        text
    })
}

/// Runs `ds` with `args` over piped streams, feeding `input` on stdin and
/// closing it, then waits bounded for the exit.
fn run_lsp(args: &[&str], input: &[u8]) -> (String, String, std::process::ExitStatus) {
    use std::io::Write as _;
    let mut child = ds()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary spawns");
    child
        .stdin
        .as_mut()
        .expect("stdin pipes")
        .write_all(input)
        .expect("the input writes");
    drop(child.stdin.take());

    let stdout = drain(child.stdout.take().expect("stdout pipes"));
    let stderr = drain(child.stderr.take().expect("stderr pipes"));

    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(status) = child.try_wait().expect("the wait probes") {
            return (
                stdout.join().expect("the stdout reader joins"),
                stderr.join().expect("the stderr reader joins"),
                status,
            );
        }
        assert!(
            Instant::now() < deadline,
            "the process never exits within {WAIT:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The face the editor relies on: `ds lsp` with no extra arguments serves
/// the protocol, answers `initialize`, and exits cleanly when the client
/// end of the stream closes.
#[test]
fn bare_lsp_serves_initialize_and_exits_clean_at_eof() {
    let (out, err, status) = run_lsp(&["lsp"], initialize_request().as_bytes());
    assert!(
        status.success(),
        "a disconnect ends the server cleanly (stderr: {err})"
    );
    assert!(
        out.contains("\"jsonrpc\":\"2.0\""),
        "the server answers on stdout: {out}"
    );
    assert!(
        out.contains("\"id\":1"),
        "the answer replies to the request's id: {out}"
    );
}

/// The refused face: `ds lsp --stdio` — the argv a stdio-transport
/// description would produce — dies before any protocol traffic with
/// clap's unexpected-argument report and a nonzero status.
#[test]
fn the_stdio_flag_refuses_as_an_unexpected_argument() {
    let (out, err, status) = run_lsp(&["lsp", "--stdio"], b"");
    assert!(
        !status.success(),
        "the flag refuses with a nonzero status (stdout: {out})"
    );
    assert!(
        err.contains("unexpected argument"),
        "the refusal names the shape: {err}"
    );
    assert!(err.contains("--stdio"), "the refusal names the flag: {err}");
    assert!(
        !out.contains("\"jsonrpc\""),
        "no protocol answer rides a refused argv: {out}"
    );
}
