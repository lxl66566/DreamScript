//! End-to-end through the `ds` binary over the real ambient: the cycle
//! collector's user-visible face. A three-node box cycle whose nodes
//! each carry a deinit-carrying payload builds in a loop — every edge
//! installed at a construction, the closing edge through the one
//! receiver that is still unique — the bindings drop, and the buffered
//! candidates cross the pass's pressure gate. Each cycle then frees
//! whole and every payload's deinit fact fires exactly once through the
//! fires door, the allocation burst forcing the last cycle's scan.
//! Under plain counting nothing here would ever free: the loop's cycles
//! leak and the "owned" lines never print, so the per-count goldens are
//! themselves the leak's regression gate.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-cycle-face-{name}-"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Runs the command, removes the working directory, answers the process
/// output.
fn run(command: &mut Command, dir: &Path) -> Output {
    let out = command.output().expect("the binary runs");
    let _ = fs::remove_dir_all(dir);
    out
}

fn ds_in(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.env("DS_CACHE", dir.join("cache"));
    command
}

/// Every loop iteration's cycle collects and fires each carried deinit
/// exactly once, whatever door the fire drains at — the counts are the
/// golden, not the interleaving.
#[test]
fn the_cycle_collector_frees_each_loop_cycle_and_fires_once() {
    let dir = workdir("three");
    let out = run(ds_in(&dir).arg("run").arg(fixture("cycle_face.ds")), &dir);
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    for n in 1..=3 {
        let line = format!("owned {n} dies");
        assert_eq!(
            stdout.matches(&line).count(),
            1200,
            "the {line} count drifted: {stdout}"
        );
    }
    assert_eq!(stdout.matches("done").count(), 1, "the run ended once");
}
