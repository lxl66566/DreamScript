//! dsmod, DreamScript's binary module format: writer, validating reader,
//! file loader, and cache path layout.
//!
//! The byte layout is locked: readers, writers, and installed artifacts share
//! these bytes, so a change to the header, the section framing, or the
//! constants payload needs written justification and a format-version decision.
//!
//! # Byte layout
//!
//! Integers are little-endian; `uleb` fields are canonical (minimal)
//! ULEB128. The artifact carries its own integrity: the body digest. The format is fixed-width
//! framed, index-based, and relocation-free: every payload is addressed by an offset/length pair in
//! the section directory, so a module is position-independent and parses
//! from any read-only byte buffer.
//!
//! ```text
//! offset  size  field
//! 0       4     magic "\0DSM"
//! 4       1     format version (currently 8)
//! 5       1     target class: 0 = bytecode, 1 = wasm, 2 = triple
//! 6       1     flags bitset: bit0 STRIP, bit1 FFI_USED, bit2 HAS_JIT_METADATA
//! 7       1     collector flags (reserved; bit 0 = two-hook interface active)
//! 8       8     collector hook slot 0 (reserved; 0 = dormant)
//! 16      8     collector hook slot 1 (reserved; 0 = dormant)
//! 24      4     max call depth (0 = value pending)
//! 28      4     IR-version checksum (0 = value pending)
//! 32      16    body digest (blake3-128 over every byte from [`BODY_AT`] on)
//! 48      var   target triple (uleb length + UTF-8 bytes), only when the
//!               target class is `triple`
//! ...     var   module name (uleb length + UTF-8 bytes)
//! ...     var   dependency list: uleb count, then per dependency a name
//!               (uleb length + UTF-8 bytes) and a 16-byte content hash
//! ...     16    source hash (blake3-128 of the module source)
//! ...     var   section directory: uleb count, then per section a kind
//!               byte, uleb offset from file start, uleb length
//! ...           section payloads, addressed only through the directory
//! ```
//!
//! The body digest is the artifact's integrity face, the `.dsi` tier's
//! discipline: the writer stamps the blake3-128 digest over every byte the
//! fixed header prefix does not carry — the variable header fields, the
//! section directory, and every section payload, the whole artifact behind
//! its own slot — and the reader verifies it before parsing any field
//! behind it, so one flipped byte anywhere in the artifact refuses as the
//! corrupt-artifact class a cache miss-and-repair flow answers, never
//! decoding to a wrong module. The fixed-prefix fields sit ahead of the
//! slot and answer their own checks (magic, version, target class, flags).
//!
//! Constants-pool entries share one locked encoding everywhere they appear
//! (every function record's own pool in the blocks payload): a tag
//! byte then the value — 0 = i64 (8 bytes LE), 1 = f64 (8 bytes LE, bit
//! pattern), 2 = bool (1 byte), 3 = UTF-8 string (uleb length + bytes),
//! 4 = FuncRef (a key selector byte then the key: selector 0 a uleb
//! dependency-list position, 0 the enclosing module itself, `n` the
//! `n-1`-th dependency entry; selector 1 a uleb-length native-surface
//! name), then a uleb function index within the addressed module's
//! blocks payload; 5 = Bound extern (a uleb-length `[artifacts]` module
//! name, a uleb symbol index in that module's export enumeration, and
//! a return-marshaling byte: 0 the absent word, 1 int, 2 float, 3 bool);
//! 6 = NativeCall (a FuncRef key selector and function index, then a uleb
//! answer-word count and one compact slot-type byte per answer word);
//! 7 = CallsSpan (a uleb staged-argument count, then a uleb answer-word
//! count and one compact slot-type byte per answer word — a callable-call
//! site's own solved shape).
//!
//! Tag 6 is additive inside the locked constants payload, the same
//! precedent as the slot-type bytes past 5: a reader that predates it
//! rejects the tag as unknown, never misreads it, so no format version
//! moves. It carries the answer span a native call site's own result type
//! sizes (the tag-less total, the borrowed total, and the keyed fallible
//! span — the three shapes the row table only floors); the producer emits
//! it for those shapes alone, and its consumer is ds-jit's typed lowering.
//! Tag 7 rides the same additivity: it carries the callable-call site's
//! staged argument count and the answer span the callee's fn type solves
//! (the callee word is runtime data, so the span is the site's own fact),
//! the `CALLS_SPAN` uop names it, and its consumer is ds-jit's typed
//! lowering too.
//!
//! The section directory lists kinds in the writer's canonical order
//! (blocks, type metadata, effect rows, templates, then
//! optionally debug spans), and payloads tile the region after the
//! directory exactly, in
//! directory order: no gaps, no overlaps, no trailing bytes. This is the
//! writer's layout, and the reader enforces both, so every accepted file
//! is byte-identical to its re-serialization by construction. Wire tag 1
//! (the module-level constants section the format carried through
//! version 6) is retired: a directory row carrying it refuses as an
//! unknown kind.
//!
//! # Locked now, completed later
//!
//! The header, the section framing, and the constants-pool encoding are
//! locked.
//! The module-level scalars (max call depth, IR-version
//! checksum) are committed fields with pending values: writers emit 0
//! until a lowering defines their computation, and the reader accepts and
//! round-trips non-zero values without validating them. The blocks payload
//! is version 8 (below); the type-metadata and effect-rows payloads remain
//! versioned minimal placeholders (payload version 0 plus a reserved zero
//! uleb), completed inside the locked framing by bumping their
//! per-section payload version. The debug-spans payload is the
//! pc-to-span table — a file-name table plus, per covered function, the
//! ascending region starts naming file, line, and column — and the only
//! strippable section: a module built with [`Flags::STRIP`] set carries
//! no debug-spans section. Its encoding is versioned (payload version 1
//! plus a reserved zero uleb, the placeholder sections' framing), so a
//! later reshape bumps the payload version, not the format version.
//!
//! # Blocks payload, version 8
//!
//! ```text
//! u8    payload version = 8
//! uleb  function count
//! per function:
//!   uleb len + UTF-8   local function name (the qualified module path is
//!                      the header's module name)
//!   uleb               params_len
//!   uleb               arg_area_len
//!   uleb               slot count, then one compact type byte per slot:
//!                      I32=0, I64=1, F64=2, Bool=3, Ref=4, Tag=5, Raw=6,
//!                      Fn=7 (tags 6 and 7 are additive payload-v1
//!                      extensions; no version bump)
//!   uleb               constant count, then entries in the locked
//!                      constants-pool encoding (the function's own pool;
//!                      uop ConstIdx operands index it)
//!   uleb               code word count, then that many u32 LE canonical
//!                      uop words (the ds-abi encoding)
//!   u32 + u32          entry-descriptor placeholder word pair: zero on
//!                      disk, filled with tier pointers by the loader at
//!                      install time
//! uleb  evidence-chain count, then per chain (the chain table the staged
//!      evidence words index; version 2's addition):
//!   u8                 row form marker (version 8's addition): zero
//!                      names a local row, nonzero fronts the uleb
//!                      position of the linked dep entry whose module's
//!                      table the function index addresses
//!   uleb               serving body's function-table index
//!   uleb               tail count, then one uleb chain-table index per
//!                      the serving body's evidence pairs
//!   uleb               member-keyed count, then per pair a member tag
//!                      byte and a uleb chain-table index (version 6's
//!                      addition)
//! uleb  tag-table count (the name side of the code's tag ids; version
//!      3's addition; version 5 adds the declaring declaration name;
//!      version 7 adds the declaring declaration's file name, the
//!      declaring identity two same-label declarations in one package
//!      need to stay distinct rows), then per row:
//!   uleb len + UTF-8   the declaring declaration's name
//!   uleb len + UTF-8   the declaring declaration's file's name (empty
//!                      for a defless structural atom)
//!   uleb len + UTF-8   member atom's declared label
//!   uleb               the module-wide tag id
//! ```
//!
//! Read-side validation: every code word must decode at its pc — uops and
//! the 0xE RC pair alike (reserved opcode bytes, non-canonical field bits,
//! and undecodable bias fields are DS4004) — and every jump target must
//! land strictly inside the function's own body. FUNCF-vs-layout
//! agreement, slot-range checking,
//! and pool-index resolution are loader/VM concerns, not format concerns.
//!
//! # Two-hook collector interface
//!
//! The two reserved u64 hook slots plus the activity flag commit the
//! two-hook collector interface (cycle-candidate registration, weak refs)
//! in the header from byte one. The slots are dormant (zero) today; the
//! reader tolerates and preserves any stored values so activating the
//! interface later does not need a format break.
//!
//! # Validation and caching
//!
//! Module identity is the checked blake3-128 source hash (PEP 552 style),
//! never mtime: [`read_checked`] verifies a module against its source
//! bytes. [`cache_path`] derives the content-addressed cache location
//! `$DS_CACHE/ir/<triple>/<hash>.dsmod`; resolving `$DS_CACHE` itself
//! belongs to the CLI layer, not this crate.

#![warn(missing_docs)]

mod cache;
mod hash;
mod header;
mod load;
mod module;
mod read;
mod varint;
mod write;

pub use cache::cache_path;
pub use hash::Hash128;
pub use header::{CollectorHooks, Dep, Flags, SectionKind, TargetClass};
pub use load::{LoadError, read_file, read_file_expecting};
pub use module::{
    Constant, EvidenceChain, FuncRefKey, FuncSpans, Function, FunctionError, MemberTag, Module,
    SpanLocation, SpanRegion, SpanTable, Template,
};
pub use read::{ReadError, read, read_checked};
pub use write::write;

/// Magic bytes every dsmod file starts with: NUL + `DSM`, four bytes.
pub const MAGIC: [u8; 4] = *b"\0DSM";

/// The byte offset where the digest-covered body starts: the fixed header
/// prefix (magic through the pending scalars) plus the digest slot itself.
/// The slot is the 16 bytes before this offset; the body is every byte from
/// it to end of file.
pub const BODY_AT: usize = 48;

/// The body digest slot's width: a blake3-128 digest over the bytes from
/// [`BODY_AT`] to end of file.
pub const BODY_DIGEST_LEN: usize = 16;

/// The dsmod format version this crate reads and writes.
///
/// Version 2 commits the module-level scalars (max call depth at
/// offset 24, IR-version checksum at offset 28) in the fixed header
/// prefix. Version 3 adds the FuncRef constants-pool kind (tag 4) for
/// qualified callees. Version 4 makes that FuncRef selector-led: a
/// dependency-position key (0 the enclosing module) addresses uop
/// dependencies, a native-by-name key covers the native surfaces; the
/// constants payload is locked and carries no payload version of its
/// own, so any change visible in it bumps this version. The Bound
/// constants-pool kind (tag 5) joined under version 4 without a bump —
/// a reader that predates it rejects the unknown tag as malformed data,
/// never misreads the entry. Version 5
/// drops the entry staging table. Version 6 adds the templates section
/// (payload version 1), which carries each declared generic body's
/// derive-expanded tree beside the lowered bodies. Version 7 removes the
/// module-level constants section and retires its wire tag 1: the
/// section had no producer (the lowering pools constants per function
/// record) and no consumer, and the locked constants-pool encoding lives
/// on in every function record. Version 8 adds the body digest: the
/// writer stamps a blake3-128 digest over every byte the fixed header
/// prefix does not carry into the slot ending at [`BODY_AT`], and the
/// reader verifies it before parsing anything behind it, so a flipped
/// body byte refuses as the corrupt-artifact class instead of decoding
/// to a wrong module. Files of older versions are rejected.
pub const FORMAT_VERSION: u8 = 8;
