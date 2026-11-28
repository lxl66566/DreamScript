//! End-to-end through the `ds` binary over the real ambient: the
//! checked reference's read-side grant. The fixture mints a reference
//! into a struct field, reads the element back through `deref`, copies
//! the reference word (structural equality and all), and removes the
//! slot the reuse reanswers under a bumped generation; the stale probe
//! traps through `ds run` with its own report and a failing exit status.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-ref-face-{name}-"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Runs the command, removes the working directory, answers the process
/// output.
fn run(command: &mut Command, dir: &PathBuf) -> Output {
    let out = command.output().expect("the binary runs");
    let _ = fs::remove_dir_all(dir);
    out
}

/// The reference fixture's golden: the minted reference reads the element
/// back through a struct field, the copied word reads the same element
/// under structural equality, and the remove/reuse keeps the live count.
#[test]
fn the_reference_face_mints_reads_and_reuses() {
    let dir = workdir("read");
    let out = run(
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg(fixture("ref_face.ds"))
            .env("DS_CACHE", dir.join("cache")),
        &dir,
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "read 41 first\n",
            "copy 41 same true\n",
            "fresh true len 1\n",
        ),
        "the reference's golden stdout drifted"
    );
}

/// The stale deref's trap report through `ds run`: the deterministic trap
/// names the remembered generation against the slot's current one, the
/// backtrace points at the trapping call's frame, and the run exits
/// failed.
#[test]
fn a_stale_reference_traps_deterministically_through_the_run() {
    let dir = workdir("trap");
    let path = dir.join("stale_main.ds");
    fs::write(
        &path,
        concat!(
            "fn main() -> int {\n",
            "  var a = arena[int]()\n",
            "  const h = a.insert(41)\n",
            "  const r = a.ref(h)\n",
            "  a.remove(h)\n",
            "  const fresh = a.insert(7)\n",
            "  const v = r.deref()\n",
            "  v\n",
            "}\n",
        ),
    )
    .expect("scratch source writes");
    let out = run(
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg(&path)
            .env("DS_CACHE", dir.join("cache")),
        &dir,
    );
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with(
            "trap: a reference to arena 0 slot 0 remembers generation 0, which the slot retired \
             (it stands at generation 1)"
        ),
        "the trap names the reference's halves: {stderr}"
    );
    assert!(
        stderr.contains("stale_main::main"),
        "the backtrace names the trapping frame: {stderr}"
    );
}
