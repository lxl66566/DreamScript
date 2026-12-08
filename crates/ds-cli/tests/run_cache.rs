//! The script-mode dsmod cache through the `ds` binary: a cold run
//! writes exactly one artifact, a warm run takes the hit path and
//! reproduces the cold output byte for byte, an edit re-keys, a corrupt
//! or byte-flipped artifact falls back and is repaired, a failing
//! program writes nothing, an unusable cache root still runs, the off
//! switch forces
//! the cold path, an `args()`-reading program answers the verbatim
//! process arguments identically warm and cold, an entry flag onto a
//! zero-parameter lambda or a synthesized member serves warm, a trapped
//! run names the entry path of its own directory, and both artifact
//! writers record the dep list a deps-first load walk resolves over the
//! cached artifact. Every spawn points `DS_CACHE` at
//! a private temp directory with the debug observable on, so the tests
//! prove which path a run took without timing it.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

use ds_mod::Hash128;

mod support;

/// A written zero-parameter entry: the shape the cache serves.
const WRITTEN_MAIN: &str = "fn main() -> () {\n  println(\"warm as toast\")\n}\n";

/// An `args()`-reading entry: the verbatim process arguments, the CLI
/// process surface's argv (the `get` member is the subset's checked read).
const ARGS_MAIN: &str = "fn main() -> () {\n  const argv = args()\n  if argv.len() == 0 {\n    \
                         println(\"no port\")\n  } else {\n    println(\"port \
                         ${argv.get(0).ok((w: string) => w).err((_: none) => \"?\")}\")\n  }\n}\n";

/// One private cache root per tag: tests never share a root and never
/// touch a real user cache directory.
fn cache_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-run-cache-{tag}-"))
}

/// One source file per tag: the cache key folds both the file's stem
/// (the module name) and the content.
fn source_file(tag: &str, text: &str) -> PathBuf {
    let dir = support::guarded_dir("ds-cli-run-cache-src-");
    let path = dir.join(format!("{tag}.ds"));
    fs::write(&path, text).expect("the source writes");
    path
}

/// Runs the binary with the private cache root and the debug observable
/// on; the `ds run cache:` line on stderr names the path the run took.
fn ds_run(cache: &Path, args: &[&str]) -> (bool, String, String) {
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

/// `ds_run` answering the exit code: a written entry's int verdict is
/// the code its answer names.
fn ds_run_code(cache: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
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

/// Every `.dsmod` under the root, recursively: the artifact count is
/// the write observable.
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

fn run_path(source: &Path) -> String {
    source
        .to_str()
        .expect("the temp source path is UTF-8")
        .to_owned()
}

#[test]
fn cold_writes_one_artifact_and_warm_hits_identically() {
    let cache = cache_dir("warm");
    let source = source_file("warm", WRITTEN_MAIN);

    let (ok, cold_out, cold_err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the cold run succeeds (stderr: {cold_err})");
    assert_eq!(cold_out, "warm as toast\n");
    assert!(
        cold_err.contains("cache: miss"),
        "cold reports miss: {cold_err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "exactly one artifact lands");

    let (ok, warm_out, warm_err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the warm run succeeds (stderr: {warm_err})");
    assert_eq!(warm_out, cold_out, "the warm run prints the cold output");
    assert!(
        warm_err.contains("cache: hit"),
        "the warm run hits: {warm_err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "the hit path writes nothing");

    // the top-level-statement script (the synthesized main) serves the
    // same way: it is a zero-parameter entry too
    let stmt = source_file("stmt", "println(\"statement script\")\n");
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&stmt)]);
    assert!(ok, "the statement script succeeds (stderr: {err})");
    assert_eq!(out, "statement script\n");
    assert!(
        err.contains("cache: miss"),
        "the statement script misses first: {err}"
    );
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&stmt)]);
    assert!(ok, "the warm statement script succeeds (stderr: {err})");
    assert_eq!(out, "statement script\n");
    assert!(
        err.contains("cache: hit"),
        "the warm statement script hits: {err}"
    );

    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn a_parameterized_entry_reports_the_vm_refusal() {
    // entries bind no parameters: a parameterized `main` refuses at the
    // VM's argument-count gate, cold and warm alike
    let cache = cache_dir("refusal");
    let source = source_file(
        "refusal",
        "fn main(name: string) -> () {\n  println(name)\n}\n",
    );
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(!ok, "the cold parameterized entry fails");
    assert_eq!(out, "", "stdout stays clean");
    assert!(
        err.contains("callee expects 1 argument(s)"),
        "the cold run answers the VM's refusal: {err}"
    );

    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(!ok, "the warm parameterized entry fails");
    assert_eq!(out, "", "stdout stays clean");
    assert!(
        err.contains("cache: hit"),
        "the artifact still serves: {err}"
    );
    assert!(
        err.contains("callee expects 1 argument(s)"),
        "the warm run answers the same refusal: {err}"
    );
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn editing_the_source_rekeys() {
    let cache = cache_dir("rekey");
    let source = source_file("rekey", WRITTEN_MAIN);
    let (ok, _, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the first run succeeds (stderr: {err})");
    assert_eq!(artifacts(&cache).len(), 1);

    let edited = WRITTEN_MAIN.replace("warm as toast", "edited");
    fs::write(&source, &edited).expect("the edit writes");
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the edited run succeeds (stderr: {err})");
    assert_eq!(out, "edited\n");
    assert!(err.contains("cache: miss"), "an edit re-keys: {err}");
    assert_eq!(
        artifacts(&cache).len(),
        2,
        "the edit lands a second artifact"
    );

    // the first artifact still serves the first content
    fs::write(&source, WRITTEN_MAIN).expect("the revert writes");
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the reverted run succeeds (stderr: {err})");
    assert_eq!(out, "warm as toast\n");
    assert!(
        err.contains("cache: hit"),
        "the first artifact still serves: {err}"
    );
    let _ = fs::remove_dir_all(&cache);
}

/// A manifest beside a running script re-keys the entry, ambient-free
/// included: the script reading folds the file's top-level statements
/// into a synthesized `main`, the package reading keeps the member
/// grammar and demands the root's own `main`, so the same bytes beside
/// the same path never serve each other's artifact.
#[test]
fn a_manifest_beside_a_running_script_rekeys_the_entry() {
    // no `fn main`: the script reading synthesizes one, the package
    // reading refuses the root
    const SOURCE: &str = "struct marker {}\n\nimpl marker {\n  fn note(self) -> () {\n    ()\n  \
                          }\n}\n\nconst k = marker {}\n";
    let cache = cache_dir("parseshape");
    let source = source_file("parseshape", SOURCE);

    let (ok, _, cold_err) = ds_run(&cache, &["run", "--no-ambient", &run_path(&source)]);
    assert!(ok, "the script entry runs (stderr: {cold_err})");
    assert!(
        cold_err.contains("cache: miss"),
        "the script entry misses first: {cold_err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "the script entry writes one");

    // the manifest's absence is no part of the script key: the same file
    // serves its own artifact warm
    let (ok, _, warm_err) = ds_run(&cache, &["run", "--no-ambient", &run_path(&source)]);
    assert!(ok, "the warm script entry runs (stderr: {warm_err})");
    assert!(
        warm_err.contains("cache: hit"),
        "the ambient-free script entry serves warm: {warm_err}"
    );

    // the manifest makes the same file a package root: the member
    // grammar refuses a root without a `main`, so no artifact may serve
    fs::write(
        source
            .parent()
            .expect("the source has a dir")
            .join("ds.pkg"),
        "name = \"app\"\nversion = \"0.1.0\"\n",
    )
    .expect("the manifest writes");
    let (ok, _, root_err) = ds_run(&cache, &["run", "--no-ambient", &run_path(&source)]);
    assert!(
        !ok,
        "the package root refuses the entryless reading (stderr: {root_err})"
    );
    assert!(
        root_err.contains("cache: miss"),
        "the package reading is another key: {root_err}"
    );
    assert!(
        root_err.contains("no lowerable `main` entry in the package"),
        "the refusal is the package contract's: {root_err}"
    );
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn a_corrupt_artifact_falls_back_and_is_repaired() {
    let cache = cache_dir("corrupt");
    let source = source_file("corrupt", WRITTEN_MAIN);
    let (ok, _, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the cold run succeeds (stderr: {err})");
    let artifact = artifacts(&cache)[0].clone();

    let bytes = fs::read(&artifact).expect("the artifact reads");
    fs::write(&artifact, &bytes[..bytes.len() / 2]).expect("the truncation writes");
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(
        ok,
        "the run over a truncated artifact succeeds (stderr: {err})"
    );
    assert_eq!(out, "warm as toast\n");
    assert!(
        err.contains("cache: miss"),
        "a truncated artifact is a miss: {err}"
    );

    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the repaired-cache run succeeds (stderr: {err})");
    assert_eq!(out, "warm as toast\n");
    assert!(
        err.contains("cache: hit"),
        "the miss repaired the artifact: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "the repair overwrites in place");
    let _ = fs::remove_dir_all(&cache);
}

/// The audit probe's twin: one flipped byte inside the cached dsmod's
/// body — structurally valid framing around a poisoned payload — is a
/// miss the run falls back from, and the miss repairs the artifact in
/// place. The v8 body digest is the door: the flip never reads as a
/// module, so a warm run can never serve the corrupted constant and
/// answer wrong with exit 0.
#[test]
fn a_flipped_artifact_byte_misses_and_is_repaired() {
    let cache = cache_dir("flip");
    let source = source_file("flip", WRITTEN_MAIN);
    let (ok, _, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the cold run succeeds (stderr: {err})");
    let artifact = artifacts(&cache)[0].clone();

    // Flip one body byte: the digest covers everything behind its header
    // slot, so any byte past the fixed prefix refuses — where it lands in
    // the payload tiling is beside the point.
    let mut bytes = fs::read(&artifact).expect("the artifact reads");
    let at = bytes.len() / 2;
    bytes[at] ^= 0x01;
    fs::write(&artifact, &bytes).expect("the flipped bytes write");
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(
        ok,
        "the run over a flipped artifact succeeds (stderr: {err})"
    );
    assert_eq!(out, "warm as toast\n");
    assert!(
        err.contains("cache: miss"),
        "a flipped body byte is a miss: {err}"
    );

    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the repaired-cache run succeeds (stderr: {err})");
    assert_eq!(out, "warm as toast\n");
    assert!(
        err.contains("cache: hit"),
        "the miss repaired the flipped artifact: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "the repair overwrites in place");
    let _ = fs::remove_dir_all(&cache);
}

/// An int-answer entry: the verdict sidecar records the declared int,
/// the verdict the drive turns into the exit code.
const INT_MAIN: &str = "fn main() -> int {\n  42\n}\n";

#[test]
fn a_corrupt_verdict_sidecar_misses_and_is_repaired() {
    let cache = cache_dir("sidecar");
    let source = source_file("sidecar", INT_MAIN);
    let (code, _, err) = ds_run_code(&cache, &["run", &run_path(&source)]);
    assert_eq!(
        code,
        Some(42),
        "the cold run answers the recorded int verdict (stderr: {err})"
    );
    let artifact = artifacts(&cache)[0].clone();
    let verdict_path = artifact.with_extension("verdict");
    let sidecar = fs::read(&verdict_path).expect("the cold sidecar reads");
    assert!(
        !sidecar.is_empty(),
        "the cold run records the entry verdict"
    );

    fs::write(&verdict_path, &sidecar[..sidecar.len() / 2]).expect("the truncation writes");
    let (code, out, err) = ds_run_code(&cache, &["run", &run_path(&source)]);
    assert!(
        err.contains("cache: miss"),
        "a sidecar that does not decode is a miss, never a serve: {err}"
    );
    assert_eq!(
        code,
        Some(42),
        "the miss falls back to the compile and answers the same verdict (stderr: {err})"
    );
    assert_eq!(out, "", "the int answer stays silent under no switch");

    let (code, _, err) = ds_run_code(&cache, &["run", &run_path(&source)]);
    assert!(
        err.contains("cache: hit"),
        "the miss's compile repaired the pair: {err}"
    );
    assert_eq!(code, Some(42), "the warm run answers the int verdict again");
    assert_eq!(
        fs::read(&verdict_path).expect("the repaired sidecar reads"),
        sidecar,
        "the repair lands the compile's own bytes"
    );
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn a_checking_failure_writes_nothing() {
    let cache = cache_dir("fails");
    let source = source_file(
        "fails",
        "fn main() -> () {\n  println(there_is_no_such_name)\n}\n",
    );
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(!ok, "a program that does not check clean fails");
    assert_eq!(out, "");
    assert!(
        err.contains("the source does not check clean"),
        "the diagnostics render as before: {err}"
    );
    assert!(
        artifacts(&cache).is_empty(),
        "only a successful compile is cached"
    );
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn a_linearity_violation_refuses_and_writes_nothing() {
    // The affine gate refuses before the compile that would cache, so a
    // moved-then-used script never produces an artifact and the next run
    // refuses through the same gate instead of serving one.
    let cache = cache_dir("linear");
    let source = source_file(
        "linear",
        concat!(
            "struct res: ~Copyable { n: int }\n",
            "fn consume (move r: res) -> int { r.n }\n",
            "fn main() -> () {\n",
            "  const r = res { n: 5 }\n",
            "  const a = consume(r)\n",
            "  const b = consume(r)\n",
            "}\n",
        ),
    );
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(!ok, "the moved-then-used run refuses");
    assert_eq!(out, "", "nothing executes");
    assert!(err.contains("DS3001"), "the move renders: {err}");
    assert!(
        err.contains("the source fails the linearity check"),
        "the refusal names the stage: {err}"
    );
    assert!(
        artifacts(&cache).is_empty(),
        "a refused compile never writes an artifact"
    );
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(!ok, "the repeat run refuses, never a served artifact");
    assert_eq!(out, "", "nothing executes");
    assert!(err.contains("DS3001"), "{err}");
    assert!(
        artifacts(&cache).is_empty(),
        "the refused script never writes an artifact"
    );
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn an_unusable_cache_root_still_runs() {
    // a cache root below an ordinary file: no directory can be created
    // there and no artifact can be read — the run must not notice
    let blocker = env::temp_dir().join(format!("ds-cli-run-cache-blocker-{}", std::process::id()));
    fs::write(&blocker, b"").expect("the blocker writes");
    let source = source_file("unusable", WRITTEN_MAIN);
    let (ok, out, err) = ds_run(&blocker, &["run", &run_path(&source)]);
    assert!(ok, "the run over an unusable root succeeds (stderr: {err})");
    assert_eq!(out, "warm as toast\n");
    assert!(
        err.contains("cache: miss"),
        "the unusable root reads as a miss: {err}"
    );
    let _ = fs::remove_file(&blocker);
}

#[test]
fn no_cache_disables_the_lookup_and_the_store() {
    let cache = cache_dir("off");
    let source = source_file("off", WRITTEN_MAIN);
    let (ok, out, _) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the cold run succeeds");
    assert_eq!(artifacts(&cache).len(), 1);

    let (ok, out2, err) = ds_run(&cache, &["run", &run_path(&source), "--no-cache"]);
    assert!(ok, "the off run succeeds (stderr: {err})");
    assert_eq!(out2, out, "the off run prints the same output");
    assert!(
        err.contains("cache: off"),
        "the off switch reports itself: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "the off switch writes nothing");
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn argv_reaches_the_program_identically_warm_and_cold() {
    // the argv-bearing cold output, from a fresh root, is the
    // byte-identical reference the warm run must reproduce
    let cold = cache_dir("argv-cold");
    let cold_source = source_file("argvcold", ARGS_MAIN);
    let (ok, cold_out, err) = ds_run(&cold, &["run", &run_path(&cold_source), "--args", "8080"]);
    assert!(ok, "the cold argv run succeeds (stderr: {err})");
    assert_eq!(cold_out, "port 8080\n");
    let _ = fs::remove_dir_all(&cold);

    let cache = cache_dir("argv");
    let source = source_file("argv", ARGS_MAIN);
    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the args-reading entry runs (stderr: {err})");
    assert_eq!(out, "no port\n");
    assert!(
        err.contains("cache: miss"),
        "the first run compiles in-process: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "the args-reading entry caches");

    let (ok, warm_out, warm_err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the warm args-reading entry runs (stderr: {warm_err})");
    assert_eq!(warm_out, out, "the warm run prints the cold output");
    assert!(
        warm_err.contains("cache: hit"),
        "the args-reading entry serves warm: {warm_err}"
    );

    let (ok, argv_out, argv_err) = ds_run(&cache, &["run", &run_path(&source), "--args", "8080"]);
    assert!(ok, "the warm argv run succeeds (stderr: {argv_err})");
    assert_eq!(
        argv_out, cold_out,
        "the warm argv run prints the cold argv output"
    );
    assert!(
        argv_err.contains("cache: hit"),
        "the argv run serves warm: {argv_err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "the hit path writes nothing");
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn an_entry_flag_onto_a_lambda_serves_warm() {
    let cache = cache_dir("entryflag");
    let source = source_file(
        "entryflag",
        "fn worker() -> int {\n  41 +% 1\n}\nfn main() -> () {\n  println(\"string \
         ${worker()}\")\n}\n",
    );
    let (code, out, err) = ds_run_code(&cache, &[
        "run",
        "--print-result",
        &run_path(&source),
        "--entry",
        "worker",
    ]);
    assert_eq!(
        code,
        Some(42),
        "the flagged entry answers its verdict: {err}"
    );
    assert_eq!(out, "42\n");
    assert!(
        err.contains("cache: miss"),
        "the flagged entry caches: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 1);

    let (code, warm_out, warm_err) = ds_run_code(&cache, &[
        "run",
        "--print-result",
        &run_path(&source),
        "--entry",
        "worker",
    ]);
    assert_eq!(
        code,
        Some(42),
        "the flagged entry answers its verdict warm: {warm_err}"
    );
    assert_eq!(warm_out, out, "the warm flagged run prints the cold output");
    assert!(
        warm_err.contains("cache: hit"),
        "the flagged lambda serves warm: {warm_err}"
    );
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn an_entry_flag_on_a_synthesized_member_serves_warm() {
    // `unit#make` is a zero-parameter synthesized member spelling; like
    // every zero-parameter entry it serves warm from the artifact
    let cache = cache_dir("member");
    let source = source_file(
        "member",
        "struct unit {}\nimpl unit {\n  fn make() -> int {\n    21 +% 21\n  }\n}\nfn main() -> () \
         {\n  println(\"string ${unit.make()}\")\n}\n",
    );
    let (ok, _, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the plain run succeeds (stderr: {err})");
    assert_eq!(artifacts(&cache).len(), 1);

    for _ in 0..2 {
        let (ok, out, err) = ds_run(&cache, &[
            "run",
            "--print-result",
            &run_path(&source),
            "--entry",
            "unit#make",
        ]);
        assert!(ok, "the synthesized-member entry runs (stderr: {err})");
        assert_eq!(out, "42\n");
        assert!(
            err.contains("cache: hit"),
            "the flagged synthesized member serves warm: {err}"
        );
    }
    assert_eq!(artifacts(&cache).len(), 1, "the hit path writes nothing");
    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn an_absent_entry_names_the_module_from_the_hit_path() {
    let cache = cache_dir("absent");
    let source = source_file("absent", WRITTEN_MAIN);
    let (ok, _, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the cold run succeeds (stderr: {err})");

    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source), "--entry", "nope"]);
    assert!(!ok, "an absent entry fails");
    assert_eq!(out, "");
    assert!(
        err.contains("cache: hit"),
        "an absent entry still serves from the cache: {err}"
    );
    assert!(
        err.contains("module `absent` has no function `nope`"),
        "the hit path reports the missing entry as before: {err}"
    );
    let _ = fs::remove_dir_all(&cache);
}

/// Both artifact writers record the dep list the bare-specifier switch
/// pins: a manifest-free script importing `@std` through two rows records
/// one entry — the package stem at the bundle's member identity, the
/// composed fold the implicit resolution resolves — in both the
/// script-cache artifact and `ds build`'s output, the cold run writes
/// the `@std` dep member's dsmod beside the root's (the shared-tier
/// copy beside both), the warm run
/// serves both families from disk (the debug markers proving the walk
/// never compiled), and the checked-in merged ambient dsmod carries
/// another identity than the bundle's (the walk refuses the stale
/// artifact naming both hashes).
#[test]
fn both_writers_record_the_dep_list_a_walk_resolves() {
    const IMPORT_MAIN: &str =
        "import @std (println)\nimport @std (datetime)\n\nfn main() -> () {\n  println(\"7\")\n}\n";
    let cache = cache_dir("deps");
    let source = source_file("deps", IMPORT_MAIN);

    let (ok, out, err) = ds_run(&cache, &["run", "--print-result", &run_path(&source)]);
    assert!(ok, "the importing run succeeds (stderr: {err})");
    assert_eq!(out, "7\n");
    let written = artifacts(&cache);
    assert_eq!(
        written.len(),
        3,
        "the root's, the @std dep member's, and the shared-tier artifacts land: {written:?}"
    );
    let module = written
        .iter()
        .map(|path| {
            ds_mod::read(&fs::read(path).expect("the artifact reads"))
                .expect("the artifact decodes")
        })
        .find(|module| module.name() == "deps")
        .expect("the root artifact lands among the family");
    let recorded = module.deps().to_vec();
    assert_eq!(
        recorded,
        vec![ds_mod::Dep {
            name: "@std".to_owned(),
            content_hash: ds_stdlib::std_member_identity(),
        }],
        "both rows link the package stem once at the bundle identity"
    );

    // the warm run serves the root and the dep member from disk: the
    // debug markers name both families' hits, so the walk compiled
    // nothing in-process
    let (ok, warm_out, warm_err) = ds_run(&cache, &["run", "--print-result", &run_path(&source)]);
    assert!(ok, "the warm run succeeds (stderr: {warm_err})");
    assert_eq!(warm_out, out, "the warm run prints the cold output");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the root artifact serves warm: {warm_err}"
    );
    assert!(
        warm_err.contains("ds dep cache: hit"),
        "the @std dep member serves warm: {warm_err}"
    );

    // `ds build` of the same source records the same dep list
    let built = source
        .parent()
        .expect("the source dir")
        .join("deps-built.dsmod");
    let (ok, _, err) = ds_run(&cache, &[
        "build",
        &run_path(&source),
        "--out",
        built.to_str().expect("UTF-8"),
    ]);
    assert!(ok, "ds build succeeds (stderr: {err})");
    assert_eq!(
        ds_mod::read(&fs::read(&built).expect("the built artifact reads"))
            .expect("the built artifact decodes")
            .deps(),
        recorded.as_slice(),
        "ds build records the same dep list"
    );

    // the merged ambient dsmod carries another identity than the
    // bundle: the walk over the cached artifact refuses the stale served
    // bytes naming both hashes — the merged artifact's identity differs
    // from the bundle the implicit resolution records
    let mut registry = ds_vm::ModuleRegistry::new();
    registry.install_platform(ds_vm::Platform::std());
    let mut vm = ds_vm::Vm::new(registry);
    let merged =
        ds_mod::read(&ds_stdlib::AMBIENT_DSMOD[16..]).expect("the embedded @std artifact reads");
    let walk = vm.load(module, |name, _| (name == "@std").then(|| merged.clone()));
    assert_eq!(
        walk.unwrap_err(),
        ds_vm::LoadError::HashMismatch {
            dep: "@std".to_owned(),
            dependent: "deps".to_owned(),
            linked: ds_stdlib::std_member_identity(),
            found: Some(Hash128::compute(ds_stdlib::AMBIENT_SOURCE.as_bytes())),
        },
        "the merged artifact refuses the bundle identity naming both hashes"
    );

    let _ = fs::remove_dir_all(&cache);
}

#[test]
fn a_trap_names_the_entry_path_of_its_own_directory() {
    // The artifact's span records carry the entry's invocation spelling, so
    // the key folds it: two byte-identical sources of one stem in different
    // directories are two entries, and each run's backtrace names its own
    // file. The stem-and-text fold alone served the first run's path in the
    // second run's backtrace, and no rebuild could clear it.
    const TRAP: &str =
        "fn main() -> () {\n  const z = 0\n  const q = 7 / z\n  println(\"${q}\")\n}\n";
    let cache = cache_dir("entrypath");
    let first = source_file("entrypath", TRAP);
    let second = source_file("entrypath", TRAP);
    assert_ne!(
        first.parent(),
        second.parent(),
        "the two staged sources sit in different directories"
    );
    let name = |path: &Path| path.display().to_string();

    let (ok, _, err) = ds_run(&cache, &["run", &run_path(&first)]);
    assert!(!ok, "the first run traps (stderr: {err})");
    assert!(
        err.contains(&name(&first)),
        "the cold run names its own entry: {err}"
    );
    assert_eq!(artifacts(&cache).len(), 1, "the cold run writes one entry");

    let (ok, _, err) = ds_run(&cache, &["run", &run_path(&second)]);
    assert!(!ok, "the second run traps (stderr: {err})");
    assert!(
        err.contains("cache: miss"),
        "another directory is another key: {err}"
    );
    assert!(
        !err.contains(&name(&first)),
        "the second run never names the first directory's file: {err}"
    );
    assert!(
        err.contains(&name(&second)),
        "the second run names its own entry: {err}"
    );
    assert_eq!(
        artifacts(&cache).len(),
        2,
        "each directory keeps its own entry"
    );

    // the alternation is two stable hits, never a rewrite race between the
    // two entries
    for (path, other) in [(&first, &second), (&second, &first)] {
        let (ok, _, err) = ds_run(&cache, &["run", &run_path(path)]);
        assert!(!ok, "the warm run traps (stderr: {err})");
        assert!(
            err.contains("cache: hit"),
            "each spelling serves warm: {err}"
        );
        assert!(
            err.contains(&name(path)) && !err.contains(&name(other)),
            "the warm run names its own entry alone: {err}"
        );
    }
    assert_eq!(artifacts(&cache).len(), 2, "the hits write nothing");
    let _ = fs::remove_dir_all(&cache);
}

/// The presence probe reads the dep prefix's header alone, so a bit-rotten
/// artifact behind a matching header is not re-written: the warm walk
/// serves the module from disk, prints the same answer, and leaves the
/// rotten bytes in place — the surface readers' full decode is what
/// refuses the payload, costing one compile, never a wrong serve.
#[test]
fn a_bit_rotten_dep_prefix_is_not_reclaimed() {
    const IMPORT_MAIN: &str =
        "import @std (println)\nimport @std (datetime)\n\nfn main() -> () {\n  println(\"7\")\n}\n";
    let cache = cache_dir("dsi-rot");
    let source = source_file("rot", IMPORT_MAIN);

    let (ok, out, err) = ds_run(&cache, &["run", "--print-result", &run_path(&source)]);
    assert!(ok, "the cold run succeeds (stderr: {err})");
    assert_eq!(out, "7\n");
    let dep_dsi = artifacts(&cache)
        .into_iter()
        .map(|path| path.with_extension("dsi"))
        .find(|path| path.is_file())
        .expect("the cold compile writes the @std dep member's prefix");
    let mut rotten = fs::read(&dep_dsi).expect("the dep prefix reads");
    let last = rotten.len() - 1;
    rotten[last] ^= 0xff;
    fs::write(&dep_dsi, &rotten).expect("the bit-rotten prefix writes back");

    let (ok, warm_out, warm_err) = ds_run(&cache, &["run", "--print-result", &run_path(&source)]);
    assert!(ok, "the warm run succeeds (stderr: {warm_err})");
    assert_eq!(warm_out, out, "the warm run prints the cold output");
    assert!(
        warm_err.contains("ds dep cache: hit"),
        "the @std dep member serves warm: {warm_err}"
    );
    assert!(
        ds_dsi::header_serves(&rotten, ds_stdlib::std_member_identity()),
        "the probe answers for the header"
    );
    assert!(
        ds_dsi::decode_prefix(&rotten, ds_stdlib::std_member_identity()).is_err(),
        "the readers' full decode refuses the payload"
    );
    assert_eq!(
        fs::read(&dep_dsi).expect("the prefix still reads"),
        rotten,
        "the walk's back-fill leaves the header-matching artifact in place"
    );

    let _ = fs::remove_dir_all(&cache);
    let _ = fs::remove_dir_all(source.parent().expect("the source dir"));
}

/// The dep `.dsi` write once rode the dsmod-writing compile alone: a
/// warm walk served the module and compiled nothing, so a prefix lost
/// beside a serving dsmod was never re-written and the surface readers (`ds
/// info`, the LSP hover) missed forever. The warm walk now back-fills:
/// the run serves the module from disk (the dep hit proving no compile
/// served the install), one compile re-writes the prefix, and the next
/// warm run pays the presence check alone — the re-written artifact
/// decodes against the same identity, and the run's output never
/// moves.
#[test]
fn a_warm_walk_backfills_a_lost_dep_prefix() {
    const IMPORT_MAIN: &str =
        "import @std (println)\nimport @std (datetime)\n\nfn main() -> () {\n  println(\"7\")\n}\n";
    let cache = cache_dir("dsi-refill");
    let source = source_file("refill", IMPORT_MAIN);

    let (ok, out, err) = ds_run(&cache, &["run", "--print-result", &run_path(&source)]);
    assert!(ok, "the cold run succeeds (stderr: {err})");
    assert_eq!(out, "7\n");
    let dep_dsi = artifacts(&cache)
        .into_iter()
        .map(|path| path.with_extension("dsi"))
        .find(|path| path.is_file())
        .expect("the cold compile writes the @std dep member's prefix");
    let written = fs::read(&dep_dsi).expect("the dep prefix reads");
    fs::remove_file(&dep_dsi).expect("the dep prefix removes for the probe");

    // the warm walk serves the module from disk — the dep hit proves no
    // compile served the install — and the back-fill re-lands the prefix
    let (ok, warm_out, warm_err) = ds_run(&cache, &["run", "--print-result", &run_path(&source)]);
    assert!(ok, "the warm run succeeds (stderr: {warm_err})");
    assert_eq!(warm_out, out, "the warm run prints the cold output");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the root artifact serves warm: {warm_err}"
    );
    assert!(
        warm_err.contains("ds dep cache: hit"),
        "the @std dep member serves warm: {warm_err}"
    );
    let relanded = fs::read(&dep_dsi).expect("the warm walk re-lands the prefix");
    assert!(
        ds_dsi::decode_prefix(&relanded, ds_stdlib::std_member_identity()).is_ok(),
        "the re-landed prefix decodes against the member's identity"
    );
    assert_eq!(
        relanded, written,
        "the back-fill writes the same bytes the cold compile wrote"
    );

    // the next warm walk pays the presence check alone: nothing
    // recompiles (the hit markers) and the prefix stays served
    let (ok, again_out, again_err) = ds_run(&cache, &["run", "--print-result", &run_path(&source)]);
    assert!(ok, "the second warm run succeeds (stderr: {again_err})");
    assert_eq!(again_out, out, "the second warm run prints the cold output");
    assert_eq!(
        fs::read(&dep_dsi).expect("the prefix still reads"),
        relanded,
        "the served prefix stays byte-identical"
    );

    let _ = fs::remove_dir_all(&cache);
    let _ = fs::remove_dir_all(source.parent().expect("the source dir"));
}

/// One stale counted-tier file under the root, stamped old so the sweep
/// reads it as the oldest entry.
fn write_stale_file(root: &Path, relative: &str, bytes: usize) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("the cache file has a parent"))
        .expect("the cache segment creates");
    fs::write(&path, vec![0u8; bytes]).expect("the cache file writes");
    let file = fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("the cache file opens");
    file.set_times(fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(60)))
        .expect("the cache file mtime stamps");
    path
}

/// Every counted byte under the root's owned segments, the walk the
/// store's own budget check reads.
fn counted_bytes(root: &Path) -> u64 {
    let mut total = 0;
    let mut stack: Vec<PathBuf> = ["ir", "dsi"].iter().map(|s| root.join(s)).collect();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|ext| ext == "dsmod" || ext == "dsi" || ext == "verdict")
            {
                total += entry.metadata().map_or(0, |meta| meta.len());
            }
        }
    }
    total
}

/// A crash-orphaned write temp sits outside every count: it carries no
/// counted extension, so no budget crossing would ever evict it and it
/// would strand uncounted bytes forever. The next run's first write
/// seeds the tally with a store walk whose sweep pass deletes the stale
/// remnant, and the run answers as before.
#[test]
fn an_orphaned_write_temp_is_swept_by_the_next_run() {
    let cache = cache_dir("orphan");
    let source = source_file("orphan", WRITTEN_MAIN);
    let orphan = write_stale_file(&cache, "ir/bytecode/.tmpstrand1", 500);

    let (ok, out, err) = ds_run(&cache, &["run", &run_path(&source)]);
    assert!(ok, "the run over an orphaned temp succeeds (stderr: {err})");
    assert_eq!(out, "warm as toast\n");
    assert!(!orphan.exists(), "the sweep pass deleted the stale remnant");
    assert_eq!(
        artifacts(&cache).len(),
        1,
        "the run still lands its own entry"
    );
    let _ = fs::remove_dir_all(&cache);
}

/// The `@std` prefix back-fill rides the tally like any counted-tier
/// write: a store at the budget edge gains the back-filled prefix, the
/// note crosses the budget, and the sweep evicts the planted filler --
/// the observable the unnoted write never produced, since nothing else
/// in a warm run touches the budget.
#[test]
fn the_std_prefix_backfill_counts_toward_the_budget() {
    const IMPORT_MAIN: &str =
        "import @std (println)\nimport @std (datetime)\n\nfn main() -> () {\n  println(\"7\")\n}\n";
    let cache = cache_dir("backfill-budget");
    let source = source_file("backfill-budget", IMPORT_MAIN);

    let (ok, out, err) = ds_run(&cache, &["run", "--print-result", &run_path(&source)]);
    assert!(ok, "the cold run succeeds (stderr: {err})");
    assert_eq!(out, "7\n");
    let dep_dsi = artifacts(&cache)
        .into_iter()
        .map(|path| path.with_extension("dsi"))
        .find(|path| path.is_file())
        .expect("the cold compile writes the @std dep member's prefix");
    let prefix_bytes = fs::metadata(&dep_dsi).expect("the prefix stats").len();
    fs::remove_file(&dep_dsi).expect("the dep prefix removes for the probe");

    // the filler is the oldest entry; the budget sits exactly at the
    // store the back-fill fills (measured without the filler), so the
    // prefix's own bytes are the crossing and evicting the filler alone
    // lands back under it
    let budget = counted_bytes(&cache) + prefix_bytes;
    let filler_len =
        usize::try_from(prefix_bytes).expect("the prefix byte length fits usize") + 4096;
    let filler = write_stale_file(&cache, "ir/bytecode/filler.dsmod", filler_len);
    let limit = budget.to_string();

    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", &cache)
        .env("DS_RUN_CACHE_DEBUG", "1")
        .env("DS_CACHE_LIMIT", &limit)
        .args(["run", "--print-result", &run_path(&source)])
        .output()
        .expect("the ds binary runs");
    let warm_err = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        output.status.success(),
        "the warm run succeeds (stderr: {warm_err})"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "7\n",
        "the warm run prints the cold output"
    );
    assert!(
        warm_err.contains("ds dep cache: hit"),
        "the @std dep member serves warm: {warm_err}"
    );
    assert!(
        dep_dsi.is_file(),
        "the walk's back-fill re-lands the lost prefix"
    );
    assert!(
        !filler.exists(),
        "the back-fill's note crossed the budget and the sweep evicted the filler"
    );
    assert_eq!(
        artifacts(&cache).len(),
        3,
        "the serving entries all stay: the filler alone covered the crossing"
    );

    let _ = fs::remove_dir_all(&cache);
    let _ = fs::remove_dir_all(source.parent().expect("the source dir"));
}
