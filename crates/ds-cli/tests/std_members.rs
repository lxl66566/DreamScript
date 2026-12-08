//! The library-boundary end-to-end pins: the ordering pair are the @std
//! package's first members, the pure string operations the ambient
//! core's member tier beside them (the private seams the lowering
//! routes by name); the entry surfaces keep the bare spellings alive
//! (the run path's script sessions composing the faces back beside the
//! core, the dev script rounds and the REPL serving the merged
//! composition). The ordering pair and the generic free max/min ride
//! the core in every registration. The list pair (fold/zip, the
//! enumerate beside them) and the race pair answer at the list's member
//! tier over the member's own generic clause (the fold's accumulator
//! and the zip's paired list solving the clause at the call site, the
//! per-shape instance carrying a multi-word accumulator whole). The
//! fork-join engine seams keep their private externs in the same file
//! with the pooled library spellings retired from the surface, the VM
//! level pinning the pooled drive's byte-identical answers.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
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
    support::shared_dir("ds-cli-std-cache-")
}

/// Writes one manifest-free script under a fresh temp dir and answers
/// the file's path.
fn script(tag: &str, text: &str) -> PathBuf {
    let dir = support::guarded_dir(&format!("ds-cli-std-{tag}-"));
    let file = dir.join("app.ds");
    fs::write(&file, text).expect("the script writes");
    file
}

/// Writes one package root (a `ds.pkg` manifest beside the members)
/// under a fresh temp dir and answers the root's path.
fn write_root(tag: &str, manifest: &str, members: &[(&str, &str)]) -> PathBuf {
    let root = support::guarded_dir(&format!("ds-cli-std-{tag}-"));
    fs::write(root.join("ds.pkg"), manifest).expect("the manifest writes");
    for (path, text) in members {
        fs::write(root.join(path), text).expect("the member writes");
    }
    root
}

fn run(args: &[&str]) -> Output {
    ds().args(args).output().expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn entry_of(root: &Path) -> String {
    root.join("app.ds")
        .to_str()
        .expect("temp path is UTF-8")
        .to_owned()
}

/// The ordering pair's program text: the int members beside the float
/// pair's own tier, the negative edges included.
const PAIR_MAIN: &str = concat!(
    "fn main() -> int {\n",
    "  println(\"${(3).max(9)} ${(3).min(9)} ${(-4).max(-2)} ${(-4).min(-2)}\")\n",
    "  0\n",
    "}\n",
);
const PAIR_OUT: &str = "9 3 -2 -4\n";

/// A bare script's session composes the @std bodied members back
/// beside the shrunk core (the implicit resolution over the implicit
/// `@std` graph), so the ordering pair's member tier runs cold and
/// serves warm under the same answer.
#[test]
fn the_bare_spellings_run_through_a_bare_script() {
    let file = script("run", PAIR_MAIN);
    let entry = file.to_str().expect("temp path is UTF-8");
    let cold = run(&["run", entry]);
    assert_eq!(
        cold.status.code(),
        Some(0),
        "the cold run exits 0: {}",
        text(&cold.stderr)
    );
    assert_eq!(
        text(&cold.stdout),
        PAIR_OUT,
        "the cold run answers the pair"
    );
    let warm = run(&["run", entry]);
    assert_eq!(warm.status.code(), Some(0), "the warm run exits 0");
    assert_eq!(
        text(&warm.stdout),
        PAIR_OUT,
        "the warm run answers identically"
    );
    fs::remove_dir_all(file.parent().expect("the temp dir")).expect("the temp tree removes");
}

/// The same ambient shape builds: `ds build` of the bare script lowers
/// the merged composition's pair into the artifact.
#[test]
fn the_bare_spellings_build_through_a_bare_script() {
    let file = script("build", PAIR_MAIN);
    let out = file.parent().expect("the temp dir").join("pair.dsmod");
    let built = run(&[
        "build",
        file.to_str().expect("temp path is UTF-8"),
        "--out",
        out.to_str().expect("temp path is UTF-8"),
    ]);
    assert_eq!(
        built.status.code(),
        Some(0),
        "the build exits 0: {}",
        text(&built.stderr)
    );
    fs::remove_dir_all(file.parent().expect("the temp dir")).expect("the temp tree removes");
}

/// The REPL session registers the merged ambient: the bare spellings
/// answer per line and the session exits clean.
#[test]
fn the_repl_answers_the_bare_spellings() {
    let mut child = ds()
        .arg("repl")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the binary spawns");
    child
        .stdin
        .as_mut()
        .expect("stdin pipes")
        .write_all(b"(3).max(9)\n(3).min(9)\n")
        .expect("the input writes");
    let out = child.wait_with_output().expect("the session drains");
    assert!(out.status.success(), "the session exits cleanly");
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("9\n: int") && stdout.contains("3\n: int"),
        "the pair answers per line: {stdout}"
    );
}

/// The dev loop's script round registers the merged ambient: the one
/// round compiles over the composed members and answers the pair, the
/// watch door echoing the entry's unit answer the way interactive
/// faces do.
#[test]
fn the_dev_script_round_answers_the_bare_spellings() {
    let file = script("dev", PAIR_MAIN);
    let out = run(&["dev", file.to_str().expect("temp path is UTF-8")]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the dev round exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), format!("{PAIR_OUT}0\n"));
    fs::remove_dir_all(file.parent().expect("the temp dir")).expect("the temp tree removes");
}

/// A root manifest declaring the @std dep at the default bundle's
/// content hash and toolchain version.
fn std_manifest() -> String {
    let package = ds_stdlib::std_package();
    let identity = package.content_hash().expect("the fixture hashes");
    let version = package
        .manifest(ds_diag::FileId::new(0))
        .expect("the default bundle's manifest parses")
        .version
        .to_string();
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@std = {{ ver = \"{version}\", hash = \
         \"blake3:{identity}\" }}\n"
    )
}

/// The manifest-root boundary the migration keeps: a package compile
/// over a std-declaring graph registers the shrunk core with its generic
/// ordering pair, while the primitive members answer through the ambient
/// band every registration carries.
#[test]
fn a_std_declared_root_runs_generic_and_binds_the_link() {
    // The core owns the generic spelling in every registration.
    let bare = write_root("core", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  println(\"${max(3, 9)} ${min(3, 9)}\")\n  0\n}\n",
    )]);
    let out = run(&["run", &entry_of(&bare)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the generic pair runs over the core: {}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "9 3\n");
    fs::remove_dir_all(&bare).expect("the temp tree removes");

    // the linked surface binds the member tier: the pair left the
    // free namespace (an `@std (max)` row now refuses), and the pair
    // answers through the int members over the link, the pair riding
    // the ambient band every registration carries
    let linked = write_root("link", &std_manifest(), &[(
        "app.ds",
        concat!(
            "import @std (rand)\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"${(3).max(9)} ${(3).min(9)}\")\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&linked)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the linked run exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stdout),
        "9 3\n",
        "the ordering pair answers over the link"
    );
    fs::remove_dir_all(&linked).expect("the temp tree removes");
}

/// The string face's program text: the bare and UFCS spellings over the
/// migrated surface — the trim and case pair, the separator pair, the
/// checked slice and char read, the search family, and the parses with
/// their `parse_err` unions extracted through the err handler.
const STRINGS_MAIN: &str = concat!(
    "fn main() -> int {\n",
    "  const t = \"  Hello World  \".trim()\n",
    "  println(\"${t}\")\n",
    "  println(\"${t.to_upper()} ${t.to_lower()}\")\n",
    "  println(t.split(' ').join('-'))\n",
    "  println(t.substring(0, 5).unwrap_or(\"none\"))\n",
    "  println(\"${t.char_at(1).unwrap_or('?')}\")\n",
    "  println(\"${t.contains(\"World\")} ${t.index_of(\"World\").err((_: none) => -1)}\")\n",
    "  println(t.replace(\"World\", \"There\"))\n",
    "  println(\"${\"42\".parse_int().err((_: parse_err) => 0)} ",
    "${\"3.5\".parse_float().err((_: parse_err) => 0.0)}\")\n",
    "  0\n",
    "}\n",
);
const STRINGS_OUT: &str = concat!(
    "Hello World\n",
    "HELLO WORLD hello world\n",
    "Hello-World\n",
    "Hello\n",
    "e\n",
    "true 6\n",
    "Hello There\n",
    "42 3.5\n",
    "",
);

/// The bare spellings of the @std string face run through a bare
/// script's session (the face composed back beside the core), cold and
/// warm under the same answer.
#[test]
fn the_bare_string_face_runs_through_a_bare_script() {
    let file = script("strings", STRINGS_MAIN);
    let entry = file.to_str().expect("temp path is UTF-8");
    let cold = run(&["run", entry]);
    assert_eq!(
        cold.status.code(),
        Some(0),
        "the cold run exits 0: {}",
        text(&cold.stderr)
    );
    assert_eq!(
        text(&cold.stdout),
        STRINGS_OUT,
        "the cold run answers the face"
    );
    let warm = run(&["run", entry]);
    assert_eq!(warm.status.code(), Some(0), "the warm run exits 0");
    assert_eq!(
        text(&warm.stdout),
        STRINGS_OUT,
        "the warm run answers identically"
    );
    fs::remove_dir_all(file.parent().expect("the temp dir")).expect("the temp tree removes");
}

/// The std-declared root keeps the boundary over the string face too: a
/// bare free use over the shrunk core refuses as an unknown name (the
/// free spellings retired to the member tier's private seams), while
/// the member spellings ride the ambient band the declaring root
/// carries — the calls routing to the builtin natives by name.
#[test]
fn a_std_declared_root_refuses_bare_strings_and_runs_the_members() {
    // the bare free spelling refuses over the core
    let bare = write_root("strings-core", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  trim(\"  hi  \")\n}\n",
    )]);
    let out = run(&["run", &entry_of(&bare)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the bare use over the core refuses"
    );
    assert!(
        text(&out.stderr).contains("DS2004")
            && text(&out.stderr).contains("did you mean the member form `s.trim()`"),
        "the refusal names the member spelling: {}",
        text(&out.stderr)
    );
    fs::remove_dir_all(&bare).expect("the temp tree removes");

    // the member spellings need no import: the band crosses every
    // registration, the routing seams private to the ambient file
    let linked = write_root("strings-link", &std_manifest(), &[(
        "app.ds",
        concat!(
            "fn main() -> int {\n",
            "  const t = \"  hi there  \".trim()\n",
            "  println(\"${t.to_upper()} ${t.to_lower()} ${t.contains(\"there\")}\")\n",
            "  println(t.replace(\"hi\", \"yo\"))\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&linked)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the member run exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stdout),
        concat!("HI THERE hi there true\n", "yo there\n", "",),
        "the string face answers over the band"
    );
    fs::remove_dir_all(&linked).expect("the temp tree removes");
}

/// The FP combinator suite's program text: the fold/zip pair,
/// `enumerate`, the slice pair, and `scan` at the list's member tier
/// (the pair's own generic clause solving from the initial value and
/// the paired list), the element values and the empty, shorter-side,
/// and clamp edges included.
const COMBINATORS_MAIN: &str = concat!(
    "fn main() -> int {\n",
    "  const xs = [1, 2, 3, 4, 5]\n",
    "  const pairs = xs.zip([\"a\", \"b\"])\n",
    "  const shorter = [7, 8].zip([\"x\", \"y\", \"z\"])\n",
    "  const words = [\"alpha\", \"beta\", \"gamma\"]\n",
    "  const enumd = words.enumerate()\n",
    "  println(\"zip ${pairs.len()} ${shorter.len()} enum ${enumd.len()} \
     ${xs.enumerate().len()}\")\n",
    "  println(\"edge ${xs.zip(list[int]()).len()} ${list[int]().enumerate().len()}\")\n",
    "  const (pi, pv) = pairs.get(1).unwrap_or((9, \"z\"))\n",
    "  const (si, sv) = shorter.get(1).unwrap_or((9, \"z\"))\n",
    "  const (ei, ev) = enumd.get(2).unwrap_or((9, \"z\"))\n",
    "  println(\"pair ${pi} ${pv} ${si} ${sv} ${ei} ${ev}\")\n",
    "  const tk = xs.take(2)\n",
    "  const dp = xs.drop(2)\n",
    "  const sc = xs.scan(0, (acc: int, x: int) => acc + x)\n",
    "  println(\"slice ${tk.len()} ${tk.get(0).unwrap_or(0)} ${tk.get(1).unwrap_or(0)} \
     ${dp.len()} ${dp.get(0).unwrap_or(0)}\")\n",
    "  println(\"scan ${sc.len()} ${sc.get(0).unwrap_or(0)} ${sc.get(4).unwrap_or(0)}\")\n",
    "  println(\"clamp ${xs.take(0).len()} ${xs.take(9).len()} ${xs.take(-1).len()} \
     ${xs.drop(0).len()} ${xs.drop(9).len()} ${xs.drop(-1).len()}\")\n",
    "  0\n",
    "}\n",
);
const COMBINATORS_OUT: &str = concat!(
    "zip 2 2 enum 3 5\n",
    "edge 0 0\n",
    "pair 2 b 8 y 2 gamma\n",
    "slice 2 1 2 3 3\n",
    "scan 5 1 15\n",
    "clamp 0 5 0 5 0 5\n",
    "",
);

/// The landed pair runs cold and serves warm under the same answer:
/// the script session composes the bodied file back beside the shrunk
/// core (the implicit resolution over the implicit `@std` graph), the
/// generic bodies lowering as ambient bodies through the seams their
/// shapes cover.
#[test]
fn the_bare_list_pair_runs_through_a_bare_script() {
    let file = script("combinators", COMBINATORS_MAIN);
    let entry = file.to_str().expect("temp path is UTF-8");
    let cold = run(&["run", entry]);
    assert_eq!(
        cold.status.code(),
        Some(0),
        "the cold run exits 0: {}",
        text(&cold.stderr)
    );
    assert_eq!(text(&cold.stdout), COMBINATORS_OUT, "the cold run answers");
    let warm = run(&["run", entry]);
    assert_eq!(warm.status.code(), Some(0), "the warm run exits 0");
    assert_eq!(
        text(&warm.stdout),
        COMBINATORS_OUT,
        "the warm run answers identically"
    );
    fs::remove_dir_all(file.parent().expect("the temp dir")).expect("the temp tree removes");
}

/// The landed pair's boundaries over a std-declaring graph: the member
/// tier rides the shrunk core itself (the ambient's own impl, the
/// enumerate beside it), so the declaring root's member spelling runs;
/// the free spelling the move took out stays the unknown name over
/// the same core; and the linked import answers its own refusal —
/// @std's exported face carries no `zip` (the member tier is the
/// ambient's own, never a linked export).
#[test]
fn a_std_declared_root_serves_the_combinator_member_and_refuses_the_retired_spelling() {
    let member = write_root("comb-member", &std_manifest(), &[(
        "app.ds",
        concat!(
            "fn main() -> int {\n",
            "  println(\"z ${[1, 2].zip([\"a\"]).len()}\")\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&member)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the member spelling runs over the core: {}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "z 1\n", "the member run answers");
    fs::remove_dir_all(&member).expect("the temp tree removes");

    let bare = write_root("comb-core", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  zip([1, 2], [\"a\"])\n}\n",
    )]);
    let out = run(&["run", &entry_of(&bare)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the free spelling refuses over the core"
    );
    assert!(
        text(&out.stderr).contains("unknown name `zip`"),
        "the refusal names the member spelling: {}",
        text(&out.stderr)
    );
    fs::remove_dir_all(&bare).expect("the temp tree removes");

    let linked = write_root("comb-link", &std_manifest(), &[(
        "app.ds",
        "import @std (zip)\n\nfn main() -> int {\n  0\n}\n",
    )]);
    let out = run(&["run", &entry_of(&linked)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the linked import refuses the selection"
    );
    assert!(
        text(&out.stderr).contains("zip"),
        "the refusal names the missing export: {}",
        text(&out.stderr)
    );
    fs::remove_dir_all(&linked).expect("the temp tree removes");
}

/// The generic count's free spelling lives behind the `coll_len`
/// seam: a bare `len` call refuses as an unknown name whose
/// did-you-mean spells the member form, the member spelling runs over
/// the core unchanged, and a user `fn len` declares and runs beside
/// the member tier (the receiver fallback keeping the disjoint
/// receivers straight).
#[test]
fn the_count_free_spelling_names_the_member_form() {
    let member = write_root("count-member", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  println(str(\"hello\".len()))\n  println(str([1, 2, 3].len()))\n  \
         0\n}\n",
    )]);
    let out = run(&["run", &entry_of(&member)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the member spelling runs over the core: {}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "5\n3\n", "both member receivers answer");
    fs::remove_dir_all(&member).expect("the temp tree removes");

    let bare = write_root("count-free", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  len([1, 2])\n}\n",
    )]);
    let out = run(&["run", &entry_of(&bare)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the free spelling refuses over the core"
    );
    let err = text(&out.stderr);
    assert!(
        err.contains("DS2004")
            && err.contains("unknown name `len`")
            && err.contains("did you mean the member form `xs.len()`"),
        "the refusal carries the member-form did-you-mean: {err}"
    );
    fs::remove_dir_all(&bare).expect("the temp tree removes");

    let user = write_root("count-user", &std_manifest(), &[(
        "app.ds",
        "fn len(xs: list[int]) -> int {\n  42\n}\n\nfn main() -> int {\n  println(str(len([1, \
         2])))\n  println(str(\"hello\".len()))\n  0\n}\n",
    )]);
    let out = run(&["run", &entry_of(&user)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the user fn of the retired spelling declares clean: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stdout),
        "42\n5\n",
        "the user fn takes its own receiver, the member the rest"
    );
    fs::remove_dir_all(&user).expect("the temp tree removes");
}

/// The pooled pair's dot spelling answers through the ambient
/// surface: the plain host runs the sequential interlock, the map
/// resolving and returning clean.
#[test]
fn the_pooled_pair_answers_through_the_dot_spelling() {
    let file = script(
        "pooled-surface",
        "fn main() -> list[int] {\n  const xs = [1, 2]\n  xs.par_map((x: int) => x * 2)\n}\n",
    );
    let entry = file.to_str().expect("temp path is UTF-8");
    let out = run(&["run", entry]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the pooled dot spelling answers: {}",
        text(&out.stderr)
    );
    fs::remove_dir_all(file.parent().expect("the temp dir")).expect("the temp tree removes");
}

/// The PRNG family's program text: the fixed-seed splitmix64 stream
/// over the bare spellings, three draws from state 0.
const PRNG_MAIN: &str = concat!(
    "fn main() -> int {\n",
    "  var s = 0\n",
    "  var i = 0\n",
    "  while i < 3 {\n",
    "    println(\"${rand(s)}\")\n",
    "    s = rand_next(s)\n",
    "    i += 1\n",
    "  }\n",
    "  0\n",
    "}\n",
);
const PRNG_OUT: &str = concat!(
    "-2152535657050944081\n",
    "7960286522194355700\n",
    "487617019471545679\n",
    "",
);

/// The seeded PRNG runs through a bare script's session (the family
/// composed back beside the shrunk core), cold and warm under the same
/// deterministic answer.
#[test]
fn the_prng_runs_through_the_bare_script() {
    let file = script("prng", PRNG_MAIN);
    let entry = file.to_str().expect("temp path is UTF-8");
    let cold = run(&["run", entry]);
    assert_eq!(
        cold.status.code(),
        Some(0),
        "the cold run exits 0: {}",
        text(&cold.stderr)
    );
    assert_eq!(text(&cold.stdout), PRNG_OUT, "the cold run answers");
    let warm = run(&["run", entry]);
    assert_eq!(warm.status.code(), Some(0), "the warm run exits 0");
    assert_eq!(
        text(&warm.stdout),
        PRNG_OUT,
        "the warm run answers identically"
    );
    fs::remove_dir_all(file.parent().expect("the temp dir")).expect("the temp tree removes");
}

/// The std-declared root keeps the boundary over the PRNG family too:
/// a bare use over the shrunk core refuses as an unknown name, while
/// the linked import binds the int-returning family (the scalar word
/// shape a linked call binds) and answers the same deterministic
/// stream.
#[test]
fn a_std_declared_root_refuses_bare_prng_and_binds_the_link() {
    // the bare spelling refuses over the core
    let bare = write_root("prng-core", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  rand(0)\n}\n",
    )]);
    let out = run(&["run", &entry_of(&bare)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the bare use over the core refuses"
    );
    assert!(
        text(&out.stderr).contains("unknown name `rand`"),
        "the refusal names the missing member: {}",
        text(&out.stderr)
    );
    fs::remove_dir_all(&bare).expect("the temp tree removes");

    // the linked import binds the family: the pure pair answering the
    // deterministic stream over the link
    let linked = write_root("prng-link", &std_manifest(), &[(
        "app.ds",
        concat!(
            "import @std (rand, rand_next)\n",
            "\n",
            "fn main() -> int {\n",
            "  var s = 0\n",
            "  var i = 0\n",
            "  while i < 3 {\n",
            "    println(\"${rand(s)}\")\n",
            "    s = rand_next(s)\n",
            "    i += 1\n",
            "  }\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&linked)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the linked run exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stdout),
        PRNG_OUT,
        "the PRNG family answers over the link"
    );
    fs::remove_dir_all(&linked).expect("the temp tree removes");

    // the time-stepped seed binds too: the world-carrying member runs
    // over the link (the wall-clock native routing by name), its value
    // the clock's — the run and its int rendering are the pin, never
    // the value
    let seeded = write_root("prng-seed-link", &std_manifest(), &[(
        "app.ds",
        concat!(
            "import @std (rand, rand_seed)\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"${rand(rand_seed())}\")\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&seeded)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the time-stepped linked run exits 0: {}",
        text(&out.stderr)
    );
    assert!(
        text(&out.stdout)
            .lines()
            .next()
            .is_some_and(|line| line.parse::<i64>().is_ok()),
        "the time-stepped draw renders an int over the link: {}",
        text(&out.stdout)
    );
    fs::remove_dir_all(&seeded).expect("the temp tree removes");
}

/// The list-side separator lives on the member tier in the ambient
/// core, so a std-declaring root carries it in the ambient band with no
/// import: the member spellings answer over either separator and the
/// empty list, while the free spelling refuses with the boundary
/// hint naming the member form and the linked selection refuses as a
/// non-exported name (the core's private seam).
#[test]
fn a_std_declared_root_serves_the_join_member_and_refuses_the_free_spelling() {
    let member = write_root("join-member", &std_manifest(), &[(
        "app.ds",
        concat!(
            "fn main() -> int {\n",
            "  const xs = [\"alpha\", \"beta\", \"gamma\"]\n",
            "  println(xs.join(','))\n",
            "  println(xs.join(\"-\"))\n",
            "  println(list[string]().join(\",\"))\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&member)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the member run exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stdout),
        "alpha,beta,gamma\nalpha-beta-gamma\n\n",
        "the join member answers over both separator kinds"
    );
    fs::remove_dir_all(&member).expect("the temp tree removes");

    let bare = write_root("join-free", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  join([\"a\"], \"-\")\n}\n",
    )]);
    let out = run(&["run", &entry_of(&bare)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the free spelling refuses over the core"
    );
    let err = text(&out.stderr);
    assert!(
        err.contains("DS2004") && err.contains("did you mean the member form `xs.join(sep)`"),
        "the refusal names the member spelling: {err}"
    );
    fs::remove_dir_all(&bare).expect("the temp tree removes");

    let linked = write_root("join-link", &std_manifest(), &[(
        "app.ds",
        "import @std (list_join)\n\nfn main() -> int {\n  0\n}\n",
    )]);
    let out = run(&["run", &entry_of(&linked)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the linked import refuses the selection"
    );
    let err = text(&out.stderr);
    assert!(
        err.contains("DS4018") && err.contains("`list_join`"),
        "the refusal names the non-exported seam: {err}"
    );
    fs::remove_dir_all(&linked).expect("the temp tree removes");
}

/// The format family lives on the scalar types' member tiers in the
/// ambient core, so a std-declaring root carries it in the ambient band
/// with no import: the member spellings answer over their receivers,
/// and the free spellings refuse with the boundary hint naming
/// the member form while the linked selection refuses as a non-exported
/// name (the core's private seam).
#[test]
fn a_std_declared_root_serves_the_format_family_members() {
    let member = write_root("format-member", &std_manifest(), &[(
        "app.ds",
        concat!(
            "fn main() -> int {\n",
            "  const n = 255\n",
            "  println(n.hex())\n",
            "  println(\"7\".pad_left(3, '0'))\n",
            "  println(\"7\".pad_right(3, '.'))\n",
            "  println((-9223372036854775807 - 1).hex())\n",
            "  println(9223372036854775807.hex())\n",
            "  println((-1).hex())\n",
            "  println(\"abcdef\".pad_left(3, '-'))\n",
            "  println(\"abcdef\".pad_right(3, '-'))\n",
            "  println(\"77\".pad_left(2, '0'))\n",
            "  println(\"7\".pad_left(2, '\u{e9}'))\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&member)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the member run exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stdout),
        "ff\n007\n7..\n-8000000000000000\n7fffffffffffffff\n-1\nabcdef\nabcdef\n77\n\u{e9}7\n",
        "the format family answers over its receivers"
    );
    fs::remove_dir_all(&member).expect("the temp tree removes");

    let bare = write_root("format-free", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  hex(255)\n}\n",
    )]);
    let out = run(&["run", &entry_of(&bare)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the free spelling refuses over the core"
    );
    let err = text(&out.stderr);
    assert!(
        err.contains("DS2004") && err.contains("did you mean the member form `n.hex()`"),
        "the refusal names the member spelling: {err}"
    );
    fs::remove_dir_all(&bare).expect("the temp tree removes");

    let linked = write_root("format-link", &std_manifest(), &[(
        "app.ds",
        "import @std (str_pad_left)\n\nfn main() -> int {\n  0\n}\n",
    )]);
    let out = run(&["run", &entry_of(&linked)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the linked import refuses the selection"
    );
    let err = text(&out.stderr);
    assert!(
        err.contains("DS4018") && err.contains("`str_pad_left`"),
        "the refusal names the non-exported seam: {err}"
    );
    fs::remove_dir_all(&linked).expect("the temp tree removes");
}

/// The zero-copy view sits on the string and view member tiers in the
/// ambient core, so a std-declaring root carries it in the ambient band
/// with no import: the constructor and the view's own members answer,
/// while the free spellings refuse with the boundary hint naming
/// the member form and the linked selection binds the shared ambient
/// declaration (the bundle's core member declares the same text the
/// registered ambient carries, one declaration by construction).
#[test]
fn a_std_declared_root_serves_the_view_members() {
    let member = write_root("view-member", &std_manifest(), &[(
        "app.ds",
        concat!(
            "fn main() -> int {\n",
            "  const base = \"hello, dreamscript world\"\n",
            "  match base.view(7, 12) {\n",
            "    none => println(\"no view\")\n",
            "    v => {\n",
            "      println(\"${v.len()} ${v.char_at(0).unwrap_or('?')}\") \n",
            "      println(\"${v.eq(\"dream\")} ${v.text()}\")\n",
            "    }\n",
            "  }\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&member)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the member run exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stdout),
        "5 d\ntrue dream\n",
        "the view members answer over the string and the view"
    );
    fs::remove_dir_all(&member).expect("the temp tree removes");

    let bare = write_root("view-free", &std_manifest(), &[(
        "app.ds",
        "fn main() -> int {\n  view_slice(\"abc\", 0, 1)\n}\n",
    )]);
    let out = run(&["run", &entry_of(&bare)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the free spelling refuses over the core"
    );
    let err = text(&out.stderr);
    assert!(
        err.contains("DS4017") && err.contains("`v.slice(start, end)`"),
        "the refusal names the member spelling: {err}"
    );
    fs::remove_dir_all(&bare).expect("the temp tree removes");

    let linked = write_root("view-link", &std_manifest(), &[(
        "app.ds",
        "import @std (string_view)\n\nfn main() -> int {\n  0\n}\n",
    )]);
    let out = run(&["run", &entry_of(&linked)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the linked selection binds the shared declaration: {}",
        text(&out.stderr)
    );
    fs::remove_dir_all(&linked).expect("the temp tree removes");
}

/// The timed race rides the ambient core with the pair it bounds, so a
/// std-declaring root serves it in the ambient band with no import: the
/// member answers the first arrival under its deadline, while the
/// linked selection refuses at the private race body's name (the core's
/// private seam).
#[test]
fn a_std_declared_root_serves_the_select_member() {
    let member = write_root("select-member", &std_manifest(), &[(
        "app.ds",
        concat!(
            "fn main() -> int {\n",
            "  const raced = [() => 5].select(500000000).err((e) => -1)\n",
            "  println(\"raced ${raced}\")\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let out = run(&["run", &entry_of(&member)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the member run exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "raced 5\n", "the select member answers");
    fs::remove_dir_all(&member).expect("the temp tree removes");

    let linked = write_root("select-link", &std_manifest(), &[(
        "app.ds",
        "import @std (select_race)\n\nfn main() -> int {\n  0\n}\n",
    )]);
    let out = run(&["run", &entry_of(&linked)]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the linked import refuses the selection"
    );
    let err = text(&out.stderr);
    assert!(
        err.contains("DS4018") && err.contains("`select_race`"),
        "the refusal names the non-exported seam: {err}"
    );
    fs::remove_dir_all(&linked).expect("the temp tree removes");
}

/// The UFCS free-first order pins across the string member tier's own
/// names: a user free fn whose first parameter takes the string
/// receiver takes the dot call for every member spelling alike — the
/// one order the route states (free functions first, then trait and
/// inherent methods). The same shape once answered member-first for
/// `len` alone.
#[test]
fn a_user_free_fn_wins_every_string_member_spelling() {
    let file = script(
        "free-first",
        concat!(
            "fn len(s: string) -> int { 99 }\n",
            "fn byte_len(s: string) -> int { 98 }\n",
            "fn trim(s: string) -> string { \"LOCAL\" }\n",
            "fn to_upper(s: string) -> string { \"UP\" }\n",
            "fn parse_int(s: string) -> string { \"local\" }\n",
            "fn contains(s: string, n: string) -> bool { true }\n",
            "fn get(s: string, i: int) -> int { 7 }\n",
            "println(\"${\"ab\".len()} ${\"ab\".byte_len()}\")\n",
            "println(\"${\"  x  \".trim()} ${\"ab\".to_upper()}\")\n",
            "println(\"${\"12\".parse_int()} ${\"ab\".contains(\"zz\")} ${\"ab\".get(0)}\")\n",
        ),
    );
    let out = run(&["run", file.to_str().expect("temp path is UTF-8")]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the free-first run exits 0: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stdout),
        "99 98\nLOCAL UP\nlocal true 7\n",
        "every member spelling keeps the free reading"
    );
    fs::remove_dir_all(file.parent().expect("the temp dir")).expect("the temp tree removes");
}
