//! End-to-end through the `ds` binary over the toml driver package:
//! the second serialization driver as an ordinary package — the
//! fixture tree under `tests/fixtures/toml_pkg` installs through `ds
//! save`, a root app imports the driver's document type and reader,
//! the decode/encode face crossing over the linked type like the json
//! family's ambient pair, and a warm run serving the cold run's bytes.
//! The derive pinning (the `to_toml`/`from_toml` pair over a producer
//! package) rides the same harness below.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_diag::FileId;
use ds_mod::Hash128;
use ds_pkg::{Manifest, Package};

mod support;

/// The driver fixture's manifest and member, checked in as the real
/// package tree the driver lives in.
const TOML_MANIFEST: &str = include_str!("fixtures/toml_pkg/ds.pkg");
const TOML_MEMBER: &str = include_str!("fixtures/toml_pkg/toml.ds");

/// The producer fixture's member: its manifest pins the driver by the
/// content hash this harness computes at save time, so only the member
/// itself checks in.
const USE_MEMBER: &str = include_str!("fixtures/toml_use/lib.ds");

/// The bundle identity a saved package installs under: the same
/// canonical bytes `ds save` frames from the tree.
fn bundle_identity(manifest: &str, sources: &[(&str, &str)]) -> Hash128 {
    let manifest = Manifest::parse(manifest, FileId::new(0)).expect("fixture manifest parses");
    let bundle = Package::new(
        &manifest,
        sources
            .iter()
            .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec())),
    )
    .expect("fixture bundle builds");
    bundle.content_hash()
}

/// Writes one package tree: the manifest plus its sources.
fn write_pkg(dir: &Path, manifest: &str, sources: &[(&str, &str)]) {
    fs::create_dir_all(dir).expect("the package dir creates");
    fs::write(dir.join("ds.pkg"), manifest).expect("the manifest writes");
    for (path, text) in sources {
        fs::write(dir.join(path), text).expect("the member writes");
    }
}

/// A unique guarded temp dir per tag, removed at the test thread's
/// exit.
fn temp_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-toml-{tag}-"))
}

/// A private per-thread store: spawned runs never touch a real user
/// cache directory, and the thread's exit removes the root.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-toml-cache-")
}

/// Runs the built binary against the shared test store and flattens the
/// outcome.
fn ds(args: &[&str]) -> (bool, String, String) {
    ds_env(&test_cache(), args)
}

/// Runs the built binary against one cache directory, flattening the
/// outcome.
fn ds_env(cache: &Path, args: &[&str]) -> (bool, String, String) {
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

/// Runs the binary with the run-cache observable on against one cache
/// directory: the `ds run cache:` line on stderr proves a warm run
/// compiled nothing in-process.
fn ds_debug(cache: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
        .env("DS_RUN_CACHE_DEBUG", "1")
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

/// Installs the driver fixture into the test store, answering the
/// content identity a consumer pins it at.
fn install_toml(work: &Path) -> String {
    let dir = work.join("toml");
    write_pkg(&dir, TOML_MANIFEST, &[("toml.ds", TOML_MEMBER)]);
    let (ok, _, err) = ds(&["save", dir.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the toml driver installs (stderr: {err})");
    bundle_identity(TOML_MANIFEST, &[("toml.ds", TOML_MEMBER)]).to_string()
}

/// Writes the root app tree beside its manifest, answering the entry
/// path.
fn write_root(work: &Path, manifest: &str, source: &str) -> PathBuf {
    let root = work.join("root");
    write_pkg(&root, manifest, &[("app.ds", source)]);
    root.join("app.ds")
}

/// The reader's rows: the quoted key, the reopened `[owner]` header
/// accumulating after its nested `[owner.tags]`, the datetime literal
/// riding as a string, the underscore integer, the multiline array with
/// its trailing comma, the inline tables nested, the literal string,
/// and the face bridge (int/byte/u32 over the numbers, char/float/bytes
/// through their bridges), a malformed header answering parse_err at
/// its offset, and a wrong-shape decode answering the failure class.
const READER_GOLDEN: &str = concat!(
    "slice one\n",
    "9\n",
    "ada\n",
    "1979-05-27T07:32:00Z\n",
    "1000\n",
    "fs:2:1.5\n",
    "true\n",
    "second visit\n",
    "inner\n",
    "face:7:255:4000000000\n",
    "face2:q:2.5:2\n",
    "bad:6\n",
    "shape:0\n",
);

/// The toml reader over the driver package: the header nesting
/// accumulation, the grammar's first-cut face, and the decode/encode
/// bridge over the crossed document type.
#[test]
fn the_toml_reader_crosses_the_driver_package() {
    let work = temp_dir("reader");
    let toml_id = install_toml(&work);
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@toml = {{ ver = \"1.0.0\", hash = \
         \"blake3:{toml_id}\" }}\n"
    );
    let entry = write_root(
        &work,
        &manifest,
        concat!(
            "import @toml (toml, parse_toml)\n",
            "\n",
            "fn member (d: toml, key: string) -> toml {\n",
            "  const m = d.dec_member(key)\n",
            "  if m is none { toml.default() } else { m }\n",
            "}\n",
            "\n",
            "fn val (v: int | parse_err) -> int { match v { parse_err => -1, n => n } }\n",
            "fn bval (v: byte | parse_err) -> byte { match v { parse_err => b'0', b => b } }\n",
            "fn uval (v: u32 | parse_err) -> u32 { match v { parse_err => u32.of(0), u => u } }\n",
            "fn cval (v: char | parse_err) -> char { match v { parse_err => '?', c => c } }\n",
            "fn fval (v: float | parse_err) -> float { match v { parse_err => 0.0, f => f } }\n",
            "fn zval (v: bytes | parse_err) -> bytes { match v { parse_err => \
             bytes_of(list[byte]()), z => z } }\n",
            "\n",
            "fn cell (d: toml, key: string) -> string {\n",
            "  const m = member(d, key)\n",
            "  match m.dec_string() {\n",
            "    parse_err => match m.dec_int() {\n",
            "      parse_err => match m.dec_bool() {\n",
            "        parse_err => \"?\"\n",
            "        b => str(b)\n",
            "      }\n",
            "      n => str(n)\n",
            "    }\n",
            "    s => s\n",
            "  }\n",
            "}\n",
            "\n",
            "fn rows (d: toml) -> () {\n",
            "  println(cell(d, \"title\"))\n",
            "  println(cell(d, \"the key\"))\n",
            "  const owner = member(d, \"owner\")\n",
            "  println(cell(owner, \"name\"))\n",
            "  println(cell(owner, \"born\"))\n",
            "  const tags = member(owner, \"tags\")\n",
            "  println(cell(tags, \"count\"))\n",
            "  match member(tags, \"nums\").dec_array() {\n",
            "    parse_err => println(\"fs_err\")\n",
            "    xs => println(\"fs:${str(xs.len())}:${str(fval(xs.first().unwrap_or(toml.\
             default()).dec_float()))}\")\n",
            "  }\n",
            "  println(cell(tags, \"on\"))\n",
            "  println(cell(owner, \"late\"))\n",
            "  const nest = member(owner, \"nest\")\n",
            "  const deep = member(nest, \"deep\")\n",
            "  const b = member(deep, \"b\")\n",
            "  println(cell(b, \"c\"))\n",
            "}\n",
            "\n",
            "fn faces () -> () {\n",
            "  const seed = toml.default()\n",
            "  println(\"face:${str(val(seed.enc_int(7).dec_int()))}:${str(int_of_byte(bval(seed.\
             enc_byte(byte_of(255).unwrap_or(b'0')).dec_byte())))}:${str(int_of_u32(uval(seed.\
             enc_u32(u32.of(4000000000)).dec_u32())))}\")\n",
            "  println(\"face2:${cval(seed.enc_char('q').dec_char())}:${str(fval(seed.enc_float(2.\
             5).dec_float()))}:${str(byte_list(zval(seed.enc_bytes(bytes_of([b'a', \
             b'0'])).dec_bytes())).len())}\")\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const text = \"title = \\\"slice one\\\"\\n\\\"the key\\\" = 9\\n[owner]\\nname = \
             'ada'\\nborn = 1979-05-27T07:32:00Z\\n[owner.tags]\\ncount = 1_000\\nnums = [ \
             1.5,\\n  2.0, ]\\non = true\\n[owner]\\nlate = 'second visit'\\n[owner.nest]\\ndeep \
             = { a = 3, b = { c = \\\"inner\\\" } }\\n\"\n",
            "  match parse_toml(text) {\n",
            "    parse_err { pos } => println(\"parse_err:${pos}\")\n",
            "    d => {\n",
            "      rows(d)\n",
            "      ()\n",
            "    }\n",
            "  }\n",
            "  faces()\n",
            "  match parse_toml(\"[owner\\nname = 1\\n\") {\n",
            "    parse_err { pos } => println(\"bad:${pos}\")\n",
            "    d => println(\"no_err\")\n",
            "  }\n",
            "  match toml.default().dec_int() {\n",
            "    parse_err { pos } => println(\"shape:${pos}\")\n",
            "    n => println(\"n:${str(n)}\")\n",
            "  }\n",
            "  0\n",
            "}\n",
        ),
    );
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = test_cache();
    let (ok, out, err) = ds_env(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the toml reader run exits 0 (stderr: {err})");
    assert_eq!(out, READER_GOLDEN);
    let (warm_ok, warm_out, warm_err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(warm_ok, "the warm run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the second run serves the cold run's artifact (stderr: {warm_err})"
    );
    assert_eq!(warm_out, out, "the served run answers the cold bytes");
}

/// The derive rows: the flat struct's writer text and round trip, the
/// nested struct's sectioned text (the scalars before the sub-table's
/// header, the optional member absent) and round trip, the writer's
/// non-table root refusal, the malformed row's parse_err offset, and
/// the enum legs both ways through text (the unit case's string
/// spelling, the payloaded case's one-member object rendering as a
/// nested section) — the linked payloaded case living in the producer
/// fn the consumer drives.
const DERIVE_GOLDEN: &str = concat!(
    "n = 3\n",
    "label = \"hi\"\n",
    "rt:3:hi\n",
    "xs = [4, 5]\n",
    "f = 2.5\n",
    "on = true\n",
    "[inner]\n",
    "n = 1\n",
    "label = \"x\"\n",
    "rt:1:x:2:2.5:true:true\n",
    "root_err:0\n",
    "mal:4\n",
    "leftu\n",
    "spin3s\n",
);

/// The `#[derive(to_toml, from_toml)]` pair crosses the package seam
/// like the wiredrv shape's did: the producer package derives over the
/// driver's document type, the consumer constructs, encodes through
/// the crossed member, writes through the driver's own writer, reads
/// back through the reader, and decodes through the crossed member
/// again with the fields asserted equal — the writer's output feeding
/// the reader's input with no other hand. A warm run serves the cold
/// run's bytes and a cache bypassing run agrees with both.
#[test]
fn the_toml_derive_roundtrips_through_the_writer_and_reader() {
    let work = temp_dir("derive");
    let toml_id = install_toml(&work);
    let use_manifest = format!(
        "name = \"@tomluse\"\nversion = \"1.0.0\"\n\n[deps]\n@toml = {{ ver = \"1.0.0\", hash = \
         \"blake3:{toml_id}\" }}\n"
    );
    let use_dir = work.join("use");
    write_pkg(&use_dir, &use_manifest, &[("lib.ds", USE_MEMBER)]);
    let (ok, _, err) = ds(&["save", use_dir.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the producer fixture installs (stderr: {err})");
    let use_id = bundle_identity(&use_manifest, &[("lib.ds", USE_MEMBER)]).to_string();
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@toml = {{ ver = \"1.0.0\", hash = \
         \"blake3:{toml_id}\" }}\n@tomluse = {{ ver = \"1.0.0\", hash = \"blake3:{use_id}\" }}\n"
    );
    let entry = write_root(
        &work,
        &manifest,
        concat!(
            "import @toml (toml, parse_toml, to_toml)\n",
            "import @tomluse (thing, shell, enum_unit_round, enum_spin_round)\n",
            "\n",
            "fn thing_pin () -> () {\n",
            "  const t = thing { n: 3, label: \"hi\" }\n",
            "  const w = to_toml(thing.to_toml(t))\n",
            "  match w {\n",
            "    parse_err { pos } => println(\"w_err:${pos}\")\n",
            "    text => {\n",
            "      print(text)\n",
            "      const back = parse_toml(text)\n",
            "      match back {\n",
            "        parse_err { pos } => println(\"r_err:${pos}\")\n",
            "        d => match thing.from_toml(d) {\n",
            "          parse_err { pos } => println(\"d_err:${pos}\")\n",
            "          t2 => println(\"rt:${str(t2.n)}:${t2.label}\")\n",
            "        }\n",
            "      }\n",
            "    }\n",
            "  }\n",
            "}\n",
            "\n",
            "fn shell_pin () -> () {\n",
            "  const s = shell { inner: thing { n: 1, label: \"x\" }, xs: [4, 5], f: 2.5, on: \
             true, extra: none }\n",
            "  const w = to_toml(shell.to_toml(s))\n",
            "  match w {\n",
            "    parse_err { pos } => println(\"w_err:${pos}\")\n",
            "    text => {\n",
            "      print(text)\n",
            "      const back = parse_toml(text)\n",
            "      match back {\n",
            "        parse_err { pos } => println(\"r_err:${pos}\")\n",
            "        d => match shell.from_toml(d) {\n",
            "          parse_err { pos } => println(\"d_err:${pos}\")\n",
            "          s2 => \
             println(\"rt:${str(s2.inner.n)}:${s2.inner.label}:${str(s2.xs.len())}:${str(s2.f)}:\
             ${str(s2.on)}:${s2.extra is none}\")\n",
            "        }\n",
            "      }\n",
            "    }\n",
            "  }\n",
            "}\n",
            "\n",
            "fn edge_pin () -> () {\n",
            "  match to_toml(toml.default().enc_int(7)) {\n",
            "    parse_err { pos } => println(\"root_err:${pos}\")\n",
            "    text => println(\"root:${text}\")\n",
            "  }\n",
            "  match parse_toml(\"x = \\n\") {\n",
            "    parse_err { pos } => println(\"mal:${pos}\")\n",
            "    d => println(\"mal_no\")\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  thing_pin()\n",
            "  shell_pin()\n",
            "  edge_pin()\n",
            "  println(enum_unit_round())\n",
            "  println(enum_spin_round())\n",
            "  0\n",
            "}\n",
        ),
    );
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = test_cache();
    let (ok, out, err) = ds_env(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the toml derive run exits 0 (stderr: {err})");
    assert_eq!(out, DERIVE_GOLDEN);
    let (warm_ok, warm_out, warm_err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(warm_ok, "the warm run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the second run serves the cold run's artifact (stderr: {warm_err})"
    );
    assert_eq!(warm_out, out, "the served run answers the cold bytes");
    let (fresh_ok, fresh_out, fresh_err) =
        ds_env(&cache, &["run", "--print-result", "--no-cache", entry]);
    assert!(fresh_ok, "the no-cache run exits 0 (stderr: {fresh_err})");
    assert_eq!(
        fresh_out, out,
        "the cache-bypassing run answers the same bytes"
    );
}
