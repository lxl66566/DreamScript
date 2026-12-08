//! The bound-artifact native tier: each `[artifacts]` library the
//! run's graph resolved installs as a native module under its manifest
//! name — the loaded library's own symbols, in export enumeration order,
//! so a pool `Constant::Bound` callee addresses one symbol by its
//! position in the same table the lowerer validated against. Each export
//! records its own loader resolution: a name the loader resolves nothing
//! for (a PE forwarder into a missing DLL, an ELF name exported at a
//! non-default version) keeps its index and refuses only its own call
//! site, so one such name never refuses the artifact's other exports.
//! Each export also records the callable/object kind its object format
//! carries: an ELF `STT_OBJECT` or `STT_TLS` global resolves to a data
//! address, and its call site refuses before any foreign frame runs —
//! `STT_NOTYPE` (a linker alias, a hand-written assembly symbol) and
//! the kind-less formats stay admitted on the declaration's claim. The
//! C-ABI marshaling itself lives in the ds-ffi crate's marshaling
//! face (the scalar words, the string/bytes pair over one enumerated
//! transmute);
//! this module owns the registry face alone (the table's lifetime, pinned
//! by the load reference) and the answer boxing, a `string`/`bytes`
//! answer becoming a fresh object on the running fiber's store under the
//! calling frame's claim.
//!
//! The bound contract clauses hold here: a bound extern means panic=abort (a
//! foreign abort kills the process, the VM never unwinding through a
//! foreign frame), and the blocking call pins its fiber for its whole
//! duration — no preemption point exists inside the C call, cancellation
//! observed only at VM re-entry. A bound module stays host-side like the
//! platform handlers: the fork-join workers' code snapshot strips it, so
//! a foreign call inside a pooled child refuses with the standard
//! unresolved-callee trap instead of running on a worker.

use std::fmt;

use ds_abi::BoundRet;
use ds_ffi::{Answer, ExportKind, Library, Ret, Symbol};

use crate::{object::Heaps, value::Value};

/// Why a bound module cannot bind: its export tables refuse to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindError {
    /// The library's export tables do not read.
    ExportRead,
}

impl fmt::Display for BindError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExportRead => out.write_str("the library's export tables refuse to read"),
        }
    }
}

impl std::error::Error for BindError {}

/// One enumerated export's loader resolution.
#[derive(Clone, Copy, Debug)]
pub enum BoundSymbol {
    /// The loader resolved the exported name to its address.
    Resolved(Symbol),
    /// The loader resolves no address for the exported name — a PE
    /// forwarder into a missing DLL, an ELF name exported at a
    /// non-default version. The enumeration reports the name, the
    /// artifact binds every other export, and a call site addressing
    /// this one refuses with
    /// [`Trap::MissingBoundSymbol`](crate::Trap::MissingBoundSymbol)
    /// before any foreign frame runs.
    Missing,
}

/// One bound artifact's installed module: the loaded library (its load
/// reference keeping every symbol address valid for the table's
/// lifetime), the enumerated exports and their per-name loader
/// resolution and recorded kinds in enumeration order — the same order
/// `ds bind` reports and the lowerer validates a bound extern against.
#[derive(Debug)]
pub struct BoundModule {
    /// The loaded library: the load reference that pins every symbol
    /// address the table holds — held for its drop, never read again.
    _library: Library,
    /// Each export's loader resolution, in export enumeration order.
    symbols: Vec<BoundSymbol>,
    /// Each export's recorded kind, in export enumeration order: the
    /// callable/object fact the object format carries, [`ExportKind::Unknown`]
    /// where it carries none.
    kinds: Vec<ExportKind>,
    /// Each export's name, the same order (diagnostics).
    names: Vec<String>,
}

impl BoundModule {
    /// Binds one loaded library over its own bytes: the export reader
    /// enumerates the C symbols, and each one records its own loader
    /// resolution — the addresses land in enumeration order, the indices
    /// the pool `Constant::Bound` callees address. One name the loader
    /// resolves nothing for binds the artifact beside its resolvable
    /// exports; only a call site addressing that name refuses. Each
    /// export also carries the kind its object format records: an ELF
    /// `STT_OBJECT` or `STT_TLS` global binds beside the callable
    /// exports and refuses only its own call site (a data address no
    /// call can serve), while `STT_NOTYPE` — a linker alias or a
    /// hand-written assembly symbol — stays admitted on the declaration's
    /// claim.
    ///
    /// # Errors
    ///
    /// [`BindError`] when the export tables refuse to read.
    pub fn bind(library: Library, bytes: &[u8]) -> Result<Self, BindError> {
        let exports = ds_ffi::exports(bytes).map_err(|_| BindError::ExportRead)?;
        let names = exports.iter().map(|export| export.name.clone()).collect();
        let kinds = exports.iter().map(|export| export.kind).collect();
        let symbols = exports
            .iter()
            .map(|export| match library.symbol(&export.name) {
                Some(symbol) => BoundSymbol::Resolved(symbol),
                None => BoundSymbol::Missing,
            })
            .collect();
        Ok(Self {
            _library: library,
            symbols,
            kinds,
            names,
        })
    }

    /// The module's exported-symbol count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    /// Whether the library exports nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }

    /// The loader resolution at `index`: `None` when the index addresses
    /// nothing past the export enumeration.
    #[must_use]
    pub fn resolution(&self, index: u32) -> Option<BoundSymbol> {
        self.symbols.get(usize::try_from(index).ok()?).copied()
    }

    /// The recorded kind at `index`: `None` when the index addresses
    /// nothing past the export enumeration.
    #[must_use]
    pub fn kind(&self, index: u32) -> Option<ExportKind> {
        self.kinds.get(usize::try_from(index).ok()?).copied()
    }

    /// The export's name at `index`, for diagnostics; the empty spelling
    /// when the index addresses nothing.
    #[must_use]
    pub fn name(&self, index: u32) -> &str {
        self.names
            .get(usize::try_from(index).unwrap_or(self.names.len()))
            .map_or("", String::as_str)
    }
}

/// The marshaling return word a pool constant's return spells: the
/// absent word, one of the scalar words, or a pair answer's own encoding,
/// the same vocabulary the marshaling face dispatches under.
#[must_use]
pub fn marshal_ret(ret: BoundRet) -> Ret {
    match ret {
        BoundRet::Unit => Ret::Unit,
        BoundRet::Int => Ret::Int,
        BoundRet::Bool => Ret::Bool,
        BoundRet::Float => Ret::Float,
        BoundRet::Str => Ret::Str,
        BoundRet::Bytes => Ret::Bytes,
        BoundRet::Wide => Ret::Wide,
    }
}

/// The frame word a foreign answer boxes into: a scalar word its own
/// kind, a pair answer a fresh object on the running fiber's store under
/// the calling frame's claim (the callee's buffer was copied out after
/// the foreign frame returned, so the interpreter heap object is the
/// answer's only owner), and the unit answer the canonical unit word (one
/// I64 word, the `()` value's own spelling — the call site's unit-typed
/// answer span reads exactly it). The wide envelope's two-word answer
/// does not box here: the instruction writes the field words onto the
/// call's whole result span (`NativeResult::Total`), the aggregate's
/// shape the receiving span's own.
#[must_use]
pub fn answer_value(heaps: &mut Heaps<'_>, answer: Answer, ret: BoundRet) -> Value {
    match (answer, ret) {
        (Answer::Int(word), BoundRet::Int) => Value::I64(word),
        (Answer::Bool(word), BoundRet::Bool) => Value::Bool(word),
        (Answer::Float(word), BoundRet::Float) => Value::F64(word),
        (Answer::Str(text), BoundRet::Str) => heaps.new_str(text),
        (Answer::Bytes(data), BoundRet::Bytes) => heaps.new_bytes(data.into_boxed_slice()),
        // every other pairing — the unit answer included — answers the
        // canonical unit word: the staged words and the dispatch agreed
        // on the return's word, so a mismatch names hand-assembled code
        // the boxing declines to mis-read
        _ => Value::I64(0),
    }
}
