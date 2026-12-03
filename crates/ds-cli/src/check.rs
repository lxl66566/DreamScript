//! The `ds check` subcommand: the static checks over one package. The
//! given sources register in a query database and every check runs as a
//! memoized query — parse (syntax errors are data), resolve, the
//! bidirectional type check with refinement, the affine pass, and the
//! effect rows (computed, informational: the platform check decides what
//! they forbid). Diagnostics print through
//! the ds-diag renderers; the exit code is 0 when nothing fatal was
//! reported.
//!
//! The package is the stdlib ambient plus the files given: the merged
//! composition (ds-stdlib) registers as a package member before the
//! user's files — the one composition every front end serves — so the
//! @std faces and the migrated members resolve bare exactly as an entry
//! script session of `ds run` resolves them (no import needed for any
//! ambient name). `--no-ambient` checks the files alone — for
//! self-contained packages whose declarations would collide with the
//! ambient's single namespace.
//!
//! Each given file registers in the reading its own run takes — the
//! manifest-beside signal `ds run` and `ds fmt` key: a bare file is the
//! script entry, a file beside a `ds.pkg` a package member — so the same
//! bytes answer one question on every verb.
//!
//! The file arguments are required: a verb that names no target has
//! nothing to check, and it refuses with the usage diagnostic rather
//! than answering success over an empty package — the convention every
//! target-taking subcommand serves (a verb either requires its target
//! or carries an explicit documented default; it never silently checks
//! nothing).
//!
//! Fatality scoping mirrors the conformance gate
//! ([`ds_check::corpus`]): in a file carrying the corpus `// items:`
//! header, diagnostics confined to items staged away from `typecheck`
//! (run leftovers, intended rejections, later-milestone constructs) are
//! corpus-owned noise — printed, never fatal. Plain files are fully
//! fatal: nothing is staged.

use std::{path::PathBuf, process::ExitCode};

use anyhow::{Context, Result, bail};
use clap::{Args, ValueEnum};
use ds_check::{DefKind, corpus};
use ds_diag::{Diagnostic, LabelStyle, render};
use ds_query::{
    Analyzed, BlockIndex, Db, DefId, EffectsOf, LinearityCheck, PackageId, ParseFile,
    PlatformCheck, QueryError, Resolve, TypeOf,
};

/// The `ds check` surface: the package's source files and the diagnostic
/// rendering.
#[derive(Debug, Args)]
pub struct CheckArgs {
    /// One or more .ds source files of the package; the files share one
    /// namespace (required: the verb checks what it is given, never an
    /// empty package)
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// Check the files alone, without the stdlib ambient package member
    #[arg(long)]
    no_ambient: bool,
    /// How diagnostics render
    #[arg(long, value_enum, default_value = "human")]
    error_format: ErrorFormat,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum ErrorFormat {
    /// Plain text with source excerpts (the ds-diag human renderer)
    Human,
    /// One JSON object per line (the ds-diag json renderer)
    Json,
}

/// One collected diagnostic plus its fatality.
struct Report {
    diag: Diagnostic,
    fatal: bool,
}

/// Checks one package: registers the sources, runs every check query over
/// them, prints the diagnostics, and reports fatality as the exit code.
pub fn check(args: &CheckArgs) -> Result<ExitCode> {
    let mut db = if args.no_ambient {
        Db::new()
    } else {
        // The ambient's effect rows and world-capability
        // attributions ride the database's tables; a package
        // without the ambient gets the pure defaults.
        Db::with_declared_rows(ds_stdlib::declared_rows().clone())
            .with_world_caps(ds_stdlib::world_caps().clone())
    };
    let mut files = Vec::with_capacity(args.files.len() + 1);
    if !args.no_ambient {
        // The ambient is the package's first member: one namespace,
        // its declarations before the user's in collection order. The
        // registration is the merged composition — the one shape every
        // front end serves, the run path's included — so a bare use of
        // any migrated @std name checks clean without an import row,
        // matching `ds run` over the same file.
        files.push(db.add_file(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE));
    }
    for path in &args.files {
        // The two target shapes a user can pass by mistake answer in the
        // verb's own words instead of the OS error's: a directory is a
        // wrong-shaped target (`ds info` walks directories, `ds check`
        // does not), a missing path is the usual typo.
        if path.is_dir() {
            bail!(
                "`{}` is a directory; ds check reads .ds source files",
                path.display()
            );
        }
        if !path.exists() {
            bail!("`{}` does not exist", path.display());
        }
        let source =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        // The file's reading is the one its own run takes, keyed on the
        // same manifest-beside signal `ds run` and `ds fmt` read: a bare
        // file is the script entry (top-level statements fold into the
        // synthesized `main`), a file beside a `ds.pkg` is a package
        // member. One reading per bytes, every verb.
        let name = path.to_string_lossy().into_owned();
        files.push(if crate::package::reads_as_script(path) {
            db.add_entry_file(name, &source)
        } else {
            db.add_file(name, &source)
        });
    }

    let mut reports = Vec::new();
    // Per-file item stages: the corpus scoping, `None` for plain files.
    let mut scopes: Vec<Option<Vec<corpus::ItemStage>>> = Vec::with_capacity(files.len());
    let mut asts: Vec<std::sync::Arc<ds_parse::Ast>> = Vec::with_capacity(files.len());
    for &file in &files {
        let parse = query(db.get::<ParseFile>(file), "parse")?;
        reports.extend(parse.diagnostics.iter().map(|diag| Report {
            diag: diag.clone(),
            // Syntax errors always gate: no stage owns broken syntax.
            fatal: true,
        }));
        if let Some(ast) = &parse.ast {
            asts.push(std::sync::Arc::clone(ast));
        }
        scopes.push(
            parse
                .ast
                .as_deref()
                .and_then(|ast| corpus::item_stages(&parse.source, ast)),
        );
    }
    // The reserved package's module vocabulary: a `@std/<module>` import
    // segment naming no public module refuses at the import, the same rule
    // the run path's import surfaces apply.
    for diag in ds_stdlib::std_module_refusals(&asts) {
        let fatal = !exempt(&scopes, &diag);
        reports.push(Report { diag, fatal });
    }

    let resolved = query(db.get::<Resolve>(PackageId::new(0)), "resolve")?;
    for diag in &*resolved.diags {
        reports.push(Report {
            diag: diag.clone(),
            fatal: !exempt(&scopes, diag),
        });
    }

    for &file in &files {
        let index = query(db.get::<BlockIndex>(file), "block index")?;
        for block in index.blocks.iter() {
            let Ok(def) = DefId::from_block(block.id) else {
                reports.push(Report {
                    diag: crate::repl::block_key_overflow(block),
                    fatal: true,
                });
                continue;
            };
            let typed = query(db.get::<TypeOf>(def), "type_of")?;
            for diag in &*typed.diags {
                reports.push(Report {
                    diag: diag.clone(),
                    fatal: !exempt(&scopes, diag),
                });
            }
            let linear = query(db.get::<LinearityCheck>(def), "linearity_check")?;
            for diag in &*linear.diags {
                reports.push(Report {
                    diag: diag.clone(),
                    fatal: !exempt(&scopes, diag),
                });
            }
        }
    }

    // Effect rows: computed for information. Value-kind definitions
    // only — type-level declarations carry no row.
    for def in 0..resolved.package.len() {
        let raw = u32::try_from(def).expect("definition count fits u32");
        if matches!(
            resolved.package.def(ds_check::DefId::from_raw(raw)).kind,
            DefKind::Fn | DefKind::Const | DefKind::Var
        ) {
            query(db.get::<EffectsOf>(DefId::new(raw)), "effects_of")?;
        }
    }

    // The platform check: world usage verified inside what the
    // package's platform declaration provides.
    let platform = query(db.get::<PlatformCheck>(PackageId::new(0)), "platform_check")?;
    for diag in &*platform.diags {
        reports.push(Report {
            diag: diag.clone(),
            fatal: !exempt(&scopes, diag),
        });
    }

    // The pooled-body refusal: fork-join combinator element bodies
    // refuse the members a pooled drive cannot serve, never gated by
    // the host's pool opt-in.
    let analyzed = query(db.get::<Analyzed>(PackageId::new(0)), "analyzed")?;
    for diag in ds_check::check_pooled_bodies(&analyzed.analyzed, db.declared_rows()) {
        let fatal = !exempt(&scopes, &diag);
        reports.push(Report { diag, fatal });
    }

    // Source order per file: the focus span of each diagnostic, pass order
    // among equals.
    reports.sort_by_key(|report| focus(&report.diag));
    for report in &reports {
        match args.error_format {
            ErrorFormat::Human => eprint!("{}", render::human(&report.diag, db.files())),
            ErrorFormat::Json => eprintln!("{}", render::to_json(&report.diag, db.files())),
        }
    }

    if reports.iter().any(|report| report.fatal) {
        Ok(ExitCode::FAILURE)
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

/// Sort key of one diagnostic: the focus span (primary label, else
/// first), grouping by file then source position; a labelless diagnostic
/// sorts last.
fn focus(diag: &Diagnostic) -> (u32, u32, u32) {
    diag.labels
        .iter()
        .find(|label| label.style == LabelStyle::Primary)
        .or_else(|| diag.labels.first())
        .map_or((u32::MAX, u32::MAX, u32::MAX), |label| {
            (label.span.file.as_u32(), label.span.start, label.span.end)
        })
}

/// Whether the diagnostic's primary label lies inside an item the
/// corpus stages away from `typecheck` — run leftovers, intended
/// rejections, later-milestone constructs. The primary span names the
/// item that owns the rejection; secondary labels are evidence the
/// rejection carries (a naming label may point at another file's
/// declaration, the ambient's included, which stages nothing), so they
/// never gate the exemption. Only `typecheck` items gate the check;
/// a file with no `// items:` header stages nothing, so its diagnostics
/// are never exempt; a diagnostic with no primary label keeps today's
/// exempt reading.
fn exempt(scopes: &[Option<Vec<corpus::ItemStage>>], diag: &Diagnostic) -> bool {
    let mut primary = diag
        .labels
        .iter()
        .filter(|label| label.style == LabelStyle::Primary);
    primary.all(|label| {
        scopes
            .get(label.span.file.as_u32() as usize)
            .and_then(Option::as_deref)
            .is_some_and(|items| {
                items.iter().any(|item| {
                    label.span.file == item.span.file
                        && label.span.start >= item.span.start
                        && label.span.end <= item.span.end
                        && item.stage != "typecheck"
                })
            })
    })
}

/// One query failure, self-describing with the pass that failed.
fn query<T>(result: Result<T, QueryError>, pass: &str) -> Result<T> {
    result.with_context(|| format!("{pass} query failed"))
}
