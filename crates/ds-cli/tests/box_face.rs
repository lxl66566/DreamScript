//! End-to-end through the `ds` binary over the real ambient: the owning
//! container face and its refusals. The tree fixture builds a
//! two-child tree declared through `box`, walks it, instantiates a
//! generic fn per held shape, unboxes at the last share (the container
//! freeing) and over a surviving holder (a copy), compares and shows
//! through the held value, and dies with the wrapper's deinit firing
//! while the branch cascade frees the tree. The refusal legs pin the
//! classes the suite keeps: the cyclic-field refusal refusing at the
//! check for the spellings without `box` (the run never lowers it), a claimed held value's unbox
//! refusing under a surviving receiver at the check (the container itself being
//! `~Copyable`), and a callable held value refusing the structural
//! equality at the plan.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-box-face-{name}-"))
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

/// The tree fixture's golden: the two-child tree walks to three, the
/// held values cross the generic instantiations, and the wrapper's
/// deinit fires at the unique death after every read.
#[test]
fn the_box_face_builds_walks_and_dies() {
    let dir = workdir("tree");
    let out = run(ds_in(&dir).arg("run").arg(fixture("box_face.ds")), &dir);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "tree 3 boxes 5 6\n",
            "root 2\n",
            "held hey\n",
            "unbox 42\n",
            "taken move me\n",
            "kept 3 still 3\n",
            "shared 5 held 5\n",
            "eq true true\n",
            "eqstr true\n",
            "eqnest true\n",
            "eqlist true true\n",
            "eqwrap true\n",
            "show box(3) box(box(7))\n",
            "derived wrap { n: 1, b: box(\"x\") }\n",
            "tracked 4 dies\n",
        ),
        "the box tree's golden stdout drifted"
    );
}

/// The cyclic-field refusal stays for the spelling without `box`: the
/// check refuses the direct self-reference (DS2059) at the declaration
/// itself, so the recursion must spell through the container word — the
/// spelling the box leg above runs green.
#[test]
fn the_cyclic_field_refusal_stays_without_box() {
    let dir = workdir("cyclic");
    let checked = run(ds_in(&dir).arg("check").arg(fixture("box_cyclic.ds")), &dir);
    assert!(!checked.status.success(), "{checked:?}");
    let stderr = String::from_utf8_lossy(&checked.stderr);
    assert!(
        stderr.contains("DS2059") && stderr.contains("no finite value layout"),
        "the cyclic declaration refuses at the check: {stderr}"
    );
    let executed = run(ds_in(&dir).arg("run").arg(fixture("box_cyclic.ds")), &dir);
    assert!(!executed.status.success(), "{executed:?}");
    assert!(
        String::from_utf8_lossy(&executed.stderr).contains("DS2059"),
        "the run reports the same check refusal"
    );
}

/// A deinit-carrying held value rides the container as a hook fact,
/// fired at whichever door ends its life: the take's move-out hands
/// the claim to the answer's own registration (its death firing once),
/// the store fires the replaced value's fact and re-arms the incoming
/// one, the container's own death cascade fires the held claim exactly
/// once (a surviving holder's last use included, a claimed box crossing
/// a struct field included), and the member read borrows — the answer
/// reaching no past the enclosing statement, the container's fact
/// owning the value's death.
#[test]
fn the_claimed_held_value_fires_once_per_death_door() {
    let dir = workdir("linear");
    let out = run(ds_in(&dir).arg("run").arg(fixture("box_linear.ds")), &dir);
    assert!(out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "held 1\n",
            "unboxed 1\n",
            "owned 2 dies\n",
            "set 3\n",
            "shown box(owned { n: 6 })\n",
            "post 6\n",
            "owned 1 dies\n",
            "owned 4 dies\n",
            "owned 3 dies\n",
            "owned 5 dies\n",
            "owned 6 dies\n",
        ),
        "the claimed held value's golden stdout drifted: {stderr}"
    );
}

/// A guarded union member rides the container's hook fact: the claim
/// spends at the construction's and the store's staging, and the fire
/// doors test the payload's tag word, so the member arm fires once at
/// the store's replaced value and once at the container's death, the
/// member read borrows, and the error arm of the same box type fires
/// nothing.
#[test]
fn the_guarded_union_payload_rides_the_hook_fact() {
    let dir = workdir("guard");
    let checked = run(
        ds_in(&dir).arg("check").arg(fixture("box_guard_union.ds")),
        &dir,
    );
    assert!(
        checked.status.success(),
        "the guarded construction checks clean: {}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let executed = run(
        ds_in(&dir).arg("run").arg(fixture("box_guard_union.ds")),
        &dir,
    );
    assert!(executed.status.success(), "{executed:?}");
    assert_eq!(
        String::from_utf8_lossy(&executed.stdout),
        concat!(
            "boxed\n",
            "handle 1 closed\n",
            "set\n",
            "read 2\n",
            "handle 2 closed\n",
        ),
        "the guarded payload's golden stdout drifted: {}",
        String::from_utf8_lossy(&executed.stderr)
    );
}

/// A claimed held value's unbox under a surviving receiver refuses at
/// the check: the container itself is `~Copyable` (a shared-count copy
/// would duplicate the hook fact), so the unbox must be the receiver's
/// last use and a later use answers the move discipline's refusal.
#[test]
fn the_claimed_unbox_refuses_a_surviving_receiver() {
    let dir = workdir("surviving");
    let checked = run(
        ds_in(&dir)
            .arg("check")
            .arg(fixture("box_claimed_unbox_survives.ds")),
        &dir,
    );
    assert!(!checked.status.success(), "{checked:?}");
    let stderr = String::from_utf8_lossy(&checked.stderr);
    assert!(
        stderr.contains("is no longer usable"),
        "the check refuses the surviving receiver's unbox: {stderr}"
    );
}

/// The structural equality descends into the held value: the container's
/// word never compares, a callable held value (no content equality)
/// refusing at the check's content gate.
#[test]
fn the_box_equality_descends_and_gates_the_held_value() {
    let dir = workdir("equality");
    for verb in ["check", "run"] {
        let out = run(ds_in(&dir).arg(verb).arg(fixture("box_eq_gate.ds")), &dir);
        assert!(!out.status.success(), "{verb}: {out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("carries no content equality"),
            "{verb} refuses the callable held value: {stderr}"
        );
    }
}
