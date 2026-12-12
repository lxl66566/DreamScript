//! Keys and dependency edges of the query graph.

use ds_diag::FileId;

use crate::error::QueryError;

/// Placeholder identifier of one definition at the block grain, to be
/// replaced by the real id type when the definition table lands: the packed
/// pair `(file << 32) | block` the [`QueryKey::TypeOf`] and
/// [`QueryKey::LinearityCheck`] computes read, since a definition is its
/// `##` block until real identity arrives. Build it through
/// [`DefId::from_block`], which rejects a value either 32-bit field cannot
/// hold.
///
/// The row query reads the other grain, a definition's package index
/// ([`DefIndex`]): the two numbers have no relation, so no key serves both.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct DefId(u64);

impl DefId {
    /// Wraps a raw identifier.
    #[must_use]
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    /// Packs one block's `(file << 32) | block` pair: the identity the
    /// `type_of` and `linearity_check` keys carry. The block and file fields
    /// are 32 bits each, so a pair past either bound is rejected here rather
    /// than packed into the next file's block 0.
    ///
    /// [`BlockId`]'s own counters are both 32-bit, so the refusal is
    /// unreachable from a parsed source: it states the representation's
    /// bound instead of narrowing silently.
    ///
    /// # Errors
    ///
    /// [`QueryError::DefIdOverflow`] when `block.index` or the file id needs
    /// bits above the 32nd.
    // `u64::from` is not const-callable on the pinned toolchain.
    #[allow(clippy::cast_lossless)]
    pub const fn from_block(block: BlockId) -> Result<Self, QueryError> {
        let file = block.file.as_u32() as u64;
        let index = block.index as u64;
        if file >> 32 != 0 || index >> 32 != 0 {
            return Err(QueryError::DefIdOverflow(block));
        }
        Ok(Self((file << 32) | index))
    }

    /// Returns the raw identifier.
    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

/// Placeholder identifier of one definition at the package grain: its index
/// in the package's declaration order, the key [`QueryKey::EffectsOf`]
/// reads.
///
/// Distinct from [`DefId`], whose packed block pair names no definition's
/// index: a caller that mirrors the block loop and hands its key here reads
/// another definition's row.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct DefIndex(u32);

impl DefIndex {
    /// Wraps a raw identifier.
    #[must_use]
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// Returns the raw identifier.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// Placeholder identifier of one package: the key grain of the
/// package-grain queries, each walking the member set the id names.
/// Replaced by the real manifest identity when `ds.pkg` loading lands.
///
/// The default id 0 is every plain registration's home — the
/// single-package hosts' grain — and always answers. A host serving
/// several packages mints one id per package root
/// ([`Db::add_file_in`](crate::Db::add_file_in),
/// [`Db::add_member_in`](crate::Db::add_member_in)); a compute refuses
/// an id no registration ever minted
/// ([`QueryError::UnknownPackage`](crate::QueryError::UnknownPackage))
/// instead of answering another package's value under the caller's key.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PackageId(u32);

impl PackageId {
    /// Wraps a raw identifier.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns the raw identifier.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// Identifies one `##`-separated block of one file. A file without
/// separators is one block.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockId {
    /// The file the block lies in.
    pub file: FileId,
    /// 0-based block position within the file, in source order.
    pub index: u32,
}

/// Key of one memoized compiler query.
///
/// The enum is `non_exhaustive`: `Lower` is the remaining placeholder,
/// documented as such; asking the engine to compute it yields
/// [`QueryError::Unavailable`](crate::QueryError::Unavailable).
/// Every other variant is a real query: the package-grain passes
/// (`Expanded`, `Resolve`, `CheckedPackage`, `Analyzed`,
/// `PackageLinearity`, `PackageEffects`, `PlatformCheck`) and the
/// per-definition slices of them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum QueryKey {
    /// Parse one file's source into the syntax tree.
    ParseFile(FileId),
    /// Map a file's byte spans to its `##` blocks.
    BlockIndex(FileId),
    /// The source text of one block: the renewal seam a block-grain
    /// consumer reads, so an edit elsewhere in the file renews (not
    /// invalidates) that reader. No consumer at this grain exists yet (see
    /// the crate docs).
    BlockSource(BlockId),
    /// One file's local scope frames: the value scopes the resolver walks
    /// (function and lambda parameters, block bindings, match-arm and
    /// for-pattern binders), each with its region and the offset each
    /// binding turns visible from — the substrate the position slice for
    /// completion reads, so the walk runs once per file instead of once
    /// per request. Package-level declarations need no frames: they are
    /// the [`QueryKey::Resolve`] value's own table.
    ScopeIndex(FileId),
    /// The derive-expanded trees of one package: every parseable
    /// file's tree through the ds-check expansion, the substrate the
    /// package-grain passes below compute over — `Resolve`, the check
    /// family, the effects and platform passes, and `Analyzed`. The
    /// `PackageId` is the package grain, like [`QueryKey::Resolve`].
    Expanded(PackageId),
    /// Name resolution for one package: collection and resolution
    /// over the [`QueryKey::Expanded`] value's derive-expanded trees, so
    /// a derive-synthesized member resolves like a hand-written one. The
    /// `PackageId` is the package grain: the id names the member set the
    /// resolution walks, until package loading mints real identity.
    Resolve(PackageId),
    /// The type story of one definition: a slice of the package's
    /// [`QueryKey::CheckedPackage`] value into the definition's block — the
    /// declaration and body diagnostics whose primary labels address it,
    /// plus the solved type of each binding it holds. `DefId` packs
    /// `(file << 32) | block` like [`QueryKey::LinearityCheck`].
    TypeOf(DefId),
    /// Effect row of one definition: the definition's row out of the
    /// package's [`QueryKey::PackageEffects`] value. The key is the
    /// definition's package index (`DefIndex`), never its block key.
    EffectsOf(DefIndex),
    /// The linearity check of one definition: a slice of its
    /// package's [`QueryKey::PackageLinearity`] facts into the
    /// definition's block, with the slice taken by the same
    /// `DefId` packing as [`QueryKey::TypeOf`].
    LinearityCheck(DefId),
    /// The platform check of one package: the package's
    /// declarations collected against its platform declaration, the rows of
    /// [`QueryKey::PackageEffects`] verified inside what the platform
    /// provides. The `PackageId` is the package grain, like
    /// [`QueryKey::Resolve`].
    PlatformCheck(PackageId),
    /// The pooled-body check of one package: every pooled call's
    /// (the fork-join engine seams and the bodied members entering
    /// them, recognized by resolved member identity) callable hunted for
    /// the worker-diverging
    /// members over the [`QueryKey::Analyzed`] value's own bundle. The
    /// `PackageId` is the package grain, like [`QueryKey::Resolve`].
    PooledCheck(PackageId),
    /// The cancel placement check of one package: every `cancel` call
    /// the script entry reaches with no nursery frame above it, walked
    /// over the [`QueryKey::Analyzed`] value's own bundle. The
    /// `PackageId` is the package grain, like [`QueryKey::Resolve`].
    CancelCheck(PackageId),
    /// The whole-package bidirectional check: collection and
    /// resolution, then the declaration and body pass over the
    /// [`QueryKey::Expanded`] value's trees. The substrate every
    /// [`QueryKey::TypeOf`] slices, so the pass runs once per package
    /// instead of once per definition. The `PackageId` is the package
    /// grain, like [`QueryKey::Resolve`].
    CheckedPackage(PackageId),
    /// The analyzed package: the full check bundle — the
    /// derive-expanded trees, namespace, per-file resolutions,
    /// declaration tables, and typed result — the analyzer's check half
    /// over the [`QueryKey::Expanded`] and [`QueryKey::Resolve`] values,
    /// so it never re-expands or re-resolves the queries' inputs. The
    /// seam the run path lowers from, over the expansion's own trees.
    /// The `PackageId` is the package grain, like
    /// [`QueryKey::Resolve`].
    Analyzed(PackageId),
    /// The affine pass over the package's derive-expanded trees
    /// through the [`QueryKey::Analyzed`] bundle — the same trees the
    /// check family checked — so a derive-synthesized impl body answers
    /// linearity facts like a hand-written one. The substrate every
    /// [`QueryKey::LinearityCheck`] slices, so the pass runs once per
    /// package instead of once per definition. The `PackageId` is the
    /// package grain, like [`QueryKey::Resolve`].
    PackageLinearity(PackageId),
    /// The effect rows of one package: every value-producing
    /// definition's row over the registered files. The substrate
    /// [`QueryKey::EffectsOf`] and [`QueryKey::PlatformCheck`] both read,
    /// so the pass runs once per package.
    PackageEffects(PackageId),
    /// Placeholder: lowering of one block. Until it lands, consumers
    /// lower from the [`QueryKey::Analyzed`] value's own trees
    /// (`ds_lower::lower` over `Analyzed::asts`): the module's
    /// consumer-specific name and source hash and its consumed-by-install
    /// ownership have no place in the memo table.
    Lower(BlockId),
}

impl QueryKey {
    /// The kind discriminant, used to dispatch compute functions.
    #[must_use]
    pub const fn kind(&self) -> QueryKind {
        match self {
            Self::ParseFile(_) => QueryKind::ParseFile,
            Self::BlockIndex(_) => QueryKind::BlockIndex,
            Self::BlockSource(_) => QueryKind::BlockSource,
            Self::ScopeIndex(_) => QueryKind::ScopeIndex,
            Self::Expanded(_) => QueryKind::Expanded,
            Self::Resolve(_) => QueryKind::Resolve,
            Self::TypeOf(_) => QueryKind::TypeOf,
            Self::EffectsOf(_) => QueryKind::EffectsOf,
            Self::LinearityCheck(_) => QueryKind::LinearityCheck,
            Self::PlatformCheck(_) => QueryKind::PlatformCheck,
            Self::PooledCheck(_) => QueryKind::PooledCheck,
            Self::CancelCheck(_) => QueryKind::CancelCheck,
            Self::CheckedPackage(_) => QueryKind::CheckedPackage,
            Self::Analyzed(_) => QueryKind::Analyzed,
            Self::PackageLinearity(_) => QueryKind::PackageLinearity,
            Self::PackageEffects(_) => QueryKind::PackageEffects,
            Self::Lower(_) => QueryKind::Lower,
        }
    }
}

/// Discriminant of a [`QueryKey`] variant, used as the registration handle
/// for compute functions ([`Db::set_compute`](crate::Db::set_compute)).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum QueryKind {
    /// Kind of [`QueryKey::ParseFile`].
    ParseFile,
    /// Kind of [`QueryKey::BlockIndex`].
    BlockIndex,
    /// Kind of [`QueryKey::BlockSource`].
    BlockSource,
    /// Kind of [`QueryKey::ScopeIndex`].
    ScopeIndex,
    /// Kind of [`QueryKey::Expanded`].
    Expanded,
    /// Kind of [`QueryKey::Resolve`].
    Resolve,
    /// Kind of [`QueryKey::TypeOf`].
    TypeOf,
    /// Kind of [`QueryKey::EffectsOf`].
    EffectsOf,
    /// Kind of [`QueryKey::LinearityCheck`].
    LinearityCheck,
    /// Kind of [`QueryKey::PlatformCheck`].
    PlatformCheck,
    /// Kind of [`QueryKey::PooledCheck`].
    PooledCheck,
    /// Kind of [`QueryKey::CancelCheck`].
    CancelCheck,
    /// Kind of [`QueryKey::CheckedPackage`].
    CheckedPackage,
    /// Kind of [`QueryKey::Analyzed`].
    Analyzed,
    /// Kind of [`QueryKey::PackageLinearity`].
    PackageLinearity,
    /// Kind of [`QueryKey::PackageEffects`].
    PackageEffects,
    /// Kind of [`QueryKey::Lower`].
    Lower,
}

/// Key of one engine input.
///
/// Package-grain invalidation adds a `PackageConfig(PackageId)`
/// variant here plus package-keyed queries reading it. The enum is
/// `non_exhaustive` so that addition breaks no consumer; the revision and
/// dependency machinery below is already per-input and needs no change.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum InputKey {
    /// The full source text of one file.
    FileContent(FileId),
    /// The registered package member set itself: the package-grain
    /// queries walk it through [`Ctx::members`](crate::Ctx::members), so
    /// registering a member invalidates them like any input change.
    FileSet,
}

/// One edge in the dependency graph: a query read an input or another
/// query's result while computing, so it must be re-derived when that
/// dependency changes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Dependency {
    /// The computing query read an engine input.
    Input(InputKey),
    /// The computing query read another query's memoized result.
    Query(QueryKey),
}
