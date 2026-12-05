//! End-to-end `ds bind` runs through the `ds` binary: the host's rustc
//! builds the fixture cdylib, a package pins it under `[artifacts]`,
//! `ds save` installs the bundle, and the store's artifact segment holds
//! the library bytes — `ds bind` then binds the installed library and
//! reports its exported C symbols, while the extern consumption seam
//! serves the marshaling slice's shapes end to end — the scalar words,
//! a string/bytes parameter's call-scoped pair, a string/bytes return's
//! answered pair (copied into the interpreter's heap), a unit return's
//! absent word — its out-of-slice shapes keeping the honest lowering
//! refusals.
//! The host's rustc (cargo sets `RUSTC` for the test binary) builds the
//! fixtures, so a build failure is a test failure, never a silent pass.

use std::{
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_diag::FileId;
use ds_mod::Hash128;
use ds_pkg::{Manifest, Package, Store};

mod support;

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
fn host_triple() -> &'static str {
    if cfg!(all(target_arch = "x86_64", target_os = "windows")) {
        "x86_64-pc-windows-msvc"
    } else if cfg!(all(target_arch = "aarch64", target_os = "windows")) {
        "aarch64-pc-windows-msvc"
    } else if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        "x86_64-unknown-linux-gnu"
    } else if cfg!(all(target_arch = "aarch64", target_os = "linux")) {
        "aarch64-unknown-linux-gnu"
    } else if cfg!(all(target_arch = "x86_64", target_os = "macos")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_arch = "aarch64", target_os = "macos")) {
        "aarch64-apple-darwin"
    } else {
        "unknown-unknown"
    }
}

/// The fixture source the host's rustc compiles as a cdylib: a real
/// C-ABI shared object, no C toolchain involved. The exports cover the
/// marshaling slice's register classes the run pins: the i64 GP pair,
/// the f64 FP pair, and the u8 GP word.
const FIXTURE_SOURCE: &str = r#"
#[unsafe(no_mangle)]
pub extern "C" fn ds_add(left: i64, right: i64) -> i64 {
    left.wrapping_add(right)
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_answer() -> i64 {
    42
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_scale(value: f64, by: f64) -> f64 {
    value * by
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_not(flag: u8) -> u8 {
    u8::from(flag == 0)
}
"#;

/// The second fixture source: one symbol of its own, so the two blobs
/// the multi-target fixtures pin under different triples report
/// distinguishable export sets.
const SECOND_FIXTURE_SOURCE: &str = r#"
#[unsafe(no_mangle)]
pub extern "C" fn ds_reverse(value: i64) -> i64 {
    -value
}
"#;

/// The marshaling-round fixture source: the tally family — the
/// borrowed (pointer, length) pair's pointer dereferenced and summed
/// (a mis-staged word answers garbage, never a pass), the pair followed
/// by an FP word (the mixed placement), two pairs (the four-GP-word
/// envelope), and the unit-returning records whose effect the scalar
/// face reads back.
const MARSHAL_FIXTURE_SOURCE: &str = r#"
use std::sync::atomic::{AtomicUsize, Ordering};

static RECORDED: AtomicUsize = AtomicUsize::new(0);

#[unsafe(no_mangle)]
pub extern "C" fn ds_tally(data: *const u8, len: usize) -> i64 {
    unsafe { read_buffer(data, len) }.iter().map(|&byte| i64::from(byte)).sum()
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_weighed(data: *const u8, len: usize, scale: f64) -> f64 {
    let tally: f64 = unsafe { read_buffer(data, len) }
        .iter()
        .map(|&byte| f64::from(byte))
        .sum();
    tally * scale
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_total(
    first: *const u8,
    first_len: usize,
    second: *const u8,
    second_len: usize,
) -> i64 {
    ds_tally(first, first_len).wrapping_add(ds_tally(second, second_len))
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_record(data: *const u8, len: usize) {
    let _ = data;
    RECORDED.store(len, Ordering::SeqCst);
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_recorded() -> i64 {
    RECORDED.load(Ordering::SeqCst) as i64
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_clear() {
    RECORDED.store(0, Ordering::SeqCst);
}

unsafe fn read_buffer<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if data.is_null() {
        return &[];
    }
    unsafe { std::slice::from_raw_parts(data, len) }
}
"#;

/// Compiles one fixture source as the cdylib into `dir` and answers its
/// bytes. Cargo sets `RUSTC` for the test binary, so a build failure is
/// a test failure carrying rustc's own stderr — never a silent pass.
fn build_fixture_source(dir: &Path, source: &str) -> Vec<u8> {
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let source_path = dir.join("fixture.rs");
    fs::write(&source_path, source).expect("the fixture source writes");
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

/// The marshaling-slice fixture over its own source.
fn build_fixture(dir: &Path) -> Vec<u8> {
    build_fixture_source(dir, FIXTURE_SOURCE)
}

/// The fixture root's source: it declares the bound extern the artifact
/// exports, the spelling the consumption seam routes.
const ROOT_SOURCE: &str = concat!(
    "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
    "\n",
    "fn main() -> int {\n",
    "ds_add(20, 22)\n",
    "}\n",
);

/// Rewrites one export name in the cdylib's bytes in place: both the
/// dynamic string table and the symbol table spell the same bytes, so
/// the enumeration reports the new name while the host loader resolves
/// no address for it — a PE forwarder into a missing DLL, an ELF name
/// exported at a non-default version, in miniature.
fn rename_export(blob: &mut [u8], from: &str, to: &str) {
    assert_eq!(
        from.len(),
        to.len(),
        "the rewrite keeps every table offset in place"
    );
    let mut renamed = 0;
    for at in 0..blob.len() - from.len() {
        if &blob[at..at + from.len()] == from.as_bytes() {
            blob[at..at + from.len()].copy_from_slice(to.as_bytes());
            renamed += 1;
        }
    }
    assert!(renamed > 0, "the fixture's bytes spell `{from}`");
}

/// Rewrites the cdylib's machine field — ELF's `e_machine`, PE's COFF
/// `Machine` — to a foreign architecture: the file stays well-formed
/// enough to install and hash, the host loader alone refuses it.
fn wrong_target_machine(blob: &mut [u8]) {
    // ELF: the machine halfword at offset 18, an unassigned value
    #[cfg(unix)]
    blob[18..20].copy_from_slice(&[0xfe, 0xde]);
    // PE: the DOS header names its PE offset, the COFF `Machine` field
    // four bytes past the signature; ARM64 answers a wrong-but-real
    // architecture the x64 loader refuses
    #[cfg(windows)]
    {
        let pe = u32::from_le_bytes(
            blob[0x3c..0x40]
                .try_into()
                .expect("the DOS header names its PE offset"),
        ) as usize;
        blob[pe + 4..pe + 6].copy_from_slice(&0xaa64u16.to_le_bytes());
    }
}

/// The root's manifest, pinning the fixture library under [artifacts].
fn root_manifest(artifact: Hash128) -> String {
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts]\nmath = {{ ver = \"1.0.0\", target = \
         \"{}\", hash = \"blake3:{artifact}\" }}\n",
        host_triple()
    )
}

/// A unique guarded temp dir per tag, removed at the test thread's
/// exit.
fn temp_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-bind-{tag}-"))
}

/// A private per-thread store: spawned runs never touch a real user
/// cache directory, and the thread's exit removes the root.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-bind-cache-")
}

/// Runs the built binary against one cache directory.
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

/// Runs the built binary against one cache directory, with extra
/// environment staged (the `DS_TARGET` spellings the override tests use).
fn ds_env(cache: &Path, extra: &[(&str, &str)], args: &[&str]) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.env("DS_CACHE", cache).env_remove("DS_REGISTRY");
    for (key, value) in extra {
        command.env(key, value);
    }
    let output = command.args(args).output().expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The multi-target fixture: one artifact name over two triples (a fake
/// one and the host), each row pinned at its own rustc-built cdylib, the
/// package saved into the cache's store with both blobs installed.
fn fixture_two_targets(tag: &str) -> (PathBuf, PathBuf, Hash128, Hash128) {
    let work = temp_dir(tag);
    let host_bytes = build_fixture(&work);
    let fake_bytes = build_fixture_source(&work, SECOND_FIXTURE_SOURCE);
    let host_identity = ds_pkg::artifact_content_hash(&host_bytes);
    let fake_identity = ds_pkg::artifact_content_hash(&fake_bytes);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(
        root.join("ds.pkg"),
        two_target_manifest(host_identity, fake_identity),
    )
    .expect("the manifest writes");
    fs::write(root.join("app.ds"), ROOT_SOURCE).expect("the source writes");
    let cache = test_cache();
    let store = Store::open(&cache);
    store
        .install_artifact(host_identity, &host_bytes)
        .expect("the host blob installs into the store");
    store
        .install_artifact(fake_identity, &fake_bytes)
        .expect("the fake-triple blob installs into the store");
    let (ok, out, err) = ds(&cache, &["save", root.to_str().expect("the path is UTF-8")]);
    assert!(ok, "ds save exits 0 (stderr: {err})");
    assert!(
        out.starts_with("saved "),
        "the install reports (stdout: {out})"
    );
    (root, cache, host_identity, fake_identity)
}

/// The multi-target manifest: one `[artifacts]` name whose `.targets`
/// section pins both triples, rows in canonical (ascending) order.
fn two_target_manifest(host: Hash128, fake: Hash128) -> String {
    let mut rows = vec![("fake-one", fake), (host_triple(), host)];
    rows.sort_by(|a, b| a.0.cmp(b.0));
    let mut text = String::from(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts.math]\nver = \
         \"1.0.0\"\n\n[artifacts.math.targets]\n",
    );
    for (triple, hash) in rows {
        let _ = writeln!(text, "{triple} = \"blake3:{hash}\"");
    }
    text
}

/// The fixture package: the cdylib bytes, their artifact identity, and
/// the root tree saved into the cache's store. The save gate's compile
/// enumerates the bound extern's library from the store, so the
/// artifact installs ahead of the save; `keep_artifact` false removes
/// it again after, leaving a store whose demand for it stays
/// unsatisfied — the missing-artifact refusals' shape.
fn fixture(tag: &str, keep_artifact: bool) -> (PathBuf, PathBuf, Hash128) {
    fixture_source(tag, keep_artifact, ROOT_SOURCE)
}

/// The same fixture with a custom root source: the source writes before
/// the save, so the installed bundle's identity covers the exact bytes
/// the run compiles.
fn fixture_source(tag: &str, keep_artifact: bool, source: &str) -> (PathBuf, PathBuf, Hash128) {
    fixture_over(tag, keep_artifact, source, build_fixture)
}

/// The same fixture over bytes a caller rewrites ahead of the install.
fn fixture_over(
    tag: &str,
    keep_artifact: bool,
    source: &str,
    build: impl FnOnce(&Path) -> Vec<u8>,
) -> (PathBuf, PathBuf, Hash128) {
    let work = temp_dir(tag);
    let dylib = build(&work);
    let identity = ds_pkg::artifact_content_hash(&dylib);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(root.join("ds.pkg"), root_manifest(identity)).expect("the manifest writes");
    fs::write(root.join("app.ds"), source).expect("the source writes");
    let cache = test_cache();
    Store::open(&cache)
        .install_artifact(identity, &dylib)
        .expect("the fixture library installs into the store");
    let (ok, out, err) = ds(&cache, &["save", root.to_str().expect("the path is UTF-8")]);
    assert!(ok, "ds save exits 0 (stderr: {err})");
    assert!(
        out.starts_with("saved "),
        "the install reports (stdout: {out})"
    );
    if !keep_artifact {
        fs::remove_file(Store::open(&cache).artifact_path(identity))
            .expect("the fixture library removes from the store");
    }
    (root, cache, identity)
}

/// The fixture package over both custom sides: the dylib source and
/// the root source, saved with its library installed ahead of the
/// save's gate and kept under its own identity when `keep_artifact`
/// answers true.
fn fixture_both(
    tag: &str,
    keep_artifact: bool,
    dylib: &str,
    source: &str,
) -> (PathBuf, PathBuf, Hash128) {
    let work = temp_dir(tag);
    let dylib_bytes = build_fixture_source(&work, dylib);
    let identity = ds_pkg::artifact_content_hash(&dylib_bytes);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(root.join("ds.pkg"), root_manifest(identity)).expect("the manifest writes");
    fs::write(root.join("app.ds"), source).expect("the source writes");
    let cache = test_cache();
    Store::open(&cache)
        .install_artifact(identity, &dylib_bytes)
        .expect("the fixture library installs into the store");
    let (ok, out, err) = ds(&cache, &["save", root.to_str().expect("the path is UTF-8")]);
    assert!(ok, "ds save exits 0 (stderr: {err})");
    assert!(
        out.starts_with("saved "),
        "the install reports (stdout: {out})"
    );
    if !keep_artifact {
        fs::remove_file(Store::open(&cache).artifact_path(identity))
            .expect("the fixture library removes from the store");
    }
    (root, cache, identity)
}

/// The fixture package whose source refuses the compile a consumer's
/// walk runs — the missing-symbol and the out-of-slice shapes: the
/// library installs and the bundle installs straight into the store,
/// the row a registry fetch would leave, keeping the run-path refusal
/// the tests pin where the save gate now stops the same package.
fn fixture_refusing(tag: &str, source: &str) -> (PathBuf, PathBuf, Hash128) {
    let work = temp_dir(tag);
    let dylib = build_fixture(&work);
    let identity = ds_pkg::artifact_content_hash(&dylib);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    let manifest = root_manifest(identity);
    fs::write(root.join("ds.pkg"), &manifest).expect("the manifest writes");
    fs::write(root.join("app.ds"), source).expect("the source writes");
    let cache = test_cache();
    let store = Store::open(&cache);
    store
        .install_artifact(identity, &dylib)
        .expect("the fixture library installs into the store");
    let manifest = Manifest::parse(&manifest, FileId::new(0)).expect("fixture manifest parses");
    let bundle = Package::new(&manifest, [(
        "app.ds".to_owned(),
        source.as_bytes().to_vec(),
    )])
    .expect("fixture bundle builds");
    store
        .install(&bundle)
        .expect("the fixture bundle installs into the store");
    (root, cache, identity)
}

/// A package with its artifact installed binds: the report names the
/// artifact's identity and every exported C symbol.
#[test]
fn a_bound_artifact_reports_its_exported_c_symbols() {
    let (root, cache, identity) = fixture("report", true);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "ds bind exits 0 (stderr: {err})");
    assert!(
        out.contains(&format!(
            "bound `math` 1.0.0 for {} (blake3:{identity})",
            host_triple()
        )),
        "the report names the artifact's bound identity (stdout: {out})"
    );
    for symbol in ["ds_add", "ds_answer"] {
        assert!(
            out.contains(symbol),
            "the report lists `{symbol}` (stdout: {out})"
        );
    }
    // the directory target answers the same report: the package root
    // names the manifest as well as a child file does
    let (ok, dir_out, err) = ds(&cache, &["bind", root.to_str().expect("the path is UTF-8")]);
    assert!(ok, "ds bind <root> exits 0 (stderr: {err})");
    assert_eq!(
        out, dir_out,
        "the file and directory targets report identically"
    );
}

/// The `--artifact` flag selects one entry, an unknown name refusing
/// with the declared spellings.
#[test]
fn the_artifact_flag_selects_one_bound_library() {
    let (root, cache, identity) = fixture("select", true);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
        "--artifact",
        "math",
    ]);
    assert!(ok, "the named artifact binds (stderr: {err})");
    assert!(
        out.contains(&format!(
            "bound `math` 1.0.0 for {} (blake3:{identity})",
            host_triple()
        )),
        "the selected artifact reports (stdout: {out})"
    );
    let (ok, out, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
        "--artifact",
        "nope",
    ]);
    assert!(!ok, "an unknown artifact name refuses");
    assert!(
        err.contains("declares no artifact `nope`") && err.contains("declared: math"),
        "the refusal names the demand and the declared spellings (stdout: {out}, stderr: {err})"
    );
}

/// A package whose artifact never installed refuses to bind: the
/// missing library is an unsatisfied demand, the same refusal a package
/// run answers before any compile.
#[test]
fn a_missing_artifact_refuses_the_bind() {
    let (root, cache, _) = fixture("missing", false);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(!ok, "a missing artifact refuses");
    assert!(
        err.contains("artifact `math` 1.0.0") && err.contains("is not installed"),
        "the refusal names the artifact and its demand (stdout: {out}, stderr: {err})"
    );
}

/// `ds bind --all` binds every declared target row, including rows the
/// host's install validation never selected: a row whose bytes are
/// missing from the store answers the not-installed refusal before any
/// loader maps anything — the bytes validate by their own hash ahead
/// of every open.
#[test]
fn an_all_row_missing_from_the_store_refuses_before_the_loader() {
    let work = temp_dir("bind-all-missing");
    let dylib = build_fixture(&work);
    let identity = ds_pkg::artifact_content_hash(&dylib);
    let foreign = if host_triple().contains("windows") {
        "aarch64-unknown-linux-gnu"
    } else {
        "aarch64-pc-windows-msvc"
    };
    let missing = Hash128::new([7; 16]);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    // the target rows spell in ascending triple order, the grammar's rule
    let mut rows = [
        (host_triple().to_owned(), identity),
        (foreign.to_owned(), missing),
    ];
    rows.sort();
    let mut targets = String::new();
    for (triple, hash) in &rows {
        let _ = writeln!(targets, "{triple} = \"blake3:{hash}\"");
    }
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts.math]\nver = \
         \"1.0.0\"\n\n[artifacts.math.targets]\n{targets}"
    );
    fs::write(root.join("ds.pkg"), &manifest).expect("the manifest writes");
    fs::write(root.join("app.ds"), ROOT_SOURCE).expect("the source writes");
    let cache = test_cache();
    Store::open(&cache)
        .install_artifact(identity, &dylib)
        .expect("the fixture library installs into the store");
    let (ok, out, err) = ds(&cache, &[
        "bind",
        root.to_str().expect("the path is UTF-8"),
        "--all",
    ]);
    assert!(!ok, "a row missing from the store refuses the all-bind");
    assert!(
        err.contains("artifact `math` 1.0.0") && err.contains("is not installed"),
        "the missing row answers the not-installed refusal, not the loader's error (stdout: \
         {out}, stderr: {err})"
    );
}

/// The externs' consumption seam is live: a scalar-signature bound
/// extern runs the installed artifact's C symbol through the run's bound
/// install, the answers pinning every register-class shape the slice
/// rules — the i64 GP pair, the f64 FP pair, the u8 GP word, and the
/// empty call — and a warm run (the script-mode cache serving the root's
/// dsmod) answering identically.
#[test]
fn a_bound_extern_call_answers_over_the_installed_artifact() {
    let (root, cache, _) = fixture("consume", true);
    let entry = root.join("app.ds");
    let (code, out, err) = ds_code(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert_eq!(
        code,
        Some(42),
        "the bound extern call answers its verdict: {err}"
    );
    assert_eq!(
        out, "42\n",
        "the answer prints one word per line (stdout: {out})"
    );
    // the warm run: the script-mode cache serves the root's dsmod and
    // the same bound install answers identically
    let (code, warm, err) = ds_code(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert_eq!(code, Some(42), "the warm run answers its verdict: {err}");
    assert_eq!(warm, out, "the warm run answers identically");
}

/// The root's source pinning the slice's remaining register-class
/// shapes: the FP pair, the u8 GP word, and the empty call, answered in
/// one run through the entry's whole word span.
const SHAPES_SOURCE: &str = concat!(
    "extern \"math\" fn ds_scale (value: float, by: float) -> float\n",
    "extern \"math\" fn ds_not (flag: bool) -> bool\n",
    "extern \"math\" fn ds_answer () -> int\n",
    "\n",
    "fn main () -> (float, bool, int) {\n",
    "(ds_scale(1.5, 4.0), ds_not(true), ds_answer())\n",
    "}\n",
);

/// The run pins the slice's remaining register-class shapes over the
/// same installed artifact: the FP pair, the u8 GP word, and the empty
/// call — the entry's whole word span answering one word per line.
#[test]
fn the_register_class_shapes_answer_over_the_installed_artifact() {
    let (root, cache, _) = fixture_source("shapes", true, SHAPES_SOURCE);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the shapes run (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "three answers print (stdout: {out})");
    assert_eq!(lines[0], "6.0", "the FP pair marshals");
    assert_eq!(
        lines[1], "false",
        "the u8 word marshals ds_not(true) flipped"
    );
    assert_eq!(lines[2], "42", "the empty call marshals");
}

/// The language-side consumption of marshaled externs: a `string`
/// or `bytes` parameter rides its call-scoped (pointer, length) pair
/// and a unit return rides the absent word, both live through `ds run`
/// over the installed artifact — the pair legs' values answered
/// directly (the fixture dereferences the pointer, so a mis-staged word
/// answers garbage, never a pass) and the unit calls' effects read back
/// through the scalar face.
#[test]
fn the_marshaled_pair_and_unit_shapes_answer_over_the_installed_artifact() {
    let source = concat!(
        "extern \"math\" fn ds_tally (data: string) -> int\n",
        "extern \"math\" fn ds_weighed (data: bytes, scale: float) -> float\n",
        "extern \"math\" fn ds_total (first: string, second: bytes) -> int\n",
        "extern \"math\" fn ds_record (data: string)\n",
        "extern \"math\" fn ds_recorded () -> int\n",
        "extern \"math\" fn ds_clear ()\n",
        "\n",
        "fn main () -> (int, float, int, int) {\n",
        "const text = \"abc\"\n",
        "const buf = utf8_encode(\"ab\")\n",
        "const a = ds_tally(text)\n",
        "const w = ds_weighed(buf, 10.0)\n",
        "const t = ds_total(text, buf)\n",
        "ds_record(\"xyz\")\n",
        "const recorded = ds_recorded()\n",
        "ds_clear()\n",
        "(a, w, t, recorded * 100 + ds_recorded())\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("marshal", true, MARSHAL_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the marshaled shapes run (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4, "four answers print (stdout: {out})");
    assert_eq!(
        lines[0], "294",
        "the string pair's borrowed bytes tally (97+98+99) (stdout: {out})"
    );
    assert_eq!(
        lines[1], "1950.0",
        "the bytes pair followed by the FP word, the mixed placement (stdout: {out})"
    );
    assert_eq!(
        lines[2], "489",
        "two pairs fill the four-C-word envelope (294+195) (stdout: {out})"
    );
    assert_eq!(
        lines[3], "300",
        "the unit calls' effects read back: 3 recorded, then cleared to 0 (stdout: {out})"
    );
}

/// One export name the host loader resolves nothing for, beside one it
/// resolves: the export reader still enumerates both names, so the
/// compile's fold accepts a source declaring either and the artifact
/// binds. The resolvable call answers and only the unresolvable export's
/// own call site refuses, naming the artifact and the symbol.
#[test]
fn an_unresolvable_export_refuses_its_own_call_site_alone() {
    let source = concat!(
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "extern \"math\" fn ds_alias () -> int\n",
        "\n",
        "fn main () -> int {\n",
        "println(ds_add(20, 22).show())\n",
        "ds_alias()\n",
        "}\n",
    );
    let (root, cache, _) = fixture_over("unresolvable", true, source, |work| {
        let mut dylib = build_fixture(work);
        rename_export(&mut dylib, "ds_scale", "ds_alias");
        dylib
    });
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &["run", entry.to_str().expect("the path is UTF-8")]);
    assert!(!ok, "the unresolvable export refuses the run");
    assert_eq!(
        out, "42\n",
        "the resolvable export's call runs (stdout: {out}, stderr: {err})"
    );
    assert!(
        err.contains("the bound extern `ds_alias`")
            && err.contains("artifact `math`")
            && err.contains("resolves no address"),
        "the refusal names the symbol and the artifact (stdout: {out}, stderr: {err})"
    );
}

/// A symbol the artifact does not export refuses at lowering, the
/// refusal naming the symbol and the artifact.
#[test]
fn a_missing_symbol_refuses_the_run() {
    let (root, cache, _) = fixture_refusing(
        "missing-symbol",
        concat!(
            "extern \"math\" fn ds_missing () -> int\n",
            "\n",
            "fn main() -> int {\n",
            "ds_missing()\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &["run", entry.to_str().expect("the path is UTF-8")]);
    assert!(!ok, "the missing symbol refuses");
    assert!(
        err.contains("the bound extern `ds_missing` refuses")
            && err.contains("exports no `ds_missing`"),
        "the refusal names the symbol (stdout: {out}, stderr: {err})"
    );
}

/// A signature outside the marshaling slice refuses at lowering, the
/// refusal naming the slice: an aggregate return here (the slice answers
/// one scalar word, a string/bytes pair, or none).
#[test]
fn a_wrong_signature_refuses_the_run() {
    let (root, cache, _) = fixture_refusing(
        "wrong-signature",
        concat!(
            "extern \"math\" fn ds_add (left: string, right: string) -> list[int]\n",
            "\n",
            "fn main () -> list[int] {\n",
            "ds_add(\"a\", \"b\")\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &["run", entry.to_str().expect("the path is UTF-8")]);
    assert!(!ok, "the out-of-slice signature refuses");
    assert!(
        err.contains("the bound extern `ds_add` refuses") && err.contains("C-ABI marshaling slice"),
        "the refusal names the slice (stdout: {out}, stderr: {err})"
    );
}

/// The returning direction's fixture: one shared buffer every answer
/// borrows, so a repeated call overwrites the bytes an earlier answer
/// named — the interpreter's copy-out is what keeps them apart.
const ANSWER_FIXTURE_SOURCE: &str = r#"
use std::cell::UnsafeCell;

struct Scratch(UnsafeCell<[u8; 32]>);

unsafe impl Sync for Scratch {}

static SCRATCH: Scratch = Scratch(UnsafeCell::new([0; 32]));

#[repr(C)]
pub struct DsPair {
    ptr: *const u8,
    len: usize,
}

fn fill(bytes: &[u8]) -> DsPair {
    let scratch = unsafe { &mut *SCRATCH.0.get() };
    scratch[..bytes.len()].copy_from_slice(bytes);
    DsPair { ptr: scratch.as_ptr(), len: bytes.len() }
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_echo(data: *const u8, len: usize) -> DsPair {
    if data.is_null() {
        return fill(&[]);
    }
    fill(unsafe { std::slice::from_raw_parts(data, len) })
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_greeting() -> DsPair {
    fill(b"dream")
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_recipe() -> DsPair {
    fill(b"hi")
}
"#;

/// A `string`/`bytes` return answers through `ds run` over the installed
/// artifact: the callee's pair is copied into the interpreter's heap
/// before the foreign frame dies, so an answer taken before a second call
/// still reads its own bytes (every answer borrows the one callee
/// buffer), and the `bytes` encoding mints a bytes object beside the
/// string one.
#[test]
fn the_marshaled_pair_answers_copy_into_the_interpreter_heap() {
    let source = concat!(
        "extern \"math\" fn ds_echo (data: string) -> string\n",
        "extern \"math\" fn ds_greeting () -> string\n",
        "extern \"math\" fn ds_recipe () -> bytes\n",
        "\n",
        "fn greet () -> string { ds_greeting() }\n",
        "\n",
        "fn main () -> (bool, bool, bool, bool, bool) {\n",
        "const first = ds_echo(\"ab\")\n",
        "const second = ds_echo(\"cdef\")\n",
        "const greeting = ds_greeting()\n",
        "const recipe = ds_recipe()\n",
        "const a = first == \"ab\"\n",
        "const b = second == \"cdef\"\n",
        "const c = greeting == \"dream\"\n",
        "const d = recipe == utf8_encode(\"hi\")\n",
        "const e = greet() == \"dream\"\n",
        "(a, b, c, d, e)\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("answers", true, ANSWER_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the pair answers run (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 5, "five answers print (stdout: {out})");
    assert!(
        lines.iter().all(|line| *line == "true"),
        "every pair answer reads its own bytes back (stdout: {out})"
    );
}

/// The deinit-carrying handle fixture: a table of open handles whose
/// keys the exports hand out, read, and close. The close counter is the
/// deinit's witness — a handle closed twice or never reads wrong. The
/// consuming export closes the resource itself, so the consuming
/// hand-off's counter reads the foreign side's close alone. The wrapped
/// exports take and answer a one-field struct by value: a C struct of one
/// eightbyte crosses in the same GP register as the bare key, so the
/// aggregate's one word is the handle's. The wide exports cross a C
/// struct of two INTEGER eightbytes — handle field first, and the
/// shifted twin with the handle second so a claim spent at the span base
/// instead of the field's own word would double-close — and the scalar
/// twin carries no handle at all.
const HANDLE_FIXTURE_SOURCE: &str = r#"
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
pub extern "C" fn ds_consume_handle(key: i64) -> i64 {
    CLOSED.fetch_add(1, Ordering::SeqCst);
    key
}

#[repr(C)]
pub struct Wrapped {
    key: i64,
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_open_wrapped() -> Wrapped {
    Wrapped { key: 2 }
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_use_wrapped(wrapped: Wrapped) -> i64 {
    wrapped.key * 10
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_consume_wrapped(wrapped: Wrapped) -> i64 {
    CLOSED.fetch_add(1, Ordering::SeqCst);
    wrapped.key
}

#[repr(C)]
pub struct Wide {
    key: i64,
    extra: i64,
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_open_wide() -> Wide {
    Wide { key: 2, extra: 40 }
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_use_wide(wide: Wide) -> i64 {
    wide.key + wide.extra
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_consume_wide(wide: Wide) -> i64 {
    CLOSED.fetch_add(1, Ordering::SeqCst);
    wide.key
}

#[repr(C)]
pub struct Pt {
    x: i64,
    y: i64,
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_make_pt() -> Pt {
    Pt { x: 3, y: 4 }
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_use_pt(pt: Pt) -> i64 {
    pt.x * pt.y
}

#[repr(C)]
pub struct Shifted {
    extra: i64,
    key: i64,
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_open_shifted() -> Shifted {
    Shifted { extra: 7, key: 3 }
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_use_shifted(shifted: Shifted) -> i64 {
    shifted.extra * 10 + shifted.key
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_consume_shifted(shifted: Shifted) -> i64 {
    CLOSED.fetch_add(1, Ordering::SeqCst);
    shifted.key
}
"#;

/// The source over both handle directions: the struct's `deinit` calls
/// the fixture's close, a bound extern hands a fresh handle over (through
/// a helper's tail position), and a borrowed one reads its key twice.
/// The `~Copyable` return transfers the resource to the receiving
/// binding, so the deinit fires exactly once at its scope end and the
/// borrows fire none.
const HANDLE_SOURCE: &str = concat!(
    "struct fixture_handle: ~Copyable {\n",
    "  key: int\n",
    "  deinit { ds_close_handle(self.key) }\n",
    "}\n",
    "\n",
    "extern \"math\" fn ds_open_handle () -> fixture_handle\n",
    "extern \"math\" fn ds_use_handle (h: fixture_handle) -> int\n",
    "extern \"math\" fn ds_close_handle (key: int)\n",
    "extern \"math\" fn ds_closed () -> int\n",
    "\n",
    "fn opened () -> fixture_handle {\n",
    "  ds_open_handle()\n",
    "}\n",
    "\n",
    "fn borrow_twice () -> int {\n",
    "  const h = opened()\n",
    "  ds_use_handle(h) + ds_use_handle(h)\n",
    "}\n",
    "\n",
    "fn main () -> (int, int) {\n",
    "  const used = borrow_twice()\n",
    "  (used, ds_closed())\n",
    "}\n",
);

/// An opaque linear handle crosses the marshaling seam: a bound extern's
/// `~Copyable` return hands the resource to the receiving binding, whose
/// `deinit` closes it exactly once, and a bound extern's handle
/// parameter borrows the opaque key — a second read fires no second
/// deinit.
#[test]
fn the_deinit_carrying_handle_answers_over_the_installed_artifact() {
    let (root, cache, _) = fixture_both("handle", true, HANDLE_FIXTURE_SOURCE, HANDLE_SOURCE);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the handle run answers (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "20",
        "both borrows read the returned handle's key (stdout: {out})"
    );
    assert_eq!(
        lines[1], "1",
        "the returned handle's deinit closed it exactly once (stdout: {out})"
    );
}

/// A consuming handle parameter hands the resource over: the `move`
/// spends the passing binding's staged claim at the call, so the
/// foreign side's close is the only one — a consumed handle fires no
/// deinit, in tail position and out. The close counter reads one close
/// per consumed handle; a claim the frame kept would read higher.
#[test]
fn a_consuming_handle_parameter_hands_the_resource_over() {
    let source = concat!(
        "struct fixture_handle: ~Copyable {\n",
        "  key: int\n",
        "  deinit { ds_close_handle(self.key) }\n",
        "}\n",
        "\n",
        "extern \"math\" fn ds_open_handle () -> fixture_handle\n",
        "extern \"math\" fn ds_consume_handle (move h: fixture_handle) -> int\n",
        "extern \"math\" fn ds_close_handle (key: int)\n",
        "extern \"math\" fn ds_closed () -> int\n",
        "\n",
        "fn opened () -> fixture_handle {\n",
        "  ds_open_handle()\n",
        "}\n",
        "\n",
        "fn consume_tail () -> int {\n",
        "  const h = opened()\n",
        "  ds_consume_handle(h)\n",
        "}\n",
        "\n",
        "fn consume_mid () -> int {\n",
        "  const h = opened()\n",
        "  const got = ds_consume_handle(h)\n",
        "  got\n",
        "}\n",
        "\n",
        "fn main () -> (int, int) {\n",
        "  (consume_tail() + consume_mid(), ds_closed())\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("handle-move", true, HANDLE_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the consuming hand-off runs (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "2",
        "both consumes answer the handed keys (stdout: {out})"
    );
    assert_eq!(
        lines[1], "2",
        "each consumed handle closed exactly once, through the C side alone (stdout: {out})"
    );
}

/// A nominal struct whose only field is the handle crosses the same one
/// key word: the returned aggregate's field claim is the value's, so a
/// second borrow fires no hook and the binding's death closes exactly
/// once; a `move`d aggregate hands the claim over the same way its bare
/// handle twin does.
#[test]
fn a_handle_wrapping_aggregate_crosses_the_key_word() {
    let source = concat!(
        "struct fixture_handle: ~Copyable {\n",
        "  key: int\n",
        "  deinit { ds_close_handle(self.key) }\n",
        "}\n",
        "\n",
        "struct wrapped { h: fixture_handle }\n",
        "\n",
        "extern \"math\" fn ds_open_wrapped () -> wrapped\n",
        "extern \"math\" fn ds_use_wrapped (w: wrapped) -> int\n",
        "extern \"math\" fn ds_use_handle (h: fixture_handle) -> int\n",
        "extern \"math\" fn ds_consume_wrapped (move w: wrapped) -> int\n",
        "extern \"math\" fn ds_close_handle (key: int)\n",
        "extern \"math\" fn ds_closed () -> int\n",
        "\n",
        "fn borrowed () -> int {\n",
        "  const w = ds_open_wrapped()\n",
        "  ds_use_wrapped(w) + ds_use_handle(w.h)\n",
        "}\n",
        "\n",
        "fn consumed () -> int {\n",
        "  const w = ds_open_wrapped()\n",
        "  ds_consume_wrapped(w)\n",
        "}\n",
        "\n",
        "fn main () -> (int, int, int) {\n",
        "  (borrowed(), consumed(), ds_closed())\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("handle-wrapped", true, HANDLE_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the wrapped handle run answers (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "three answers print (stdout: {out})");
    assert_eq!(
        lines[0], "40",
        "the returned aggregate's key reads through the foreign side and its field (20+20) \
         (stdout: {out})"
    );
    assert_eq!(
        lines[1], "2",
        "the consumed aggregate answers the handed key (stdout: {out})"
    );
    assert_eq!(
        lines[2], "2",
        "the returned aggregate closed exactly once, the consumed one through the C side alone \
         (stdout: {out})"
    );
}

/// The wider GP aggregate crosses both words, both directions: the
/// returned aggregate's handle field claim anchors at its own word (the
/// foreign side reads both field words, one close at the binding's
/// death), and the consumed aggregate answers its key over the C side's
/// one close.
#[test]
fn a_wider_gp_aggregate_crosses_the_two_words() {
    let source = concat!(
        "struct fixture_handle: ~Copyable {\n",
        "  key: int\n",
        "  deinit { ds_close_handle(self.key) }\n",
        "}\n",
        "\n",
        "struct wide { h: fixture_handle, extra: int }\n",
        "\n",
        "extern \"math\" fn ds_open_wide () -> wide\n",
        "extern \"math\" fn ds_use_wide (w: wide) -> int\n",
        "extern \"math\" fn ds_use_handle (h: fixture_handle) -> int\n",
        "extern \"math\" fn ds_consume_wide (move w: wide) -> int\n",
        "extern \"math\" fn ds_close_handle (key: int)\n",
        "extern \"math\" fn ds_closed () -> int\n",
        "\n",
        "fn borrowed () -> int {\n",
        "  const w = ds_open_wide()\n",
        "  ds_use_wide(w) + ds_use_handle(w.h)\n",
        "}\n",
        "\n",
        "fn consumed () -> int {\n",
        "  const w = ds_open_wide()\n",
        "  ds_consume_wide(w)\n",
        "}\n",
        "\n",
        "fn main () -> (int, int, int) {\n",
        "  (borrowed(), consumed(), ds_closed())\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("handle-wide", true, HANDLE_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the wide aggregate run answers (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "three answers print (stdout: {out})");
    assert_eq!(
        lines[0], "62",
        "both field words cross positionally (42 key+extra, 20 the handle's key) (stdout: {out})"
    );
    assert_eq!(
        lines[1], "2",
        "the consumed aggregate answers the handed key (stdout: {out})"
    );
    assert_eq!(
        lines[2], "2",
        "the returned aggregate's field claim closes exactly once, the consumed one through the C \
         side alone (stdout: {out})"
    );
}

/// The all-scalar aggregate crosses the envelope with no claim story at
/// all: both `int` field words stage and answer positionally.
#[test]
fn an_all_scalar_aggregate_crosses_the_two_words() {
    let source = concat!(
        "struct pt { x: int, y: int }\n",
        "\n",
        "extern \"math\" fn ds_make_pt () -> pt\n",
        "extern \"math\" fn ds_use_pt (p: pt) -> int\n",
        "\n",
        "fn main () -> (int, int) {\n",
        "  const p = ds_make_pt()\n",
        "  (ds_use_pt(p), p.x)\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("handle-scalar-pair", true, HANDLE_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(
        ok,
        "the scalar pair run answers (stderr: {err}, stdout: {out})"
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "12",
        "the returned pair's words answer positionally (3*4) (stdout: {out})"
    );
    assert_eq!(
        lines[1], "3",
        "the borrowed pair's field reads back through the span (stdout: {out})"
    );
}

/// The handle past the span base pins the field-anchored claim spend:
/// `shifted`'s deinit-carrying field is word 1, so a claim spent at the
/// value's base would fire on the scalar word and leak the close — the
/// counter reads exactly one close per aggregate, the borrowed one
/// through its own deinit and the consumed one through the C side.
#[test]
fn a_handle_past_the_base_word_spends_its_field_claim() {
    let source = concat!(
        "struct fixture_handle: ~Copyable {\n",
        "  key: int\n",
        "  deinit { ds_close_handle(self.key) }\n",
        "}\n",
        "\n",
        "struct shifted { extra: int, h: fixture_handle }\n",
        "\n",
        "extern \"math\" fn ds_open_shifted () -> shifted\n",
        "extern \"math\" fn ds_use_shifted (s: shifted) -> int\n",
        "extern \"math\" fn ds_use_handle (h: fixture_handle) -> int\n",
        "extern \"math\" fn ds_consume_shifted (move s: shifted) -> int\n",
        "extern \"math\" fn ds_close_handle (key: int)\n",
        "extern \"math\" fn ds_closed () -> int\n",
        "\n",
        "fn borrowed () -> int {\n",
        "  const s = ds_open_shifted()\n",
        "  ds_use_shifted(s) + ds_use_handle(s.h)\n",
        "}\n",
        "\n",
        "fn consumed () -> int {\n",
        "  const s = ds_open_shifted()\n",
        "  ds_consume_shifted(s)\n",
        "}\n",
        "\n",
        "fn main () -> (int, int, int) {\n",
        "  (borrowed(), consumed(), ds_closed())\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("handle-shifted", true, HANDLE_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the shifted aggregate run answers (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "three answers print (stdout: {out})");
    assert_eq!(
        lines[0], "103",
        "both field words cross positionally (73 the scalar pair, 30 the handle's key) (stdout: \
         {out})"
    );
    assert_eq!(
        lines[1], "3",
        "the consumed aggregate answers the handed key past the base word (stdout: {out})"
    );
    assert_eq!(
        lines[2], "2",
        "the field's own claim closes exactly once per aggregate (stdout: {out})"
    );
}

/// The bound extern crosses as a callable value: the fn-typed parameter
/// accepts it and the call through the value answers through the
/// plan-time stub — the plain function word naming the one-CALL body
/// the mint keyed by the extern's identity. Two sites over one extern
/// share the record, both calls answering the C side.
#[test]
fn a_bound_extern_crosses_as_a_callable_value() {
    let source = concat!(
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "\n",
        "fn apply (f: fn (int, int) -> int, a: int, b: int) -> int { f(a, b) }\n",
        "\n",
        "fn main () -> (int, int) {\n",
        "  (apply(ds_add, 20, 22), apply(ds_add, 3, 4))\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("bind-value", true, FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the callable-value run answers (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "42",
        "the bound extern answers through the shared stub (stdout: {out})"
    );
    assert_eq!(
        lines[1], "7",
        "the second site's call answers through the same record (stdout: {out})"
    );
}

/// A `const` binding carries the bound extern's value across its own
/// scope: the binding's word names the same shared stub, so a
/// fn-typed call site away from the initializer answers identically —
/// two calls through the one binding answering the C side twice.
#[test]
fn a_const_binding_of_a_bound_extern_answers_through_the_stub() {
    let source = concat!(
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "\n",
        "fn apply (f: fn (int, int) -> int, a: int, b: int) -> int { f(a, b) }\n",
        "\n",
        "fn main () -> (int, int) {\n",
        "  const f = ds_add\n",
        "  (apply(f, 20, 22), apply(f, 3, 4))\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("bind-value-const", true, FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the const binding run answers (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "42",
        "the binding's word answers through the stub (stdout: {out})"
    );
    assert_eq!(
        lines[1], "7",
        "the second call through the binding shares the record (stdout: {out})"
    );
}

/// A consuming handle parameter crosses the callable-value seam: the
/// extern read as a value in the call's own frame mints the stub, whose
/// declared `move` spends the passing binding's staged claim at the
/// staging — the C side's close is the only one, the binding's death
/// stays silent.
#[test]
fn a_consuming_handle_parameter_crosses_as_a_callable_value() {
    let source = concat!(
        "struct fixture_handle: ~Copyable {\n",
        "  key: int\n",
        "  deinit { ds_close_handle(self.key) }\n",
        "}\n",
        "\n",
        "extern \"math\" fn ds_open_handle () -> fixture_handle\n",
        "extern \"math\" fn ds_consume_handle (move h: fixture_handle) -> int\n",
        "extern \"math\" fn ds_close_handle (key: int)\n",
        "extern \"math\" fn ds_closed () -> int\n",
        "\n",
        "fn main () -> (int, int) {\n",
        "  const h = ds_open_handle()\n",
        "  const g = ds_consume_handle\n",
        "  (g(h), ds_closed())\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("handle-move-value", true, HANDLE_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(
        ok,
        "the consuming callable-value run answers (stderr: {err})"
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "1",
        "the stub hands the key over and answers it (stdout: {out})"
    );
    assert_eq!(
        lines[1], "1",
        "the C side's close is the only one (stdout: {out})"
    );
}

/// A borrowed handle parameter crosses the callable-value seam: the
/// stub's declared borrow keeps the passing binding's claim anchored,
/// so two reads over the one value close it exactly once at the
/// binding's own death.
#[test]
fn a_borrowed_handle_parameter_crosses_as_a_callable_value() {
    let source = concat!(
        "struct fixture_handle: ~Copyable {\n",
        "  key: int\n",
        "  deinit { ds_close_handle(self.key) }\n",
        "}\n",
        "\n",
        "extern \"math\" fn ds_open_handle () -> fixture_handle\n",
        "extern \"math\" fn ds_use_handle (h: fixture_handle) -> int\n",
        "extern \"math\" fn ds_close_handle (key: int)\n",
        "extern \"math\" fn ds_closed () -> int\n",
        "\n",
        "fn borrow_once () -> int {\n",
        "  const h = ds_open_handle()\n",
        "  const g = ds_use_handle\n",
        "  g(h) + g(h)\n",
        "}\n",
        "\n",
        "fn main () -> (int, int) {\n",
        "  (borrow_once(), ds_closed())\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("handle-borrow-value", true, HANDLE_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(
        ok,
        "the borrowed callable-value run answers (stderr: {err})"
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "20",
        "both reads answer the borrowed key (stdout: {out})"
    );
    assert_eq!(
        lines[1], "1",
        "the binding's death closed the handle exactly once (stdout: {out})"
    );
}

/// A string parameter's extern answers as a callable value: the stub
/// stages the call-scoped (pointer, length) pair from the shared
/// record and the marshal tally reads the bytes — two reads over the
/// two words, both verdicts the C side's own sums.
#[test]
fn a_string_parameter_extern_answers_as_a_callable_value() {
    let source = concat!(
        "extern \"math\" fn ds_tally (s: string) -> int\n",
        "\n",
        "fn main () -> (int, int) {\n",
        "  const g = ds_tally\n",
        "  (g(\"abc\"), g(\"def\"))\n",
        "}\n",
    );
    let (root, cache, _) = fixture_both("string-value", true, MARSHAL_FIXTURE_SOURCE, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the string callable-value run answers (stderr: {err})");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "two answers print (stdout: {out})");
    assert_eq!(
        lines[0], "294",
        "the stub's pair staging reads the marshaled bytes (stdout: {out})"
    );
    assert_eq!(
        lines[1], "303",
        "the second read stages the pair the same way (stdout: {out})"
    );
}

/// A claim-carrying argument behind a fn-typed parameter stays refused:
/// the parameter's fn type erases the mode, so the affine pass borrows
/// the argument and no staging fact can promise the callee's
/// disposition (the named twin refuses at the checker's own escape
/// gate). The callable-value stub serves the value word's own frame,
/// where the extern's declared modes are readable.
#[test]
fn an_erased_fn_parameter_keeps_the_claim_carrying_refusal() {
    let source = concat!(
        "struct fixture_handle: ~Copyable {\n",
        "  key: int\n",
        "  deinit { ds_close_handle(self.key) }\n",
        "}\n",
        "\n",
        "extern \"math\" fn ds_open_handle () -> fixture_handle\n",
        "extern \"math\" fn ds_consume_handle (move h: fixture_handle) -> int\n",
        "extern \"math\" fn ds_close_handle (key: int)\n",
        "extern \"math\" fn ds_closed () -> int\n",
        "\n",
        "fn apply (f: fn (fixture_handle) -> int, h: fixture_handle) -> int { f(h) }\n",
        "\n",
        "fn main () -> int {\n",
        "  const h = ds_open_handle()\n",
        "  apply(ds_consume_handle, h)\n",
        "}\n",
    );
    let work = temp_dir("handle-erased");
    let dylib = build_fixture_source(&work, HANDLE_FIXTURE_SOURCE);
    let identity = ds_pkg::artifact_content_hash(&dylib);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(root.join("ds.pkg"), root_manifest(identity)).expect("the manifest writes");
    fs::write(root.join("app.ds"), source).expect("the source writes");
    let cache = test_cache();
    Store::open(&cache)
        .install_artifact(identity, &dylib)
        .expect("the fixture library installs into the store");
    let (_, _, err) = ds(&cache, &["save", root.to_str().expect("the path is UTF-8")]);
    assert!(
        err.contains("the callable's fn type erases the parameter mode"),
        "the erased fn parameter keeps the erasure refusal (stderr: {err})"
    );
}

/// Runs the binary with the run-cache debug observable on, answering
/// the exit code: a written main's int verdict is the code its answer
/// names, so the repin pass pins both the taken path and the verdict.
fn ds_traced(cache: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
        .env_remove("DS_REGISTRY")
        .env("DS_RUN_CACHE_DEBUG", "1")
        .args(args)
        .output()
        .expect("the ds binary runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Fixture A's exports: ds_answer alone, so the sorted enumeration gives
/// it index 0.
const PIN_A_SOURCE: &str = r#"
#[unsafe(no_mangle)]
pub extern "C" fn ds_answer() -> i64 {
    42
}
"#;

/// Fixture B's exports: ds_aaa sorts ahead of ds_answer, so the
/// enumeration moves ds_answer to index 1 — the library a stale module
/// compiled against A must never be served over.
const PIN_B_SOURCE: &str = r#"
#[unsafe(no_mangle)]
pub extern "C" fn ds_aaa() -> i64 {
    999
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_answer() -> i64 {
    42
}
"#;

/// A repinned artifact re-keys the warm module: the same source over a
/// moved `[artifacts]` pin takes a fresh compile that addresses the new
/// library's own enumeration, and the run still answers 42 — a stale
/// module compiled against fixture A would call B's index-0 export and
/// answer 999.
#[test]
fn a_repinned_artifact_never_serves_the_warm_module() {
    let work = temp_dir("repin");
    let a = build_fixture_source(&work, PIN_A_SOURCE);
    let b = build_fixture_source(&work, PIN_B_SOURCE);
    let pin_a = ds_pkg::artifact_content_hash(&a);
    let pin_b = ds_pkg::artifact_content_hash(&b);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    let entry = root.join("app.ds");
    fs::write(
        &entry,
        "extern \"math\" fn ds_answer () -> int\n\nfn main() -> int {\nds_answer()\n}\n",
    )
    .expect("the source writes");
    fs::write(root.join("ds.pkg"), root_manifest(pin_a)).expect("the manifest writes");
    let cache = test_cache();
    let store = Store::open(&cache);
    store
        .install_artifact(pin_a, &a)
        .expect("fixture A installs");
    store
        .install_artifact(pin_b, &b)
        .expect("fixture B installs");
    let run = || {
        let (code, out, err) = ds_traced(&cache, &[
            "run",
            "--print-result",
            entry.to_str().expect("the path is UTF-8"),
        ]);
        assert_eq!(
            code,
            Some(42),
            "the run over the pinned artifact answers its verdict (stderr: {err})"
        );
        assert_eq!(out, "42\n", "the answer prints (stderr: {err})");
        err
    };
    // cold then warm over pin A, both answering 42
    let cold = run();
    assert!(
        cold.contains("ds run cache: miss"),
        "the first run compiles: {cold}"
    );
    let warm = run();
    assert!(
        warm.contains("ds run cache: hit"),
        "the second run serves the cold run's artifact: {warm}"
    );
    // repin to B: the moved pin re-keys, the warm artifact compiled
    // against A never serves, and the fresh module addresses B's own
    // enumeration — still 42
    fs::write(root.join("ds.pkg"), root_manifest(pin_b)).expect("the manifest rewrites");
    let repinned = run();
    assert!(
        repinned.contains("ds run cache: miss"),
        "the repinned run recompiles: {repinned}"
    );
    let warm_b = run();
    assert!(
        warm_b.contains("ds run cache: hit"),
        "the repin's own artifact serves: {warm_b}"
    );
}

/// A script with no manifest beside it keeps the graphless refusal: a
/// bound extern addresses an artifact entry only a package graph
/// resolves.
#[test]
fn a_graphless_bound_extern_refuses() {
    let work = temp_dir("plain-bound");
    let source = work.join("plain.ds");
    fs::write(
        &source,
        concat!(
            "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
            "\n",
            "fn main() -> int {\n",
            "ds_add(20, 22)\n",
            "}\n",
        ),
    )
    .expect("the source writes");
    let cache = test_cache();
    let (ok, out, err) = ds(&cache, &[
        "run",
        source.to_str().expect("the path is UTF-8"),
    ]);
    assert!(!ok, "a graphless bound extern refuses");
    assert!(
        err.contains("declares no [artifacts] entry `math`"),
        "the refusal names the missing fold (stdout: {out}, stderr: {err})"
    );
}

/// A plain script with no manifest beside it refuses: nothing declares
/// an artifact to bind.
#[test]
fn a_manifest_free_target_refuses() {
    let work = temp_dir("plain");
    let source = work.join("plain.ds");
    fs::write(&source, "fn main() -> int { 1 }\n").expect("the source writes");
    let cache = test_cache();
    let (ok, out, err) = ds(&cache, &[
        "bind",
        source.to_str().expect("the path is UTF-8"),
    ]);
    assert!(!ok, "a manifest-free target refuses");
    assert!(
        err.contains("declares no package"),
        "the refusal names the missing manifest (stdout: {out}, stderr: {err})"
    );
}

/// A package whose manifest declares no artifact refuses with the empty
/// `[artifacts]` bound named.
#[test]
fn an_artifact_free_package_refuses() {
    let work = temp_dir("empty");
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(root.join("ds.pkg"), "name = \"app\"\nversion = \"0.1.0\"\n")
        .expect("the manifest writes");
    fs::write(root.join("app.ds"), "fn main() -> int { 1 }\n").expect("the source writes");
    let cache = test_cache();
    let (ok, out, err) = ds(&cache, &["save", root.to_str().expect("the path is UTF-8")]);
    assert!(ok, "ds save exits 0 (stderr: {err})");
    assert!(
        out.starts_with("saved "),
        "the install reports (stdout: {out})"
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(!ok, "an artifact-free package refuses");
    assert!(
        err.contains("declares no [artifacts] entry"),
        "the refusal names the empty artifact bound (stdout: {out}, stderr: {err})"
    );
}

/// One store serving two triple-tagged blobs: the plain bind selects the
/// host row, its export set alone reporting.
#[test]
fn the_host_selection_binds_the_declared_host_row() {
    let (root, cache, host_identity, fake_identity) = fixture_two_targets("select-host");
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "ds bind exits 0 (stderr: {err})");
    assert!(
        out.contains(&format!(
            "bound `math` 1.0.0 for {} (blake3:{host_identity})",
            host_triple()
        )),
        "the host row binds (stdout: {out})"
    );
    assert!(
        out.contains("ds_add"),
        "the host blob's exports report (stdout: {out})"
    );
    assert!(
        !out.contains("ds_reverse") && !out.contains(&format!("blake3:{fake_identity}")),
        "the fake row never binds without the override (stdout: {out})"
    );
}

/// `--target` selects the non-host row: the fake triple's blob binds and
/// reports, the host row staying unbound.
#[test]
fn the_target_flag_binds_the_non_host_row() {
    let (root, cache, host_identity, fake_identity) = fixture_two_targets("select-flag");
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
        "--target",
        "fake-one",
    ]);
    assert!(ok, "the --target bind exits 0 (stderr: {err})");
    assert!(
        out.contains(&format!(
            "bound `math` 1.0.0 for fake-one (blake3:{fake_identity})"
        )),
        "the fake row binds (stdout: {out})"
    );
    assert!(
        out.contains("ds_reverse") && !out.contains("ds_add"),
        "the fake blob's exports alone report (stdout: {out})"
    );
    assert!(
        !out.contains(&format!("blake3:{host_identity}")),
        "the host row never binds (stdout: {out})"
    );
}

/// The `DS_TARGET` variable stages the same override the flag spells:
/// the selection matches against the staged triple.
#[test]
fn the_ds_target_variable_binds_the_non_host_row() {
    let (root, cache, _host_identity, fake_identity) = fixture_two_targets("select-env");
    let entry = root.join("app.ds");
    let (ok, out, err) = ds_env(&cache, &[("DS_TARGET", "fake-one")], &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(ok, "the staged bind exits 0 (stderr: {err})");
    assert!(
        out.contains(&format!(
            "bound `math` 1.0.0 for fake-one (blake3:{fake_identity})"
        )),
        "the staged triple selects its row (stdout: {out})"
    );
}

/// `--all` binds every declared variant, both rows reporting beside each
/// other.
#[test]
fn the_all_flag_binds_every_declared_variant() {
    let (root, cache, host_identity, fake_identity) = fixture_two_targets("select-all");
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
        "--all",
    ]);
    assert!(ok, "the --all bind exits 0 (stderr: {err})");
    assert!(
        out.contains(&format!("for {} (blake3:{host_identity})", host_triple()))
            && out.contains(&format!("for fake-one (blake3:{fake_identity})")),
        "both rows report (stdout: {out})"
    );
    assert!(
        out.contains("ds_add") && out.contains("ds_reverse"),
        "both blobs' exports report (stdout: {out})"
    );
}

/// A manifest declaring no row for the host refuses the run at install,
/// ahead of any compile, naming the artifact, the host triple, and the
/// declared rows; the bind path refuses the same install.
#[test]
fn a_manifest_without_a_host_row_refuses_before_any_compile() {
    let work = temp_dir("no-host-row");
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(
        root.join("ds.pkg"),
        concat!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts.math]\nver = \"1.2.0\"\n\n",
            "[artifacts.math.targets]\nfake-one = \"blake3:0102030405060708090a0b0c0d0e0f10\"\n",
        ),
    )
    .expect("the manifest writes");
    fs::write(root.join("app.ds"), "fn main() -> int { 1 }\n").expect("the source writes");
    let cache = test_cache();
    let (ok, _out, err) = ds(&cache, &["save", root.to_str().expect("the path is UTF-8")]);
    assert!(ok, "ds save installs (stderr: {err})");
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&cache, &[
        "run",
        "--print-result",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(!ok, "the run refuses at install, before any compile");
    assert!(
        err.contains("artifact `math` 1.2.0 declares no build for host triple"),
        "the refusal names the artifact and its demand (stdout: {out}, stderr: {err})"
    );
    assert!(
        err.contains(&format!("host triple `{}`", host_triple())),
        "the refusal names the host triple (stderr: {err})"
    );
    assert!(
        err.contains("declared: fake-one"),
        "the refusal lists the declared rows (stderr: {err})"
    );
    let (ok, _, err) = ds(&cache, &[
        "bind",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(!ok, "the bind path refuses the same install");
    assert!(
        err.contains("declares no build for host triple"),
        "the bind refusal names the demand (stderr: {err})"
    );
}

/// A wrong-target blob that still reaches the loader keeps the bind
/// refusal: the recorded reason names the declared target and, new here,
/// the physical host triple the override did not change.
#[test]
fn a_wrong_target_blob_keeps_the_bind_refusal_with_the_host_hint() {
    let work = temp_dir("wrong-blob");
    // the real cdylib with its machine field set to a foreign
    // architecture: the export table still enumerates (the compile
    // reads bytes, not the loader), while the host loader refuses the
    // file — a wrong-target blob that reaches the loader
    let mut blob = build_fixture(&work);
    wrong_target_machine(&mut blob);
    let identity = ds_pkg::artifact_content_hash(&blob);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts.math]\nver = \
         \"1.0.0\"\n\n[artifacts.math.targets]\nfake-one = \"blake3:{identity}\"\n"
    );
    fs::write(root.join("ds.pkg"), &manifest).expect("the manifest writes");
    fs::write(root.join("app.ds"), ROOT_SOURCE).expect("the source writes");
    let cache = test_cache();
    let store = Store::open(&cache);
    store
        .install_artifact(identity, &blob)
        .expect("the blob installs into the store");
    // the bundle installs straight into the store (the row a registry
    // fetch would leave), the run staged at the fake triple the row
    // declares
    let manifest = Manifest::parse(&manifest, FileId::new(0)).expect("the fixture manifest parses");
    let bundle = Package::new(&manifest, [(
        "app.ds".to_owned(),
        ROOT_SOURCE.as_bytes().to_vec(),
    )])
    .expect("the fixture bundle builds");
    store
        .install(&bundle)
        .expect("the fixture bundle installs into the store");
    let entry = root.join("app.ds");
    let (ok, out, err) = ds_env(&cache, &[("DS_TARGET", "fake-one")], &[
        "run",
        entry.to_str().expect("the path is UTF-8"),
    ]);
    assert!(!ok, "the wrong-target blob refuses the run");
    assert!(
        err.contains("the artifact `math` does not bind, so its bound externs refuse the run"),
        "the bind refusal rides the install (stdout: {out}, stderr: {err})"
    );
    assert!(
        err.contains("the target `fake-one`"),
        "the declared target names (stderr: {err})"
    );
    assert!(
        err.contains(&format!("the host triple is `{}`", host_triple())),
        "the hint names the physical host triple (stderr: {err})"
    );
}
