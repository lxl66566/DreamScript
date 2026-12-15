//! The deinit-hook face's tier pair: the two corpus legs the compiled
//! pages dropped (the corpus tier-pair findings' class C) byte-pin the
//! tier-1 golden under `--tier2` on the stencil-gated host — the
//! cancel-cut child's kept frame firing its claim at the teardown drain
//! (the parked-kept drain leg the park face carries), and the closure
//! capture hooks firing at each frame's death — the deinit contract
//! holding identically on both tiers. The gate false stages nothing:
//! a host without stencils skips, never fails, the differential's
//! degradation convention.

use std::{env, path::PathBuf, process::Command};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", support::guarded_dir("ds-cli-tier-pair-"));
    command
}

fn corpus(name: &str) -> PathBuf {
    ds_corpus_path::file(name)
}

/// Runs the fixture once per tier and answers (status, stdout, stderr)
/// for each.
fn both_tiers(path: &PathBuf) -> [(bool, String, String); 2] {
    let run = |extra: &[&str]| {
        let produced = ds()
            .arg("run")
            .args(extra)
            .arg("--no-cache")
            .arg(path)
            .output()
            .expect("the binary runs");
        (
            produced.status.success(),
            String::from_utf8_lossy(&produced.stdout).into_owned(),
            String::from_utf8_lossy(&produced.stderr).into_owned(),
        )
    };
    [run(&[]), run(&["--tier2"])]
}

/// The tier pair's one decision point: the stencil-gated host runs the
/// legs, every other host skips.
fn tier_pair_ask() -> bool {
    ds_jit::word1::available()
}

const TEARDOWN_GOLDEN: &str = "ran clean\nfreed clean\nclean kept 0\nstart cut\nfreed cut\nt\n";
const CAPTURE_GOLDEN: &str = "dying 3\n5\ndying 1\ndying 2\nread 3 3\ndying 6\nread 6\n";

/// The cancel-cut child's kept frame fires its `~Copyable` claim at the
/// teardown drain on both tiers: tier 1's `start / freed cut / t` is the
/// byte contract tier 2 answers — the parked mid-loop child's compiled
/// body mirrors its claim witness into the kept frame at the ride's end,
/// so the drain's walk fires the same hook in the same order.
#[test]
fn the_cancel_cut_kept_frame_fires_at_the_drain_on_both_tiers() {
    if !tier_pair_ask() {
        return;
    }
    let [off, on] = both_tiers(&corpus("teardown_deinit.ds"));
    assert!(off.0, "the tier-1 run completes: {off:?}");
    assert_eq!(off.1, TEARDOWN_GOLDEN, "the tier-1 golden holds");
    assert!(on.0, "the tier-2 run completes: {on:?}");
    assert_eq!(
        (on.0, on.1, on.2),
        (off.0, off.1, off.2),
        "the tiers disagree on the kept-frame drain"
    );
}

/// The closure capture hooks fire at each frame's death on both tiers:
/// tier 1's interleaving (`dying 3` before the sibling's print, the
/// two_claims pair before the read boundary) is the byte contract tier 2
/// answers — the pages' call boundaries drain the cascade fires the
/// interpreter's OP_CALL boundary drains.
#[test]
fn the_capture_hooks_fire_at_frame_death_on_both_tiers() {
    if !tier_pair_ask() {
        return;
    }
    let [off, on] = both_tiers(&corpus("closure_capture_hooks.ds"));
    assert!(off.0, "the tier-1 run completes: {off:?}");
    assert_eq!(off.1, CAPTURE_GOLDEN, "the tier-1 golden holds");
    assert!(on.0, "the tier-2 run completes: {on:?}");
    assert_eq!(
        (on.0, on.1, on.2),
        (off.0, off.1, off.2),
        "the tiers disagree on the capture-hook boundaries"
    );
}
