//! End-to-end through the `ds` binary over the real ambient: the shared
//! mutable cell face. The fixture constructs `cell[t](init)` over a
//! scalar and a record payload, reads and stores through the member
//! tier (`get` the borrowed copy-out, `set` the in-place replace
//! answering the receiver), shares one cell between two closures — the
//! mutable-upvalue channel whose captured-`var` shape refuses DS3001 —
//! and aliases the object through a list element. The refusal legs pin
//! the classes the suite keeps: the `~Copyable` payload refusal (the
//! store writes in place at every alias count, so a claimed value's
//! claim has no cell story), the assignment-to-a-cell-binding refusal,
//! and the place-write refusals.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-cell-face-{name}-"))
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

/// The cell face's golden: one counter shared by a parameter, a bare
/// statement store, and two closures; the chaining store; the aliased
/// list element; the record payload.
#[test]
fn the_cell_face_shares_one_counter_over_get_and_set() {
    let dir = workdir("counter");
    let out = run(ds_in(&dir).arg("run").arg(fixture("cell_face.ds")), &dir);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "init 5\n",
            "bumped 6 via 7\n",
            "shared 10\n",
            "chain 41\n",
            "list 41 1\n",
            "aliased 7\n",
            "point 1 2\n",
            "moved 5 6\n",
        ),
        "the cell face's golden stdout drifted"
    );
    // the check is clean: two closures capturing one cell compose with
    // no DS3001 — the mutable-upvalue channel the captured-`var` shape
    // never had
    let dir = workdir("counter-check");
    let checked = run(ds_in(&dir).arg("check").arg(fixture("cell_face.ds")), &dir);
    assert!(checked.status.success(), "{checked:?}");
    assert!(
        String::from_utf8_lossy(&checked.stderr).is_empty(),
        "the cell capture composes clean: {checked:?}"
    );
}

/// The identity compare's golden: `==` over cell operands answers the
/// two words' object identity (the equality decision's carve-out), the
/// held values never read — aliases stay equal across mutations,
/// distinct cells stay unequal while their held values read equal, and
/// the membership walk answers the same way.
#[test]
fn the_cell_identity_compare_answers_by_object() {
    let dir = workdir("identity");
    let out = run(ds_in(&dir).arg("run").arg(fixture("cell_eq.ds")), &dir);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "identity true false true\n",
            "mutated true false 5 7\n",
            "contains true false\n",
        ),
        "the cell identity compare's golden stdout drifted"
    );
}

/// The refusal legs: the `~Copyable` payload (the in-place store
/// answers no claim), the assignment to a cell binding (the handle
/// copies, `set` writes), the `mut` window over the shared-handle
/// domain (the single-fiber domain, not a count, makes each named
/// member call exclusive), the cell beside a non-cell operand (the
/// types share no member, the comparison would be constant), and the
/// union side carrying a cell (the identity compare admits whole
/// cells alone).
#[test]
fn the_cell_refusals_stay() {
    let legs = [
        (
            "cell_linear_payload.ds",
            "the cell payload copies",
            "`~Copyable` value's claim has no cell story",
        ),
        (
            "cell_assign_refusal.ds",
            "a cell binding never assigns",
            "`set` replaces the held value in place",
        ),
        (
            "cell_mut_window_refusal.ds",
            "never hands out over the shared-handle domain",
            "`mut` window over a cell",
        ),
        ("cell_eq_refusal.ds", "share no member", "always unequal"),
        (
            "cell_eq_mixed_refusal.ds",
            "a cell compares by identity",
            "cell operand",
        ),
    ];
    for (name, first, second) in legs {
        let dir = workdir(name.trim_end_matches(".ds"));
        let checked = run(ds_in(&dir).arg("check").arg(fixture(name)), &dir);
        assert!(!checked.status.success(), "{name}: {checked:?}");
        let stderr = String::from_utf8_lossy(&checked.stderr);
        assert!(
            stderr.contains(first) && stderr.contains(second),
            "{name}: {stderr}"
        );
    }
}

/// The captured-`var` defect stays retired only through the cell: two
/// bodies capturing one mutable binding still move it, and the second
/// capture refuses DS3001 — the composition the cell capture spells
/// instead.
#[test]
fn the_captured_var_defect_stays_pinned() {
    let dir = workdir("var-capture");
    let checked = run(
        ds_in(&dir)
            .arg("check")
            .arg(fixture("cell_var_capture_refusal.ds")),
        &dir,
    );
    assert!(!checked.status.success(), "{checked:?}");
    let stderr = String::from_utf8_lossy(&checked.stderr);
    assert!(
        stderr.contains("DS3001") && stderr.contains("a body captured"),
        "the second var capture refuses: {stderr}"
    );
}
