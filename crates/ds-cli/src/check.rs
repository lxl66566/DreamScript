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
//! A directory argument names a package root: the `ds.pkg` inside
//! declares the package, the `main.ds` beside it is the entry, and the
//! verb checks the root's member set — the entry first, every linked
//! member beside it, the same set the package run composes. The root
//! stands alone: files and a root never share one invocation.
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
use clap::Args;
use ds_check::{DefKind, corpus};
use ds_diag::{Diagnostic, LabelStyle, Severity};
use ds_query::{
    Analyzed, BlockIndex, Db, DefId, DefIndex, EffectsOf, LinearityCheck, PackageId, ParseFile,
    PlatformCheck, Resolve, TypeOf,
};

// the host-shared focus and query helpers repl.rs publishes, the same
// pair dev.rs consumes
use crate::repl::{block_key_overflow, focus, query};
use crate::{
    package,
    report::{self, CompileArgs},
};

/// The `ds check` surface: the package's source files and the diagnostic
/// rendering.
#[derive(Debug, Args)]
pub struct CheckArgs {
    /// The .ds source files of the package, or one package root whose
    /// members check (the files share one namespace; required: the verb
    /// checks what it is given, never an empty package)
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// Check the files alone, without the stdlib ambient package member
    #[arg(long)]
    no_ambient: bool,
    #[command(flatten)]
    pub(crate) format: CompileArgs,
}

/// The check targets: the files as given, or one package root expanded
/// to its member set (the entry first, every linked member beside it —
/// the same set the package run composes, one namespace). A directory
/// argument names a package root and stands alone: the root's members
/// are the verb's target, never a file list beside it.
///
/// # Errors
///
/// A root that holds no ds.pkg or no entry file, and an invocation
/// naming a root beside other arguments.
fn targets(files: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut roots = files.iter().filter(|path| path.is_dir());
    let Some(root_arg) = roots.next() else {
        return Ok(files.to_vec());
    };
    if roots.next().is_some() || files.len() > 1 {
        bail!(
            "`{}` names a package root; it stands alone: ds check checks the root's members, \
             never a file list beside it",
            root_arg.display()
        );
    }
    let root = package::package_root(root_arg)?;
    let entry = package::root_entry(&root)?;
    package::root_member_files(&root, &entry)
}

/// One collected diagnostic plus its fatality.
struct Report {
    diag: Diagnostic,
    fatal: bool,
}

/// Checks one package: registers the sources, runs every check query over
/// them, prints the diagnostics, and reports fatality as the exit code.
pub fn check(args: &CheckArgs) -> Result<ExitCode> {
    let targets = targets(&args.files)?;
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
    for path in &targets {
        // The remaining wrong shape is the usual typo: every directory
        // argument resolved above, into its root's member set.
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
        files.push(if package::reads_as_script(path) {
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
        let fatal = diag.severity == Severity::Error && !exempt(&scopes, &diag);
        reports.push(Report { diag, fatal });
    }

    let resolved = query(db.get::<Resolve>(PackageId::new(0)), "resolve")?;
    for diag in &*resolved.diags {
        reports.push(Report {
            diag: diag.clone(),
            fatal: diag.severity == Severity::Error && !exempt(&scopes, diag),
        });
    }

    for &file in &files {
        let index = query(db.get::<BlockIndex>(file), "block index")?;
        for block in index.blocks.iter() {
            let Ok(def) = DefId::from_block(block.id) else {
                reports.push(Report {
                    diag: block_key_overflow(block),
                    fatal: false,
                });
                continue;
            };
            let typed = query(db.get::<TypeOf>(def), "type_of")?;
            for diag in &*typed.diags {
                reports.push(Report {
                    diag: diag.clone(),
                    fatal: diag.severity == Severity::Error && !exempt(&scopes, diag),
                });
            }
            let linear = query(db.get::<LinearityCheck>(def), "linearity_check")?;
            for diag in &*linear.diags {
                reports.push(Report {
                    diag: diag.clone(),
                    fatal: diag.severity == Severity::Error && !exempt(&scopes, diag),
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
            query(db.get::<EffectsOf>(DefIndex::new(raw)), "effects_of")?;
        }
    }

    // The platform check: world usage verified inside what the
    // package's platform declaration provides.
    let platform = query(db.get::<PlatformCheck>(PackageId::new(0)), "platform_check")?;
    for diag in &*platform.diags {
        reports.push(Report {
            diag: diag.clone(),
            fatal: diag.severity == Severity::Error && !exempt(&scopes, diag),
        });
    }

    // The pooled-body refusal: fork-join combinator element bodies
    // refuse the members a pooled drive cannot serve, never gated by
    // the host's pool opt-in.
    let analyzed = query(db.get::<Analyzed>(PackageId::new(0)), "analyzed")?;
    for diag in ds_check::check_pooled_bodies(&analyzed.analyzed, db.declared_rows()) {
        let fatal = diag.severity == Severity::Error && !exempt(&scopes, &diag);
        reports.push(Report { diag, fatal });
    }

    // The cancel placement refusal: a `cancel` the script entry reaches
    // with no nursery frame above it traps at run; the gate mirrors the
    // spawn placement demand at the check verb.
    for diag in ds_check::check_cancel_placement(&analyzed.analyzed) {
        let fatal = diag.severity == Severity::Error && !exempt(&scopes, &diag);
        reports.push(Report { diag, fatal });
    }

    // Source order per file: the focus span of each diagnostic, pass order
    // among equals.
    reports.sort_by_key(|report| focus(&report.diag));
    for report in &reports {
        report::emit_diagnostic(args.format.error_format, &report.diag, db.files());
    }

    if reports.iter().any(|report| report.fatal) {
        Ok(ExitCode::FAILURE)
    } else {
        Ok(ExitCode::SUCCESS)
    }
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
