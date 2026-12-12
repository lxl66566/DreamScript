//! The check-vs-run parity differential leg, shared by the cargo-fuzz
//! target `fuzz_parity` and its nextest mirror
//! (`crates/ds-cli/tests/fuzz_parity.rs`), included by path so the target
//! and the mirror can never drift.
//!
//! Property: a program the checker admits must build. One .ds source runs
//! the single-package pipeline the CLI serves, in-process, through the
//! library crates: the script reading's parse, the ambient registration
//! (the merged composition, the host `die` provision beside it), the
//! derive-expanding analyze, the affine walk, the effect rows, the
//! platform, pooled-body, and cancel-placement gates, the comptime
//! evaluator, and lowering to a dsmod artifact written under the temp
//! dir. The import graph stays declarative — the check verb's own
//! composition (`ds check` never builds link surfaces), and a
//! manifest-free script's run takes the same graphless lowering — so a
//! multi-package probe resolves only what its own text admits; the link
//! seam's typed refusals need real linked surfaces and stay outside this
//! leg's reach.
//!
//! A check-stage refusal (syntax, the checker classes, the affine walk,
//! the corpus staging's scoping) is in parity by construction: both
//! verbs refuse the source. A build-stage refusal rides its
//! [`LowerError`]'s own face, exactly the CLI's rendering rule: a typed
//! code (`DS4025`-`DS4027` replay, `DS4029` linked tag row, `DS4030`
//! internal breach) or a spanned construct the CLI renders under
//! `DS4009` is a PARITY GAP — the checker admitted a program the build
//! refuses. The bare package-level refusals (no lowerable main, the
//! frame cap, the writer's rejection) carry no code and stay in parity:
//! the CLI renders them one line, codeless. A comptime fence refusal is
//! a build-stage refusal too; its codes are non-module, so it stays in
//! parity unless a module-class code ever rides one.
//!
//! The corpus staging rides with the check verb's fatality reading
//! (diagnostics confined to items staged away from `typecheck` are the
//! corpus's own noise, never fatal), so a staged conformance file
//! reaches the build stage and its staged-away items' lowering refusals
//! answer [`Verdict::Gap`] with the refusal's span inside the user
//! source; the mirror separates those corpus-owned refusals from the
//! carded classes it pins. The fuzz target keeps the strict reading: it
//! panics on every [`Verdict::Gap`], and a staged file reaching it is
//! triage's to explain.
//!
//! Termination rests on the pipeline's own budgets — the parser's
//! nesting and arrow caps, the checker's distribution caps, the comptime
//! fence's step and heap caps — the same invariants the CLI leans on; a
//! mirror's nextest slow period and a fuzz run's explicit `-timeout=`
//! are the outer walls, never this leg's.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::Arc,
};

use ds_check::{
    DeclaredRows, Effect, EffectRow,
    corpus::{self, ItemStage},
};
use ds_diag::{Diagnostic, ErrorClass, ErrorCode, FileId, Files, LabelStyle, Severity, render};
use ds_lower::{ComptimeValues, LowerError};
use ds_parse::parse_script;
use ds_stdlib::{AMBIENT_FILE, AmbientShape};

/// The parity verdict for one source.
#[derive(Debug)]
pub enum Verdict {
    /// No derivable module name, or a reserved one: the CLI never
    /// pipelines the source (its usage refusal precedes the pipeline).
    Skipped,
    /// Syntax errors: both stages refuse the source.
    ParseRefused,
    /// The check stage refused: this many fatal diagnostics. Only the
    /// mirror's census reads it, so the fuzz compilation alone leaves it
    /// unread (the shared-module allow).
    #[allow(dead_code)]
    CheckRefused { fatal: usize },
    /// The source checks clean and builds; the artifact landed at the
    /// temp path (the dsmod bytes the `ds build` seam would write). Only
    /// the mirror's census reads it, so the fuzz compilation alone leaves
    /// it unread (the shared-module allow).
    #[allow(dead_code)]
    Built { artifact: PathBuf },
    /// The source checks clean and the build refuses with no DS4xxx-class
    /// code: a comptime fence refusal (its non-module code, when coded)
    /// or a bare package-level refusal (no lowerable main, the frame
    /// cap, the writer's rejection). In parity by the charter sentence;
    /// the refusal's own line rides for the census. Only the mirror's
    /// census reads them, so the fuzz compilation alone leaves them
    /// unread (the shared-module allow).
    #[allow(dead_code)]
    BuildRefused { code: Option<String>, text: String },
    /// PARITY GAP: the source checks clean and the build refuses with a
    /// DS4xxx-class code.
    Gap(Gap),
}

/// A parity gap: the refusal's DS4xxx code, its rendered text verbatim
/// (the CLI's own human face, spans included), and the primary span's
/// byte offsets inside the user source when the refusal names it.
#[derive(Debug)]
pub struct Gap {
    /// The DS4xxx code the CLI renders the refusal under.
    pub code: String,
    /// The rendered refusal, verbatim.
    pub text: String,
    /// The primary label's byte range within the user source, when the
    /// refusal's primary span names it (a blamed or seeded span may name
    /// another member).
    pub at: Option<(u32, u32)>,
}

/// The host provision's member, verbatim the CLI's own declaration
/// (`ds-cli`'s source seam owns the spelling; an integration test and a
/// fuzz target cannot read a `pub(crate)` const, so the two-line text
/// rides here and the mirror's compile keeps the two in step through the
/// one seam the run contract serves: every entry session registers it).
const HOST_FILE: &str = "$host.ds";
const HOST_SOURCE: &str = "pub extern fn die(msg: string) -> never\n";

/// The stems the CLI refuses before any pipeline stage.
const RESERVED_STEMS: [&str; 2] = ["builtin", "std"];

/// The temp root the built artifacts land under; one dir for the whole
/// host, every artifact name derived from its source path, so a sweep
/// overwrites its own outputs and nothing accumulates per iteration.
fn artifact_root() -> PathBuf {
    std::env::temp_dir().join("ds-parity-artifacts")
}

/// The script module name the CLI derives: the display path's stem,
/// refused when empty, reserved, or the stdlib package's own.
fn module_name(display: &str) -> Option<String> {
    let stem = Path::new(display)
        .file_stem()?
        .to_string_lossy()
        .into_owned();
    if stem.is_empty() || RESERVED_STEMS.contains(&stem.as_str()) {
        return None;
    }
    Some(stem)
}

/// The artifact path for one source: the display path's separators
/// flattened, tail-truncated, suffixed with a digest of the full path so
/// distinct sources never collide and one source always overwrites
/// itself.
fn artifact_path(display: &str) -> PathBuf {
    let flat: String = display
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let mut hasher = DefaultHasher::new();
    display.hash(&mut hasher);
    let digest = hasher.finish();
    let tail: String = {
        let start = flat.len().saturating_sub(80);
        flat[start..].to_owned()
    };
    artifact_root().join(format!("{tail}-{digest:016x}.dsmod"))
}

/// The check verb's fatality over one diagnostic: a plain file is fully
/// fatal; a staged file's diagnostics confined to items staged away from
/// `typecheck` are the corpus's own noise. A diagnostic with no primary
/// label inside a staged file keeps the check verb's exempt reading; a
/// label naming another member never exempts.
fn exempt(scopes: Option<&[ItemStage]>, diag: &Diagnostic) -> bool {
    let Some(items) = scopes else {
        return false;
    };
    diag.labels
        .iter()
        .filter(|label| label.style == LabelStyle::Primary)
        .all(|label| {
            items.iter().any(|item| {
                label.span.file == item.span.file
                    && label.span.start >= item.span.start
                    && label.span.end <= item.span.end
                    && item.stage != "typecheck"
            })
        })
}

/// One gate's fatal count under the corpus staging.
fn fatal_of(scopes: Option<&[ItemStage]>, diags: &[Diagnostic]) -> usize {
    diags
        .iter()
        .filter(|diag| diag.severity == Severity::Error && !exempt(scopes, diag))
        .count()
}

/// One lowering failure's parity verdict, the CLI's own rendering rule
/// (`lower_diagnostic` at the compile seam): a typed code renders under
/// its own registered code, a spanned construct under `DS4009`, and a
/// package-level condition renders one bare line — never a gap.
fn lower_verdict(files: &Files, user: FileId, error: &LowerError) -> Verdict {
    let diagnostic = match (error.code(), error.span()) {
        (Some(code), at) => {
            let label = match error {
                LowerError::LinkedTagRow { .. } => "the import serving this row",
                _ => "the import replaying this body",
            };
            let diag = Diagnostic::error(code, error.to_string());
            Some(match at {
                Some(span) => diag.with_primary(span, label),
                None => diag,
            })
        },
        (None, Some(span)) => Some(
            Diagnostic::error(ErrorCode::LowerUnsupported, error.to_string())
                .with_primary(span, "outside the M3 lowering contract"),
        ),
        (None, None) => None,
    };
    let Some(diag) = diagnostic else {
        return Verdict::BuildRefused {
            code: None,
            text: error.to_string(),
        };
    };
    let at = diag
        .labels
        .iter()
        .find(|label| label.style == LabelStyle::Primary && label.span.file == user)
        .map(|label| (label.span.start, label.span.end));
    Verdict::Gap(Gap {
        code: diag.code.as_str().to_owned(),
        text: render::human(&diag, files),
        at,
    })
}

/// Drives one source through the pipeline. `display` names the file the
/// way the CLI would (its path; a script's stem becomes the module name),
/// so diagnostics render against it.
pub fn exercise(source: &str, display: &str) -> Verdict {
    let Some(name) = module_name(display) else {
        return Verdict::Skipped;
    };
    let hash = ds_mod::Hash128::compute(source.as_bytes());

    let mut files = Files::new();
    // the registration the entry session serves: the ambient's merged
    // composition first, the user source, the host provision last
    let ambient_id = files.add_source(AMBIENT_FILE, AmbientShape::Merged.source());
    let user_id = files.add_source(display, source);
    let host_id = files.add_source(HOST_FILE, HOST_SOURCE);
    let ambient = Arc::new(ds_parse::parse(&files, ambient_id).expect("the ambient parses"));
    let user = match parse_script(&files, user_id) {
        Ok(ast) => Arc::new(ast),
        Err(_) => return Verdict::ParseRefused,
    };
    let host = Arc::new(ds_parse::parse(&files, host_id).expect("the host provision parses"));
    let parsed = [ambient, user.clone(), host];

    let analyzed = ds_meta::analyze(&files, &parsed);
    let scopes = corpus::item_stages(source, &user);
    let mut fatal = fatal_of(scopes.as_deref(), &ds_stdlib::std_module_refusals(&parsed));
    fatal += fatal_of(scopes.as_deref(), &analyzed.checked.diags);
    if fatal > 0 {
        return Verdict::CheckRefused { fatal };
    }

    let linear = ds_check::linearity_check(
        &analyzed.asts,
        &analyzed.package,
        &analyzed.resolutions,
        &analyzed.decls,
        &analyzed.checked,
    );
    fatal += fatal_of(scopes.as_deref(), &linear.diags);

    // the rows the entry session declares: the ambient's table plus the
    // host provision's trap row for `die`
    let rows: DeclaredRows = ds_stdlib::declared_rows()
        .clone()
        .with("die", EffectRow::of(Effect::Trap));
    let effects = ds_check::effects::effects_of_resolved(
        &analyzed.asts,
        &analyzed.package,
        &analyzed.resolutions,
        &analyzed.checked.hole_show_dispatches,
        &rows,
        ds_stdlib::world_caps(),
    );
    fatal += fatal_of(
        scopes.as_deref(),
        &ds_check::check_platform(&analyzed.asts, &effects),
    );
    fatal += fatal_of(
        scopes.as_deref(),
        &ds_check::check_pooled_bodies(&analyzed, &rows),
    );
    fatal += fatal_of(
        scopes.as_deref(),
        &ds_check::check_cancel_placement(&analyzed),
    );
    if fatal > 0 {
        return Verdict::CheckRefused { fatal };
    }

    let comptime: ComptimeValues =
        match ds_comptime::evaluate(&name, hash, &analyzed.asts, &analyzed, &effects) {
            Ok(values) => values,
            Err(diags) => {
                // a module-class code on a comptime refusal would be a gap by
                // the same rule; today the fence's refusals are type-class
                if let Some(code) = diags
                    .iter()
                    .map(|diag| diag.code)
                    .find(|code| code.class() == ErrorClass::Module)
                {
                    let diag = Diagnostic::error(code, "the comptime fence refuses");
                    return Verdict::Gap(Gap {
                        code: code.as_str().to_owned(),
                        text: render::human(&diag, &files),
                        at: None,
                    });
                }
                return Verdict::BuildRefused {
                    code: diags.first().map(|diag| diag.code.as_str().to_owned()),
                    text: diags
                        .first()
                        .map_or(String::new(), |diag| diag.message.clone()),
                };
            },
        };

    match ds_lower::lower_with_comptime(
        &name,
        hash,
        &analyzed.asts,
        &analyzed,
        Some(&linear),
        &comptime,
    ) {
        Ok(lowered) => {
            let bytes = ds_mod::write(lowered.module());
            let artifact = artifact_path(display);
            std::fs::create_dir_all(artifact_root())
                .and_then(|()| std::fs::write(&artifact, &bytes))
                .expect("the artifact lands under the temp dir");
            Verdict::Built { artifact }
        },
        Err(error) => lower_verdict(&files, user_id, &error),
    }
}
