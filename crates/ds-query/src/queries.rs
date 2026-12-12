//! The front-end computes: parse, block index, the block-source seam, and
//! the linearity check.
//!
//! Dependency shape, top to bottom:
//!
//! * `parse` reads the `FileContent` input (through [`Ctx::file_content`]) and the `ds-diag`
//!   registry (through [`Ctx::files`]), and runs `ds-parse` in the file's registered reading
//!   (through [`Ctx::file_reading`]: library, or the entry reading whose top-level statements fold
//!   into the synthesized `main`). The value carries the tree and the diagnostics together: syntax
//!   errors are data, not engine errors, so a broken file does not poison dependents.
//! * `block_index` reads the parse result and maps the tree's block spans to [`BlockId`]s. When the
//!   parse failed (`ast: None`) it degrades to the `##` text scan below, so tooling keeps block
//!   structure — and the block-grain seam — for files with syntax errors.
//! * `block_source` reads the parse result and the block index and slices out one block's text. A
//!   block-grain consumer reads this value — not the file — so a file edit that leaves a block's
//!   text unchanged renews (not invalidates) that block's readers. No checker pass reads this grain
//!   yet: the resolve and check family is package-grain and re-derives on any parse move.
//! * `scope_index` reads the expanded and resolve values and runs the ds-check scope walk over the
//!   file's tree — the arm member-test rule reads the resolved package, and derive-synthesized
//!   items skip — keeping one frame per value scope the resolver pushes (with each binding's
//!   visible-from offset) — the substrate completion's position slice reads, so the walk runs once
//!   per file; an unparseable member file answers empty frames, and a registered display file (no
//!   package member) refuses the file grain.
//! * `expanded` reads every registered file's parse (and the file-set input through
//!   [`Ctx::members`]) and runs the ds-check derive expansion: the one place the package's trees
//!   expand, so every package-grain pass below checks the same synthesized impls. Package grain —
//!   any parse edit, and a derive attribute edit in particular, re-derives this value and
//!   everything reading it.
//! * `resolve` reads the expanded value and runs the ds-check collection and resolution passes over
//!   the expanded trees — expansion precedes resolution — so a derive-synthesized member resolves
//!   like a hand-written one. Every registered file is the package, a file whose parse failed
//!   contributes no declarations, and the value carries the namespace, per-file use tables, their
//!   reverse-edge index (every use of each resolved target, built in the same compute the tables
//!   are), and the expansion-refusal, collection, and resolution diagnostics; its dependency is the
//!   expansion alone, so the query invalidates at file grain and on registration through it
//!   (collection is package-wide, so any parse edit can change any resolution).
//! * `checked_package` reads the resolve and expanded values and runs the ds-check bidirectional
//!   pass over the expanded trees once, carrying the analyzer's whole bundle beside the package's
//!   check-family diagnostics and every top-level binding's rendered type. Package grain: its
//!   dependencies are the two values.
//! * `analyzed` reads the expansion as its identity anchor and slices the checked package's own
//!   bundle: the shared trees, namespace, resolutions, declaration tables, and typed result — the
//!   value the run path lowers from, over the expansion's own trees — so a round that reads both
//!   check-family queries runs the bidirectional pass once, and no consumer re-expands or
//!   re-resolves the queries' inputs. Package grain like `checked_package`.
//! * `package_linearity` reads the analyzed bundle and the expansion and runs the affine pass over
//!   the expansion's own trees — the same trees the check family checked — so a derive-synthesized
//!   impl body answers linearity facts like a hand-written one, computed from the bundle's own
//!   tables with no second expansion, resolution, or check. When the first tree is the stdlib
//!   ambient, the pass parks behind the process cell the ambient serve owns: the first query's walk
//!   fills it, later queries install it and walk only their own files. Package grain like
//!   `checked_package`: the expansion is the identity anchor (its recompute always counts as
//!   changed), the fact lists are the value's own renewal identity.
//! * `package_effects` reads the resolve and expanded values and runs the ds-check effects pass
//!   over the already collected and resolved expanded trees: the package is all registered files, a
//!   file whose parse failed contributes no tree (its definitions are absent). The file-set input
//!   rides along through the expansion, so registration invalidates every row too.
//! * `type_of` reads the checked package and slices one definition's story out of it: the
//!   declaration and body diagnostics whose primary labels address the definition's block, plus the
//!   solved type of each binding it holds. The slice's dependencies are the checked package and the
//!   definition file's block index, so deep verification walks three keys however many files or
//!   definitions the package has; a registered display file refuses the definition grain.
//! * `linearity_check` reads the package's `package_linearity` value and the block index, and
//!   slices out the definition's facts. Same per-definition dependency shape and membership door as
//!   `type_of`.
//! * `effects_of` reads `package_effects` and answers one definition's row by its package index.
//! * `platform_check` reads the expanded value and `package_effects`, and runs
//!   `ds_check::check_platform` over the same trees against the package's platform declaration.
//! * `pooled_check` reads the analyzed bundle and the fixed declared-row table, and runs
//!   `ds_check::check_pooled_bodies`: the pooled-body refusal the CLI compile seam and the editor's
//!   diagnostics publish alike. Package grain like `platform_check`.
//! * `cancel_check` reads the analyzed bundle and runs `ds_check::check_cancel_placement`: the
//!   script-entry cancel placement refusal the CLI check verb and compile seam, the editor's
//!   diagnostics, and the REPL's per-submission gate publish alike. Package grain like
//!   `platform_check`.
//!
//! [`Ctx::file_content`]: crate::Ctx::file_content
//! [`Ctx::members`]: crate::Ctx::members
//! [`Ctx::files`]: crate::Ctx::files

use std::sync::Arc;

use ds_diag::{Diagnostic, FileId, Span};
use ds_parse::Ast;

use crate::{
    db::Ctx,
    error::{Grain, QueryError},
    facts::{BlockFacts, primary_label_spans},
    key::{BlockId, DefId, PackageId, QueryKey},
    query::{BlockIndex, ParseFile},
    value::{
        AnalyzedOutput, BlockIndexOutput, BlockInfo, CancelCheckOutput, CheckedPackageOutput,
        ExpandedOutput, LinearityFacts, LinearityOutput, PackageEffectsOutput,
        PackageLinearityOutput, ParseOutput, PlatformCheckOutput, PooledCheckOutput, QueryValue,
        ResolveOutput, ScopeIndexOutput, TypeOfOutput,
    },
};

/// The door of the package-grain computes: the default package always
/// answers (every plain registration's home, the single-package hosts'
/// grain), and a minted package — an id some registration or member join
/// created — answers its own member set. An id no registration ever
/// minted refuses: answering another package's value under the caller's
/// key would be a wrong answer at the wrong grain, and the value itself
/// never says which package it came from.
fn open_package(ctx: &Ctx<'_>, package: PackageId) -> Result<(), QueryError> {
    if package == PackageId::new(0) || ctx.has_package(package) {
        return Ok(());
    }
    Err(QueryError::UnknownPackage(package))
}

/// The membership door of the fact queries: an unregistered file refuses
/// like every file query, and a registered non-member (a display file, the
/// import surface's span carrier) has no package facts to answer — the
/// package-grain passes walk the member set alone, so an empty value there
/// would read as "no bindings in scope" or "nothing typed".
fn member(ctx: &Ctx<'_>, file: FileId, grain: Grain) -> Result<(), QueryError> {
    if !ctx.is_registered(file) {
        return Err(QueryError::UnknownFile(file));
    }
    if !ctx.is_member(file) {
        return Err(QueryError::NonMember { file, grain });
    }
    Ok(())
}

/// The parsed trees of one package's members, in file order; a file
/// whose parse failed contributes no tree (its declarations are absent).
fn package_asts(ctx: &mut Ctx<'_>, package: PackageId) -> Result<Vec<Arc<Ast>>, QueryError> {
    let mut asts = Vec::new();
    for file in ctx.members(package) {
        if let Some(ast) = &ctx.get::<ParseFile>(file)?.ast {
            asts.push(Arc::clone(ast));
        }
    }
    Ok(asts)
}

/// The package's derive-expanded trees: every registered file's
/// parse through the ds-check expansion, the substrate the resolve and
/// check family below computes over — the one place the package's trees
/// expand, so every pass checks the same synthesized impls. Package
/// grain like `resolve`: the dependency is the whole parse set plus the
/// file-set input, so a derive attribute edit anywhere re-derives this
/// value. Renewal is tree equality (see [`ExpandedOutput`]): a parse
/// move whose trees recomputed identically stands on the memo, and the
/// resolve and check family below never recomputes with it.
pub(crate) fn expanded(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::Expanded(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    let asts = package_asts(ctx, package)?;
    let (asts, diags) = ds_meta::expand_owned(asts, &[]);
    Ok(QueryValue::Expanded(ExpandedOutput {
        asts: asts.into(),
        diags: diags.into(),
    }))
}

/// Name resolution for the package: the ds-check collection and
/// resolution passes over the expanded trees (the `expanded` value's),
/// so a derive-synthesized member resolves like a hand-written one; the
/// value's diagnostics carry the expansion's refusal classes ahead of
/// the collection and resolution ones. The value also carries the
/// tables' reverse edge (`UseIndex::build` in the same compute): uses
/// are fully materialized at this grain, so the def-to-uses index costs
/// one walk here and every reference request after is one lookup. The
/// [`PackageId`] key is the package grain: the id names the member
/// set the resolution walks, the real identity package loading mints
/// later.
// Package is a single-threaded collection; the Arc is the query value
// cache's shared-handle shape
#[allow(clippy::arc_with_non_send_sync)]
pub(crate) fn resolve(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::Resolve(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    let expanded = ctx.get::<crate::query::Expanded>(package)?;
    let (package, resolutions, diags) = ds_check::resolve_package(&expanded.asts);
    let uses = Arc::new(ds_check::UseIndex::build(&resolutions));
    let mut all = expanded.diags.to_vec();
    all.extend(diags);
    Ok(QueryValue::Resolve(ResolveOutput {
        package: Arc::new(package),
        resolutions: resolutions.into(),
        uses,
        diags: all.into(),
    }))
}

/// One file's local scope frames: the ds-check scope walk over the file's
/// derive-expanded tree, reading the resolved package's declared types so
/// arm patterns bind exactly as the resolver binds them (a bare arm
/// identifier naming a constructor type or the predeclared `none` is a
/// member test that binds nothing) and skipping derive-synthesized items,
/// whose minted spans lie inside the attributed declaration. Package
/// grain through the expansion and resolution like the resolve family:
/// the dependency is the whole expansion plus the resolved package, so
/// an edit anywhere re-derives this file's frames and renews them through
/// frame equality when the walk repeats itself; a member file whose parse
/// failed contributes no tree and answers empty frames, and a file the
/// registry never saw refuses like every other file-grain query — an empty
/// frame list there would read as "no bindings in scope". A registered
/// display file is no package member, so it refuses the file grain: the
/// editor's display band is published by the link pass, never queried here.
pub(crate) fn scope_index(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::ScopeIndex(file) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    member(ctx, file, Grain::File)?;
    let package = ctx.member_package(file);
    let expanded = ctx.get::<crate::query::Expanded>(package)?;
    let resolved = ctx.get::<crate::query::Resolve>(package)?;
    let frames = expanded
        .asts
        .iter()
        .find(|ast| ast.file == file)
        .map(|ast| ds_check::scope::scope_frames(ast, &resolved.package))
        .unwrap_or_default();
    Ok(QueryValue::ScopeIndex(ScopeIndexOutput {
        frames: frames.into(),
    }))
}

/// The block span of one definition: `DefId` packs `(file << 32) | block`
/// until real definition identity arrives, and a file's block indices are
/// dense in source order, so the block index is a direct lookup. The file
/// is the package member the slice is drawn from, so a registry file that
/// is no member refuses the definition grain here.
fn def_block(ctx: &mut Ctx<'_>, def: DefId) -> Result<(BlockId, Span), QueryError> {
    let file = FileId::new(u32::try_from(def.as_u64() >> 32).expect("the file field is 32 bits"));
    member(ctx, file, Grain::Definition)?;
    let block = BlockId {
        file,
        index: u32::try_from(def.as_u64() & 0xffff_ffff).expect("the block field is 32 bits"),
    };
    let index = ctx.get::<BlockIndex>(file)?;
    let span = index
        .blocks
        .get(block.index as usize)
        .map(|info| info.span)
        .ok_or(QueryError::UnknownBlock(block))?;
    Ok((block, span))
}

/// The `(fact index, span)` pairs of a placement list, for bucketing.
fn placement_spans(facts: impl Iterator<Item = Span>) -> Vec<(u32, Span)> {
    facts
        .enumerate()
        .map(|(index, span)| (u32::try_from(index).expect("fact count fits u32"), span))
        .collect()
}

/// The whole-package bidirectional check: the analyzer's bundle
/// over the package's expanded trees, after the collection and
/// resolution over the same trees. The substrate every definition's
/// typed story and the `analyzed` query's bundle both slice, so the pass
/// runs once per package however many check-family queries a round
/// reads; the value derives its own payloads — the check-family
/// diagnostics, the rendered type names, and the fact index that
/// buckets every definition and every diagnostic's primary label by the
/// block it addresses — off that one bundle.
pub(crate) fn checked_package(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::CheckedPackage(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    let resolved = ctx.get::<crate::query::Resolve>(package)?;
    let expanded = ctx.get::<crate::query::Expanded>(package)?;
    let bundle = ds_check::analyze_resolved(
        ctx.files(),
        expanded.asts,
        Arc::clone(&resolved.package),
        Arc::clone(&resolved.resolutions),
        resolved.diags.to_vec(),
        Arc::default(),
    );
    Ok(QueryValue::CheckedPackage(CheckedPackageOutput::new(
        bundle,
    )))
}

/// The analyzed package: the checked package's own bundle, sliced
/// — the one bidirectional run that value already paid serves both
/// check-family queries, so a keystroke a session reads both (the
/// editor's diagnostics plus a hover) checks the package once. The
/// expansion read is the identity anchor alone: the bundle's span-keyed
/// tables move only when the expansion does, and a renewal that pinned
/// the bundle against a shifted span would serve stale facts, so the
/// recompute keys on the expansion's renewal — a re-derivation that
/// renews changed moves the slices onto the fresh substrate the checked
/// package just built, and one that renews through tree equality leaves
/// the memo standing.
pub(crate) fn analyzed(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::Analyzed(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    // The expansion read is the identity anchor, not a data source: the
    // bundle below may renew against an unchanged identity while a
    // span-keyed fact moved, so the recompute keys on the expansion's
    // renewal.
    ctx.get::<crate::query::Expanded>(package)?;
    let checked = ctx.get::<crate::query::CheckedPackage>(package)?;
    Ok(QueryValue::Analyzed(AnalyzedOutput::new(
        checked.bundle.clone(),
    )))
}

/// The type story of one definition: a slice of the checked package
/// into the definition's block. `DefId` packs `(file << 32) | block` like
/// [`queries::linearity_check`](crate), so the definition is its block
/// until real definition identity arrives; a registered non-member file
/// refuses the definition grain ([`QueryError::NonMember`]).
///
/// A member file that fails to parse contributes no tree to the package,
/// so no diagnostic or binding address its blocks and every one of its
/// stories is empty: syntax diagnostics are the parse query's data and
/// flow through it.
pub(crate) fn type_of(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::TypeOf(def) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    let (block, _) = def_block(ctx, def)?;
    let checked = ctx.get::<crate::query::CheckedPackage>(ctx.member_package(block.file))?;
    let types = checked
        .facts
        .defs
        .slice(block)
        .into_iter()
        .filter_map(|raw| {
            let id = ds_check::DefId::from_raw(raw);
            let def = checked.package.def(id);
            checked
                .type_names
                .get(&id)
                .map(|ty| (def.name.clone(), ty.clone()))
        })
        .collect::<Vec<_>>()
        .into();
    let diags = checked
        .facts
        .diags
        .slice(block)
        .into_iter()
        .map(|at| checked.diags[at as usize].clone())
        .collect::<Vec<_>>()
        .into();
    Ok(QueryValue::TypeOf(TypeOfOutput { types, diags }))
}

/// The affine pass over the package's expanded trees: the
/// walk the run path lowers from, reusing the analyzed bundle's own
/// trees, namespace, resolutions, declaration tables, and binder facts,
/// so a derive-synthesized impl body answers linearity facts like a
/// hand-written one and no second expansion, resolution, or check runs.
/// A package whose first tree is the stdlib ambient walks it behind the
/// ambient serve's process park (see the compute below): the first
/// query's own walk fills the park at the ambient's file boundary, and
/// every later query in the process installs it and walks only its own
/// files — the same rows the one plain walk answers, since the fresh
/// analyze mints the ambient's namespace identically to the serve.
/// Package grain like `checked_package`: the bundle is the data substrate
/// and the expansion is the identity anchor — the bundle may renew
/// against an unchanged identity while a span-keyed fact moved, so the
/// pass re-derives whenever the expansion renews changed and renews
/// through its own fact lists (an expansion recompute that stood on
/// tree equality leaves this pass standing too). The fact index buckets every placement and
/// every diagnostic's primary label by the block it addresses, so a
/// definition's facts are one lookup.
pub(crate) fn package_linearity(
    ctx: &mut Ctx<'_>,
    key: QueryKey,
) -> Result<QueryValue, QueryError> {
    let QueryKey::PackageLinearity(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    // The expansion read is the identity anchor, not a data source: the
    // bundle below may renew against an unchanged identity while a
    // span-keyed fact moved, so the recompute keys on the expansion's
    // renewal.
    ctx.get::<crate::query::Expanded>(package)?;
    let analyzed = ctx.get::<crate::query::Analyzed>(package)?;
    let bundle = &analyzed.analyzed;
    // The ambient prefix parks behind the process cell the merged ambient
    // serve owns whenever the first tree is the standard first-registered
    // member: the first query's own walk fills the park at the file
    // boundary, and every later walk in the process (this session's next
    // edit, another session's, a run-path compile) installs it and walks
    // only its own files. The rows name spans and the park's definition
    // ids key a namespace every fresh analyze mints identically (the
    // serve-vs-fresh equivalence gates pin it), so the query host and the
    // run path share one park without either serving the other. A
    // package whose first tree is not the merged ambient keeps the plain
    // walk — the park must never fill over a boundary it did not walk,
    // nor install rows a different composition minted.
    let ambient_files = usize::from(bundle.asts.first().is_some_and(|ast| {
        ast.file == FileId::new(0)
            && ctx.file_content(ast.file).is_ok_and(|source| {
                ds_stdlib::AmbientShape::of(source.as_ref())
                    == Some(ds_stdlib::AmbientShape::Merged)
            })
    }));
    let lin = if ambient_files > 0 {
        ds_check::linearity_check_served(
            &bundle.asts,
            &bundle.package,
            &bundle.resolutions,
            &bundle.decls,
            &bundle.checked,
            ambient_files,
            ds_stdlib::ambient_linearity(),
        )
    } else {
        ds_check::linearity_check(
            &bundle.asts,
            &bundle.package,
            &bundle.resolutions,
            &bundle.decls,
            &bundle.checked,
        )
    };
    let blocks: Vec<(u32, Span)> = bundle
        .asts
        .iter()
        .flat_map(|ast| {
            ast.blocks
                .iter()
                .map(|block| (ast.file.as_u32(), block.span))
        })
        .collect();
    let facts = Arc::new(LinearityFacts {
        diags: BlockFacts::build(blocks.iter().copied(), primary_label_spans(&lin.diags)),
        moves: BlockFacts::build(
            blocks.iter().copied(),
            placement_spans(lin.moves.iter().map(|fact| fact.at)),
        ),
        drops: BlockFacts::build(
            blocks.iter().copied(),
            placement_spans(lin.drops.iter().map(|fact| fact.at)),
        ),
        last_uses: BlockFacts::build(
            blocks,
            placement_spans(lin.last_uses.iter().map(|fact| fact.at)),
        ),
    });
    Ok(QueryValue::PackageLinearity(PackageLinearityOutput {
        diags: lin.diags.into(),
        moves: lin.moves.into(),
        drops: lin.drops.into(),
        last_uses: lin.last_uses.into(),
        facts,
    }))
}

/// One definition's effect row: a slice of the package's computed
/// rows by the definition's package index ([`DefIndex`](crate::DefIndex)),
/// the grain distinct from its block key.
///
/// Package grain: the package's member set is the row table's input,
/// so an edit anywhere in it — or a member registered or joined
/// mid-session — moves the row memo's value and every reader
/// re-derives. One limit stays for the
/// `PackageConfig` seam: the ambient row table (`ds_check::DeclaredRows`)
/// is fixed when the database is built, so world rows flow only once the
/// platform declaration supplies it.
pub(crate) fn effects_of(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::EffectsOf(def) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    // The row table is per package and this key carries no package id
    // (the definition's package index is its only payload), so it
    // answers the default package's table — the single-package hosts'
    // grain. A multi-package host reads the package's own value.
    let effects = ctx.get::<crate::query::PackageEffects>(PackageId::new(0))?;
    effects
        .effects
        .of(ds_check::DefId::from_raw(def.as_u32()))
        .map(QueryValue::EffectRow)
        .ok_or(QueryError::NoEffectRow(def))
}

/// The package's effect rows: the ds-check effects pass over the
/// expanded trees, reusing the `resolve` value's collected package and
/// per-file resolutions (built over the same trees) instead of re-running
/// collection and resolution per file. Package grain like `resolve` — its
/// dependencies are the resolve and expanded values, and the declared-row
/// and capability tables are fixed database inputs. The analyzed value's
/// checked tables ride along, so an interpolation hole that staged an
/// implicit `show` dispatch unions the dispatched member's row — the
/// walk is resolution-driven and no surface name sits behind the
/// implicit call.
pub(crate) fn package_effects(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::PackageEffects(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    let resolved = ctx.get::<crate::query::Resolve>(package)?;
    let expanded = ctx.get::<crate::query::Expanded>(package)?;
    let analyzed = ctx.get::<crate::query::Analyzed>(package)?;
    let effects = ds_check::effects::effects_of_resolved(
        &expanded.asts[..],
        &resolved.package,
        &resolved.resolutions,
        &analyzed.analyzed.checked.hole_show_dispatches,
        ctx.declared_rows(),
        ctx.world_caps(),
    );
    Ok(QueryValue::PackageEffects(PackageEffectsOutput {
        effects: Arc::new(effects),
    }))
}

/// Parses one file with `ds-parse` in the file's registered reading: tree
/// plus diagnostics as one value. The reading is the registration-time
/// decision ([`Db::add_file`] library, [`Db::add_entry_file`] entry) the
/// CLI callers key on the same signal the run path reads, so a bare
/// file's check answers the reading its own run takes.
///
/// The ambient member is the one file with a shortcut: when the content is
/// the ambient source and the embedded blob verifies (source hash plus file
/// id), the precompiled tree serves in place of the parse — a pure cache,
/// every blob miss falling back to the fresh parse. The served tree carries
/// the derive expansion from artifact build time, so the `expanded`
/// compute's pass over it is the identity (expansion consumes derive
/// attributes, and an expanded tree has none) and its parse answers the
/// same expanded trees a fresh parse would expand to; the blob miss parses
/// pre-expansion and expands at query time, answering the same way. The
/// blob is a build-time constant, so the compute stays a pure function of
/// exactly two inputs — the file's `FileContent` read through
/// [`Ctx::file_content`], and its registration-time reading read through
/// [`Ctx::file_reading`]; nothing else in the context is read.
/// `ParseOutput::eq` (value.rs) compares the source text and the reading
/// on the strength of that purity: if this compute ever grows more inputs,
/// that equality must widen with it.
pub(crate) fn parse(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::ParseFile(file) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    let source = ctx.file_content(file)?;
    let reading = ctx.file_reading(file);
    let (ast, diagnostics) = match ds_stdlib::AmbientShape::of(source.as_ref()) {
        Some(shape) => match ds_stdlib::ambient_ast(file, shape) {
            Ok(ast) => (Some(ast), Vec::new()),
            Err(_) => parse_fresh(ctx, file, reading),
        },
        None => parse_fresh(ctx, file, reading),
    };
    Ok(QueryValue::ParseFile(ParseOutput {
        ast,
        diagnostics: Arc::from(diagnostics),
        source,
        reading,
    }))
}

/// The fresh-parse half of the parse compute: `ds-parse` over the file in
/// the registered reading — library grammar, or the entry reading whose
/// top-level statements fold into the synthesized `main` — tree plus
/// diagnostics as one value.
fn parse_fresh(
    ctx: &Ctx<'_>,
    file: FileId,
    reading: crate::value::FileReading,
) -> (Option<Arc<Ast>>, Vec<Diagnostic>) {
    let result = match reading {
        crate::value::FileReading::Library => ds_parse::parse(ctx.files(), file),
        crate::value::FileReading::EntryScript => ds_parse::parse_script(ctx.files(), file),
    };
    match result {
        Ok(ast) => (Some(Arc::new(ast)), Vec::new()),
        Err(diags) => (None, diags),
    }
}

/// The package's platform check: the package's computed rows
/// (rows plus world-capability attribution) verified inside what its
/// platform declaration provides. Package grain like `resolve` — the
/// dependencies are read through the `package_effects` and `expanded`
/// memos, so the effects pass and the expansion each run once.
pub(crate) fn platform_check(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::PlatformCheck(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    let effects = ctx.get::<crate::query::PackageEffects>(package)?;
    let expanded = ctx.get::<crate::query::Expanded>(package)?;
    let diags = ds_check::check_platform(&expanded.asts[..], &effects.effects);
    Ok(QueryValue::PlatformCheck(PlatformCheckOutput {
        diags: diags.into(),
    }))
}

/// The package's pooled-body refusal: every pooled call's (the
/// fork-join engine seams and the bodied members entering them,
/// recognized by resolved member identity) callable argument hunted for
/// the worker-diverging
/// members — the sibling-addressing fiber control natives and the
/// world surface — over the analyzed bundle, with the
/// declared-row table the effects pass reads (a callee whose declared row
/// carries `world` refuses). Package grain like `resolve` — the
/// dependency is the analyzed value alone, and the declared rows are
/// fixed database inputs.
pub(crate) fn pooled_check(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::PooledCheck(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    let analyzed = ctx.get::<crate::query::Analyzed>(package)?;
    let diags = ds_check::check_pooled_bodies(&analyzed.analyzed, ctx.declared_rows());
    Ok(QueryValue::PooledCheck(PooledCheckOutput {
        diags: diags.into(),
    }))
}

/// The package's cancel placement refusal: every `cancel` call the
/// script entry reaches with no nursery frame above it, walked over the
/// analyzed bundle (the entry's own path plus every plain callee it
/// reaches). Package grain like `resolve` — the dependency is the
/// analyzed value alone.
pub(crate) fn cancel_check(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::CancelCheck(package) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    open_package(ctx, package)?;
    let analyzed = ctx.get::<crate::query::Analyzed>(package)?;
    let diags = ds_check::check_cancel_placement(&analyzed.analyzed);
    Ok(QueryValue::CancelCheck(CancelCheckOutput {
        diags: diags.into(),
    }))
}

/// Indexes a file's blocks: tree spans when the parse succeeded, the `##`
/// scan when it failed.
pub(crate) fn block_index(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::BlockIndex(file) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    let parse = ctx.get::<ParseFile>(file)?;
    let blocks = match parse.ast.as_deref() {
        Some(ast) => ast
            .blocks
            .iter()
            .enumerate()
            .map(|(index, block)| BlockInfo {
                id: BlockId {
                    file,
                    index: u32::try_from(index).expect("block count overflows u32"),
                },
                span: block.span,
            })
            .collect::<Vec<_>>(),
        None => split_blocks(file, &parse.source),
    };
    Ok(QueryValue::BlockIndex(BlockIndexOutput {
        blocks: blocks.into(),
    }))
}

/// Slices one block's text out of the parse result: the seam a
/// block-grain consumer reads in place of the file. Contract unchanged
/// since the placeholder: the value is the block's source text, and text
/// equality is what renews that consumer on unrelated file edits. The
/// checker family is package-grain, so no such consumer exists yet.
pub(crate) fn block_source(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::BlockSource(block) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    let parse = ctx.get::<ParseFile>(block.file)?;
    let index = ctx.get::<BlockIndex>(block.file)?;
    let Some(info) = index.blocks.get(block.index as usize) else {
        return Err(QueryError::UnknownBlock(block));
    };
    let range = info.span.start as usize..info.span.end as usize;
    let text = parse.source.get(range).expect(
        "block spans are char boundaries (tree spans from the parser, scan spans from separator \
         token edges)",
    );
    Ok(QueryValue::BlockSource(Arc::from(text)))
}

/// Slices one definition's facts out of the package's linearity pass.
/// `DefId` packs `(file, block)` until the real definition table lands, so
/// the definition is its block and its facts are those the block's bucket
/// holds; a registered non-member file refuses the definition grain
/// ([`QueryError::NonMember`]).
///
/// A member file that fails to parse yields empty facts for every
/// definition: it contributes no tree to the expansion, so no fact
/// addresses its blocks.
pub(crate) fn linearity_check(ctx: &mut Ctx<'_>, key: QueryKey) -> Result<QueryValue, QueryError> {
    let QueryKey::LinearityCheck(def) = key else {
        return Err(QueryError::KindMismatch(key));
    };
    let (block, _) = def_block(ctx, def)?;
    let lin = ctx.get::<crate::query::PackageLinearity>(ctx.member_package(block.file))?;
    let diags = lin
        .facts
        .diags
        .slice(block)
        .into_iter()
        .map(|at| lin.diags[at as usize].clone())
        .collect::<Vec<_>>()
        .into();
    let moves = lin
        .facts
        .moves
        .slice(block)
        .into_iter()
        .map(|at| lin.moves[at as usize])
        .collect::<Vec<_>>()
        .into();
    let drops = lin
        .facts
        .drops
        .slice(block)
        .into_iter()
        .map(|at| lin.drops[at as usize])
        .collect::<Vec<_>>()
        .into();
    let last_uses = lin
        .facts
        .last_uses
        .slice(block)
        .into_iter()
        .map(|at| lin.last_uses[at as usize])
        .collect::<Vec<_>>()
        .into();
    Ok(QueryValue::LinearityCheck(LinearityOutput {
        diags,
        moves,
        drops,
        last_uses,
    }))
}

/// Lexical frames of the degraded block scan: the nested context the cursor
/// is inside. A separator is recognized only at the file level (empty
/// stack), mirroring the grammar's `sep_unit` at `file_blocks` level.
#[derive(Clone, Copy)]
enum ScanFrame {
    /// A code bracket `(`, `[`, or `{`.
    Open,
    /// An interpolation hole `${` inside a string.
    Hole,
    /// An ordinary string; single-line `[6.1]`, so a newline closes it.
    Str,
    /// A char or byte literal; single-line.
    Char,
    /// A raw string with `hashes` closing `#`s.
    Raw(usize),
    /// A line comment, to its newline.
    LineComment,
    /// A block comment, to `*/`.
    BlockComment,
}

/// The line-initial `##` block separator.
const SEPARATOR: &str = "##";

/// Splits `source` into blocks for files whose parse failed: a byte-level
/// scan aligned with the grammar's separator rule (`sep_unit` requires a
/// newline before `block_sep = "##" + rest of line`). A `##` separates
/// only where the grammar accepts one — at the file level, outside every
/// bracket, at column 0 — and never inside strings, raw strings, char
/// literals, interpolation holes, comments, brackets, or mid-line. The
/// separator owns the rest of its line; a leading separator opens an empty
/// first block; a file without separators is one block.
///
/// A block's extent runs from the newline ending the previous separator
/// line (its opening newline, as in the tree) to its last content byte —
/// the same rule the tree applies, so a file healing from scan to tree
/// keeps every intact block's text and renews its dependents instead of
/// recomputing them. Block 0 is the exception on the opening side: the
/// tree's `top_gap` eats the leading gap before the first item (it lives
/// outside `file_blocks`, unlike the gap after a separator, which the
/// first `file_block` owns), so block 0 opens at its first content byte.
/// Content is every byte outside comments, plus whitespace inside strings
/// and raw strings; horizontal whitespace, newlines, and comment lines
/// trailing an item stay outside the extent, exactly like the tree's span.
///
/// Residual approximation, inherent to scanning unparseable input: pairing
/// brackets and strings on a broken file can mis-lex (a stray closer pops a
/// bracket early; an unterminated raw string runs to end of input), and a
/// `##` hidden by such a mis-lex then goes unseen — degraded extents are
/// advisory until the file parses again and the tree takes over.
fn split_blocks(file: FileId, source: &str) -> Vec<BlockInfo> {
    let b = source.as_bytes();
    let mut blocks = Vec::new();
    let mut block_start = 0_u32;
    let mut content_end = 0_u32;
    // First content byte of block 0 (None while none was seen): the offset
    // the tree's block 0 opens at. An empty block 0 takes its position from
    // the push sites below instead.
    let mut first_content: Option<u32> = None;
    let mut stack: Vec<ScanFrame> = Vec::new();
    let mut i = 0_usize;
    while i < b.len() {
        let at = |n: usize| b.get(i + n).copied().unwrap_or(0);
        let prev = i.checked_sub(1).and_then(|p| b.get(p).copied());
        let boundary_prev = !matches!(prev, Some(c) if c.is_ascii_alphanumeric() || c == b'_');
        // A line-initial `##` at the file level opens a separator line.
        if stack.is_empty()
            && b.get(i..i + SEPARATOR.len()) == Some(SEPARATOR.as_bytes())
            && matches!(prev, None | Some(b'\n'))
        {
            let start = if blocks.is_empty() {
                match first_content {
                    // The tree's empty block 0 sits at the newline ending
                    // the leading gap (sep_unit claims it; top_gap stops
                    // right before).
                    Some(start) => start,
                    None => u32::try_from(i.saturating_sub(1)).expect("offset overflows u32"),
                }
            } else {
                block_start
            };
            blocks.push(BlockInfo {
                id: BlockId {
                    file,
                    index: u32::try_from(blocks.len()).expect("block count overflows u32"),
                },
                span: Span::new(file, start, content_end.max(start)),
            });
            // The separator owns the rest of its line; the newline ending
            // it opens the next block (the tree agrees).
            i = match b[i..].iter().position(|&c| c == b'\n') {
                Some(p) => i + p,
                None => b.len(),
            };
            block_start = u32::try_from(i).expect("offset overflows u32");
            content_end = block_start;
            continue;
        }
        // Content tracking for extent ends (see `content_end`'s contract).
        // A byte opening a comment is trivia, not content.
        match stack.last() {
            Some(ScanFrame::LineComment | ScanFrame::BlockComment) => {},
            Some(ScanFrame::Str | ScanFrame::Char | ScanFrame::Raw(..)) => {
                if blocks.is_empty() {
                    first_content.get_or_insert(u32::try_from(i).expect("offset overflows u32"));
                }
                content_end = u32::try_from(i + 1).expect("offset overflows u32");
            },
            _ if b[i] == b'/' && matches!(at(1), b'/' | b'*') => {},
            _ if matches!(b[i], b' ' | b'\t' | b'\n' | b'\r') => {},
            _ => {
                if blocks.is_empty() {
                    first_content.get_or_insert(u32::try_from(i).expect("offset overflows u32"));
                }
                content_end = u32::try_from(i + 1).expect("offset overflows u32");
            },
        }
        match stack.last().copied() {
            Some(ScanFrame::LineComment) => {
                if b[i] == b'\n' {
                    stack.pop();
                }
                i += 1;
            },
            Some(ScanFrame::BlockComment) => {
                if b[i] == b'*' && at(1) == b'/' {
                    stack.pop();
                    i += 2;
                } else {
                    i += 1;
                }
            },
            Some(ScanFrame::Str) => match b[i] {
                // Single-line [6.1]: resync at the newline.
                b'\n' => {
                    stack.pop();
                },
                b'\\' => i += 2,
                b'"' => {
                    stack.pop();
                    i += 1;
                },
                b'$' if at(1) == b'{' => {
                    stack.push(ScanFrame::Hole);
                    i += 2;
                },
                _ => i += 1,
            },
            Some(ScanFrame::Char) => match b[i] {
                b'\n' | b'\'' => {
                    stack.pop();
                    i += 1;
                },
                b'\\' => i += 2,
                _ => i += 1,
            },
            Some(ScanFrame::Raw(hashes)) => {
                if b[i] == b'"' {
                    let mut k = 0;
                    while b.get(i + 1 + k) == Some(&b'#') {
                        k += 1;
                    }
                    if k == hashes {
                        stack.pop();
                        i += 1 + k;
                    } else {
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            },
            // Code: inside a hole, inside brackets, or at the file level.
            Some(ScanFrame::Hole | ScanFrame::Open) | None => {
                match b[i] {
                    b'/' if at(1) == b'/' => {
                        stack.push(ScanFrame::LineComment);
                        i += 2;
                    },
                    b'/' if at(1) == b'*' => {
                        stack.push(ScanFrame::BlockComment);
                        i += 2;
                    },
                    b'"' => {
                        stack.push(ScanFrame::Str);
                        i += 1;
                    },
                    b'\'' => {
                        stack.push(ScanFrame::Char);
                        i += 1;
                    },
                    b'r' if boundary_prev && (at(1) == b'"' || at(1) == b'#') => {
                        let mut k = 0;
                        while at(1 + k) == b'#' {
                            k += 1;
                        }
                        stack.push(ScanFrame::Raw(k));
                        // Skip `r`, the hashes, and the opening quote.
                        i += 1 + k + 1;
                    },
                    b'b' if boundary_prev && at(1) == b'\'' => {
                        stack.push(ScanFrame::Char);
                        // Skip `b` and the opening quote.
                        i += 2;
                    },
                    b'{' | b'(' | b'[' => {
                        stack.push(ScanFrame::Open);
                        i += 1;
                    },
                    b'}' if matches!(stack.last(), Some(ScanFrame::Hole)) => {
                        stack.pop();
                        i += 1;
                    },
                    b')' | b']' | b'}' if matches!(stack.last(), Some(ScanFrame::Open)) => {
                        stack.pop();
                        i += 1;
                    },
                    _ => i += 1,
                }
            },
        }
    }
    let start = if blocks.is_empty() {
        match first_content {
            Some(start) => start,
            // An all-trivia file: the tree's single block sits at the end
            // of the gap, which is the end of input.
            None => u32::try_from(b.len()).expect("offset overflows u32"),
        }
    } else {
        block_start
    };
    blocks.push(BlockInfo {
        id: BlockId {
            file,
            index: u32::try_from(blocks.len()).expect("block count overflows u32"),
        },
        span: Span::new(file, start, content_end.max(start)),
    });
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Db, FileReading};

    /// The reading the registration states is the parse the compute
    /// answers: the same bytes registered library keep the top-level
    /// const a package declaration, registered as the entry file fold it
    /// into the synthesized `main` — and the reading rides the value's
    /// own identity, so equal sources under different readings stay
    /// distinct values.
    #[test]
    fn the_registered_reading_picks_the_parse() {
        let binds = |ast: &Ast, want: &str| {
            ast.blocks[0].items.iter().any(|item| {
                matches!(&item.kind, ds_parse::ItemKind::Local(local) if matches!(
                    &local.pat,
                    ds_parse::Pattern::Binding { name, .. } if name.name == want
                ))
            })
        };
        let source = "const a = 1\nfn f() { a }\n";

        let mut library = Db::new();
        let file = library.add_file("overlap.ds", source);
        let lib = library.get::<ParseFile>(file).unwrap();
        assert_eq!(lib.reading, FileReading::Library);
        let lib_ast = lib.ast.as_deref().unwrap();
        assert!(binds(lib_ast, "a"), "library keeps the const a declaration");
        assert!(!binds(lib_ast, "main"), "library synthesizes nothing");

        let mut entry = Db::new();
        let file = entry.add_entry_file("overlap.ds", source);
        let script = entry.get::<ParseFile>(file).unwrap();
        assert_eq!(script.reading, FileReading::EntryScript);
        let script_ast = script.ast.as_deref().unwrap();
        assert!(
            !binds(script_ast, "a"),
            "the fold moves the const out of the block"
        );
        assert!(
            binds(script_ast, "f"),
            "the fn stays a declaration under the fold"
        );
        assert!(
            binds(script_ast, "main"),
            "the entry reading synthesizes main"
        );

        // Equality widens with the reading: identical source text under
        // different readings is a different value.
        assert_eq!(lib, lib.clone());
        assert_ne!(lib, script);
    }

    fn spans(file: FileId, source: &str) -> Vec<(u32, u32)> {
        split_blocks(file, source)
            .into_iter()
            .map(|info| (info.span.start, info.span.end))
            .collect()
    }

    #[test]
    fn no_separators_is_one_block() {
        let spans = spans(FileId::new(0), "const a = 1\nconst b = a\n");
        assert_eq!(spans, vec![(0, 23)]);
    }

    #[test]
    fn separators_split_and_belong_to_no_block() {
        // "const a" [0,7), "##" [8,10), "const b" [11,18): the newline
        // ending a separator line opens the following block, and a block
        // ends at its last content byte.
        let spans = spans(FileId::new(0), "const a\n##\nconst b\n");
        assert_eq!(spans, vec![(0, 7), (10, 18)]);
    }

    #[test]
    fn leading_gap_before_block_0_stays_outside_the_extent() {
        // The tree's `top_gap` before `file_blocks` owns the leading gap;
        // block 0 opens at its first content byte under the scan too, so a
        // file healing from scan to tree renews block 0's dependents.
        let got = spans(FileId::new(0), "// header\nconst a = 1\n");
        assert_eq!(got, vec![(10, 21)]);
        let got = spans(FileId::new(0), "\nconst a = 1\n");
        assert_eq!(got, vec![(1, 12)]);
        let got = spans(FileId::new(0), "// h\nconst a = 1\n##\nconst b = 2\n");
        assert_eq!(got, vec![(5, 16), (19, 31)]);
    }

    #[test]
    fn leading_separator_opens_empty_first_block() {
        let spans = spans(FileId::new(0), "##\nconst b = 2\n");
        assert_eq!(spans, vec![(0, 0), (2, 14)]);
    }

    #[test]
    fn indented_hash_line_is_not_a_separator() {
        // Only column 0 separates; the grammar rejects the file outright,
        // and the scan keeps the line inside the preceding block.
        let src = "const a = 1\n  ##  \nconst b = 2\n";
        let end = u32::try_from(src.len() - 1).expect("source overflows u32 spans");
        let spans = spans(FileId::new(0), src);
        assert_eq!(spans, vec![(0, end)]);
    }

    #[test]
    fn mid_line_hash_is_not_a_separator() {
        // `item ##` never separates (the separator is line-initial).
        let src = "const a = x ##\nconst b = 2\n";
        let end = u32::try_from(src.len() - 1).expect("source overflows u32 spans");
        let got = spans(FileId::new(0), src);
        assert_eq!(got, vec![(0, end)]);
    }

    #[test]
    fn comment_line_before_a_separator_does_not_hide_it() {
        // The comment line is trivia before the separator: block 0 ends at
        // its item, block 1 opens at the separator line's newline and runs
        // to its own last content byte.
        let src = "const a = 1\n/* c */\n##\nconst b = 2\n";
        // "const a = 1" [0,11); "##" at [20,22); "const b = 2" [23,34).
        let got = spans(FileId::new(0), src);
        assert_eq!(got, vec![(0, 11), (22, 34)]);
    }

    #[test]
    fn separator_inside_a_line_comment_is_not_a_separator() {
        let src = "const a = 1 // ##\nconst b = 2\n";
        let end = u32::try_from(src.len() - 1).expect("source overflows u32 spans");
        let spans = spans(FileId::new(0), src);
        assert_eq!(spans, vec![(0, end)]);
    }

    #[test]
    fn separator_inside_a_string_is_not_a_separator() {
        let src = "const a = \"##\"\nconst b = 2\n";
        let end = u32::try_from(src.len() - 1).expect("source overflows u32 spans");
        let spans = spans(FileId::new(0), src);
        assert_eq!(spans, vec![(0, end)]);
    }

    #[test]
    fn separator_inside_a_raw_string_is_not_a_separator() {
        let src = "const a = r#\"##\"#\nconst b = 2\n";
        let end = u32::try_from(src.len() - 1).expect("source overflows u32 spans");
        let spans = spans(FileId::new(0), src);
        assert_eq!(spans, vec![(0, end)]);
    }

    #[test]
    fn separator_inside_brackets_is_not_a_separator() {
        // sep_unit lives at file level only; inside `{ }` the `##` is
        // body text (and the grammar rejects the file outright).
        let src = "fn f() { ##\nconst b = 2\n";
        let end = u32::try_from(src.len() - 1).expect("source overflows u32 spans");
        let spans = spans(FileId::new(0), src);
        assert_eq!(spans, vec![(0, end)]);
    }

    #[test]
    fn empty_file_is_one_empty_block() {
        let spans = spans(FileId::new(0), "");
        assert_eq!(spans, vec![(0, 0)]);
    }

    #[test]
    fn scan_mirrors_tree_block_indices() {
        // A file that later fails to parse degrades to the scan, so the
        // scan must number blocks exactly like the tree it replaces:
        // same count, and every item of tree block i lands in scan block i.
        // The spans must agree too, or healing from scan to tree would
        // spuriously invalidate the blocks whose text never changed.
        let sources = [
            "##\n",
            "##",
            "const a = 1\n",
            "##\nconst b = 2\n",
            "const a = 1\n##\n",
            "const a = 1\n## s\n",
            "##\nconst a = 1\n##\nconst b = 2\n##\n",
            "##\n##\ntag a\n",
            "// c\n##\nconst b = 2\n",
            "const a = 1\n\n##\n\nconst b = 2\n",
            "## one\nconst b = 2\n## two\nconst c = 3\n",
            "// header\nconst a = 1\n",
            "\n\nconst a = 1\n",
            "// h\nconst a = 1\n##\nconst b = 2\n",
            "// a\nconst x = 1 // tail\n##\nconst y = 2\n",
        ];
        for src in sources {
            let mut files = ds_diag::Files::new();
            let file = files.add_source("m.ds", src);
            let ast = ds_parse::parse(&files, file)
                .unwrap_or_else(|d| panic!("{src:?} fails to parse: {d:?}"));
            let scan = split_blocks(file, src);
            assert_eq!(scan.len(), ast.blocks.len(), "block count for {src:?}");
            let tree: Vec<(u32, u32)> = ast
                .blocks
                .iter()
                .map(|b| (b.span.start, b.span.end))
                .collect();
            let got: Vec<(u32, u32)> = scan.iter().map(|b| (b.span.start, b.span.end)).collect();
            assert_eq!(got, tree, "scan spans for {src:?}");
            for (i, block) in ast.blocks.iter().enumerate() {
                for item in &block.items {
                    let hit = scan
                        .iter()
                        .position(|b| {
                            b.span.start <= item.span.start && item.span.start < b.span.end
                        })
                        .unwrap_or_else(|| {
                            panic!("no scan block covers offset {} in {src:?}", item.span.start)
                        });
                    assert_eq!(
                        hit, i,
                        "item of tree block {i} in scan block {hit}: {src:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn block_ids_are_numbered_in_source_order() {
        let blocks = split_blocks(FileId::new(3), "const a = 1\n##\nconst b = 2\n");
        let ids: Vec<u32> = blocks.iter().map(|info| info.id.index).collect();
        assert_eq!(ids, vec![0, 1]);
        assert!(blocks.iter().all(|info| info.id.file.as_u32() == 3));
    }
}
