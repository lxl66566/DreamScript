//! The package-root target through the `ds` binary, the verbs the review
//! left refusing a directory: `ds check .` checks the root's member set
//! (the entry first, every linked member beside it, one namespace), `ds
//! run .` runs the entry, `ds fmt .` formats the package's own ds files
//! (the walked members and the tests tree's entries), and `ds info .`
//! renders the member surface without a link alias's duplicate. The
//! resolution is the shared one: a directory target names a package root
//! — the `ds.pkg` inside declares the package, the `main.ds` beside it
//! the entry — and stands alone, so a root beside files refuses and a
//! directory holding no manifest refuses in the same words on every
//! verb.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

/// The one fixture package every pin reads: `ds.pkg`, the entry `main.ds`
/// greeting through the linked member, a second member, and one test
/// entry — the shapes the verbs compose.
struct Fixture {
    root: PathBuf,
    cache: PathBuf,
}

impl Fixture {
    fn stage(tag: &str) -> Self {
        let root = support::guarded_dir(&format!("ds-cli-pkg-root-{tag}-"));
        fs::write(
            root.join("ds.pkg"),
            "name = \"pkg_root\"\nversion = \"0.1.0\"\n",
        )
        .expect("the manifest writes");
        fs::write(
            root.join("main.ds"),
            "fn main() {\n  println(\"hello \" + greet())\n}\n",
        )
        .expect("the entry writes");
        fs::write(
            root.join("util.ds"),
            "pub fn greet() -> string {\n  \"world\"\n}\n",
        )
        .expect("the member writes");
        fs::create_dir(root.join("tests")).expect("the tests tree creates");
        fs::write(
            root.join("tests").join("a.ds"),
            "fn main() {\n  assert(greet() == \"world\")\n}\n",
        )
        .expect("the test writes");
        let cache = support::guarded_dir(&format!("ds-cli-pkg-root-cache-{tag}-"));
        Self { root, cache }
    }

    /// Runs the verb against the root, the cache pinned private.
    fn run(&self, verb: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .env("DS_CACHE", &self.cache)
            .env_remove("DS_REGISTRY")
            .args([verb])
            .arg(&self.root)
            .args(args)
            .output()
            .expect("the ds binary runs")
    }

    /// Formats (or `--check`s), the verb's verdict back.
    fn fmt(&self, args: &[&str]) -> (bool, String, String) {
        let out = self.run("fmt", args);
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn stdout(&self, verb: &str, args: &[&str]) -> String {
        String::from_utf8_lossy(&self.run(verb, args).stdout).into_owned()
    }
}

/// The canonical member file's bytes: the formatter's fixed point the
/// planted drift compares against.
const GREET_CANONICAL: &str = "pub fn greet() -> string {\n  \"world\"\n}\n";

/// `ds check .` checks the root's member set: the entry and the linked
/// member compose one namespace (the entry's call resolves the member's
/// `pub fn`), the root checking clean. A refusal planted in a linked
/// member fails the root check with that member's diagnostic, the set
/// one namespace and not a file list.
#[test]
fn check_root_checks_the_member_set() {
    let fix = Fixture::stage("check");
    let out = fix.run("check", &[]);
    assert!(
        out.status.success(),
        "the clean root checks: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    fs::write(
        fix.root.join("util.ds"),
        "pub fn greet() -> string {\n  nope\n}\n",
    )
    .expect("the drifted member writes");
    let out = fix.run("check", &[]);
    assert!(!out.status.success(), "the broken member fails the root");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("util.ds"),
        "the diagnostic names the linked member: {stderr}"
    );
}

/// `ds run .` runs the package entry: the greeting prints once, the
/// member's `pub fn` resolving through the composed namespace.
#[test]
fn run_root_runs_the_entry() {
    let fix = Fixture::stage("run");
    let out = fix.run("run", &[]);
    assert!(
        out.status.success(),
        "the entry runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello world\n");
}

/// `ds fmt .` reads the package's own ds files: the canonical tree
/// reports every file unchanged (members and the tests entry), a
/// planted drift in a member and in the test entry reports those files
/// under `--check`, and the writing pass restores the fixed point.
#[test]
fn fmt_root_formats_the_packages_own_files() {
    let fix = Fixture::stage("fmt");
    let (ok, out, err) = fix.fmt(&["--check"]);
    assert!(ok, "the canonical tree checks clean: {err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "the package's own files report: {out}");
    assert!(
        lines.iter().all(|line| line.starts_with("unchanged ")),
        "the canonical tree reports unchanged: {out}"
    );
    for name in ["main.ds", "util.ds", "tests/a.ds"] {
        assert!(
            lines.iter().any(|line| line.ends_with(name)),
            "the {name} file reports: {out}"
        );
    }

    fs::write(
        fix.root.join("util.ds"),
        "pub fn greet() -> string {\n     \"world\"\n}\n",
    )
    .expect("the drifted member writes");
    fs::write(
        fix.root.join("tests").join("a.ds"),
        "fn main() {\n  assert(  1 == 1)\n}\n",
    )
    .expect("the drifted test writes");
    let (ok, out, _) = fix.fmt(&["--check"]);
    assert!(!ok, "the drift reports under --check");
    assert!(
        out.contains("would reformat"),
        "the drifted files report: {out}"
    );

    let (ok, _, err) = fix.fmt(&[]);
    assert!(ok, "the writing pass formats: {err}");
    assert_eq!(
        fs::read_to_string(fix.root.join("util.ds")).expect("the member reads"),
        GREET_CANONICAL,
        "the member restores the fixed point"
    );
    let (ok, out, _) = fix.fmt(&["--check"]);
    assert!(ok, "the formatted tree checks clean again: {out}");
}

/// `ds info .` renders the member surface without duplicating it: a .ds
/// link aliased beside its target walks twice, and the surface still
/// spells the member's declarations once. The alias rides the unix hosts
/// alone (no portable windows spelling); the plain surface runs
/// everywhere.
#[test]
fn info_root_renders_the_surface_once() {
    let fix = Fixture::stage("info");
    let out = fix.stdout("info", &[]);
    assert_eq!(out, "pub fn greet() -> string\n", "the plain surface");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(fix.root.join("util.ds"), fix.root.join("aliased.ds"))
            .expect("the alias links");
        let out = fix.stdout("info", &[]);
        assert_eq!(
            out, "pub fn greet() -> string\n",
            "the aliased member renders once"
        );
    }
}

/// The root resolution's refusals, one story on every verb: a directory
/// holding no ds.pkg refuses naming the manifest, a root holding no
/// entry refuses naming main.ds, and a root beside other arguments
/// refuses standing alone.
#[test]
fn the_root_resolution_refuses_one_way_on_every_verb() {
    let bare = support::guarded_dir("ds-cli-pkg-root-bare-");
    fs::write(bare.join("main.ds"), "fn main() {}\n").expect("the bare entry writes");
    for verb in ["check", "run", "fmt"] {
        let out = Command::new(env!("CARGO_BIN_EXE_ds"))
            .env(
                "DS_CACHE",
                support::guarded_dir("ds-cli-pkg-root-bare-cache-"),
            )
            .env_remove("DS_REGISTRY")
            .args([verb])
            .arg(&bare)
            .output()
            .expect("the ds binary runs");
        assert!(!out.status.success(), "{verb}: the bare directory refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("holds no ds.pkg"),
            "{verb}: the refusal names the manifest: {stderr}"
        );
    }

    let fix = Fixture::stage("refusals");
    fs::remove_file(fix.root.join("main.ds")).expect("the entry leaves");
    for verb in ["check", "run"] {
        let out = fix.run(verb, &[]);
        assert!(!out.status.success(), "{verb}: the entry-less root refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("main.ds"),
            "{verb}: the refusal names the entry: {stderr}"
        );
    }

    let fix = Fixture::stage("alone");
    let member = fix.root.join("util.ds");
    for verb in ["check", "fmt"] {
        let out = Command::new(env!("CARGO_BIN_EXE_ds"))
            .env("DS_CACHE", &fix.cache)
            .env_remove("DS_REGISTRY")
            .args([verb])
            .arg(&fix.root)
            .arg(&member)
            .output()
            .expect("the ds binary runs");
        assert!(!out.status.success(), "{verb}: the root stands alone");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("stands alone"),
            "{verb}: the refusal names the shape: {stderr}"
        );
    }
}

/// A file target keeps its own story beside the root story: the verbs'
/// file arguments run exactly as before (the root pins never touch
/// them), the one regression guard the card owes the verbs' old face.
#[test]
fn the_file_targets_keep_their_own_story() {
    let fix = Fixture::stage("files");
    let entry = fix.root.join("main.ds");
    let spelled = entry.to_str().expect("the path spells");
    let member = fix.root.join("util.ds");
    let member_spelled = member.to_str().expect("the path spells");

    // the file face checks what it is given: the entry beside its member,
    // the namespace the spellings share
    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", &fix.cache)
        .env_remove("DS_REGISTRY")
        .args(["check", spelled, member_spelled])
        .output()
        .expect("the ds binary runs");
    assert!(
        out.status.success(),
        "the file check keeps: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", &fix.cache)
        .env_remove("DS_REGISTRY")
        .args(["run", spelled])
        .output()
        .expect("the ds binary runs");
    assert!(
        out.status.success(),
        "the file run keeps: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello world\n");

    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .args(["fmt", "--check", spelled])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the ds binary runs");
    assert!(
        out.status.success(),
        "the file fmt keeps: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .args(["info", spelled])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the ds binary runs");
    assert!(
        out.status.success(),
        "the file info keeps: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "",
        "the entry spells no pub items"
    );
}
