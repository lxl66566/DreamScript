//! The parse-mode parity pins: one file, one reading, every verb. A
//! plain top-level `const` parses in BOTH modes — a package declaration
//! to the library grammar, the entry's folded `main` binding to the
//! script grammar — so the file sits exactly on the seam where a
//! try-library-first fmt pick answers differently than the run path.
//! The pins hold the beside-a-manifest signal (the run path's own
//! decision, one point shared by every verb) as the only mode choice:
//! fmt refuses what the entry reading refuses, formats what the
//! package reading keeps, and the two readings' canonical text
//! coincides wherever both parse.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

use ds_diag::{ErrorCode, Files};
use ds_parse::{ItemKind, parse, parse_script};

mod support;

/// Runs the built binary with a private cache root.
fn ds(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", support::shared_dir("ds-cli-parity-cache-"))
        .args(args)
        .output()
        .expect("the ds binary runs")
}

/// One scratch directory per test, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = support::guarded_dir(&format!("ds-cli-parity-{name}-"));
        Self(dir)
    }

    fn write(&self, name: &str, source: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, source).expect("the scratch source writes");
        path
    }
}

/// The overlap file whose two readings agree on every verb: a bare
/// top-level `const` checks clean as a package declaration, runs clean
/// as the entry's folded `main` binding, and formats unchanged under
/// the script reading fmt now takes — the same bytes, three verbs, one
/// verdict.
#[test]
fn an_overlap_file_answers_identically_on_every_verb() {
    let scratch = Scratch::new("overlap");
    let path = scratch.write("entry.ds", "const a = 1\n");
    let arg = path.to_str().expect("temp path is UTF-8");
    let out = ds(&["check", arg]);
    assert!(
        out.status.success(),
        "check: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = ds(&["run", arg]);
    assert!(
        out.status.success(),
        "run: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, [] as [u8; 0]);
    for verb in [vec!["fmt", "--check", arg], vec!["fmt", arg]] {
        let out = ds(&verb);
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(out.status.code(), Some(0), "{verb:?}: {stdout}");
        assert_eq!(stdout, format!("unchanged {}\n", path.display()));
    }
    assert_eq!(
        fs::read_to_string(&path).expect("the file stays"),
        "const a = 1\n"
    );
}

/// The signal, not the bytes, picks the reading: the same overlap
/// bytes beside a `ds.pkg` read library (the `const` stays a package
/// declaration beside the written `main`, which the script reading
/// would refuse), and bare they read the script entry — fmt answers
/// with the file's own run verdict on both sides of the signal.
#[test]
fn fmt_takes_the_run_paths_reading_beside_a_manifest() {
    let scratch = Scratch::new("signal");
    let source = "const a = 1\nfn main() -> () { print(\"pkg\") }\n";
    let pkg = scratch.0.join("pkg");
    fs::create_dir(&pkg).expect("the package dir creates");
    let pkg_main = pkg.join("main.ds");
    fs::write(&pkg_main, source).expect("the scratch source writes");
    fs::write(pkg.join("ds.pkg"), "name = \"app\"\nversion = \"0.1.0\"\n")
        .expect("the manifest writes");
    let pkg_arg = pkg_main.to_str().expect("temp path is UTF-8");
    // The package entry's own reading is library: the run proceeds, and
    // fmt keeps the file exactly as the package compile reads it.
    let out = ds(&["run", pkg_arg]);
    assert!(
        out.status.success(),
        "package run: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "pkg");
    let out = ds(&["fmt", "--check", pkg_arg]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("unchanged {}\n", pkg_main.display())
    );

    // The bare twin: identical bytes, no manifest — the entry reading,
    // which refuses the `const` beside the written `main`, is the
    // reading fmt refuses with too.
    let bare = scratch.write("bare.ds", source);
    let bare_arg = bare.to_str().expect("temp path is UTF-8");
    let out = ds(&["run", bare_arg]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("DS1015"),
        "the entry run refuses: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = ds(&["fmt", "--check", bare_arg]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("DS1015"),
        "fmt refuses the same refusal: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        fs::read_to_string(&bare).expect("the file is untouched"),
        source
    );
}

/// Both parses of the overlap source succeed and genuinely disagree on
/// the tree — the overlap is real — while the formatter renders both
/// readings to the same canonical text, so the mode choice is
/// byte-invisible wherever both modes parse.
#[test]
fn the_overlap_parses_both_ways_and_formats_identically() {
    let mut files = Files::new();
    let source = "const a = 1\nfn f() { a }\n";
    let file = files.add_source("overlap.ds", source);
    let library = parse(&files, file).expect("the library reading parses");
    let script = parse_script(&files, file).expect("the script reading parses");
    // The trees disagree: library keeps the `const` as the block's own
    // declaration ahead of the `fn` (a `fn` converts to a binding of
    // one lambda); script folds the `const` out of the block into the
    // synthesized `main` trailing the `fn` — no script item spans the
    // const's bytes, and the folded entry binding carries the
    // empty-span name no written node owns.
    let folded_main = |items: &[ds_parse::Item]| {
        items.iter().any(|item| {
            matches!(&item.kind, ItemKind::Local(local) if matches!(
                &local.pat,
                ds_parse::Pattern::Binding { name, .. } if name.name == "main" && name.span.is_empty()
            ))
        })
    };
    let binds = |items: &[ds_parse::Item], want: &str| {
        items.iter().any(|item| {
            matches!(&item.kind, ItemKind::Local(local) if matches!(
                &local.pat,
                ds_parse::Pattern::Binding { name, .. } if name.name == want
            ))
        })
    };
    assert!(
        binds(&library.blocks[0].items, "a"),
        "library keeps the const as the block's own declaration"
    );
    assert!(
        !binds(&script.blocks[0].items, "a"),
        "script folds the const out of the block"
    );
    assert!(
        binds(&script.blocks[0].items, "f"),
        "the fn stays a block declaration under the fold"
    );
    assert!(
        folded_main(&script.blocks[0].items),
        "the synthesized main rides the script tree"
    );
    assert!(
        !folded_main(&library.blocks[0].items),
        "the library tree synthesizes nothing"
    );
    // Both readings format to the same bytes — the source's own
    // canonical text.
    let library_text = ds_fmt::format_source(&files, file, &library);
    let script_text = ds_fmt::format_source(&files, file, &script);
    assert_eq!(library_text, source);
    assert_eq!(script_text, source);

    // A doc comment above the overlap const rides both readings to the
    // same line: item doc in the library tree, statement trivia in the
    // script tree.
    let source = "/// the answer\nconst a = 1\n";
    let file = files.add_source("doc.ds", source);
    let library = parse(&files, file).expect("the library reading parses");
    let script = parse_script(&files, file).expect("the script reading parses");
    assert_eq!(ds_fmt::format_source(&files, file, &library), source);
    assert_eq!(ds_fmt::format_source(&files, file, &script), source);

    // `##` groups of plain consts: the fold's statement groups render
    // back behind their separators, identical under both readings.
    let messy = "const  a=1\n## part two\nconst  b=2\n";
    let canonical = "const a = 1\n## part two\nconst b = 2\n";
    let file = files.add_source("groups.ds", messy);
    let library = parse(&files, file).expect("the library reading parses");
    let script = parse_script(&files, file).expect("the script reading parses");
    assert_eq!(ds_fmt::format_source(&files, file, &library), canonical);
    assert_eq!(ds_fmt::format_source(&files, file, &script), canonical);
}

/// The reverse overlap edge at the parse level: a top-level `const`
/// beside a written `main` parses library (a package's legal shape)
/// and refuses the script reading with the collision diagnostic — the
/// refusal fmt surfaces for a bare file instead of silently formatting
/// the package reading its own run refuses.
#[test]
fn the_const_beside_a_written_main_splits_the_modes() {
    let mut files = Files::new();
    let file = files.add_source("split.ds", "const a = 1\nfn main() { }\n");
    assert!(parse(&files, file).is_ok(), "the package reading parses");
    let diags = parse_script(&files, file).expect_err("the entry reading refuses");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ErrorCode::ScriptMainConflict);
}
