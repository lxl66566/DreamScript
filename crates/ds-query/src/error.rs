//! Errors reported by the query engine.

use std::fmt;

use ds_diag::FileId;
use thiserror::Error;

use crate::key::{BlockId, DefIndex, PackageId, QueryKey};

/// The grain at which a fact query answers: one file's own scope frames, or
/// one definition's typed and affine facts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grain {
    /// One file's local scopes ([`QueryKey::ScopeIndex`]).
    File,
    /// One definition's facts ([`QueryKey::TypeOf`],
    /// [`QueryKey::LinearityCheck`]).
    Definition,
}

impl fmt::Display for Grain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::File => "file",
            Self::Definition => "definition",
        })
    }
}

/// Everything the engine can fail with. Query computes that fail for
/// language reasons report `ds-diag` diagnostics through their values
/// instead; this type covers engine-level failures only.
#[derive(Clone, PartialEq, Eq, Debug, Error)]
pub enum QueryError {
    /// A query transitively read its own in-flight result. Query-level
    /// non-termination is an engine error; `path` lists the full
    /// cycle, starting and ending at the repeated key. Intra-package
    /// definition cycles are different — legal language semantics resolved
    /// by whole-package fixpoint, no concern of this engine.
    #[error("query cycle: {path:?}")]
    Cycle {
        /// The cycle, from the repeated key through every query on the path
        /// back to the repeated key.
        path: Vec<QueryKey>,
    },
    /// No file with the given id was ever registered.
    #[error("no file with id {}", .0.as_u32())]
    UnknownFile(FileId),
    /// The file is registered but is no package member: it has a parse and a
    /// block index, but the package-grain passes never walk it, so there are
    /// no facts to answer. A display file — a linked member's source an
    /// import surface's spans address — is the registered non-member, and an
    /// empty value would read as "no bindings in scope" or "nothing typed".
    #[error("file {} is no package member: no {grain} facts to answer", .file.as_u32())]
    NonMember {
        /// The registered non-member's file id.
        file: FileId,
        /// The grain the refused query answers at.
        grain: Grain,
    },
    /// No block with the given id exists in the file's block index.
    #[error("no block {} in file {}", .0.index, .0.file.as_u32())]
    UnknownBlock(BlockId),
    /// The (file, block) pair does not fit DefId's placeholder packing:
    /// the block and file fields are 32 bits each, so a value needing bits
    /// above the 32nd would alias another block. `BlockId`'s own counters
    /// are 32-bit, so no parsed source reaches this refusal.
    #[error(
        "block {} of file {} does not fit the DefId packing",
        .0.index,
        .0.file.as_u32()
    )]
    DefIdOverflow(BlockId),
    /// The key belongs to a query whose compute is not registered: either a
    /// placeholder variant or a kind unregistered via
    /// [`Db::set_compute`](crate::Db::set_compute).
    #[error("no compute registered for {0:?}")]
    Unavailable(QueryKey),
    /// The engine holds no package with this id: every package-grain compute
    /// walks the whole registered member set, so answering another id would
    /// serve this package's value under the caller's key.
    #[error("no package with id {}", .0.as_u32())]
    UnknownPackage(PackageId),
    /// The id names no definition of the package, or the definition is a
    /// type-level declaration, which carries no effect row.
    #[error("no effect row for definition {}", .0.as_u32())]
    NoEffectRow(DefIndex),
    /// A value of the wrong kind was produced for the key: an internal
    /// contract break between a compute function and its typed accessor.
    #[error("value kind does not match {0:?}")]
    KindMismatch(QueryKey),
}
