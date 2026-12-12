//! The in-memory module value: header data, functions, and debug spans.

use ds_abi::{BoundParam, BoundRet, EncodeError, FrameLayout, Inst, SlotType, Uop};

use crate::{
    hash::Hash128,
    header::{CollectorHooks, Dep, Flags, TargetClass},
};

/// One entry of the locked constants payload: an i64, f64, bool, UTF-8
/// string, or function reference.
///
/// f64 values are stored and restored by bit pattern, so NaN payloads
/// survive a round trip unchanged.
#[derive(Clone, PartialEq, Debug)]
pub enum Constant {
    /// 64-bit signed integer.
    I64(i64),
    /// 64-bit float, serialized by bit pattern.
    F64(f64),
    /// Boolean.
    Bool(bool),
    /// UTF-8 string bytes.
    Str(String),
    /// A callee reference for CALL/CALLT pool operands: the module key
    /// selecting the callee's module, plus the callee's function index
    /// within that module's blocks payload. The loader resolves the key
    /// at install time — a dependency position to the linked module, a
    /// native name to its own table.
    FuncRef {
        /// The callee's module key.
        key: FuncRefKey,
        /// The callee's function index within the addressed module's
        /// blocks payload.
        func: u32,
    },
    /// A native call site: the row reference a `FuncRef` carries beside
    /// the answer's solved word span. Only a shape whose width the call
    /// site's result type sizes needs the span — the tag-less total, the
    /// borrowed total, the keyed fallible span, and the checked read
    /// (the ok payload's span is the element's own) — and the producer
    /// emits the tag for those alone.
    NativeCall {
        /// The row's module key.
        key: FuncRefKey,
        /// The row's index within the addressed native table.
        func: u32,
        /// The answer words, in overlay order: the call's solved result
        /// span.
        answer: Vec<SlotType>,
    },
    /// A callable-call site's own shape: the staged argument count and the
    /// answer words, in overlay order, the site's solved result span. The
    /// callee word is runtime data (the ISA's one dynamic-dispatch point),
    /// so the span is a site fact the producer solves from the callee's
    /// fn type — the callable-call analogue of [`Constant::NativeCall`]'s
    /// site-sized answer. The `CALLS_SPAN` uop names this entry; the
    /// plain `CALLS` form carries none, and a static reader that needs
    /// answer kinds refuses that form honestly.
    CallsSpan {
        /// The site's staged argument count.
        nargs: u8,
        /// The answer words, in overlay order: the call's solved result
        /// span.
        answer: Vec<SlotType>,
    },
    /// A bound extern's C-ABI callee: the `[artifacts]` name whose
    /// installed library owns the symbol, the symbol's position in that
    /// library's export enumeration, the return's marshaling shape —
    /// a scalar word, the `string`/`bytes` (pointer, length) pair, or the
    /// absent word a unit return rides — and each parameter's crossing
    /// shape. The parameters marshal by the staged words' own kinds (the
    /// lowering proved the written signature inside the marshaling slice
    /// ahead of the run), so only the return and the wide-aggregate
    /// crossings need a payload of their own: the crossing names which
    /// parameters stage a two-GP-word aggregate, the platform rule
    /// deciding at the call whether the pair rides the register pair or
    /// the one pointer word its by-reference rule spells.
    Bound {
        /// The artifact's manifest name: the bound module the run
        /// installs the library's symbol table under.
        module: String,
        /// The symbol's index in the artifact's export enumeration.
        index: u32,
        /// The return's marshaling shape: the absent word (`unit`), the
        /// scalar `int`/`bool`/`float` word, or the `string`/`bytes`
        /// pair the interpreter copies into its own heap.
        ret: BoundRet,
        /// Each parameter's crossing shape, in declaration order; empty
        /// when every parameter's staged words marshal by their own
        /// kinds.
        params: Vec<BoundParam>,
    },
}

/// A FuncRef's module key (the format-v4 selector-led spelling): a uop
/// dependency by position, or a native surface by its reserved name.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FuncRefKey {
    /// A uop dependency's position in the header's dependency list:
    /// position 0 is the enclosing module itself, position `n` the
    /// `n-1`-th dependency entry.
    Dep(u32),
    /// A native surface's name: the `builtin` core, the platform the
    /// source's declaration names, or the runtime-evidence dispatch
    /// sentinel — modules the loader resolves through their own tables.
    Native(String),
}

/// A constants-pool dedupe key: the variant tag plus the value, with an f64
/// keyed by its bit pattern so a NaN payload survives as its own key.
///
/// `Eq` is the marker [`std::collections::HashMap`] needs; the derived
/// `PartialEq` still compares f64 by value, so `0.0` and `-0.0` are equal yet
/// hash apart and a repeated NaN never matches itself. Both only cost a
/// missed dedupe: no two distinct bit patterns are ever merged onto one pool
/// entry.
impl Eq for Constant {}

impl core::hash::Hash for Constant {
    /// Bit-exact for every variant.
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::I64(value) => {
                0u8.hash(state);
                value.hash(state);
            },
            Self::F64(value) => {
                1u8.hash(state);
                value.to_bits().hash(state);
            },
            Self::Bool(value) => {
                2u8.hash(state);
                value.hash(state);
            },
            Self::Str(text) => {
                3u8.hash(state);
                text.hash(state);
            },
            Self::FuncRef { key, func } => {
                4u8.hash(state);
                key.hash(state);
                func.hash(state);
            },
            Self::NativeCall { key, func, answer } => {
                6u8.hash(state);
                key.hash(state);
                func.hash(state);
                answer.hash(state);
            },
            Self::CallsSpan { nargs, answer } => {
                7u8.hash(state);
                nargs.hash(state);
                answer.hash(state);
            },
            Self::Bound {
                module,
                index,
                ret,
                params,
            } => {
                5u8.hash(state);
                module.hash(state);
                index.hash(state);
                ret.hash(state);
                params.hash(state);
            },
        }
    }
}

/// One evidence-chain object of the runtime-evidence seam: the
/// serving body a staged evidence word names, plus one tail chain index
/// per that body's own evidence demands (in the body's pair order). The
/// staged words carry indices into the module's chain table; a nested
/// runtime dispatch reads its frame's slot word, resolves the chain, and
/// stages the tail objects' indices as the serving body's trailing
/// evidence parameters — a static table read per hop, so depth is
/// table-bounded, never frame-bounded. The serving body is this
/// module's own or a linked dep's (the dep row the crossing face), the
/// dispatch resolving the dep name through the same dep list the pool
/// FuncRefs address.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EvidenceChain {
    /// The serving body's function-table index: within this module when
    /// `dep` is `None`, within the dep module `dep` names otherwise.
    /// Unused by a member-keyed entry (the dispatch resolves `keyed`
    /// first and reads the picked entry's `func`).
    pub func: u32,
    /// The serving body's linked dep entry, its position in this
    /// module's recorded dep list: `Some` exactly when the serving body
    /// lives in a linked module's own table (`func` indexes that table,
    /// the dispatch resolves the module through the dep name). A dep row
    /// carries a direct body — the linked mirror answers no member-keyed
    /// pick and stages no tail list, the impl-fact walk crossing
    /// evidence-free member bodies alone.
    pub dep: Option<u32>,
    /// One chain-table index per the serving body's evidence pairs.
    pub next: Vec<u32>,
    /// The member-keyed dispatch table: one `(member tag id, chain
    /// table index)` pair per covered union member. Empty for a direct
    /// chain (`func` names the serving body); non-empty entries carry
    /// no body of their own — the runtime dispatch reads the receiver's
    /// live tag word and continues at the picked entry's chain, whose
    /// own `func` and `next` serve the call.
    pub keyed: Vec<(u8, u32)>,
}

/// One row of the module's tag table: a declared union member atom's
/// declaring declaration (name and file) beside its label, and its
/// module-wide tag id. The code words carry the ids (tag tests and staged
/// member words); this table is the name side, so a host can build
/// `Value::Tag` arguments without the front end — and the declaring
/// declaration beside the label keeps a row unambiguous where several
/// declarations share a label, within one package as across packages.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MemberTag {
    /// The declaring declaration's name (a free-standing `tag`
    /// declaration names itself).
    pub decl: String,
    /// The declaring declaration's file's name, the stable cross-compile
    /// address the declaring identity resolves through: two files of one
    /// package may declare one label (distinct atoms, distinct ids), and
    /// the declaration's name alone cannot tell them apart. Empty beside
    /// an empty [`MemberTag::decl`] for a defless structural atom (a body
    /// check's minted application), which carries no declaring identity.
    pub file: String,
    /// The member atom's declared label.
    pub name: String,
    /// The module-wide tag id.
    pub id: u8,
}

/// One generic body's template: the derive-expanded tree the producer
/// lowered the body from, so a consumer re-instantiates the body over its
/// own call sites through the same lowering path. The rows ride beside
/// the function table rather than inside it, because a generic body holds
/// no table entry of its own — its instances do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Template {
    /// The declared body's plan name: the source name of a free
    /// generic fn (the only bodies the rows carry today).
    pub name: String,
    /// The declaring file's name, the file the tree's spans address.
    pub file: String,
    /// The derive-expanded body tree, postcard-encoded by the producer.
    pub tree: Vec<u8>,
    /// The span-keyed checked-records bundle the replay reads the tree
    /// under. Reserved by the template payload's version 1: the replay
    /// slice encodes it, and the reader treats the bytes as opaque.
    pub records: Vec<u8>,
}

/// A source position the span table names: the file table's index plus a
/// 1-based line and column.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpanLocation {
    /// The file table's index.
    pub file: u16,
    /// 1-based line.
    pub line: u32,
    /// 1-based column.
    pub col: u32,
}

/// One instruction region's start: the pc the location holds from, up to
/// the next region's pc (or the function's end).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpanRegion {
    /// First instruction pc the location covers.
    pub pc: u32,
    /// The location from this pc on.
    pub at: SpanLocation,
}

/// One function's pc-to-source regions, ascending by pc with no two
/// regions sharing a start.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FuncSpans {
    /// The function's index in the blocks payload's function table.
    pub func: u32,
    /// The regions, ascending by pc.
    pub regions: Vec<SpanRegion>,
}

impl FuncSpans {
    /// The location `pc` runs under: the last region whose pc is at or
    /// below it, or `None` before the first region.
    #[must_use]
    pub fn location(&self, pc: u32) -> Option<SpanLocation> {
        let at = match self.regions.binary_search_by_key(&pc, |region| region.pc) {
            Ok(at) => at,
            Err(0) => return None,
            Err(at) => at - 1,
        };
        self.regions.get(at).map(|region| region.at)
    }
}

/// The strippable pc-to-span section's payload: a file-name table and,
/// per covered function, the pc regions mapping instructions to source
/// positions. The trap renderer, debugger breakpoints, and sampling
/// profiler name source only through this table; a module built with
/// [`crate::Flags::STRIP`] set carries none.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SpanTable {
    /// The file names, in the writer's first-use order.
    pub files: Vec<String>,
    /// Per covered function, ascending by function index.
    pub funcs: Vec<FuncSpans>,
}

impl SpanTable {
    /// The file name a location's index names, or `None` past the table.
    #[must_use]
    pub fn file(&self, index: u16) -> Option<&str> {
        self.files.get(usize::from(index)).map(String::as_str)
    }

    /// The source position one function's pc runs at, or `None` when the
    /// function carries no region covering the pc.
    #[must_use]
    pub fn location(&self, func: u32, pc: u32) -> Option<(&str, u32, u32)> {
        let at = self
            .funcs
            .binary_search_by_key(&func, |row| row.func)
            .ok()?;
        let found = self.funcs.get(at)?.location(pc)?;
        Some((self.file(found.file)?, found.line, found.col))
    }
}

/// Why a [`Function`] cannot be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FunctionError {
    /// A jump target is at or past the end of the function's own code.
    #[error("jump target {target} at pc {pc} escapes the function body ({len} words)")]
    JumpEscapesBody {
        /// Instruction index of the jump.
        pc: u32,
        /// The escaping target.
        target: u32,
        /// The function's code length, in words.
        len: u32,
    },
    /// An instruction cannot be encoded at its pc (bias window overflow).
    #[error("instruction cannot be encoded at its pc: {0:?}")]
    Encode(EncodeError),
}

/// One per-function record of the blocks payload: local name, frame
/// layout, its constant pool, and the validated body as canonical 32-bit
/// words — uops interleaved with the 0xE RC pair.
///
/// Construction validates the body once: every word encodes canonically at
/// its pc, and every jump lands inside the function's own code. The record
/// keeps the encoded words, so the writer copies them out verbatim and the
/// loader takes them as-is: one encode and one decode per word on each
/// direction, no re-encoding.
#[derive(Clone, PartialEq, Debug)]
pub struct Function {
    name: String,
    layout: FrameLayout,
    constants: Vec<Constant>,
    code: Vec<u32>,
}

impl Function {
    /// Builds a validated function record.
    ///
    /// # Errors
    ///
    /// Returns [`FunctionError::JumpEscapesBody`] when a jump target is at
    /// or past the code length, and [`FunctionError::Encode`] when a word
    /// cannot be encoded at its pc. The body accepts any mix of uops and
    /// RC ops (a bare uop stream is the common pure-uop fixture).
    pub fn new(
        name: impl Into<String>,
        layout: FrameLayout,
        constants: Vec<Constant>,
        code: impl IntoIterator<Item = impl Into<Inst>>,
    ) -> Result<Self, FunctionError> {
        let body: Vec<Inst> = code.into_iter().map(Into::into).collect();
        let len = u32::try_from(body.len()).expect("code length fits u32");
        let mut words = Vec::with_capacity(body.len());
        for (pc, inst) in body.iter().enumerate() {
            let pc = u32::try_from(pc).expect("pc fits u32");
            words.push(inst.encode(pc).map_err(FunctionError::Encode)?);
            if let Inst::Uop(uop) = inst
                && let Some(target) = jump_target_of(*uop)
                && target >= len
            {
                return Err(FunctionError::JumpEscapesBody { pc, target, len });
            }
        }
        Ok(Self {
            name: name.into(),
            layout,
            constants,
            code: words,
        })
    }

    /// Builds a record from words the caller has already validated (the
    /// reader decodes and bounds-checks each word exactly once).
    pub(crate) fn from_words(
        name: String,
        layout: FrameLayout,
        constants: Vec<Constant>,
        code: Vec<u32>,
    ) -> Self {
        Self {
            name,
            layout,
            constants,
            code,
        }
    }

    /// The local function name; the qualified module path lives in the
    /// header's module name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The static frame layout.
    #[must_use]
    pub fn layout(&self) -> &FrameLayout {
        &self.layout
    }

    /// The function's constant pool, indexed by uop `ConstIdx` operands.
    #[must_use]
    pub fn constants(&self) -> &[Constant] {
        &self.constants
    }

    /// The validated instruction body: one canonical 32-bit word per
    /// instruction, in pc order. This is the on-disk form.
    #[must_use]
    pub fn code(&self) -> &[u32] {
        &self.code
    }

    /// Consumes the record into its parts: local name, frame layout,
    /// constant pool, and the validated body words. The owning install
    /// path takes each record over this seam, so the words reach the
    /// installed table without a copy.
    #[must_use]
    pub fn into_parts(self) -> (String, FrameLayout, Vec<Constant>, Vec<u32>) {
        (self.name, self.layout, self.constants, self.code)
    }
}

/// The absolute jump target of a jump uop, or `None` for non-jumps.
pub(crate) fn jump_target_of(uop: Uop) -> Option<u32> {
    match uop {
        Uop::Jmp { target } | Uop::Jmpif { target, .. } | Uop::JmpifNot { target, .. } => {
            Some(target)
        },
        _ => None,
    }
}

/// The compact wire byte for one [`SlotType`]: I32=0, I64=1, F64=2, Bool=3,
/// Ref=4, Tag=5, Raw=6, Fn=7. Tags 6 and 7 are additive payload-v1
/// extensions: readers that predate them reject the byte as an unknown slot
/// type, so no payload version bump is needed and existing writers stay
/// byte-stable.
pub(crate) const fn slot_tag(slot: SlotType) -> u8 {
    match slot {
        SlotType::I32 => 0,
        SlotType::I64 => 1,
        SlotType::F64 => 2,
        SlotType::Bool => 3,
        SlotType::Ref => 4,
        SlotType::Tag => 5,
        SlotType::Raw => 6,
        SlotType::Fn => 7,
    }
}

/// One bound extern's return as a compact byte: `Unit` rides
/// the tag no [`SlotType`] spells (`slot_tag`'s I32 byte, a kind the
/// bound return never legally held), the scalar words their own
/// [`slot_tag`] bytes — so an artifact the scalar round wrote decodes
/// unchanged over the richer vocabulary — and the pair and wide
/// envelopes answer the bytes past every slot tag.
pub(crate) const fn bound_ret_tag(ret: BoundRet) -> u8 {
    match ret {
        BoundRet::Unit => 0,
        BoundRet::Int => slot_tag(SlotType::I64),
        BoundRet::Bool => slot_tag(SlotType::Bool),
        BoundRet::Float => slot_tag(SlotType::F64),
        BoundRet::Str => PAIR_STR_TAG,
        BoundRet::Bytes => PAIR_BYTES_TAG,
        BoundRet::Wide => WIDE_TAG,
    }
}

/// The `string` return's compact byte: past every [`SlotType`] tag, so
/// no slot spelling collides with it.
const PAIR_STR_TAG: u8 = 8;

/// The `bytes` return's compact byte, beside the string one.
const PAIR_BYTES_TAG: u8 = 9;

/// The two-GP-word envelope's compact byte, beside the pair ones.
/// Additive inside the payload version, the constants-pool precedent: a
/// reader that predates it rejects the unknown byte as malformed, never
/// misreads it, so no format bump rides.
const WIDE_TAG: u8 = 10;

/// Parses a bound return's compact byte; `None` for unknown tags.
pub(crate) const fn bound_ret_from_tag(tag: u8) -> Option<BoundRet> {
    match tag {
        0 => Some(BoundRet::Unit),
        1 => Some(BoundRet::Int),
        2 => Some(BoundRet::Float),
        3 => Some(BoundRet::Bool),
        PAIR_STR_TAG => Some(BoundRet::Str),
        PAIR_BYTES_TAG => Some(BoundRet::Bytes),
        WIDE_TAG => Some(BoundRet::Wide),
        _ => None,
    }
}

/// One parameter crossing as a compact byte: the plain words their own
/// zero byte, the wide-aggregate envelope beside it.
pub(crate) const fn bound_param_tag(param: BoundParam) -> u8 {
    match param {
        BoundParam::Words => 0,
        BoundParam::WideAggregate => 1,
    }
}

/// Parses a parameter crossing's compact byte; `None` for unknown tags.
pub(crate) const fn bound_param_from_tag(tag: u8) -> Option<BoundParam> {
    match tag {
        0 => Some(BoundParam::Words),
        1 => Some(BoundParam::WideAggregate),
        _ => None,
    }
}

/// Parses a compact slot-type byte; `None` for unknown tags.
pub(crate) const fn slot_from_tag(tag: u8) -> Option<SlotType> {
    match tag {
        0 => Some(SlotType::I32),
        1 => Some(SlotType::I64),
        2 => Some(SlotType::F64),
        3 => Some(SlotType::Bool),
        4 => Some(SlotType::Ref),
        5 => Some(SlotType::Tag),
        6 => Some(SlotType::Raw),
        7 => Some(SlotType::Fn),
        _ => None,
    }
}

/// A dsmod module: the full header plus the sections carried in memory.
///
/// The type-metadata and effect-rows sections are versioned placeholders
/// with no in-memory data yet; the writer always emits their current
/// placeholder payload.
#[derive(Clone, PartialEq, Debug)]
pub struct Module {
    pub(crate) target: TargetClass,
    pub(crate) flags: Flags,
    pub(crate) name: String,
    pub(crate) deps: Vec<Dep>,
    pub(crate) source_hash: Hash128,
    pub(crate) collector: CollectorHooks,
    /// Committed field, value pending: 0 until the lowering defines the
    /// computation. Non-zero values read from a file are round-tripped,
    /// not validated.
    pub(crate) max_call_depth: u32,
    /// Committed field (IR-version checksum), value pending: 0 until
    /// the lowering defines the computation. Non-zero values read from a file are
    /// round-tripped, not validated.
    pub(crate) ir_checksum: u32,
    pub(crate) functions: Vec<Function>,
    /// The evidence-chain table: the staged evidence words index it,
    /// the nested runtime dispatches walk it one hop per call.
    pub(crate) chains: Vec<EvidenceChain>,
    /// The tag table (member atom name to tag id), in first-use order.
    pub(crate) tags: Vec<MemberTag>,
    /// The generic bodies' templates, in plan order.
    pub(crate) templates: Vec<Template>,
    /// `None` means the module carries no pc-to-span section.
    pub(crate) pc_spans: Option<SpanTable>,
}

impl Module {
    /// Creates a module with default flags, the dormant collector, the
    /// pending fields (zero), no dependencies, no functions, and no debug
    /// spans.
    #[must_use]
    pub fn new(name: impl Into<String>, target: TargetClass, source_hash: Hash128) -> Self {
        Self {
            target,
            flags: Flags::default(),
            name: name.into(),
            deps: Vec::new(),
            source_hash,
            collector: CollectorHooks::dormant(),
            max_call_depth: 0,
            ir_checksum: 0,
            functions: Vec::new(),
            chains: Vec::new(),
            tags: Vec::new(),
            templates: Vec::new(),
            pc_spans: None,
        }
    }

    /// The module name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The compilation target.
    #[must_use]
    pub fn target(&self) -> &TargetClass {
        &self.target
    }

    /// The header flags.
    #[must_use]
    pub fn flags(&self) -> Flags {
        self.flags
    }

    /// Replaces the header flags.
    #[must_use]
    pub fn with_flags(mut self, flags: Flags) -> Self {
        self.flags = flags;
        self
    }

    /// Marks the module stripped: sets [`Flags::STRIP`] and drops the
    /// span table so the writer emits no debug-spans section.
    #[must_use]
    pub fn stripped(mut self) -> Self {
        self.flags = self.flags.with_strip(true);
        self.pc_spans = None;
        self
    }

    /// The dependency list, in stored order.
    #[must_use]
    pub fn deps(&self) -> &[Dep] {
        &self.deps
    }

    /// Appends a dependency entry.
    #[must_use]
    pub fn with_dep(mut self, name: impl Into<String>, content_hash: Hash128) -> Self {
        self.deps.push(Dep {
            name: name.into(),
            content_hash,
        });
        self
    }

    /// The checked blake3-128 source hash.
    #[must_use]
    pub fn source_hash(&self) -> Hash128 {
        self.source_hash
    }

    /// The reserved two-hook collector interface state.
    #[must_use]
    pub fn collector(&self) -> CollectorHooks {
        self.collector
    }

    /// The committed max-call-depth field; 0 means "value pending"
    /// until the lowering defines the computation.
    #[must_use]
    pub const fn max_call_depth(&self) -> u32 {
        self.max_call_depth
    }

    /// The committed IR-version checksum field; 0 means "value
    /// pending" until the lowering defines the computation.
    #[must_use]
    pub const fn ir_checksum(&self) -> u32 {
        self.ir_checksum
    }

    /// The function records of the blocks payload, in stored order.
    #[must_use]
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// The function records of the blocks payload, consumed: the owning
    /// install path takes every body over without copying it.
    #[must_use]
    pub fn into_functions(self) -> Vec<Function> {
        self.functions
    }

    /// Appends a validated function record to the blocks payload.
    #[must_use]
    pub fn with_function(mut self, function: Function) -> Self {
        self.functions.push(function);
        self
    }

    /// Replaces the record named by `function.name()` in place, keeping
    /// the table's order and every other module section (the park-splice
    /// seam: the REPL rewrites the entry function's body between the
    /// lowerer and the install). Returns false when no record carries the
    /// name.
    pub fn replace_function(&mut self, function: Function) -> bool {
        match self
            .functions
            .iter()
            .position(|f| f.name() == function.name())
        {
            Some(at) => {
                self.functions[at] = function;
                true
            },
            None => false,
        }
    }

    /// The evidence-chain table, in stored order.
    #[must_use]
    pub fn chains(&self) -> &[EvidenceChain] {
        &self.chains
    }

    /// Appends one evidence-chain object; the caller validates the
    /// function and tail indexes against the finished tables (the writer's
    /// producer is the lowerer, the reader re-validates at parse).
    #[must_use]
    pub fn with_chain(mut self, chain: EvidenceChain) -> Self {
        self.chains.push(chain);
        self
    }

    /// The tag table (member atom name to module-wide tag id), in the
    /// lowerer's first-use order.
    #[must_use]
    pub fn tags(&self) -> &[MemberTag] {
        &self.tags
    }

    /// The module-wide tag id of a declared member atom name.
    #[must_use]
    pub fn tag_id(&self, name: &str) -> Option<u8> {
        self.tags
            .iter()
            .find(|tag| tag.name == name)
            .map(|tag| tag.id)
    }

    /// Appends one tag-table row; the caller keeps ids unique and the
    /// declaring identity honest (the lowerer's first-use assignment and
    /// its per-def rows do by construction).
    #[must_use]
    pub fn with_tag(
        mut self,
        file: impl Into<String>,
        decl: impl Into<String>,
        name: impl Into<String>,
        id: u8,
    ) -> Self {
        self.tags.push(MemberTag {
            file: file.into(),
            decl: decl.into(),
            name: name.into(),
            id,
        });
        self
    }

    /// The generic bodies' templates, in plan order.
    #[must_use]
    pub fn templates(&self) -> &[Template] {
        &self.templates
    }

    /// Appends one generic body's template.
    #[must_use]
    pub fn with_template(
        mut self,
        name: impl Into<String>,
        file: impl Into<String>,
        tree: Vec<u8>,
        records: Vec<u8>,
    ) -> Self {
        self.templates.push(Template {
            name: name.into(),
            file: file.into(),
            tree,
            records,
        });
        self
    }

    /// The pc-to-span table, or `None` when the section is absent
    /// (stripped or never recorded).
    #[must_use]
    pub fn pc_spans(&self) -> Option<&SpanTable> {
        self.pc_spans.as_ref()
    }

    /// Attaches the pc-to-span table.
    #[must_use]
    pub fn with_pc_spans(mut self, spans: SpanTable) -> Self {
        self.pc_spans = Some(spans);
        self
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        hash::{DefaultHasher, Hash, Hasher},
    };

    use super::{Constant, FuncRefKey};

    fn hash_of(constant: &Constant) -> u64 {
        let mut hasher = DefaultHasher::new();
        constant.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn constant_hash_keys_the_value_and_variant() {
        assert_eq!(hash_of(&Constant::I64(-42)), hash_of(&Constant::I64(-42)));
        assert_ne!(hash_of(&Constant::I64(1)), hash_of(&Constant::Bool(true)));
        assert_ne!(hash_of(&Constant::I64(1)), hash_of(&Constant::I64(0)));
        assert_eq!(
            hash_of(&Constant::Str("pool".to_owned())),
            hash_of(&Constant::Str("pool".to_owned()))
        );
        assert_eq!(
            hash_of(&Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 3
            }),
            hash_of(&Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 3
            })
        );
        assert_eq!(
            hash_of(&Constant::FuncRef {
                key: FuncRefKey::Native("m".to_owned()),
                func: 3
            }),
            hash_of(&Constant::FuncRef {
                key: FuncRefKey::Native("m".to_owned()),
                func: 3
            })
        );
        // a dependency position and a native name never collide as keys
        assert_ne!(
            hash_of(&Constant::FuncRef {
                key: FuncRefKey::Dep(1),
                func: 0
            }),
            hash_of(&Constant::FuncRef {
                key: FuncRefKey::Native("1".to_owned()),
                func: 0
            })
        );
    }

    #[test]
    fn constant_hash_keys_the_f64_bit_pattern() {
        assert_eq!(hash_of(&Constant::F64(3.25)), hash_of(&Constant::F64(3.25)));
        // distinct bit patterns stay distinct keys, so no dedupe merges a
        // signed zero or a NaN payload onto another entry
        assert_ne!(hash_of(&Constant::F64(0.0)), hash_of(&Constant::F64(-0.0)));
        assert_ne!(
            hash_of(&Constant::F64(f64::from_bits(0x7ff8_0000_dead_beef))),
            hash_of(&Constant::F64(f64::from_bits(0x7ff8_0000_beef_dead)))
        );
    }

    #[test]
    fn constant_is_a_pool_index_key() {
        let mut index = HashMap::new();
        index.insert(Constant::Str("pool".to_owned()), 0u16);
        index.insert(Constant::I64(7), 1u16);
        assert_eq!(index.get(&Constant::Str("pool".to_owned())), Some(&0));
        assert_eq!(index.get(&Constant::I64(7)), Some(&1));
        assert_eq!(index.get(&Constant::I64(8)), None);
    }
}
