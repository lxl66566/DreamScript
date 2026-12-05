//! The free generic fn through the `ds build` artifact: the module that
//! lowers a generic fn's per-shape instances also carries the declared
//! body's derive-expanded tree, because the body holds no function-table
//! entry of its own. The module runs to the source run's output, and the
//! template's tree decodes back to the declared lambda, which is what a
//! dependent package re-instantiates from.

use std::{env, fs, path::PathBuf, process::Command};

use ds_parse::Expr;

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
    support::shared_dir("ds-cli-free-generic-cache-")
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/free_generic_build.ds")
}

fn run_ok(command: &mut Command) -> String {
    let out = command.output().expect("the binary runs");
    assert!(out.status.success(), "the run failed: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The acceptance: the built module reproduces the source run's output
/// and carries one template row per declared generic body, the tree
/// decoding to the fn's own lambda.
#[test]
fn the_built_module_carries_the_generic_body_template() {
    let path = env::temp_dir().join(format!(
        "ds_free_generic_build-{}.dsmod",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);
    let out = ds()
        .arg("build")
        .arg(fixture())
        .arg("-o")
        .arg(&path)
        .output()
        .expect("the binary builds");
    assert!(out.status.success(), "the build failed: {out:?}");
    let expected = run_ok(ds().arg("run").arg(fixture()));
    assert_eq!(run_ok(ds().arg("run").arg(&path)), expected);

    let bytes = fs::read(&path).expect("the module lands");
    let module = ds_mod::read(&bytes).expect("the built artifact reads");
    // The script-mode module composes the ambient member in, so its
    // generic bodies' rows ride along exactly as its spliced bodies do;
    // the root's own row is beside them.
    let mut named: Vec<&str> = module
        .templates()
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    named.sort_unstable();
    assert_eq!(named, [
        "par_map",
        "par_reduce",
        "scan",
        "select_race",
        "twice"
    ]);
    let row = module
        .templates()
        .iter()
        .find(|row| row.name == "twice")
        .expect("the root's generic body carries its row");
    assert!(
        row.file.ends_with("free_generic_build.ds"),
        "the row names the tree's declaring file: {}",
        row.file
    );
    assert!(
        !row.records.is_empty(),
        "the body's checked records ride beside its tree"
    );
    let tree: Expr = postcard::from_bytes(&row.tree).expect("the template tree decodes");
    let Expr::Lambda { params, .. } = &tree else {
        panic!("a template is the generic body's lambda, got {tree:?}");
    };
    assert_eq!(params.len(), 1);
    assert_eq!(params[0].name.name, "x");
    let _ = fs::remove_file(&path);
}
