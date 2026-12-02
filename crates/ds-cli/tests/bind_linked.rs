//! The linked-extern consumption seam end to end: a dep package pins
//! the `[artifacts]` library and declares the externs, the consuming
//! app imports the bare externs, and the consumer's own lowering binds
//! the call against the dep-declared artifact — the consuming fold
//! enumerates the linked surfaces' stored bind targets beside its own
//! sources' binds. The handle rides the same seam: the dep's returned
//! linear handle borrows in the consumer and the dep's close counter
//! reads exactly one close at the binding's death.

mod support;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_mod::Hash128;
use ds_pkg::Store;
use support::guarded_dir;

/// The fixture library's file name per platform.
fn library_name() -> &'static str {
    if cfg!(windows) {
        "dscli_bind_fixture.dll"
    } else if cfg!(target_os = "macos") {
        "libdscli_bind_fixture.dylib"
    } else {
        "libdscli_bind_fixture.so"
    }
}

/// The host's target triple, the spelling the fixture's manifest pins.
fn host_triple() -> String {
    ds_pkg::cfg_host_triple()
}

/// The fixture source the host's rustc compiles as a cdylib: the handle
/// table's open, borrow, and counted close beside the scalar add.
const FIXTURE_SOURCE: &str = r#"
use std::sync::atomic::{AtomicI64, Ordering};

static CLOSED: AtomicI64 = AtomicI64::new(0);

#[unsafe(no_mangle)]
pub extern "C" fn ds_open_handle() -> i64 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_use_handle(key: i64) -> i64 {
    key * 10
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_close_handle(key: i64) {
    let _ = key;
    CLOSED.fetch_add(1, Ordering::SeqCst);
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_closed() -> i64 {
    CLOSED.load(Ordering::SeqCst)
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_add(left: i64, right: i64) -> i64 {
    left + right
}
"#;

/// Builds the cdylib with the host's rustc (cargo sets `RUSTC`), so a
/// build failure is a test failure, never a silent pass.
fn build_fixture(dir: &Path) -> Vec<u8> {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let source_path = dir.join("fixture.rs");
    fs::write(&source_path, FIXTURE_SOURCE).expect("the fixture source writes");
    let out = dir.join(library_name());
    let built = Command::new(rustc)
        .arg("--edition=2024")
        .arg("--crate-type=cdylib")
        .arg("--crate-name=dscli_bind_fixture")
        .arg(&source_path)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap_or_else(|error| panic!("the fixture's rustc runs: {error}"));
    assert!(
        built.status.success(),
        "the fixture cdylib builds (rustc stderr: {})",
        String::from_utf8_lossy(&built.stderr)
    );
    fs::read(&out).expect("the built fixture reads back")
}

/// The dep package: the manifest pinning the fixture library under
/// `[artifacts]`, the handle struct whose `deinit` calls the close, the
/// pub externs a consumer imports bare (the close and the counter stay
/// unexported — the deinit's own seam), and the scalar add.
fn write_lib(work: &Path) -> (PathBuf, Hash128) {
    let dylib_bytes = build_fixture(work);
    let identity = ds_pkg::artifact_content_hash(&dylib_bytes);
    let lib = work.join("lib");
    fs::create_dir_all(&lib).expect("the lib dir creates");
    fs::write(
        lib.join("ds.pkg"),
        format!(
            "name = \"@lib\"\nversion = \"1.0.0\"\n\n[artifacts]\nmath = {{ ver = \"1.0.0\", \
             target = \"{}\", hash = \"blake3:{identity}\" }}\n",
            host_triple()
        ),
    )
    .expect("the manifest writes");
    fs::write(
        lib.join("lib.ds"),
        concat!(
            "pub struct lib_handle: ~Copyable {\n",
            "  key: int\n",
            "  deinit { ds_close_handle(self.key) }\n",
            "}\n",
            "\n",
            "pub extern \"math\" fn ds_open_handle () -> lib_handle\n",
            "pub extern \"math\" fn ds_use_handle (h: lib_handle) -> int\n",
            "pub extern \"math\" fn ds_add (left: int, right: int) -> int\n",
            "pub extern \"math\" fn ds_closed () -> int\n",
            "extern \"math\" fn ds_close_handle (key: int)\n",
        ),
    )
    .expect("the lib source writes");
    let cache = work.join("cache");
    Store::open(&cache)
        .install_artifact(identity, &dylib_bytes)
        .expect("the fixture library installs into the store");
    (cache, identity)
}

/// One consuming app over the dep: a path-dep manifest and the entry
/// importing the bare externs.
fn write_app(work: &Path, name: &str, entry: &str) -> PathBuf {
    let app = work.join(name);
    fs::create_dir_all(&app).expect("the app dir creates");
    fs::write(
        app.join("ds.pkg"),
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@lib]\npath = \"../lib\"\n",
    )
    .expect("the manifest writes");
    fs::write(app.join("main.ds"), entry).expect("the app source writes");
    app
}

/// Runs the binary against one cache directory.
fn ds(cache: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
        .env_remove("DS_REGISTRY")
        .args(args)
        .output()
        .expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// `ds` answering the exit code: a written main's int verdict is the
/// code its answer names.
fn ds_code(cache: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
        .env_remove("DS_REGISTRY")
        .args(args)
        .output()
        .expect("the ds binary runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A linked package's bare extern consumes in the importing package:
/// the dep's returned linear handle borrows twice through the consumer's
/// own bound calls and closes exactly once at the binding's scope end,
/// the dep's counter reading the deinit's one close — the dep-declared
/// artifact's symbol table enumerating into the consumer's fold.
#[test]
fn a_linked_handle_extern_consumes_over_the_dep_pinned_artifact() {
    let work = guarded_dir("ds-cli-bind-linked-handle-");
    let (cache, _) = write_lib(&work);
    let app = write_app(
        &work,
        "app",
        concat!(
            "import @lib (lib_handle, ds_open_handle, ds_use_handle, ds_closed)\n",
            "\n",
            "fn main () -> (int, int) {\n",
            "  const answer = {\n",
            "    const h = ds_open_handle()\n",
            "    ds_use_handle(h) + ds_use_handle(h)\n",
            "  }\n",
            "  (answer, ds_closed())\n",
            "}\n",
        ),
    );
    let entry = app.join("main.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(
        ok,
        "the linked handle run answers (stdout: {out}, stderr: {err})"
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "20",
        "both borrows read the linked handle's key (stdout: {out})"
    );
    assert_eq!(
        lines[1], "1",
        "the linked handle's deinit closed it exactly once (stdout: {out})"
    );
}

/// A linked package's scalar extern consumes the same way: the consumer
/// imports the bare extern and the call binds against the dep's own
/// pinned library, no artifact row of its own.
#[test]
fn a_linked_scalar_extern_consumes_over_the_dep_pinned_artifact() {
    let work = guarded_dir("ds-cli-bind-linked-scalar-");
    let (cache, _) = write_lib(&work);
    let app = write_app(
        &work,
        "app",
        concat!(
            "import @lib (ds_add)\n",
            "\n",
            "fn main () -> int {\n",
            "  ds_add(20, 22)\n",
            "}\n",
        ),
    );
    let entry = app.join("main.ds");
    let (code, out, err) = ds_code(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert_eq!(
        code,
        Some(42),
        "the linked scalar run answers its verdict: {err}"
    );
    assert_eq!(out, "42\n", "the linked extern answers (stdout: {out})");
}
