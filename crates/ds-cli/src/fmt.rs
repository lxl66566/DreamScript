//! The `ds fmt` subcommand: rewrite .ds sources in place through the
//! zero-option formatter. A package root directory target formats the
//! package's own .ds files — the walked members and the `tests/` tree's
//! entries, the same walks `ds save` and `ds test` read. Each file
//! parses in the reading its own `ds
//! run` would take — the beside-a-manifest signal, one decision shared
//! with the run path: a file beside a `ds.pkg` reads library (the
//! package member grammar), a bare file reads the script entry, its
//! top-level statements folding into the synthesized `main` and
//! formatting back in their script shape, never a written `fn main`. A
//! file that parses both ways — a plain top-level `const` — formats
//! identically under either reading (the fold renders its statements
//! back at top level, in source order), so the signal changes no bytes;
//! it only keeps fmt from blessing what the file's own run refuses. A
//! script-reading failure refuses the file, exactly as the entry path
//! does. Syntax failures render through the ds-diag human renderer and
//! the file is left untouched; the exit code is 1 when any file failed
//! or, under `--check`, when any file would change.

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use ds_diag::{Diagnostic, Files, render};
use ds_fmt::{FormattedSource, format_source_tracked};
use ds_parse::{parse, parse_script};

/// The `ds fmt` surface: the files — or one package root whose own .ds
/// files format — and the CI gate. No style options — the formatter's
/// contract is zero of them.
#[derive(Debug, Args)]
pub struct FmtArgs {
    /// The .ds source files to format in place, or one package root
    /// whose members and tests format
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// Report the files that would change without writing; exit 1 when any would
    #[arg(long)]
    check: bool,
}

/// What one invocation did to one file.
enum Action {
    /// Rewritten in place.
    Formatted,
    /// Already canonical; nothing written.
    Unchanged,
    /// Would change; `--check` wrote nothing.
    WouldReformat,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Formatted => "formatted",
            Self::Unchanged => "unchanged",
            Self::WouldReformat => "would reformat",
        }
    }
}

/// Formats every given file, reporting one action line per file (stdout);
/// a failed file renders its diagnostics (stderr) but never stops the
/// others. Exit 1 when any file failed or, under `--check`, would change.
pub fn fmt(args: &FmtArgs) -> ExitCode {
    let targets = match fmt_targets(&args.files) {
        Ok(targets) => targets,
        Err(error) => {
            eprintln!("{error:#}");
            return ExitCode::FAILURE;
        },
    };
    let mut clean = true;
    for path in &targets {
        match format_file(path, args.check) {
            Ok(action) => {
                if matches!(action, Action::WouldReformat) {
                    clean = false;
                }
                println!("{} {}", action.label(), path.display());
            },
            // The diagnostics behind the summary are already on stderr.
            Err(error) => {
                clean = false;
                eprintln!("{error:#}");
            },
        }
    }
    if clean { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// The fmt targets: the files as given, or one package root expanded to
/// its own .ds files — the walked members (the set `ds save` bundles)
/// and the `tests/` tree's entries (the set `ds test` runs), ascending
/// path order. A directory argument names a package root and stands
/// alone: the root's files are the verb's targets, never a file list
/// beside it.
///
/// # Errors
///
/// A root that holds no ds.pkg, the tests tree's own refusals, and an
/// invocation naming a root beside other arguments.
fn fmt_targets(files: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut roots = files.iter().filter(|path| path.is_dir());
    let Some(root_arg) = roots.next() else {
        return Ok(files.to_vec());
    };
    if roots.next().is_some() || files.len() > 1 {
        bail!(
            "`{}` names a package root; it stands alone: ds fmt formats the root's own ds files, \
             never a file list beside it",
            root_arg.display()
        );
    }
    let root = crate::package::package_root(root_arg)?;
    let mut targets = crate::package::walk_sources(&root)?;
    targets.extend(crate::test::test_paths(&root)?);
    targets.sort();
    Ok(targets)
}

/// Formats one file: parse in the reading the beside-a-manifest signal
/// picks (the same answer `ds run` gives the same path), format, and
/// write back only when the output differs — an already-formatted file
/// is never touched.
fn format_file(path: &Path, check_only: bool) -> Result<Action> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("ds") => {},
        Some(ext) => {
            return Err(anyhow!(
                "`{}` has extension `{ext}`; ds fmt formats .ds sources",
                path.display()
            ));
        },
        None => {
            return Err(anyhow!(
                "`{}` has no extension; ds fmt formats .ds sources",
                path.display()
            ));
        },
    }
    let source =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut files = Files::new();
    let id = files.add_source(path.to_string_lossy().into_owned(), &source);
    // One reading per bytes, keyed on the run path's own signal (never
    // on whichever mode happens to parse): a bare file is the script
    // entry, a file beside a `ds.pkg` a package member. The old
    // try-library-fall-back-to-script pick read a file that parses both
    // ways — a plain top-level `const` — as a package declaration while
    // `ds run` folds it into the synthesized `main`, and formatted a
    // `const` beside a written `main` the entry reading refuses.
    let ast = if crate::package::reads_as_script(path) {
        parse_script(&files, id)
    } else {
        parse(&files, id)
    }
    .map_err(|diags| reject(&files, &diags, path))?;
    let formatted = format_source_tracked(&files, id, &ast);
    // The comparison and the write-back both speak the source's dominant
    // line ending: the canonical form is about layout, not EOL style, and
    // a CRLF workspace file is byte-stable under fmt instead of being
    // rewritten to LF wholesale.
    let written = with_source_newlines(&source, formatted);
    if written == source {
        return Ok(Action::Unchanged);
    }
    if check_only {
        return Ok(Action::WouldReformat);
    }
    std::fs::write(path, &written).with_context(|| format!("writing {}", path.display()))?;
    Ok(Action::Formatted)
}

/// Re-spells the formatted text with the source's dominant line ending:
/// the count of CRLF breaks vs bare-LF ones picks the winner (ties and
/// an all-LF file stay LF, the formatter's native spelling). Only layout
/// folds: the formatted text's verbatim ranges (string literals and
/// comments) keep their own bytes, so a literal's line endings survive a
/// mixed-EOL file byte for byte.
fn with_source_newlines(source: &str, formatted: FormattedSource) -> String {
    let bytes = source.as_bytes();
    let (mut crlf, mut lf) = (0usize, 0usize);
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => {
                crlf += 1;
                i += 2;
            },
            b'\n' => {
                lf += 1;
                i += 1;
            },
            _ => i += 1,
        }
    }
    if crlf <= lf {
        return formatted.text;
    }
    let text = &formatted.text;
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for &(start, end) in &formatted.verbatim {
        fold_bare_lf(&mut out, &text[pos..start]);
        out.push_str(&text[start..end]);
        pos = end;
    }
    fold_bare_lf(&mut out, &text[pos..]);
    out
}

/// Folds every bare-LF break to CRLF. Layout text never carries `\r`, so
/// each `\n` is a line break of its own.
fn fold_bare_lf(out: &mut String, text: &str) {
    for c in text.chars() {
        if c == '\n' {
            out.push_str("\r\n");
        } else {
            out.push(c);
        }
    }
}

/// Renders every syntax diagnostic to stderr and summarizes the report as
/// one error; the rendered diagnostics are the message.
fn reject(files: &Files, diags: &[Diagnostic], path: &Path) -> anyhow::Error {
    for diag in diags {
        eprint!("{}", render::human(diag, files));
    }
    anyhow!(
        "{}: {} syntax diagnostic(s); left unformatted",
        path.display(),
        diags.len()
    )
}
