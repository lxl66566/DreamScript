//! Values produced by queries.

use std::{fmt, sync::Arc};

use ds_check::{
    Analyzed, EffectRow, Effects, ScopeFrame,
    linearity::{DropSite, LastUse, Move},
    resolve::{Package, Resolutions},
};
use ds_diag::{Diagnostic, Span};
use ds_parse::Ast;

use crate::{
    facts::{BlockFacts, primary_label_spans},
    key::BlockId,
};

/// The reading a file's parse takes: the package-member grammar, or the
/// entry reading whose top-level statements fold into the synthesized
/// `main`. The registration states it ([`Db::add_file`] library,
/// [`Db::add_entry_file`] entry) and the parse compute consumes it, so
/// one registration-level decision answers every consumer the same way.
///
/// [`Db::add_file`]: crate::Db::add_file
/// [`Db::add_entry_file`]: crate::Db::add_entry_file
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileReading {
    /// The package-member grammar: top-level declarations only.
    Library,
    /// The entry reading: top-level statements and plain bindings fold
    /// into the synthesized `main`.
    EntryScript,
}

/// Result of the [`ParseFile`](crate::QueryKey::ParseFile) query.
///
/// Parse failures are data, not engine errors: a syntax-broken file still
/// produces a value (with `ast: None` and the diagnostics), so dependents
/// such as the block index keep working for the rest of the file instead of
/// being poisoned by an error.
///
/// [`Ast`] implements neither `PartialEq` nor `Eq`, so [`ParseOutput`]
/// defines equality by source text and reading. That is sound only because
/// the parse compute (`queries::parse`) is a pure function of exactly two
/// inputs — the file's `FileContent` and its registration-time reading,
/// nothing else in [`Ctx`](crate::Ctx) — so equal inputs yield identical
/// trees and diagnostics and renewal never misses a change. The two facts
/// are one contract split across two files: if the parse compute ever
/// reads more, this equality must widen with it.
#[derive(Clone, Debug)]
pub struct ParseOutput {
    /// The parsed tree, or `None` when the source had syntax errors.
    pub ast: Option<Arc<Ast>>,
    /// Syntax diagnostics; empty on a clean parse.
    pub diagnostics: Arc<[Diagnostic]>,
    /// The source the tree was parsed from; also the block-source substrate.
    pub source: Arc<str>,
    /// The reading the tree was parsed under; part of the value's identity.
    pub reading: FileReading,
}

impl PartialEq for ParseOutput {
    // Source and reading equality stand in for whole-value equality; see
    // the type docs for the purity contract this leans on. Sharing the
    // source arc is the one case that answers without reading the text.
    fn eq(&self, other: &Self) -> bool {
        self.reading == other.reading
            && (Arc::ptr_eq(&self.source, &other.source) || self.source == other.source)
    }
}

impl Eq for ParseOutput {}

/// One block of a file: identity plus the byte span of its source text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockInfo {
    /// The block's identity.
    pub id: BlockId,
    /// Byte range of the block within the file. Tree-derived when the parse
    /// succeeded (item extents per the grammar's `file_block` spans); the
    /// `##` text-scan extents when it failed.
    pub span: Span,
}

/// Result of the [`BlockIndex`](crate::QueryKey::BlockIndex) query: the
/// file's blocks in source order, mapping byte spans to blocks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BlockIndexOutput {
    /// Blocks in source order; every file has at least one. Shared like
    /// the parse payload: a memo hit clones the arc, not the blocks.
    pub blocks: Arc<[BlockInfo]>,
}

/// Result of the [`ScopeIndex`](crate::QueryKey::ScopeIndex) query: one
/// file's local scope frames, shared so a memo hit clones the arc, not
/// the frames. Package-level declarations need no frames: they are the
/// [`Resolve`](crate::QueryValue::Resolve) value's own table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScopeIndexOutput {
    /// The file's scope frames in walk order.
    pub frames: Arc<[ScopeFrame]>,
}

/// Result of the [`LinearityCheck`](crate::QueryKey::LinearityCheck)
/// query: the linearity facts of one definition — the diagnostics and
/// placements whose spans address its block, sliced out of the package
/// pass.
///
/// The slice is defined by primary spans: a diagnostic belongs to the
/// definition its primary label addresses, so the two-span `DS3001`
/// (moved here / used again) lands with the definition doing the second
/// use even when its first use was passed a value from elsewhere.
#[derive(Clone, Debug)]
pub struct LinearityOutput {
    /// Linearity diagnostics addressing this definition. Shared like the
    /// parse payload: memo hits clone the arc, not the diagnostics.
    pub diags: Arc<[Diagnostic]>,
    /// Consuming uses of owned non-copyable bindings in this definition.
    pub moves: Arc<[Move]>,
    /// Scope-exit deaths in this definition where deinit must run.
    pub drops: Arc<[DropSite]>,
    /// Final uses in this definition, borrowed or consuming.
    pub last_uses: Arc<[LastUse]>,
}

/// Compare two shared payloads by mutation identity first: a memo hit hands
/// out the same arc, so pointer identity answers before the contents walk.
fn same_arc<T: ?Sized + PartialEq>(left: &Arc<T>, right: &Arc<T>) -> bool {
    Arc::ptr_eq(left, right) || left == right
}

impl PartialEq for LinearityOutput {
    // Identity: the fact lists whole. Every field of a diagnostic is a fact a
    // consumer publishes — the severity styles the client's marker, the label
    // texts and notes render beside the excerpts, the suggestions render as
    // edits — so a list that moved any of them is a different answer, however
    // the slices are attributed.
    fn eq(&self, other: &Self) -> bool {
        self.diags == other.diags
            && self.moves == other.moves
            && self.drops == other.drops
            && self.last_uses == other.last_uses
    }
}

impl Eq for LinearityOutput {}

/// Result of the [`PackageLinearity`](crate::QueryKey::PackageLinearity)
/// query: the affine pass over the package's derive-expanded
/// trees, the substrate every definition's [`LinearityOutput`] slices. The
/// fact lists are shared, so a memo hit clones arcs, not the facts.
///
/// Renewal identity: the fact lists themselves. The pass reads the analyzed
/// bundle for its tables, but the bundle may renew against an unchanged
/// identity while a span-keyed fact moved, so the dependency set also
/// carries the expansion — which renews through tree equality, so an
/// expansion recompute that stood there leaves this pass standing — and
/// the pass re-derives when the expansion renews changed, renewing only
/// when its own facts compare equal.
#[derive(Clone, Debug)]
pub struct PackageLinearityOutput {
    /// Diagnostics in walk order.
    pub diags: Arc<[Diagnostic]>,
    /// Consuming uses of owned non-copyable bindings.
    pub moves: Arc<[Move]>,
    /// Scope-exit deaths of live owned non-copyable bindings.
    pub drops: Arc<[DropSite]>,
    /// The final use of every tracked binding.
    pub last_uses: Arc<[LastUse]>,
    /// The block-grain index of those four lists, built from the same walk:
    /// a definition's facts are one bucket, not a scan of the whole file.
    pub(crate) facts: Arc<LinearityFacts>,
}

/// The block-grain index of the package's affine pass.
#[derive(Clone, Debug, Default)]
pub(crate) struct LinearityFacts {
    /// Diagnostics, by index into [`PackageLinearityOutput::diags`].
    pub(crate) diags: BlockFacts,
    /// Moves, by index into [`PackageLinearityOutput::moves`].
    pub(crate) moves: BlockFacts,
    /// Drop sites, by index into [`PackageLinearityOutput::drops`].
    pub(crate) drops: BlockFacts,
    /// Final uses, by index into [`PackageLinearityOutput::last_uses`].
    pub(crate) last_uses: BlockFacts,
}

impl PartialEq for PackageLinearityOutput {
    // Identity: the fact lists whole, as the per-definition slice compares
    // them; the block-grain index is derived from these lists and the trees.
    fn eq(&self, other: &Self) -> bool {
        self.diags == other.diags
            && self.moves == other.moves
            && self.drops == other.drops
            && self.last_uses == other.last_uses
    }
}

impl Eq for PackageLinearityOutput {}

impl PackageLinearityOutput {
    /// The walk's rows as the checker's own pass result: the handoff an
    /// embedder that lowers from the queries passes to the lowerer's
    /// precomputed-facts seam, so a round that already paid the gate's
    /// walk never pays the lowerer's backstop re-walk.
    #[must_use]
    pub fn rows(&self) -> ds_check::Linearity {
        ds_check::Linearity {
            diags: self.diags.to_vec(),
            moves: self.moves.to_vec(),
            drops: self.drops.to_vec(),
            last_uses: self.last_uses.to_vec(),
        }
    }
}

/// Result of the [`Expanded`](crate::QueryKey::Expanded) query: the
/// package's parse memos' trees through the derive expansion, shared
/// so every package-grain pass checks the same synthesized impls without
/// expanding per query.
///
/// Renewal identity: the trees themselves, compared structurally. The
/// expansion is a pure function of the parse set — the same purity
/// contract the parse value's source equality leans on — and the trees
/// implement full structural equality (every field the parse mints,
/// compiler-checked by the derives), so a recompute that mints identical
/// trees proves itself equal and every package-grain reader stands on
/// its memo. The edit class this serves: a source change the parse
/// renews (its text moved) whose tree is identical — comment bytes
/// inside an unchanged comment span, for example — re-derives the
/// expansion once and renews it, and the resolve/check/linearity family
/// below never recomputes. A tree that moved (any token insertion shifts
/// the spans after it) renews changed, exactly as the always-changed rule
/// did. The diagnostics are a pure function of the trees, so tree
/// equality carries them; nothing else rides in the value.
#[derive(Clone, Debug)]
pub struct ExpandedOutput {
    /// The expanded trees, position-aligned with the package's parseable
    /// files (a file whose parse failed contributes no tree). Shared
    /// handles one apiece, so the ambient's resident tree serves to
    /// every session and compute without a clone.
    pub asts: Arc<[Arc<Ast>]>,
    /// Derive-refusal diagnostics: unimplemented or unknown derive names,
    /// un-derivable parts, and the structural equality refusal. Shared like the
    /// parse payload: memo hits clone the arc, not the diagnostics.
    pub diags: Arc<[Diagnostic]>,
}

impl PartialEq for ExpandedOutput {
    // Tree equality stands in for whole-value equality: the diagnostics
    // are a pure function of the trees (see the type docs). Sharing a
    // tree arc is the one case that answers without the walk.
    fn eq(&self, other: &Self) -> bool {
        self.asts.len() == other.asts.len()
            && self
                .asts
                .iter()
                .zip(other.asts.iter())
                .all(|(left, right)| same_arc(left, right))
    }
}

impl Eq for ExpandedOutput {}

/// Result of the [`Resolve`](crate::QueryKey::Resolve) query: one
/// package's collected namespace, per-file resolutions, reverse-edge
/// index, and the derive-refusal, collection, and resolution diagnostics
/// — the expansion's classes ride with the resolve half because the
/// expanded trees are its input.
#[derive(Clone, Debug)]
pub struct ResolveOutput {
    /// The package namespace every file of the package declared into.
    pub package: Arc<Package>,
    /// Each file's use table, aligning with the package's collected files
    /// (parseable ones only; a file whose parse failed contributes no
    /// declarations and no uses).
    pub resolutions: Arc<[Resolutions]>,
    /// The reverse edge of those tables: every use of each resolved
    /// target, package grain, built in the same compute the tables are
    /// (uses are fully materialized there, so a reference request is one
    /// lookup instead of a scan of the package). Shared like the parse
    /// payload: a memo hit clones the arc, not the index.
    pub uses: Arc<ds_check::UseIndex>,
    /// Derive-refusal, duplicate-definition, and unknown-name
    /// diagnostics. Shared like the parse payload: memo hits clone the
    /// arc, not the diagnostics.
    pub diags: Arc<[Diagnostic]>,
}

impl PartialEq for ResolveOutput {
    // The reverse-edge index is derived: it is a pure function of
    // `resolutions`, which the equality below compares, so comparing the
    // index too would walk the package twice.
    fn eq(&self, other: &Self) -> bool {
        same_arc(&self.package, &other.package)
            && same_arc(&self.resolutions, &other.resolutions)
            && same_arc(&self.diags, &other.diags)
    }
}

impl Eq for ResolveOutput {}

/// Result of the [`TypeOf`](crate::QueryKey::TypeOf) query: one
/// definition's typed story, sliced out of the package check.
///
/// The slice is defined by primary spans, like
/// [`LinearityOutput`](crate::LinearityOutput): a diagnostic belongs to
/// the definition its primary label addresses. The types render through
/// the package universe because solved handles are meaningful only
/// inside it, and query values outlive the check that minted them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TypeOfOutput {
    /// The rendered solved type of every binding the definition's block
    /// holds: (definition name, type name). Shared like the diagnostics, so
    /// a memo hit clones the arc, not the pairs.
    pub types: Arc<[(String, String)]>,
    /// Declaration and body diagnostics addressing this definition.
    /// Shared like the parse payload: memo hits clone the arc, not the
    /// diagnostics.
    pub diags: Arc<[Diagnostic]>,
}

/// Result of the [`CheckedPackage`](crate::QueryKey::CheckedPackage) query:
/// the whole-package bidirectional check, the substrate every
/// definition's [`TypeOfOutput`] and the
/// [`Analyzed`](crate::QueryKey::Analyzed) query's bundle both slice. The
/// payloads are shared, so a memo hit clones arcs, not the package.
#[derive(Clone)]
pub struct CheckedPackageOutput {
    /// The package namespace the slices key their definitions on: the same
    /// arc the `resolve` query carries.
    pub package: Arc<Package>,
    /// Declaration and body diagnostics of the whole package.
    pub diags: Arc<[Diagnostic]>,
    /// The rendered solved type of every top-level binding, keyed by
    /// definition id. Solved handles are meaningful only inside the
    /// universe that minted them, so the check renders them to names.
    pub type_names: Arc<rustc_hash::FxHashMap<ds_check::DefId, String>>,
    /// The block-grain index of the definitions and diagnostics, built from
    /// the same walk: a definition's story is one bucket, not a scan of
    /// every definition and diagnostic in the package.
    pub(crate) facts: Arc<CheckedPackageFacts>,
    /// The analyzer's bundle this value's own payloads were derived from:
    /// the one bidirectional run a round pays however many check-family
    /// queries it reads, handed to the `analyzed` query as its substrate.
    pub(crate) bundle: Analyzed,
}

impl CheckedPackageOutput {
    /// Derives the slice payloads off the freshly checked bundle: the
    /// check-family diagnostics split out of the merged list, the
    /// rendered type names, and the block-grain fact index over the
    /// bundle's own trees and namespace.
    pub(crate) fn new(bundle: Analyzed) -> Self {
        let blocks: Vec<(u32, Span)> = bundle
            .asts
            .iter()
            .flat_map(|ast| {
                ast.blocks
                    .iter()
                    .map(|block| (ast.file.as_u32(), block.span))
            })
            .collect();
        let defs = (0..bundle.package.len()).map(|raw| {
            let raw = u32::try_from(raw).expect("def count fits u32");
            let def = bundle.package.def(ds_check::DefId::from_raw(raw));
            (raw, def.span)
        });
        let diags: Arc<[Diagnostic]> = bundle.check_diags().to_vec().into();
        let facts = Arc::new(CheckedPackageFacts {
            defs: BlockFacts::build(blocks.iter().copied(), defs),
            diags: BlockFacts::build(blocks, primary_label_spans(&diags)),
        });
        Self {
            package: Arc::clone(&bundle.package),
            type_names: Arc::new(bundle.type_names()),
            diags,
            facts,
            bundle,
        }
    }
}

impl PartialEq for CheckedPackageOutput {
    // The fact index is derived from these three payloads: equal payloads
    // build equal buckets, so comparing them would walk the package twice.
    // The bundle is data, not identity: the engine stores the freshly
    // computed value even on a renewal, and the reader whose facts key on
    // spans (the analyzed query slicing it) anchors on the expansion
    // itself, so the substrate it slices is never staler than the last
    // compute.
    fn eq(&self, other: &Self) -> bool {
        same_arc(&self.package, &other.package)
            && same_arc(&self.diags, &other.diags)
            && same_arc(&self.type_names, &other.type_names)
    }
}

impl Eq for CheckedPackageOutput {}

impl fmt::Debug for CheckedPackageOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The bundle owns no renderable summary beyond counts, like the
        // diagnostics and definitions it carries.
        f.debug_struct("CheckedPackageOutput")
            .field("diags", &self.diags.len())
            .field("defs", &self.package.len())
            .field("type_names", &self.type_names.len())
            .finish_non_exhaustive()
    }
}

/// The block-grain index of one checked package.
#[derive(Clone, Debug, Default)]
pub(crate) struct CheckedPackageFacts {
    /// Definitions, by raw package index.
    pub(crate) defs: BlockFacts,
    /// Diagnostics, by index into [`CheckedPackageOutput::diags`].
    pub(crate) diags: BlockFacts,
}

/// Result of the [`PackageEffects`](crate::QueryKey::PackageEffects) query:
/// the whole-package effect rows, the substrate the per-definition
/// rows and the platform check both read.
///
/// Equality compares the pass's whole observable product (`Effects`
/// equality: the computed definitions, the `DefId` index `of` reads, and
/// the per-expression row table): every row a consumer can read off the
/// value — a definition's, a name's, an expression's — is identity, so a
/// recompute that moved any of them renews its readers.
#[derive(Clone)]
pub struct PackageEffectsOutput {
    /// The computed rows, in declaration order.
    pub effects: Arc<Effects>,
}

impl fmt::Debug for PackageEffectsOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `Effects` keeps its index private; the computed definitions are
        // its whole observable surface.
        f.debug_struct("PackageEffectsOutput")
            .field("effects", &self.effects.defs())
            .finish()
    }
}

impl PartialEq for PackageEffectsOutput {
    // Sharing the effects arc is the one case that answers without the
    // walk; otherwise `Effects` equality compares the product, so the
    // compare never reads a private projection.
    fn eq(&self, other: &Self) -> bool {
        same_arc(&self.effects, &other.effects)
    }
}

impl Eq for PackageEffectsOutput {}

/// Result of the [`Analyzed`](crate::QueryKey::Analyzed) query: the full
/// check bundle — the derive-expanded trees, namespace, per-file
/// resolutions, declaration tables, and typed result — as shared handles
/// (the trees, namespace, resolutions, and resolution-time diagnostics
/// are the `Expanded` and `Resolve` memos' own arcs), so a memo hit
/// clones pointers, not the package, and a consumer holding the bundle
/// keeps the universe its `Ty`s were minted by alive.
#[derive(Clone)]
pub struct AnalyzedOutput {
    /// The bundle: everything the affine pass and the lowering pass
    /// read, the analyzer's own pass over the parse memos' trees.
    pub analyzed: Analyzed,
    /// Every top-level binding's id and rendered solved type, order-stable
    /// across the type map's iteration order. Solved handles are
    /// meaningless outside the universe that minted them, so renewal
    /// compares rendered names; the rows render once here at construction
    /// so the compare walks cached strings instead of re-rendering both
    /// sides through their universes.
    pub(crate) rendered_def_types: Arc<[(u32, String)]>,
}

impl AnalyzedOutput {
    /// Wraps a freshly checked bundle with its rendered type rows.
    #[must_use]
    pub(crate) fn new(analyzed: Analyzed) -> Self {
        let mut rows: Vec<_> = analyzed
            .checked
            .def_types
            .iter()
            .map(|(&def, &ty)| (def.index(), analyzed.decls.universe.render(ty)))
            .collect();
        rows.sort_unstable();
        Self {
            analyzed,
            rendered_def_types: rows.into(),
        }
    }
}

impl PartialEq for AnalyzedOutput {
    // Renewal identity: the facts consumers observe — the namespace, the
    // resolutions, the diagnostics, and every top-level type rendered
    // through the bundle's own universe (solved handles are meaningless
    // outside the universe that minted them), the same identity
    // `CheckedPackageOutput` carries. The expanded trees and the
    // span-keyed side tables (binder, expression, and call facts) are not
    // identity: they move only when the expansion value moves, and the
    // expansion recomputes only when some parse value moved — its source
    // text did — so a reader whose tables went stale re-derives through
    // its own dependency chain, never through this renewal alone.
    //
    // The package and the resolutions ride as shared handles, and
    // [`same_arc`] answers pointer-identical arcs without a walk, so a
    // bundle recomputed against a renewed resolve skips both deep walks; the
    // type rows are cached per value (see [`AnalyzedOutput::new`]), so the
    // compare never renders.
    fn eq(&self, other: &Self) -> bool {
        let (left, right) = (&self.analyzed, &other.analyzed);
        same_arc(&left.package, &right.package)
            && same_arc(&left.resolutions, &right.resolutions)
            && left.checked.diags == right.checked.diags
            && same_arc(&self.rendered_def_types, &other.rendered_def_types)
    }
}

impl Eq for AnalyzedOutput {}

impl fmt::Debug for AnalyzedOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The bundle owns no renderable summary beyond its counts; the
        // diagnostics and definitions are its whole observable surface.
        f.debug_struct("AnalyzedOutput")
            .field("diags", &self.analyzed.checked.diags.len())
            .field("defs", &self.analyzed.package.len())
            .field("def_type_rows", &self.rendered_def_types.len())
            .finish()
    }
}

/// Result of the [`PlatformCheck`](crate::QueryKey::PlatformCheck) query:
/// the platform-declaration and capability-subset diagnostics of
/// one package, shared like the resolve payload so memo hits clone the
/// arc, not the diagnostics.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlatformCheckOutput {
    /// The package's platform-check diagnostics, source order not
    /// guaranteed (the caller sorts).
    pub diags: Arc<[Diagnostic]>,
}

/// Result of the [`PooledCheck`](crate::QueryKey::PooledCheck) query: the
/// pooled-body refusal diagnostics of one package, shared like the
/// resolve payload so memo hits clone the arc, not the diagnostics.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PooledCheckOutput {
    /// The package's pooled-body refusal diagnostics, source order not
    /// guaranteed (the caller sorts).
    pub diags: Arc<[Diagnostic]>,
}

/// Result of the [`CancelCheck`](crate::QueryKey::CancelCheck) query: the
/// cancel placement refusal diagnostics of one package, shared like the
/// resolve payload so memo hits clone the arc, not the diagnostics.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CancelCheckOutput {
    /// The package's cancel placement refusal diagnostics, source order
    /// not guaranteed (the caller sorts).
    pub diags: Arc<[Diagnostic]>,
}

/// Computed value of one query, stored in the memo table.
///
/// `non_exhaustive` so a new payload variant breaks no consumer.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum QueryValue {
    /// Value of [`QueryKey::ParseFile`](crate::QueryKey::ParseFile).
    ParseFile(ParseOutput),
    /// Value of [`QueryKey::BlockIndex`](crate::QueryKey::BlockIndex).
    BlockIndex(BlockIndexOutput),
    /// Value of [`QueryKey::BlockSource`](crate::QueryKey::BlockSource): the
    /// block's source text.
    BlockSource(Arc<str>),
    /// Value of [`QueryKey::ScopeIndex`](crate::QueryKey::ScopeIndex).
    ScopeIndex(ScopeIndexOutput),
    /// Value of [`QueryKey::Expanded`](crate::QueryKey::Expanded).
    Expanded(ExpandedOutput),
    /// Value of [`QueryKey::Resolve`](crate::QueryKey::Resolve).
    Resolve(ResolveOutput),
    /// Value of [`QueryKey::TypeOf`](crate::QueryKey::TypeOf).
    TypeOf(TypeOfOutput),
    /// Value of [`QueryKey::LinearityCheck`](crate::QueryKey::LinearityCheck).
    LinearityCheck(LinearityOutput),
    /// Value of [`QueryKey::EffectsOf`](crate::QueryKey::EffectsOf): the
    /// definition's effect row.
    EffectRow(EffectRow),
    /// Value of [`QueryKey::CheckedPackage`](crate::QueryKey::CheckedPackage).
    CheckedPackage(CheckedPackageOutput),
    /// Value of [`QueryKey::Analyzed`](crate::QueryKey::Analyzed).
    Analyzed(AnalyzedOutput),
    /// Value of
    /// [`QueryKey::PackageLinearity`](crate::QueryKey::PackageLinearity).
    PackageLinearity(PackageLinearityOutput),
    /// Value of [`QueryKey::PackageEffects`](crate::QueryKey::PackageEffects).
    PackageEffects(PackageEffectsOutput),
    /// Value of [`QueryKey::PlatformCheck`](crate::QueryKey::PlatformCheck):
    /// the package's platform-check diagnostics, shared like the resolve
    /// payload.
    PlatformCheck(PlatformCheckOutput),
    /// Value of [`QueryKey::PooledCheck`](crate::QueryKey::PooledCheck):
    /// the package's pooled-body refusal diagnostics, shared like the
    /// resolve payload.
    PooledCheck(PooledCheckOutput),
    /// Value of [`QueryKey::CancelCheck`](crate::QueryKey::CancelCheck):
    /// the package's cancel placement refusal diagnostics, shared like
    /// the resolve payload.
    CancelCheck(CancelCheckOutput),
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ds_diag::{Diagnostic, ErrorCode, FileId, Span};

    use super::{LinearityOutput, same_arc};

    fn span(file: u32, start: u32, end: u32) -> Span {
        Span::new(FileId::new(file), start, end)
    }

    /// One linearity answer over `diags`: the payload whose renewal identity
    /// these tests pin.
    fn linear(diags: Vec<Diagnostic>) -> LinearityOutput {
        LinearityOutput {
            diags: diags.into(),
            moves: Vec::new().into(),
            drops: Vec::new().into(),
            last_uses: Vec::new().into(),
        }
    }

    fn moved(file: u32) -> Diagnostic {
        Diagnostic::error(ErrorCode::MovedThenUsed, "used after move".to_owned())
            .with_primary(span(file, 10, 11), "used again")
            .with_secondary(span(file, 0, 1), "moved here")
    }

    /// A diagnostic's byte offsets alone are not its identity: the same
    /// range in another file is another fact, so a memo comparing the old
    /// and new lists must renew instead of serving the stale label.
    #[test]
    fn a_same_range_diagnostic_in_another_file_differs() {
        assert_eq!(linear(vec![moved(0)]), linear(vec![moved(0)]));
        assert_ne!(linear(vec![moved(0)]), linear(vec![moved(1)]));
    }

    /// The checked package and the analyzed query share one substrate: a
    /// round that reads both runs the bidirectional check once, and the
    /// bundle the analyzed query hands out is the very value the checked
    /// package derived its own payloads from — not a second check's
    /// equal-looking twin, whose universe would mint unrelated handles.
    #[test]
    fn the_analyzed_query_slices_the_checked_package_s_bundle() {
        let mut db = crate::Db::new();
        let _ = db.add_file("plain.ds", "tag int\n##\nconst answer = 42\n");
        let checked = db
            .get::<crate::query::CheckedPackage>(crate::PackageId::new(0))
            .unwrap();
        let analyzed = db
            .get::<crate::query::Analyzed>(crate::PackageId::new(0))
            .unwrap();
        assert!(std::rc::Rc::ptr_eq(
            &checked.bundle.decls,
            &analyzed.analyzed.decls
        ));
        assert!(std::rc::Rc::ptr_eq(
            &checked.bundle.checked,
            &analyzed.analyzed.checked
        ));
        assert!(Arc::ptr_eq(&checked.bundle.asts, &analyzed.analyzed.asts));
    }

    /// A primary/secondary swap moves the fact between blocks (the slice
    /// keys on primary spans), so the lists differ even at identical
    /// ranges in the same file.
    #[test]
    fn a_primary_secondary_swap_differs() {
        let swapped = Diagnostic::error(ErrorCode::MovedThenUsed, "used after move".to_owned())
            .with_primary(span(0, 0, 1), "moved here")
            .with_secondary(span(0, 10, 11), "used again");
        assert_ne!(linear(vec![moved(0)]), linear(vec![swapped]));
    }

    /// A message that moved while its code and labels held is a different
    /// fact: the reader sees the text, so the memo must renew instead of
    /// serving the stale wording.
    #[test]
    fn a_moved_message_differs() {
        let reworded = Diagnostic::error(ErrorCode::MovedThenUsed, "used again here".to_owned())
            .with_primary(span(0, 10, 11), "used again")
            .with_secondary(span(0, 0, 1), "moved here");
        assert_ne!(linear(vec![moved(0)]), linear(vec![reworded]));
    }

    /// A note the recompute added (or dropped) moves the list's identity
    /// with the code and labels held, and equal texts stay green.
    #[test]
    fn a_moved_note_differs_and_equal_texts_stay_green() {
        let noted = || moved(0).with_note("the value moved at the secondary label");
        assert_ne!(linear(vec![moved(0)]), linear(vec![noted()]));
        assert_ne!(linear(vec![noted()]), linear(vec![moved(0)]));
        assert_eq!(linear(vec![noted()]), linear(vec![noted()]));
    }

    /// The severity rides the published marker: a list that moved from error
    /// to warning is another answer even with every span, text, and note held.
    #[test]
    fn a_flipped_severity_differs() {
        let warned = Diagnostic::warning(ErrorCode::MovedThenUsed, "used after move".to_owned())
            .with_primary(span(0, 10, 11), "used again")
            .with_secondary(span(0, 0, 1), "moved here");
        assert_ne!(linear(vec![moved(0)]), linear(vec![warned]));
    }

    /// A label's text publishes beside its span (the LSP's related
    /// information), so a list that reworded one renews however its spans held.
    #[test]
    fn a_moved_label_text_differs() {
        let reworded = Diagnostic::error(ErrorCode::MovedThenUsed, "used after move".to_owned())
            .with_primary(span(0, 10, 11), "used again HERE")
            .with_secondary(span(0, 0, 1), "moved here");
        assert_ne!(linear(vec![moved(0)]), linear(vec![reworded]));
    }

    /// A suggestion is a fact the renderer publishes (`= help:`, the JSON
    /// `suggestions` array), so an added or moved one renews the list.
    #[test]
    fn a_moved_suggestion_differs() {
        let suggested = |start: u32| {
            moved(0).with_suggestion(ds_diag::Suggestion::Replace {
                span: span(0, start, start + 1),
                with: "h".to_owned(),
            })
        };
        assert_ne!(linear(vec![moved(0)]), linear(vec![suggested(10)]));
        assert_ne!(linear(vec![suggested(10)]), linear(vec![suggested(20)]));
        assert_eq!(linear(vec![suggested(10)]), linear(vec![suggested(10)]));
    }

    /// Content equality says nothing; only pointer identity answers true here,
    /// so the shared-arc spelling is what this asserts.
    struct NeverEqual;

    impl PartialEq for NeverEqual {
        fn eq(&self, _other: &Self) -> bool {
            false
        }
    }

    /// One payload shared by both sides answers equal without a content walk.
    #[test]
    fn a_shared_arc_answers_by_pointer_identity() {
        let shared = Arc::new(NeverEqual);
        assert!(same_arc(&shared, &shared));
    }

    /// Distinct arcs over equal contents still renew the memo: equality stays
    /// "equal contents renew".
    #[test]
    fn a_distinct_arc_compares_its_contents() {
        assert!(same_arc(&Arc::new(1_u32), &Arc::new(1_u32)));
        assert!(!same_arc(&Arc::new(1_u32), &Arc::new(2_u32)));
    }
}
