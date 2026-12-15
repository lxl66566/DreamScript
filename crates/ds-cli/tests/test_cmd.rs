//! The `ds test` runner through the binary: discovery in ascending
//! order, `--list` without running, the pinned per-test lines and the
//! trailing summary, the failing tests' captured output under its
//! fence (a passing test's output stays swallowed), the exit
//! discipline (0 all-pass, 1 any failure), the bare `no tests`
//! answer on a root without the directory, and the required root — a
//! rootless invocation refuses at the usage gate. The script-mode caches ride
//! the re-entry: a warm run answers the cold summaries verbatim, the
//! root and dep-member artifacts serve a package's tests from disk
//! (the debug observable proves which path each run took), an edit to
//! the test file, a dep, or the package's own source re-keys, the
//! re-entry's keys are the run path's own (a manifest-free probe
//! composes the same compile both ways, each command serving the
//! other's artifacts), `--no-cache` runs the same tests and writes
//! nothing.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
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
    support::shared_dir("ds-cli-test-cmd-cache-")
}

/// One private cache root per tag: the cache-facing tests never share
/// a root and never touch a real user cache directory.
fn cache_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-test-cmd-cache-{tag}-"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn out(command: &mut Command) -> String {
    let produced = command.output().expect("the binary runs");
    String::from_utf8_lossy(&produced.stdout).into_owned()
}

/// Runs the binary against one cache root; answers (ok, stdout,
/// stderr). The debug observable rides every spawn that inspects the
/// cache paths.
fn ds_at(cache: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
        .env("DS_RUN_CACHE_DEBUG", "1")
        .args(args)
        .output()
        .expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The parent runner's stdout with the per-test wall times normalized
/// away: the summary lines' cache-invariant shape.
fn normalized(stdout: &str) -> String {
    let mut lines = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim_end();
        if let Some(at) = trimmed.rfind(" (")
            && trimmed.ends_with(')')
            && trimmed[..at].contains(" ... ")
        {
            lines.push(trimmed[..at].to_owned());
            continue;
        }
        lines.push(trimmed.to_owned());
    }
    lines.join("\n")
}

/// Every `.dsmod` under the root, recursively: the write observable.
fn artifacts(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "dsmod") {
                found.push(path);
            }
        }
    }
    found
}

/// One package root beside a path dep, both programmatic: the dep's
/// one member the root's own member imports, one test file asserting
/// through the pair. Answers (root, dep, test file).
fn dep_fixture(tag: &str, dep_value: u32) -> (PathBuf, PathBuf, PathBuf) {
    let base = support::guarded_dir(&format!("ds-cli-test-cmd-pkg-{tag}-"));
    let dep = base.join("helper");
    let root = base.join("app");
    fs::create_dir_all(dep.join("tests")).expect("the dep tree creates");
    fs::create_dir_all(root.join("tests")).expect("the root tree creates");
    fs::write(
        dep.join("ds.pkg"),
        "name = \"@helper\"\nversion = \"1.0.0\"\n",
    )
    .expect("the dep manifest writes");
    fs::write(
        dep.join("lib.ds"),
        format!("pub fn val() -> int {{\n  {dep_value}\n}}\n"),
    )
    .expect("the dep member writes");
    fs::write(
        root.join("ds.pkg"),
        "name = \"cache_app\"\nversion = \"0.1.0\"\n\n[deps.@helper]\npath = \"../helper\"\n",
    )
    .expect("the root manifest writes");
    fs::write(
        root.join("lib.ds"),
        "import @helper (val)\n\npub fn seven() -> int {\n  val()\n}\n",
    )
    .expect("the root member writes");
    let test = root.join("tests").join("pass.ds");
    fs::write(
        &test,
        "fn main() -> () {\n  if seven() != 7 {\n    die(\"seven drifted\")\n    \
         println(\"unreached\")\n  }\n}\n",
    )
    .expect("the test writes");
    (root, dep, test)
}

fn run_path(path: &Path) -> String {
    path.to_str().expect("the temp path is UTF-8").to_owned()
}

#[test]
fn list_prints_the_discovered_tests_in_ascending_order() {
    let stdout = out(ds().arg("test").arg(fixture("test_pkg")).arg("--list"));
    assert_eq!(stdout, "fail_exit.ds\nfail_trap.ds\npass.ds\n");
}

#[test]
fn a_root_without_tests_answers_bare_no_tests_clean() {
    let mut command = ds();
    command.arg("test").arg(fixture("test_pkg_notests"));
    let produced = command.output().expect("the binary runs");
    assert!(produced.status.success(), "no tests is a clean answer");
    assert_eq!(
        String::from_utf8_lossy(&produced.stdout),
        "no tests\n",
        "one line, nothing else"
    );
}

/// A `tests` path of another shape is a tree mistake, never the clean
/// `no tests` answer: the selection would silently stand empty on it.
#[test]
fn a_tests_path_of_another_shape_refuses() {
    let root = support::guarded_dir("ds-cli-test-cmd-shape-");
    fs::write(root.join("tests"), "not a directory\n").expect("the wrong-shaped entry writes");
    for flag in [None, Some("--list")] {
        let mut command = ds();
        command.arg("test").arg(&root);
        if let Some(flag) = flag {
            command.arg(flag);
        }
        let produced = command.output().expect("the binary runs");
        assert_eq!(
            produced.status.code(),
            Some(1),
            "{flag:?}: a shape mistake refuses"
        );
        assert_eq!(produced.stdout, [] as [u8; 0], "{flag:?}: no clean line");
        let stderr = String::from_utf8_lossy(&produced.stderr);
        assert!(
            stderr.contains("is not a directory") && stderr.contains("tests"),
            "{flag:?}: the refusal names the path: {stderr}"
        );
    }
}

/// Discovery recurses the `tests/` tree the member walk's way: a nested
/// entry runs, and the listing and every per-test line name it by its
/// path relative to `tests/` alone.
#[test]
fn a_nested_test_runs_named_by_its_path_below_tests() {
    let root = fixture("test_pkg_nested");
    let stdout = out(ds().arg("test").arg(&root).arg("--list"));
    assert_eq!(stdout, "nested/deep.ds\ntop.ds\n");

    let mut command = ds();
    command.arg("test").arg(&root);
    let produced = command.output().expect("the binary runs");
    assert!(
        produced.status.success(),
        "the nested entry passes: {produced:?}"
    );
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(stdout.contains("test nested/deep.ds ... ok ("), "{stdout}");
    assert!(stdout.contains("test top.ds ... ok ("), "{stdout}");
    assert!(
        stdout.contains("test result: ok. 2 passed; 0 failed; 2 total"),
        "{stdout}"
    );
}

/// A dot-prefixed entry below `tests/` is tooling debris, never a tree
/// mistake: the member walk skips such names at every depth, so the
/// discovery admits the same entries and a browser's `.DS_Store` never
/// refuses a green run.
#[test]
fn a_dot_prefixed_tests_entry_is_tooling_debris() {
    let base = support::guarded_dir("ds-cli-test-cmd-dotdebris-");
    let root = base.join("app");
    fs::create_dir_all(root.join("tests").join(".hidden")).expect("the tree creates");
    fs::write(
        root.join("ds.pkg"),
        "name = \"dot_app\"\nversion = \"0.1.0\"\n",
    )
    .expect("the manifest writes");
    fs::write(root.join("lib.ds"), "pub fn val() -> int {\n  7\n}\n").expect("the member writes");
    fs::write(
        root.join("tests").join("pass.ds"),
        "fn main() -> () {\n  if val() != 7 {\n    die(\"drifted\")\n    \
         println(\"unreached\")\n  }\n}\n",
    )
    .expect("the test writes");
    // the debris a file browser leaves, and a hidden directory's script
    fs::write(root.join("tests").join(".DS_Store"), "junk").expect("the debris writes");
    fs::write(
        root.join("tests").join(".hidden").join("swap.ds"),
        "fn main() -> () {\n}\n",
    )
    .expect("the hidden entry writes");

    let listed = out(ds().arg("test").arg(&root).arg("--list"));
    assert_eq!(listed, "pass.ds\n", "the debris is never discovered");

    let mut command = ds();
    command.arg("test").arg(&root);
    let produced = command.output().expect("the binary runs");
    assert!(
        produced.status.success(),
        "the debris never refuses the run: {produced:?}"
    );
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(
        stdout.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "{stdout}"
    );
}

/// `--filter` drives a subset of the discovered relative names: the
/// listing and the run select exactly the matching cases.
#[test]
fn a_filter_selects_exactly_the_matching_cases() {
    let root = fixture("test_pkg_nested");
    let listed = out(ds()
        .arg("test")
        .arg(&root)
        .arg("--list")
        .arg("--filter")
        .arg("nested/"));
    assert_eq!(
        listed, "nested/deep.ds\n",
        "the listing is the filtered set"
    );

    let mut command = ds();
    command
        .arg("test")
        .arg(&root)
        .arg("--filter")
        .arg("nested/");
    let produced = command.output().expect("the binary runs");
    assert!(
        produced.status.success(),
        "the filtered run passes: {produced:?}"
    );
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(stdout.contains("test nested/deep.ds ... ok ("), "{stdout}");
    assert!(
        !stdout.contains("test top.ds"),
        "the filter excluded top.ds: {stdout}"
    );
    assert!(
        stdout.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "{stdout}"
    );
}

/// A filter matching none of the discovered tests refuses in both modes:
/// an empty listing or an empty green run would hide the mistyped filter.
#[test]
fn a_zero_match_filter_refuses_in_both_modes() {
    let root = fixture("test_pkg_nested");
    for flag in [None, Some("--list")] {
        let mut command = ds();
        command.arg("test").arg(&root).arg("--filter").arg("typo");
        if let Some(flag) = flag {
            command.arg(flag);
        }
        let produced = command.output().expect("the binary runs");
        assert_eq!(
            produced.status.code(),
            Some(1),
            "{flag:?}: a bare filter refuses"
        );
        assert_eq!(produced.stdout, [] as [u8; 0], "{flag:?}: no clean line");
        let stderr = String::from_utf8_lossy(&produced.stderr);
        assert!(
            stderr.contains("--filter typo") && stderr.contains("matches none of the 2"),
            "{flag:?}: the refusal names the filter and the count: {stderr}"
        );
    }
}

/// An absent `tests/` entry keeps the bare `no tests` answer whatever a
/// filter spells: there is no discovery to filter.
#[test]
fn an_absent_tests_entry_answers_no_tests_whatever_the_filter_spells() {
    let mut command = ds();
    command
        .arg("test")
        .arg(fixture("test_pkg_notests"))
        .arg("--filter")
        .arg("anything");
    let produced = command.output().expect("the binary runs");
    assert!(produced.status.success(), "no tests stays a clean answer");
    assert_eq!(String::from_utf8_lossy(&produced.stdout), "no tests\n");
}

/// Creates a directory link at `link` naming `target`: a junction on
/// Windows (no privilege), a symlink on Unix.
fn link_dir(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    {
        Command::new("cmd")
            .arg("/c")
            .arg("mklink")
            .arg("/J")
            .arg(link.as_os_str())
            .arg(target.as_os_str())
            .output()
            .is_ok_and(|output| output.status.success())
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

/// A `tests/` entry that can never be a test refuses instead of standing
/// outside the selection: a misspelled extension, a compiled `.dsmod`
/// artifact (a test runs from source), a directory link (never expanded,
/// named as the directory it is), and an empty directory.
#[test]
fn a_tests_entry_that_can_never_run_refuses() {
    let typo = support::guarded_dir("ds-cli-test-cmd-typo-");
    fs::create_dir_all(typo.join("tests")).expect("the tests dir creates");
    fs::write(typo.join("tests/pass.dsx"), "fn main() -> () {\n}\n")
        .expect("the misspelled entry writes");
    let artifact = support::guarded_dir("ds-cli-test-cmd-dsmod-");
    fs::create_dir_all(artifact.join("tests")).expect("the tests dir creates");
    fs::write(artifact.join("tests/built.dsmod"), b"a compiled module")
        .expect("the artifact writes");
    let linked = support::guarded_dir("ds-cli-test-cmd-dirlink-");
    fs::create_dir_all(linked.join("tests")).expect("the tests dir creates");
    fs::create_dir_all(linked.join("elsewhere")).expect("the link target creates");
    assert!(
        link_dir(&linked.join("elsewhere"), &linked.join("tests/linked")),
        "the platform creates directory links"
    );
    let empty = support::guarded_dir("ds-cli-test-cmd-emptydir-");
    fs::create_dir_all(empty.join("tests/empty")).expect("the empty tests dir creates");

    let cases = [
        (typo, "is not a `.ds` script"),
        (artifact, "a `.dsmod` is a compiled artifact"),
        (linked, "is a directory, not a test script"),
        (empty, "holds no test"),
    ];
    for (root, message) in &cases {
        for flag in [None, Some("--list")] {
            let mut command = ds();
            command.arg("test").arg(root);
            if let Some(flag) = flag {
                command.arg(flag);
            }
            let produced = command.output().expect("the binary runs");
            assert_eq!(
                produced.status.code(),
                Some(1),
                "{message}: {flag:?} refuses"
            );
            assert_eq!(produced.stdout, [] as [u8; 0], "{message}: no clean line");
            let stderr = String::from_utf8_lossy(&produced.stderr);
            assert!(
                stderr.contains(*message),
                "{message}: the refusal states the rule: {stderr}"
            );
        }
    }
}

/// An existing but empty `tests/` directory is a tree mistake the author
/// can fix; only an absent one is the legitimate no-suite case.
#[test]
fn an_empty_tests_directory_refuses() {
    let root = support::guarded_dir("ds-cli-test-cmd-notestsdir-");
    fs::create_dir_all(root.join("tests")).expect("the empty tests dir creates");
    let mut command = ds();
    command.arg("test").arg(&root);
    let produced = command.output().expect("the binary runs");
    assert_eq!(produced.status.code(), Some(1), "an empty tests/ refuses");
    assert_eq!(produced.stdout, [] as [u8; 0], "no clean line");
    let stderr = String::from_utf8_lossy(&produced.stderr);
    assert!(
        stderr.contains("holds no test") && stderr.contains("tests"),
        "the refusal names the directory: {stderr}"
    );
}

#[test]
fn a_rootless_invocation_refuses_at_the_usage_gate() {
    let mut command = ds();
    command.arg("test");
    let produced = command.output().expect("the binary runs");
    assert!(
        !produced.status.success(),
        "the verb names no target and refuses, never an implicit cwd"
    );
    let stderr = String::from_utf8_lossy(&produced.stderr);
    assert!(stderr.contains("required arguments"), "{stderr}");
}

#[test]
fn the_runner_pins_the_lines_the_fence_and_the_summary() {
    let mut command = ds();
    command.arg("test").arg(fixture("test_pkg"));
    let produced = command.output().expect("the binary runs");
    assert_eq!(
        produced.status.code(),
        Some(1),
        "any failure exits 1 (a trap and a deliberate exit(2) failed)"
    );
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    // ascending order, one line per test, the wall time trailing
    assert!(
        stdout.contains("test fail_exit.ds ... FAILED ("),
        "{stdout}"
    );
    assert!(
        stdout.contains("test fail_trap.ds ... FAILED ("),
        "{stdout}"
    );
    assert!(stdout.contains("test pass.ds ... ok ("), "{stdout}");
    // the failing runs' captured output shows under its fence, the
    // passing run's output stays swallowed
    assert!(stdout.contains("---- fail_trap.ds ----"), "{stdout}");
    assert!(stdout.contains("trap: die: boom"), "{stdout}");
    assert!(stdout.contains("---- fail_exit.ds ----"), "{stdout}");
    assert!(!stdout.contains("unreached"), "{stdout}");
    // the trailing summary closes the run
    assert!(
        stdout.contains("test result: failed. 1 passed; 2 failed; 3 total"),
        "{stdout}"
    );
    // the fence and the summary follow every per-test line
    let last_line = stdout.find("test pass.ds ... ok").expect("pass line");
    let fence = stdout.find("---- fail_trap.ds ----").expect("the fence");
    let summary = stdout.find("test result:").expect("the summary");
    assert!(last_line < fence && fence < summary, "{stdout}");
}

#[test]
fn an_all_pass_root_exits_clean_and_swallows_the_output() {
    let mut command = ds();
    command.arg("test").arg(fixture("test_pkg_pass"));
    let produced = command.output().expect("the binary runs");
    assert!(produced.status.success(), "all-pass exits 0");
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(stdout.contains("test pass.ds ... ok ("), "{stdout}");
    assert!(
        stdout.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "{stdout}"
    );
    // a passing test's stdout never reaches the runner's output
    assert!(!stdout.contains("hidden"), "{stdout}");
}

/// A warm run composes from the cache and answers the cold summaries
/// verbatim: the dep member and the composed root land on the cold
/// re-entry and serve warm from disk (the debug observable rides the
/// re-entry child — the parent swallows a passing test's stderr), the
/// artifact count stands still on the hit path, and the wall-clock-
/// normalized parent output is byte-identical across the two runs.
#[test]
fn a_warm_run_serves_the_cache_and_answers_the_cold_summaries() {
    let cache = cache_dir("warm");
    let (root, _dep, test) = dep_fixture("warm", 7);
    let root_arg = run_path(&root);
    let test_arg = run_path(&test);

    // the cold re-entry: both artifacts land, the paths name misses
    let (ok, _, cold_err) = ds_at(&cache, &["test", &root_arg, "--run-one", &test_arg]);
    assert!(ok, "the cold re-entry passes (stderr: {cold_err})");
    assert!(cold_err.contains("cache: miss"), "cold misses: {cold_err}");
    assert!(
        !cold_err.contains("cache: hit"),
        "the cold run never hits: {cold_err}"
    );
    assert_eq!(
        artifacts(&cache).len(),
        3,
        "the composed root and the dep member both land, the shared copy beside"
    );

    // the full parent run over the cold cache: the pinned summary
    let (ok, cold_out, _) = ds_at(&cache, &["test", &root_arg]);
    assert!(ok, "the parent run passes");
    assert!(
        cold_out.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "{cold_out}"
    );

    // the warm re-entry: both tiers serve from disk, nothing writes
    let (ok, _, warm_err) = ds_at(&cache, &["test", &root_arg, "--run-one", &test_arg]);
    assert!(ok, "the warm re-entry passes");
    assert!(
        warm_err.contains("ds dep cache: hit"),
        "the dep member serves from disk: {warm_err}"
    );
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the composed root serves from disk: {warm_err}"
    );
    assert_eq!(artifacts(&cache).len(), 3, "the hit path writes nothing");

    // the full parent run over the warm cache: the summaries match the
    // cold run's, wall times aside
    let (ok, warm_out, warm_err) = ds_at(&cache, &["test", &root_arg]);
    assert!(ok, "the warm parent run passes (stderr: {warm_err})");
    assert_eq!(
        normalized(&cold_out),
        normalized(&warm_out),
        "the warm summaries answer the cold ones"
    );
    let _ = fs::remove_dir_all(&cache);
}

/// An edit between runs re-keys: a moved dep's content fails the
/// asserting test (no stale artifact serves the old graph), the
/// content-addressed originals still serve after the restore, and the
/// package's own member's benign edit re-keys the composed root.
#[test]
fn an_edit_between_runs_rekeys_the_verdict() {
    let cache = cache_dir("rekey");
    let (root, dep, test) = dep_fixture("rekey", 7);
    let root_arg = run_path(&root);

    let (ok, _, err) = ds_at(&cache, &["test", &root_arg]);
    assert!(ok, "the first run passes (stderr: {err})");
    assert_eq!(
        artifacts(&cache).len(),
        3,
        "the composed root and the dep member land, the shared copy beside"
    );

    // the dep's content moves: the composed test asserts the old
    // value, so a stale serve would keep it green — it must fail
    fs::write(dep.join("lib.ds"), "pub fn val() -> int {\n  8\n}\n").expect("the dep edit writes");
    let (ok, out, err) = ds_at(&cache, &["test", &root_arg]);
    assert!(!ok, "the moved dep fails the run (stderr: {err})");
    assert!(
        out.contains("test pass.ds ... FAILED"),
        "the stale assertion surfaces: {out}"
    );
    assert!(
        out.contains("seven drifted"),
        "the trap rides the fence: {out}"
    );
    assert_eq!(
        artifacts(&cache).len(),
        6,
        "the moved graph compiles and lands its own keys, shared copies beside"
    );

    // the dep's content restores: the original keys' artifacts are
    // still current, the run passes again with no new artifacts
    fs::write(dep.join("lib.ds"), "pub fn val() -> int {\n  7\n}\n")
        .expect("the dep restore writes");
    let (ok, _, err) = ds_at(&cache, &["test", &root_arg]);
    assert!(ok, "the restored dep passes (stderr: {err})");
    assert_eq!(
        artifacts(&cache).len(),
        6,
        "the restored keys serve the standing artifacts"
    );

    // the package's own member edits: the composed identity moves, the
    // root re-keys (a miss), and the run stays green
    fs::write(
        root.join("lib.ds"),
        "import @helper (val)\n\npub fn seven() -> int {\n  val()\n}\n\npub fn spare() -> int {\n  \
         0\n}\n",
    )
    .expect("the root edit writes");
    // the re-entry child shows the miss (the parent swallows a passing
    // test stderr)
    let (ok, _, err) = ds_at(&cache, &["test", &root_arg, "--run-one", &run_path(&test)]);
    assert!(ok, "the edited root passes (stderr: {err})");
    assert!(
        err.contains("ds run cache: miss"),
        "the sibling edit re-keys the composed root: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 7, "only the re-keyed root lands");
    let _ = fs::remove_dir_all(&cache);
}

/// The re-entry's keys are the run path's own: a manifest-free probe
/// composes the same compile both ways — the implicit `@std` graph,
/// the session shape, the lone member under the same bundle-relative
/// path — so `ds run` and the re-entry land and serve the same
/// artifacts in either order. Any divergence between the two key
/// constructions (a component moved on one path alone, a session
/// shape picked differently) turns the second command into a miss
/// that recompiles and rewrites.
#[test]
fn the_reentry_serves_the_keys_a_run_composes() {
    let root = support::guarded_dir("ds-cli-test-cmd-keyeq-");
    let probe = root.join("probe.ds");
    fs::write(
        &probe,
        concat!(
            "import @std (println)\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"${(3).max(9)} ${(3).min(9)}\")\n",
            "  0\n",
            "}\n",
        ),
    )
    .expect("the probe writes");
    let root_arg = run_path(&root);
    let probe_arg = run_path(&probe);

    // the cold run lands the probe's module and the walk's @std member
    let cache = cache_dir("keyeq-run-first");
    let (ok, _, err) = ds_at(&cache, &["run", &probe_arg]);
    assert!(ok, "the probe run passes (stderr: {err})");
    assert!(
        err.contains("ds run cache: miss"),
        "the run compiles: {err}"
    );
    assert!(
        err.contains("ds dep cache: miss"),
        "the walk compiles @std: {err}"
    );
    assert_eq!(
        artifacts(&cache).len(),
        3,
        "the probe, @std, and the shared copy land"
    );

    // the re-entry serves both tiers from the run's keys and writes
    // nothing
    let (ok, _, err) = ds_at(&cache, &["test", &root_arg, "--run-one", &probe_arg]);
    assert!(ok, "the re-entry passes (stderr: {err})");
    assert!(
        err.contains("ds run cache: hit"),
        "the re-entry serves the run's root: {err}"
    );
    assert!(
        err.contains("ds dep cache: hit"),
        "the re-entry serves the run's @std: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 3, "the served path writes nothing");
    let _ = fs::remove_dir_all(&cache);

    // the reverse order answers the same: the re-entry lands, the run
    // serves
    let cache = cache_dir("keyeq-test-first");
    let (ok, _, err) = ds_at(&cache, &["test", &root_arg, "--run-one", &probe_arg]);
    assert!(ok, "the cold re-entry passes (stderr: {err})");
    assert!(
        err.contains("ds run cache: miss"),
        "the re-entry compiles: {err}"
    );
    assert_eq!(
        artifacts(&cache).len(),
        3,
        "the re-entry lands both tiers and the shared copy"
    );
    let (ok, _, err) = ds_at(&cache, &["run", &probe_arg]);
    assert!(ok, "the probe run passes (stderr: {err})");
    assert!(
        err.contains("ds run cache: hit"),
        "the run serves the re-entry's root: {err}"
    );
    assert!(
        err.contains("ds dep cache: hit"),
        "the run serves the re-entry's @std: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 3, "the served path writes nothing");
    let _ = fs::remove_dir_all(&cache);
}

/// An edit to the test file itself re-keys the entry: the composed
/// member identity moves, the re-entry misses, and the fresh compile
/// answers the edited verdict — a stale artifact serving the old
/// module would stay green where the edited test dies, and the dep
/// member keeps serving from its standing key.
#[test]
fn an_edit_to_the_test_file_rekeys_the_entry() {
    let cache = cache_dir("entry");
    let (root, _dep, test) = dep_fixture("entry", 7);
    let root_arg = run_path(&root);
    let test_arg = run_path(&test);

    let (ok, _, err) = ds_at(&cache, &["test", &root_arg, "--run-one", &test_arg]);
    assert!(ok, "the cold re-entry passes (stderr: {err})");
    assert_eq!(
        artifacts(&cache).len(),
        3,
        "the composed root and the dep member land, the shared copy beside"
    );

    // the edited test dies where the old one passed, so a stale serve
    // answers green and the fresh compile fails
    fs::write(
        &test,
        "fn main() -> () {\n  if seven() == 7 {\n    die(\"the stale artifact served\")\n    \
         println(\"unreached\")\n  }\n}\n",
    )
    .expect("the test edit writes");
    let (ok, out, err) = ds_at(&cache, &["test", &root_arg, "--run-one", &test_arg]);
    assert!(!ok, "the edited test fails its run (stderr: {err})");
    assert!(
        err.contains("ds run cache: miss"),
        "the entry edit re-keys the composed root: {err}"
    );
    assert!(
        err.contains("ds dep cache: hit"),
        "the dep member keeps its standing key: {err}"
    );
    let combined = format!("{out}{err}");
    assert!(
        combined.contains("the stale artifact served"),
        "the fresh compile answers the edited die: {combined}"
    );
    assert_eq!(artifacts(&cache).len(), 4, "only the re-keyed root lands");
    let _ = fs::remove_dir_all(&cache);
}

/// `--no-cache` runs the same tests and writes nothing: the parent
/// summary answers the cached spelling's, the re-entry reports the
/// cache off and consults nothing, and no artifact lands anywhere
/// under the root.
#[test]
fn no_cache_runs_the_tests_and_writes_nothing() {
    let cache = cache_dir("nocache");
    let (root, _dep, test) = dep_fixture("nocache", 7);
    let root_arg = run_path(&root);
    let test_arg = run_path(&test);

    let (ok, out, err) = ds_at(&cache, &["test", &root_arg, "--no-cache"]);
    assert!(ok, "the bypassed run passes (stderr: {err})");
    assert!(
        artifacts(&cache).is_empty(),
        "the bypass writes no artifact"
    );
    assert!(
        out.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "{out}"
    );

    // the cached run fills the root; the bypassed re-entry over the
    // warm cache consults and writes nothing
    let (ok, warm_out, _) = ds_at(&cache, &["test", &root_arg]);
    assert!(ok, "the cached run passes");
    assert_eq!(artifacts(&cache).len(), 3, "the cached run fills");
    let (ok, _, bypass_err) = ds_at(&cache, &[
        "test",
        &root_arg,
        "--run-one",
        &test_arg,
        "--no-cache",
    ]);
    assert!(ok, "the bypassed re-entry passes");
    assert!(
        bypass_err.contains("ds run cache: off"),
        "the re-entry reports the cache off: {bypass_err}"
    );
    assert!(
        !bypass_err.contains("cache: hit") && !bypass_err.contains("cache: miss"),
        "the bypass consults nothing: {bypass_err}"
    );
    assert_eq!(
        artifacts(&cache).len(),
        3,
        "the bypass writes nothing over a warm cache"
    );

    // the flag leaves the parent summaries alone
    let (ok, bypass_out, bypass_err) = ds_at(&cache, &["test", &root_arg, "--no-cache"]);
    assert!(ok, "the bypassed parent run passes (stderr: {bypass_err})");
    assert_eq!(
        normalized(&warm_out),
        normalized(&bypass_out),
        "the flag leaves the summaries alone"
    );
    assert_eq!(artifacts(&cache).len(), 3, "the bypass writes nothing");
    let _ = fs::remove_dir_all(&cache);
}

/// One wedged test dies named under the per-test budget instead of
/// hanging the whole run behind it: the runner's env budget override
/// keeps the pin fast, the per-test line names the test and the
/// budget, the fence reports the kill, and the summary counts the
/// failure. The fixture's loop never advances, so the kill — not the
/// script — bounds the pin.
#[test]
fn a_wedged_test_dies_named_under_the_per_test_budget() {
    let root = support::guarded_dir("ds-cli-test-cmd-budget-");
    fs::create_dir_all(root.join("tests")).expect("the tests dir creates");
    fs::write(
        root.join("tests").join("loop.ds"),
        "fn main() -> () {\n  var i = 0\n  while i < 1 {\n    i = i + 0\n  }\n}\n",
    )
    .expect("the wedged test writes");
    let root_arg = run_path(&root);

    let produced = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache_dir("budget").join("run"))
        .env("DS_TEST_TIMEOUT_SECS", "3")
        .arg("test")
        .arg(&root_arg)
        .output()
        .expect("the ds binary runs");
    assert!(!produced.status.success(), "the wedged test fails the run");
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(
        stdout.contains("test loop.ds ... FAILED (timed out after 3s)"),
        "{stdout}"
    );
    assert!(stdout.contains("---- loop.ds ----"), "{stdout}");
    assert!(
        stdout.contains("the run exceeded the 3s per-test budget and was killed"),
        "{stdout}"
    );
    assert!(
        stdout.contains("test result: failed. 0 passed; 1 failed; 1 total"),
        "{stdout}"
    );
}

/// The `--target` fold on `ds test`: the same host override the run and
/// bind paths spell selects the root graph's `[artifacts]` rows — a
/// manifest declaring no row for the physical host refuses the root's
/// tests ahead of any run, while the flag folds the declared row and the
/// tests pass. The re-entries the runner spawns inherit the folded
/// spelling the way they inherit a staged environment value.
#[test]
fn the_target_flag_folds_the_host_selection_on_test() {
    let base = support::guarded_dir("ds-cli-test-cmd-target-");
    let bytes: &[u8] = b"a prebuilt native library's bytes";
    let identity = ds_pkg::artifact_content_hash(bytes);
    let root = base.join("app");
    fs::create_dir_all(root.join("tests")).expect("the test tree creates");
    fs::write(
        root.join("ds.pkg"),
        format!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts]\nnativelib = {{ ver = \"1.0.0\", \
             target = \"fake-one\", hash = \"blake3:{identity}\" }}\n"
        ),
    )
    .expect("the manifest writes");
    fs::write(root.join("app.ds"), "pub fn one() -> int {\n1\n}\n").expect("the member writes");
    fs::write(
        root.join("tests").join("ok.ds"),
        "fn main() -> () {\n  if one() != 1 {\n    die(\"one drifted\")\n  }\n}\n",
    )
    .expect("the test writes");
    let cache = base.join("cache");
    ds_pkg::Store::open(&cache)
        .install_artifact(identity, bytes)
        .expect("the fixture library installs");
    let root_arg = run_path(&root);

    // no override: the manifest declares no row for the physical host
    let produced = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", &cache)
        .arg("test")
        .arg(&root_arg)
        .output()
        .expect("the ds binary runs");
    assert!(
        !produced.status.success(),
        "a manifest without a host row refuses the tests"
    );
    // the runner captures the re-entry's refusal under the failure's fence
    let captured = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(
        captured.contains("declares no build for host triple"),
        "the refusal names the host demand (captured: {captured})"
    );

    // the flag folds the declared row and the tests run
    let produced = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", &cache)
        .arg("test")
        .arg("--target")
        .arg("fake-one")
        .arg(&root_arg)
        .output()
        .expect("the ds binary runs");
    assert!(
        produced.status.success(),
        "the folded run passes the tests (stderr: {}, stdout: {})",
        String::from_utf8_lossy(&produced.stderr),
        String::from_utf8_lossy(&produced.stdout)
    );
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(
        stdout.contains("test ok.ds ... ok")
            && stdout.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "the tests pass under the folded row (stdout: {stdout})"
    );
}

/// The runner's kill faces, end to end on the Linux host (the process
/// group kill, the kill extern, and the 128+signum die split live only
/// there): the budget cut and the door cut both kill the running
/// re-entry's whole process group — the process-surface children the
/// wedged test spawned die with it, never orphaned. The child's pid
/// rides a marker file the child itself writes at birth (`echo $$`),
/// the honest observable; every wait is bounded, no fixed port, no
/// sleep-dependent ordering — the marker's birth is the spawn's own
/// signal, and the kills name the group by the re-entry's own pid.
#[cfg(target_os = "linux")]
mod group_kill {
    use std::{
        fs,
        io::Read as _,
        process::{Child, Command, ExitStatus, Stdio},
        thread,
        time::{Duration, Instant},
    };

    use super::{cache_dir, run_path, support};

    /// The wall bound one cut may take to land: generous against
    /// parallel load, short enough that a wedged run never holds the
    /// gate.
    const BOUND: Duration = Duration::from_secs(60);

    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    const SIGINT: i32 = 2;

    /// Kill-on-drop guard: a failed assertion between spawn and the
    /// bounded exit never leaks the runner.
    struct Runner {
        child: Child,
    }

    impl Drop for Runner {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// The wedged fixture: the test spawns a sleeper through the
    /// process surface (the sleeper's pid rides the marker file), then
    /// parks the re-entry on the sleeper's wait forever — the kill, not
    /// the script, bounds the run. The sleeper is a shell script beside
    /// the package root (written by the fixture, so the ds string holds
    /// no `$` — the interpolation hole grammar would refuse one).
    fn wedged() -> (std::path::PathBuf, std::path::PathBuf) {
        let root = support::guarded_dir("ds-cli-test-cmd-groupkill-");
        let marker = root.join("sleeper.pid");
        let script = root.join("sleeper.sh");
        fs::write(
            &script,
            format!("echo $$ > {}\nexec sleep 120\n", marker.display()),
        )
        .expect("the sleeper script writes");
        fs::create_dir_all(root.join("tests")).expect("the tests dir creates");
        fs::write(
            root.join("tests").join("wedged.ds"),
            format!(
                "fn main() -> () {{\n  const p = proc_spawn(\"sh\", [\"{script}\"])\n  if p is \
                 io_err {{\n    return\n  }}\n  if wait(p) is int {{\n    exit(0)\n  }}\n}}\n",
                script = script.to_string_lossy().replace('\\', "/"),
            ),
        )
        .expect("the wedged test writes");
        (root, marker)
    }

    /// Polls until the marker file a spawned child wrote at birth
    /// exists, answering the pid it recorded.
    fn spawned_pid(marker: &std::path::Path) -> i32 {
        let deadline = Instant::now() + BOUND;
        while Instant::now() < deadline {
            if let Ok(text) = fs::read_to_string(marker)
                && let Ok(pid) = text.trim().parse::<i32>()
            {
                return pid;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("the wedged test never spawned its sleeper");
    }

    /// Polls until the pid's /proc entry is gone: the reap's honest
    /// observable (the kill-and-reap took the entry down whole — no
    /// zombie stands behind it).
    fn reaped(pid: i32) -> bool {
        let entry = format!("/proc/{pid}");
        let deadline = Instant::now() + BOUND;
        while Instant::now() < deadline {
            if !std::path::Path::new(&entry).exists() {
                return true;
            }
            thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// The child's exit status behind a wall bound: a poll loop, the
    /// bound failing the test (the guard's kill answers the leak)
    /// instead of hanging.
    fn exit_within(child: &mut Child) -> ExitStatus {
        let deadline = Instant::now() + BOUND;
        loop {
            if let Some(status) = child.try_wait().expect("the runner's wait reads") {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "the runner never exited within {BOUND:?}"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// The budget cut reaps the wedged test's spawned sleeper: the
    /// re-entry stood in its own process group, the kill named the
    /// group, the sleeper died with it.
    #[test]
    fn the_budget_cut_reaps_the_wedged_tests_spawned_children() {
        let (root, marker) = wedged();
        let root_arg = run_path(&root);
        let produced = Command::new(env!("CARGO_BIN_EXE_ds"))
            .env("DS_CACHE", cache_dir("groupkill").join("run"))
            .env("DS_TEST_TIMEOUT_SECS", "3")
            .arg("test")
            .arg(&root_arg)
            .output()
            .expect("the ds binary runs");
        assert!(!produced.status.success(), "the wedged test fails the run");
        let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
        assert!(
            stdout.contains("test wedged.ds ... FAILED (timed out after 3s)"),
            "{stdout}"
        );
        let pid = spawned_pid(&marker);
        assert!(
            reaped(pid),
            "the sleeper died with the budget cut, never orphaned"
        );
    }

    /// The door cut reaps the same way: SIGINT to the runner kills the
    /// running re-entry's group and answers 128+signum, the run
    /// stopping before the summary line.
    #[test]
    fn a_sigint_cuts_the_runner_and_reaps_the_running_tests_children() {
        let (root, marker) = wedged();
        let root_arg = run_path(&root);
        let mut spawned = Command::new(env!("CARGO_BIN_EXE_ds"))
            .env("DS_CACHE", cache_dir("groupkill-door").join("run"))
            .arg("test")
            .arg(&root_arg)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the ds binary spawns");
        let mut stdout_pipe = spawned.stdout.take().expect("stdout pipes");
        let mut runner = Runner { child: spawned };
        // the marker's birth is the child's own signal: the running
        // test spawned its sleeper, the runner sits in its poll loop
        let pid = spawned_pid(&marker);
        // SAFETY: the pid belongs to the spawned runner alone
        let _ = unsafe { kill(i32::try_from(runner.child.id()).expect("a pid"), SIGINT) };
        let status = exit_within(&mut runner.child);
        assert_eq!(status.code(), Some(130), "the door answers 128+signum");
        drop(runner);
        let mut text = String::new();
        stdout_pipe
            .read_to_string(&mut text)
            .expect("the runner's stdout reads");
        assert!(
            text.contains("test wedged.ds ... FAILED (interrupted)"),
            "{text}"
        );
        assert!(
            !text.contains("test result:"),
            "the cut run prints no summary: {text}"
        );
        assert!(
            reaped(pid),
            "the sleeper died with the door cut, never orphaned"
        );
    }
}
