//! A deinit-carrying value read out of a borrow cannot seed a second
//! claim: the `var` slot, the constructor element, and a generic body's
//! answer each copy the value out of a window that does not own it, so
//! the run would fire the hook twice. The checker refuses the two
//! reproductions with DS3005, and the consuming twin — a `move` parameter
//! or a `move`-mode generic identity — transfers the claim and fires the
//! hook exactly once.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", support::shared_dir("ds-cli-deinit-copy-cache-"));
    command
}

/// Writes one script under a guarded temp dir and answers its path.
fn script(tag: &str, text: &str) -> PathBuf {
    let dir = support::guarded_dir(&format!("ds-cli-deinit-copy-{tag}-"));
    let file = dir.join("probe.ds");
    fs::write(&file, text).expect("the script writes");
    file
}

fn run(file: &Path) -> Output {
    ds().args(["run", file.to_str().expect("script path is UTF-8")])
        .output()
        .expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The shared deinit-bearing shape.
const RES: &str = concat!(
    "struct res: ~Copyable {\n",
    "  id: int\n",
    "  deinit { println(\"dying ${self.id}\") }\n",
    "}\n",
    "\n",
);

/// A refused source never lowers: the linearity diagnostic names DS3005
/// and the hook prints nothing.
fn refuses(tag: &str, body: &str) {
    let out = run(&script(tag, &format!("{RES}{body}")));
    assert_ne!(out.status.code(), Some(0), "{tag}: the source refuses");
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("DS3005"),
        "{tag}: the refusal names DS3005:\n{stderr}"
    );
    assert!(
        !text(&out.stdout).contains("dying"),
        "{tag}: no hook fires before the refusal:\n{}",
        text(&out.stdout)
    );
}

#[test]
fn a_var_binding_over_a_borrowed_parameter_refuses_before_the_run() {
    refuses(
        "var",
        concat!(
            "fn take(x: res) -> int {\n",
            "  var y = x\n",
            "  y.id\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 7 }\n",
            "  println(\"got ${take(r)}\")\n",
            "  0\n",
            "}\n",
        ),
    );
}

#[test]
fn a_generic_identity_over_a_borrowed_variable_refuses_at_the_call_site() {
    refuses(
        "generic",
        concat!(
            "fn id[t](x: t) -> t { x }\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 9 }\n",
            "  const s = id(r)\n",
            "  println(\"got ${s.id}\")\n",
            "  0\n",
            "}\n",
        ),
    );
}

#[test]
fn a_consuming_twin_transfers_the_claim_and_fires_once() {
    // the `var` slot over a `move` parameter owns the value
    let out = run(&script(
        "move-var",
        &format!(
            "{RES}fn take(move x: res) -> int {{\n  var y = x\n  y.id\n}}\n\nfn main() -> int \
             {{\n  const r = res {{ id: 7 }}\n  println(\"got ${{take(r)}}\")\n  0\n}}\n"
        ),
    ));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "dying 7\ngot 7\n");

    // the consuming generic identity transfers too
    let out = run(&script(
        "move-id",
        &format!(
            "{RES}fn id[t](move x: t) -> t {{ x }}\n\nfn main() -> int {{\n  const r = res {{ id: \
             9 }}\n  const s = id(r)\n  println(\"got ${{s.id}}\")\n  0\n}}\n"
        ),
    ));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "got 9\ndying 9\n");
}
