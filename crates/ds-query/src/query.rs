//! Typed query accessors.
//!
//! Raw engine access works on [`QueryKey`]/[`QueryValue`]; this module adds
//! the compile-time-checked layer: each query is a marker type implementing
//! [`Query`], tying its key type to its value type so `db.get::<ParseFile>(f)`
//! cannot mix them up. Consumers may implement [`Query`] for their own
//! markers over existing key kinds (for example, tools keying into the
//! placeholder variants).

use std::sync::Arc;

use ds_diag::FileId;

use crate::{
    key::{BlockId, DefId, DefIndex, PackageId, QueryKey},
    value::{
        AnalyzedOutput, BlockIndexOutput, CancelCheckOutput, CheckedPackageOutput, ExpandedOutput,
        LinearityOutput, PackageEffectsOutput, PackageLinearityOutput, ParseOutput,
        PlatformCheckOutput, PooledCheckOutput, QueryValue, ResolveOutput, ScopeIndexOutput,
        TypeOfOutput,
    },
};

/// Binds a query's key type to its value type.
pub trait Query {
    /// The caller-facing key.
    type Key;
    /// The caller-facing value.
    type Value;
    /// Builds the engine key.
    fn make_key(key: Self::Key) -> QueryKey;
    /// Extracts the typed value from the engine value, or `None` on a kind
    /// mismatch (the engine maps that to
    /// [`QueryError::KindMismatch`](crate::QueryError::KindMismatch)).
    fn extract(value: QueryValue) -> Option<Self::Value>;
}

/// Marker for the parse query: [`QueryKey::ParseFile`].
pub struct ParseFile;

impl Query for ParseFile {
    type Key = FileId;
    type Value = ParseOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::ParseFile(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::ParseFile(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the block-index query: [`QueryKey::BlockIndex`].
pub struct BlockIndex;

impl Query for BlockIndex {
    type Key = FileId;
    type Value = BlockIndexOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::BlockIndex(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::BlockIndex(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the scope-index query: [`QueryKey::ScopeIndex`]. The key is
/// the file; the value is its local scope frames, the substrate
/// completion's position slice reads. A registered file that is no
/// package member (a display file) refuses
/// [`QueryError::NonMember`](crate::QueryError::NonMember) at the file
/// grain.
pub struct ScopeIndex;

impl Query for ScopeIndex {
    type Key = FileId;
    type Value = ScopeIndexOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::ScopeIndex(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::ScopeIndex(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the linearity-check query: [`QueryKey::LinearityCheck`]. A
/// definition whose file is no package member refuses
/// [`QueryError::NonMember`](crate::QueryError::NonMember) at the
/// definition grain.
pub struct LinearityCheck;

impl Query for LinearityCheck {
    type Key = DefId;
    type Value = LinearityOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::LinearityCheck(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::LinearityCheck(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the expanded-package query: [`QueryKey::Expanded`]. The
/// key is the package id; the value is the package's parse memos' trees
/// through the derive expansion, the substrate the resolve and
/// check family computes over.
pub struct Expanded;

impl Query for Expanded {
    type Key = PackageId;
    type Value = ExpandedOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::Expanded(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::Expanded(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the resolve query: [`QueryKey::Resolve`]. The key is the
/// package id — 0 while the one package is every registered file; the
/// value is the package's namespace, per-file resolutions, and the
/// expansion-refusal, collection, and resolution diagnostics.
pub struct Resolve;

impl Query for Resolve {
    type Key = PackageId;
    type Value = ResolveOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::Resolve(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::Resolve(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the type-of query: [`QueryKey::TypeOf`]. The key is the
/// definition's block packed `(file << 32) | block` (see
/// [`QueryKey::TypeOf`]); the value is its typed story. A definition whose
/// file is no package member refuses
/// [`QueryError::NonMember`](crate::QueryError::NonMember) at the
/// definition grain.
pub struct TypeOf;

impl Query for TypeOf {
    type Key = DefId;
    type Value = TypeOfOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::TypeOf(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::TypeOf(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the effects-of query: [`QueryKey::EffectsOf`]. The key is
/// the definition's package index ([`DefIndex`]) — declaration order across
/// the registered files; the value is its effect row. A block-grain
/// [`DefId`] is the other definition grain and does not build this key:
///
/// ```compile_fail
/// use ds_query::{Db, DefId, EffectsOf};
///
/// let mut db = Db::new();
/// db.add_file("a.ds", "fn f(x: int) -> int { x }\n");
/// let _ = db.get::<EffectsOf>(DefId::new(0));
/// ```
pub struct EffectsOf;

impl Query for EffectsOf {
    type Key = DefIndex;
    type Value = ds_check::EffectRow;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::EffectsOf(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::EffectRow(row) => Some(row),
            _ => None,
        }
    }
}

/// Marker for the platform-check query: [`QueryKey::PlatformCheck`]. The
/// key is the package id; the value is the package's platform-check
/// diagnostics.
pub struct PlatformCheck;

impl Query for PlatformCheck {
    type Key = PackageId;
    type Value = PlatformCheckOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::PlatformCheck(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::PlatformCheck(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the pooled-check query: [`QueryKey::PooledCheck`]. The key
/// is the package id; the value is the pooled-body refusal the CLI
/// compile seam and the editor's diagnostics both publish.
pub struct PooledCheck;

impl Query for PooledCheck {
    type Key = PackageId;
    type Value = PooledCheckOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::PooledCheck(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::PooledCheck(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the cancel placement check query:
/// [`QueryKey::CancelCheck`]. The key is the package id; the value is
/// the script-entry cancel placement refusal the editor's diagnostics
/// and the REPL's per-submission gate both publish.
pub struct CancelCheck;

impl Query for CancelCheck {
    type Key = PackageId;
    type Value = CancelCheckOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::CancelCheck(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::CancelCheck(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the checked-package query: [`QueryKey::CheckedPackage`]. The
/// key is the package id; the value is the whole-package bidirectional
/// check the per-definition stories and the
/// [`Analyzed`](crate::Analyzed) query's bundle slice.
pub struct CheckedPackage;

impl Query for CheckedPackage {
    type Key = PackageId;
    type Value = CheckedPackageOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::CheckedPackage(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::CheckedPackage(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the analyzed-package query: [`QueryKey::Analyzed`]. The key
/// is the package id; the value is the full check bundle the run path
/// lowers from, sliced off the checked package's own pass over the parse
/// memos' trees.
pub struct Analyzed;

impl Query for Analyzed {
    type Key = PackageId;
    type Value = AnalyzedOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::Analyzed(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::Analyzed(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the package-linearity query:
/// [`QueryKey::PackageLinearity`]. The key is the package id; the value
/// is the affine pass over the expansion's own trees, the
/// substrate the per-definition facts slice.
pub struct PackageLinearity;

impl Query for PackageLinearity {
    type Key = PackageId;
    type Value = PackageLinearityOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::PackageLinearity(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::PackageLinearity(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the package-effects query: [`QueryKey::PackageEffects`]. The
/// key is the package id; the value is the whole package's effect rows,
/// the substrate the per-definition rows slice.
pub struct PackageEffects;

impl Query for PackageEffects {
    type Key = PackageId;
    type Value = PackageEffectsOutput;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::PackageEffects(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::PackageEffects(out) => Some(out),
            _ => None,
        }
    }
}

/// Marker for the block-source query: [`QueryKey::BlockSource`].
pub struct BlockSource;

impl Query for BlockSource {
    type Key = BlockId;
    type Value = Arc<str>;

    fn make_key(key: Self::Key) -> QueryKey {
        QueryKey::BlockSource(key)
    }

    fn extract(value: QueryValue) -> Option<Self::Value> {
        match value {
            QueryValue::BlockSource(text) => Some(text),
            _ => None,
        }
    }
}
