//! The two-slot module table: versioned module slots and
//! fully-qualified function resolution.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

use ds_abi::{
    BoundParam, BoundRet, EntryDescriptor, Inst, InstDecodeError, Uop, uop::MAX_FRAME_SLOTS,
};

use crate::{
    bound::BoundModule,
    native::NativeFunction,
    platform::Platform,
    program::{Const, ConstFuncRef, ConstKind, FunctionDef},
};

/// Why a module version cannot be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleBuildError {
    /// Two functions in one version share a name.
    DuplicateFunction(String),
    /// A function's pool exceeds the u16 index space the encoding addresses.
    PoolTooLarge { func: String, len: usize },
    /// A function's frame exceeds the 256-slot cap the ISA's u8 slot
    /// operands address — the same width limit the lowerer enforces,
    /// caught here so a producer bypassing ds-lower fails at load instead
    /// of panicking at a slot operand.
    FrameTooWide {
        /// The function whose layout is too wide.
        func: String,
        /// The layout's slot count.
        slots: usize,
    },
    /// A body word does not decode: the stream is not canonical.
    BodyDecode {
        /// The function whose body is malformed.
        func: String,
        /// The instruction index of the malformed word.
        pc: u32,
        /// Why the word does not decode (uops outside 0xE, RC ops inside).
        cause: InstDecodeError,
    },
    /// A `FUNCF` word disagrees with the function's frame layout slot count.
    FuncfMismatch {
        /// The function whose entry disagrees.
        func: String,
        /// The `FUNCF` operand.
        funcef: u16,
        /// The layout's slot count.
        layout: usize,
    },
    /// A pool-index operand is out of range for its function's pool.
    PoolIndex {
        /// The function whose body addresses the pool.
        func: String,
        /// The offending pool index.
        kidx: u16,
    },
    /// A pool entry is loaded by an opcode of the wrong kind.
    PoolKind {
        /// The function whose pool holds the entry.
        func: String,
        /// The offending pool index.
        kidx: u16,
        /// The kind the opcode requires.
        expected: ConstKind,
        /// The kind the entry holds.
        found: ConstKind,
    },
    /// A RETSPAN addresses slots past its function's frame: the span must
    /// fit inside the callee's own slots (`src + n <= slots`), which is a
    /// static layout fact.
    RetSpanLayout {
        /// The function whose body carries the op.
        func: String,
        /// The span's first slot.
        src: u8,
        /// The span's word count.
        span: u8,
        /// The function's slot count.
        slots: usize,
    },
    /// An evidence-chain entry indexes outside the module's own tables
    /// (the function or the chain table itself): the dsmod reader rejects
    /// this class at parse, so reaching it names a bypassed producer.
    ChainIndex {
        /// The offending chain-table index.
        chain: usize,
        /// The index that escapes its table.
        index: u32,
    },
    /// An `ARENA_RESTORE` reads a slot this body never wrote a mark into:
    /// a hand-packed cursor can rewind below the frame's entry, name a
    /// chunk the arena re-grew, or address a slot past the function's
    /// frame, so the body is refused at load. The refusal also stands in
    /// for the dominance analysis's budget guard, which no converging
    /// body reaches.
    ArenaRestoreWithoutMark {
        /// The function whose body carries the rewind.
        func: String,
        /// The instruction index of the rewind.
        pc: u32,
        /// The source slot the body reads the cursor from.
        slot: u8,
    },
}

/// A loaded function: definition plus its two-word entry descriptor.
/// Word 1 stays null until the JIT writer compiles this function, so
/// [`EntryDescriptor::resolve`] answers with word 0: this function's index
/// in the module version's function table.
#[derive(Debug)]
pub struct Function {
    /// The function's name within its module.
    pub name: String,
    /// The function's static frame layout.
    pub layout: ds_abi::FrameLayout,
    /// The function's constant pool (the dsmod blocks-payload granularity).
    pub pool: Vec<Const>,
    /// The encoded uop body.
    pub code: Vec<u32>,
    /// The function's content identity — the body (code words and pool
    /// constants) plus the frame layout, whose parameter words carry a
    /// lambda's capture set — hashed on the first identity demand, never
    /// at table build. The name is excluded on purpose: a synthesized
    /// lambda's name changes when its enclosing declaration renames, so
    /// hashing it would turn a pure rename into a content change and
    /// close the content rescue. Session-internal identity (two tables
    /// of one VM compare); never serialized.
    content: OnceLock<u64>,
    /// The two-word entry descriptor; word 0 is this function's table index.
    pub entry: EntryDescriptor,
}

impl Function {
    /// The function's content identity: body plus capture set, the value a
    /// moved lambda's re-key judges (two functions hashing equal are
    /// behaviorally identical, so the re-key only preserves identity).
    /// Hashed here on first read: only a module swap's re-key judges it, so
    /// a load pays nothing for it.
    #[must_use]
    pub fn content_hash(&self) -> u64 {
        *self
            .content
            .get_or_init(|| content_hash(&self.layout, &self.code, &self.pool))
    }

    /// Whether the name keys by the plan's mint ordinal: the synthesized
    /// spelling `{enclosing}${ordinal}` (a value-position lambda or a
    /// spawn child), minted with `$` outside the identifier charset so a
    /// user-declared name never carries it. The ordinal replays with the
    /// enclosing body's mint order, so the name survives a table reorder
    /// and the name judge owns the identity; the content judge stays
    /// this name class's fallback for what the name judge misses (a
    /// renamed spelling, an edited capture set). Every other name
    /// (`{name}$deinit`, the `#`-mangled impl members, declared names)
    /// owns its identity outright.
    #[must_use]
    pub fn embeds_mint_ordinal(&self) -> bool {
        self.name
            .rsplit_once('$')
            .is_some_and(|(_, tail)| tail.parse::<u32>().is_ok())
    }
}

/// One function's content hash: the frame layout (slots, parameter count,
/// argument area — the parameter words are a lambda's capture set), the
/// encoded body, and the pool constants, in order. The FuncRef entries
/// hash by their resolved spelling, which is stable across a module's own
/// swaps (module ids never move), so a reordered table and its retiring
/// predecessor compare like for like.
fn content_hash(layout: &ds_abi::FrameLayout, code: &[u32], pool: &[Const]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    layout.slots().hash(&mut hasher);
    layout.params_len().hash(&mut hasher);
    layout.arg_area_len().hash(&mut hasher);
    for word in code {
        hasher.write_u32(*word);
    }
    for entry in pool {
        std::mem::discriminant(entry).hash(&mut hasher);
        match entry {
            Const::I64(v) => hasher.write_i64(*v),
            Const::F64(v) => hasher.write_u64(v.to_bits()),
            Const::Bool(v) => hasher.write_u8(u8::from(*v)),
            Const::Str(s) => s.hash(&mut hasher),
            Const::FuncRef(ConstFuncRef::Uop { module, func }) => {
                hasher.write_u8(0);
                hasher.write_u32(*module);
                hasher.write_u32(*func);
            },
            Const::FuncRef(ConstFuncRef::Named { module, func }) => {
                hasher.write_u8(1);
                module.hash(&mut hasher);
                hasher.write_u32(*func);
            },
            Const::FuncRef(ConstFuncRef::Bound {
                module,
                index,
                ret,
                params,
            }) => {
                hasher.write_u8(2);
                module.hash(&mut hasher);
                hasher.write_u32(*index);
                hasher.write_u8(match ret {
                    BoundRet::Unit => 0,
                    BoundRet::Int => 1,
                    BoundRet::Float => 2,
                    BoundRet::Bool => 3,
                    BoundRet::Str => 4,
                    BoundRet::Bytes => 5,
                    BoundRet::Wide => 6,
                });
                for crossing in params {
                    hasher.write_u8(match crossing {
                        BoundParam::Words => 0,
                        BoundParam::WideAggregate => 1,
                    });
                }
            },
            Const::CallsSpan { nargs, answer } => {
                hasher.write_u8(*nargs);
                answer.hash(&mut hasher);
            },
        }
    }
    hasher.finish()
}

/// One immutable version of a module: a name, a function table, its name
/// index, and the content hash the load protocol validates dependency
/// links against when the version is installed. Every function body is
/// decode-checked once at load, its `FUNCF` cross-checked against its
/// layout, and every pool-index operand checked against its pool's
/// kinds, so a bad stream never reaches the dispatcher.
#[derive(Debug)]
pub struct ModuleVersion {
    name: String,
    functions: Vec<Function>,
    /// The dependency list's names in header order: the dep-position
    /// encoding a stamped hook fact carries resolves its declaring
    /// module's install id through this list (position `n` names
    /// `dep_names[n - 1]`), the container fact's own module-scoped
    /// identity walk. A directly built version carries none.
    dep_names: Vec<String>,
    /// The evidence-chain table: one entry per chain object the
    /// staged evidence words index. A chain's `next` tail indexes
    /// address this version's own table, resolved at dispatch like the
    /// sentinel slot word; a dep row's `func` addresses the linked dep
    /// module's own table through the dep name, so no install-time
    /// rewrite runs over the rows.
    chains: Vec<ds_mod::EvidenceChain>,
    /// The module's tag table: a tag word's atom id to the declaring
    /// declaration and label, the name side the host faces render a
    /// tag answer through (the code words carry the ids alone).
    tags: Vec<ds_mod::MemberTag>,
    index: BTreeMap<String, u32>,
    /// The content identity the load protocol validates dependency
    /// links against (a dsmod module's content hash is its source hash);
    /// `None` for a directly built version, which carries
    /// no content identity.
    content_hash: Option<ds_mod::Hash128>,
    /// The strippable pc-to-span table: the one source channel the
    /// trap renderer, the debugger breakpoints, and the sampling
    /// profiler name positions through. `None` when the module was
    /// stripped or built directly.
    spans: Option<ds_mod::SpanTable>,
    /// The tier-2 SSA lowering the load path built behind the tier
    /// switch: a read-only pass over the module's own records, stored
    /// for the word-1 writer and consumed by nothing in tier 1. The
    /// lowering is per function — a function whose record refused keeps
    /// an empty slot in the map and stays interpreted. `None` for a
    /// switch-off load or a direct host build, and no tier-1 behavior
    /// reads either absence.
    lowering: Option<ds_jit::LoweredModule>,
    /// The compiled-entry facts of each function, written at load behind
    /// the tier switch exactly when the function's descriptor flipped:
    /// the scratch width the call seam stages and the answer word's kind.
    /// `None` stays `None` — a refused function never flips.
    word1: Vec<Option<ds_jit::word1::Facts>>,
    /// The compiled bodies this version owns: the pages the flipped
    /// descriptors name. Keeping them here pins each page's lifetime to
    /// the version's own, and a dying version's pages die with it.
    word1_bodies: Vec<ds_jit::word1::CompiledBody>,
    /// The version-wide constant pool the word-1 context stamps: every
    /// function's constants in table order, the string loads' operands
    /// rebased onto it at lowering, so a page-to-page hop forwarding the
    /// context unchanged reads the right entry from every page of the
    /// chain. Empty for a switch-off load, where no context is ever
    /// built.
    word1_pool: Vec<Const>,
}

impl ModuleVersion {
    /// Loads a version: rejects duplicate names, checks every frame against
    /// the ISA's u8 slot space, decode-checks every body word, cross-checks
    /// each `FUNCF` against its layout, validates every pool access, and
    /// assigns function-table indices (which become entry descriptor word
    /// 0). The tier-2 word stays null; it flips exactly once when the JIT
    /// compiles the function.
    pub fn new(name: impl Into<String>, defs: Vec<FunctionDef>) -> Result<Self, ModuleBuildError> {
        let mut functions = Vec::with_capacity(defs.len());
        let mut index = BTreeMap::new();
        for (position, def) in defs.into_iter().enumerate() {
            let func_id = u32::try_from(position).expect("function table exceeds u32");
            if index.insert(def.name.clone(), func_id).is_some() {
                return Err(ModuleBuildError::DuplicateFunction(def.name));
            }
            validate_body(&def)?;
            functions.push(Function {
                entry: EntryDescriptor::new_interpreted(position),
                content: OnceLock::new(),
                name: def.name,
                layout: def.layout,
                pool: def.pool,
                code: def.code,
            });
        }
        Ok(Self {
            name: name.into(),
            functions,
            dep_names: Vec::new(),
            chains: Vec::new(),
            tags: Vec::new(),
            index,
            content_hash: None,
            spans: None,
            lowering: None,
            word1: Vec::new(),
            word1_bodies: Vec::new(),
            word1_pool: Vec::new(),
        })
    }

    /// A version built without the load checks: the entry-check pin's
    /// seam. A host-registered module that skipped [`ModuleVersion::new`]
    /// is the only way a frame past the u8 slot space reaches the
    /// dispatcher, and the tests build exactly that.
    #[cfg(test)]
    pub(crate) fn unvalidated(name: impl Into<String>, defs: Vec<FunctionDef>) -> Self {
        let mut functions = Vec::with_capacity(defs.len());
        let mut index = BTreeMap::new();
        for (position, def) in defs.into_iter().enumerate() {
            let func_id = u32::try_from(position).expect("function table exceeds u32");
            index.insert(def.name.clone(), func_id);
            functions.push(Function {
                entry: EntryDescriptor::new_interpreted(position),
                content: OnceLock::new(),
                name: def.name,
                layout: def.layout,
                pool: def.pool,
                code: def.code,
            });
        }
        Self {
            name: name.into(),
            functions,
            dep_names: Vec::new(),
            chains: Vec::new(),
            tags: Vec::new(),
            index,
            content_hash: None,
            spans: None,
            lowering: None,
            word1: Vec::new(),
            word1_bodies: Vec::new(),
            word1_pool: Vec::new(),
        }
    }

    /// Attaches the module's evidence-chain table, validating every
    /// entry's function index against the function table and every tail
    /// index against the chain table itself.
    ///
    /// # Errors
    ///
    /// Returns [`ModuleBuildError::ChainIndex`] when an entry escapes its
    /// table — the dsmod reader already rejects the class at parse, so a
    /// failure here names a producer that bypassed it.
    pub fn with_chains(
        mut self,
        chains: Vec<ds_mod::EvidenceChain>,
    ) -> Result<Self, ModuleBuildError> {
        let len = chains.len();
        for (chain, entry) in chains.iter().enumerate() {
            if usize::try_from(entry.func).is_ok_and(|func| func < self.functions.len())
                && entry
                    .next
                    .iter()
                    .all(|tail| usize::try_from(*tail).is_ok_and(|tail| tail < len))
            {
                continue;
            }
            let index = if usize::try_from(entry.func).is_ok_and(|func| func < self.functions.len())
            {
                entry.next.first().copied().unwrap_or(u32::MAX)
            } else {
                entry.func
            };
            return Err(ModuleBuildError::ChainIndex { chain, index });
        }
        self.chains = chains;
        Ok(self)
    }

    /// Records the version's content hash: the identity the load
    /// protocol validates a dependent's linked hash against. The dsmod
    /// install stamps it from the module's source hash; a host building
    /// a version directly records none.
    #[must_use]
    pub fn with_content_hash(mut self, hash: ds_mod::Hash128) -> Self {
        self.content_hash = Some(hash);
        self
    }

    /// Attaches the module's pc-to-span table; the dsmod install takes
    /// it from the module's debug-spans section, a host building a
    /// version directly records none.
    #[must_use]
    pub fn with_spans(mut self, spans: Option<ds_mod::SpanTable>) -> Self {
        self.spans = spans;
        self
    }

    /// Records the dependency list's names in header order: the load
    /// path stamps them from the module's header, so a stamped hook
    /// fact's dep-position encoding resolves its declaring module. A
    /// host building a version directly records none.
    #[must_use]
    pub fn with_dep_names(mut self, names: Vec<String>) -> Self {
        self.dep_names = names;
        self
    }

    /// The dependency name a dep-position encoding addresses: encoding
    /// `n` (one based, `0` the enclosing module itself) names the
    /// `n - 1`-th entry.
    #[must_use]
    pub fn dep_name(&self, at: usize) -> Option<&str> {
        self.dep_names.get(at).map(String::as_str)
    }

    /// Attaches the tier-2 lowering the load path built behind the tier
    /// switch: the crate-internal write side ([`crate::loader::build`]),
    /// while [`Self::lowering`] is the word-1 writer's read side.
    pub(crate) fn with_lowering(mut self, lowering: Option<ds_jit::LoweredModule>) -> Self {
        self.lowering = lowering;
        self
    }

    /// Attaches the compiled entries the word-1 writer built at load and
    /// flips each named function's descriptor, the one-way compare-and-
    /// swap. The version is not yet published, so the rows and the pages
    /// land before the descriptors do, and a fresh version's descriptors
    /// are always null: the flip cannot race a caller and cannot repeat.
    pub(crate) fn with_word1(
        mut self,
        entries: Vec<(u32, ds_jit::word1::CompiledBody, ds_jit::word1::Facts)>,
    ) -> Self {
        debug_assert!(
            self.word1.is_empty(),
            "the writer attaches once per version"
        );
        self.word1 = vec![None; self.functions.len()];
        self.word1_bodies = Vec::with_capacity(entries.len());
        for (func, body, facts) in entries {
            let code = body.code_ptr();
            self.word1_bodies.push(body);
            self.word1[func as usize] = Some(facts);
            self.functions[func as usize]
                .entry
                .try_compile(code)
                .expect("a fresh version's descriptor is null");
        }
        self
    }

    /// Attaches the version-wide word-1 pool the load built behind the
    /// tier switch: the mapped functions' constants in table order, the
    /// runs the lowering's string-load rebase prefixes over the same
    /// records.
    pub(crate) fn with_word1_pool(mut self, pool: Vec<Const>) -> Self {
        assert!(
            self.word1_pool.is_empty(),
            "the word-1 pool attaches once per version"
        );
        self.word1_pool = pool;
        self
    }

    /// The version-wide word-1 pool: the merged constants the word-1
    /// context stamps, the string loads' operands naming its indices.
    pub(crate) fn word1_pool(&self) -> &[Const] {
        &self.word1_pool
    }

    /// The compiled-entry facts of one function, present exactly when its
    /// descriptor flipped at load: the scratch width the call seam stages
    /// and the answer word's kind. A refused or switch-off function has
    /// no compiled entry and answers `None`, whatever the tier state.
    #[must_use]
    pub fn word1(&self, func: u32) -> Option<ds_jit::word1::Facts> {
        if self.functions[func as usize].entry.tier2_code() == 0 {
            return None;
        }
        self.word1.get(func as usize).copied().flatten()
    }

    /// The version's tier-2 SSA lowering, when the load built one: the
    /// word-1 writer's input. `None` never changes tier-1 behavior.
    #[must_use]
    pub fn lowering(&self) -> Option<&ds_jit::LoweredModule> {
        self.lowering.as_ref()
    }

    /// The version's pc-to-span table, `None` when stripped or absent:
    /// the only source channel the tools name positions through.
    #[must_use]
    pub fn pc_spans(&self) -> Option<&ds_mod::SpanTable> {
        self.spans.as_ref()
    }

    /// The source position one function's pc runs at: file name, line,
    /// and column, read only through the span table; `None` before a
    /// region or with no table.
    #[must_use]
    pub fn location(&self, func: u32, pc: u32) -> Option<(&str, u32, u32)> {
        self.spans.as_ref()?.location(func, pc)
    }

    /// The version's recorded content hash, if any: what a dependency
    /// link's hash is compared against when this version holds the
    /// linked name's current slot.
    #[must_use]
    pub const fn content_hash(&self) -> Option<ds_mod::Hash128> {
        self.content_hash
    }

    /// The module's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// All functions in table order; the position is entry word 0.
    #[must_use]
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// The evidence-chain table the staged evidence words index.
    #[must_use]
    pub fn chains(&self) -> &[ds_mod::EvidenceChain] {
        &self.chains
    }

    /// The module's tag table, in the lowerer's first-use order: the
    /// name side a host face renders a tag word's atom through.
    #[must_use]
    pub fn tags(&self) -> &[ds_mod::MemberTag] {
        &self.tags
    }

    /// Attaches the module's tag table: ids only, nothing to validate.
    #[must_use]
    pub fn with_tags(mut self, tags: Vec<ds_mod::MemberTag>) -> Self {
        self.tags = tags;
        self
    }

    /// Looks a function up by name.
    #[must_use]
    pub fn function(&self, name: &str) -> Option<&Function> {
        let &func_id = self.index.get(name)?;
        self.functions.get(func_id as usize)
    }

    /// The position in `incoming` whose function is the surviving identity
    /// of this table's function `at`: the name-plus-layout judge first (the
    /// ordinary redirect, at whatever position the name landed), then — for
    /// a synthesized `$`-ordinal name the judge missed (a renamed
    /// spelling, an edited capture set) — the content judge: body plus
    /// capture set hashing equal against exactly one incoming candidate.
    /// Zero or multiple content matches answer `None`: the re-key never
    /// guesses.
    #[must_use]
    pub(crate) fn surviving_index(&self, at: u32, incoming: &Self) -> Option<u32> {
        let old = self.functions.get(usize::try_from(at).ok()?)?;
        let by_identity = incoming
            .functions
            .iter()
            .position(|f| f.name == old.name && f.layout == old.layout)
            .and_then(|at| u32::try_from(at).ok());
        by_identity.or_else(|| {
            old.embeds_mint_ordinal()
                .then(|| incoming.content_unique(old.content_hash()))
                .flatten()
        })
    }

    /// The one function whose content identity hashes to `content`, or
    /// `None` when none or several do (the ambiguous match no re-key may
    /// resolve).
    #[must_use]
    pub(crate) fn content_unique(&self, content: u64) -> Option<u32> {
        let mut matches = self
            .functions
            .iter()
            .enumerate()
            .filter(|(_, f)| f.content_hash() == content);
        let (at, _) = matches.next()?;
        matches
            .next()
            .is_none()
            .then(|| u32::try_from(at).expect("function tables fit u32"))
    }
}

/// Load-time body validation: canonical decode, FUNCF-vs-layout agreement,
/// and pool-index/kind agreement.
fn validate_body(def: &FunctionDef) -> Result<(), ModuleBuildError> {
    if def.pool.len() > usize::from(u16::MAX) + 1 {
        return Err(ModuleBuildError::PoolTooLarge {
            func: def.name.clone(),
            len: def.pool.len(),
        });
    }
    // slot operands are u8: the cap is 256 slots (indices 0-255), and a
    // wider frame could never be fully addressed
    if def.layout.slots().len() > usize::from(MAX_FRAME_SLOTS) {
        return Err(ModuleBuildError::FrameTooWide {
            func: def.name.clone(),
            slots: def.layout.slots().len(),
        });
    }
    // decode once: the load checks and the arena dominance walk read the
    // same stream
    let mut ops: Vec<Inst> = Vec::with_capacity(def.code.len());
    for (pc, &word) in def.code.iter().enumerate() {
        let pc = u32::try_from(pc).expect("pc fits u32");
        ops.push(
            Inst::decode(pc, word).map_err(|cause| ModuleBuildError::BodyDecode {
                func: def.name.clone(),
                pc,
                cause,
            })?,
        );
    }
    for inst in &ops {
        let op = match inst {
            Inst::Uop(op) => *op,
            // the 0xE RC pair: no pool, no layout fact to check —
            // the slot addressing traps at run time like every other
            // operand
            Inst::Rc(_) => continue,
        };
        if let Uop::Funcf { frame_slots } = op
            && usize::from(frame_slots) != def.layout.slots().len()
        {
            return Err(ModuleBuildError::FuncfMismatch {
                func: def.name.clone(),
                funcef: frame_slots,
                layout: def.layout.slots().len(),
            });
        }
        // the RETSPAN span is a static frame-layout fact: it must fit
        // inside the callee's own slots
        if let Uop::RetSpan { src, n } = op
            && usize::from(src) + usize::from(n) > def.layout.slots().len()
        {
            return Err(ModuleBuildError::RetSpanLayout {
                func: def.name.clone(),
                src,
                span: n,
                slots: def.layout.slots().len(),
            });
        }
        // which pool kinds each loading opcode accepts, and the primary
        // kind its trap names: KIMM loads i64 entries, KCONST the non-i64
        // constant words (this VM executes f64, bool, and fn words), KSTR
        // the string entries, CALL/CALLT/CALLG/CALLTG the function
        // references
        let (kidx, accepts, expected): (_, &[_], _) = match op {
            Uop::Kimm { kidx, .. } => (kidx, &[ConstKind::I64], ConstKind::I64),
            Uop::Kconst { kidx, .. } => (
                kidx,
                &[ConstKind::F64, ConstKind::Bool, ConstKind::FuncRef],
                ConstKind::F64,
            ),
            Uop::Kstr { kidx, .. } | Uop::KstrBorrow { kidx, .. } => {
                (kidx, &[ConstKind::Str], ConstKind::Str)
            },
            Uop::Call { callee, .. }
            | Uop::Callt { callee, .. }
            | Uop::Callg { callee, .. }
            | Uop::Calltg { callee, .. } => (callee, &[ConstKind::FuncRef], ConstKind::FuncRef),
            Uop::CallsSpan { span, .. } => (span, &[ConstKind::CallsSpan], ConstKind::CallsSpan),
            _ => continue,
        };
        let found = def
            .pool
            .get(usize::from(kidx.0))
            .ok_or(ModuleBuildError::PoolIndex {
                func: def.name.clone(),
                kidx: kidx.0,
            })?;
        if !accepts.contains(&found.kind()) {
            return Err(ModuleBuildError::PoolKind {
                func: def.name.clone(),
                kidx: kidx.0,
                expected,
                found: found.kind(),
            });
        }
    }
    check_arena_restores(def, &ops)
}

/// One word per 64 frame slots: the u8 slot operands cap a frame at 256
/// slots, so a per-pc mark state fits this stride.
const SLOT_WORDS: usize = 4;

/// Refuses an `ARENA_RESTORE` whose source slot no `ARENA_MARK` dominates
/// (a source addressing past the function's frame holds no mark any
/// spelling could have written, so it refuses under the same rule): a
/// cursor read from a constant or an argument can name a re-grown chunk
/// or a position below the frame's entry, and no runtime check tells it from
/// a live cursor once the arena re-grew the chunk. The forward
/// must-analysis keeps one bit per frame slot per pc: a slot holds a mark
/// only where every predecessor agrees, `ARENA_MARK` is the one write that
/// sets a bit, every other write clears it, and the entry frame holds none.
/// Each worklist step strictly narrows at least one bit, so a converging
/// walk stays under `ops.len() * words * 64 + 2` steps; a generous multiple
/// of that bound arms the budget guard, which turns a narrowing regression
/// into this rule's refusal instead of a hang.
fn check_arena_restores(def: &FunctionDef, ops: &[Inst]) -> Result<(), ModuleBuildError> {
    // the walk's states are read at restores alone: a body without one
    // skips the analysis entirely
    if !ops
        .iter()
        .any(|inst| matches!(inst, Inst::Uop(Uop::ArenaRestore { .. })))
    {
        return Ok(());
    }
    let slots = def.layout.slots().len();
    let words = slots.div_ceil(64).max(1);
    debug_assert!(words <= SLOT_WORDS);
    // in-states: the universe for every pc but entry; the fixpoint only
    // removes bits, so a join narrows to what all its predecessors agree on
    let mut states = vec![u64::MAX; ops.len() * words];
    states[..words].fill(0);
    // the worklist carries the pcs whose in-state a predecessor changed;
    // the budget holds four times the converging bound, so a body that
    // spends it names a regression in the narrowing, not its own shape
    let budget = ops
        .len()
        .saturating_mul(words * 64)
        .saturating_mul(4)
        .saturating_add(16);
    let mut steps = 0usize;
    let mut work = vec![0u32];
    while let Some(pc) = work.pop() {
        steps += 1;
        if steps > budget {
            // a converging walk cannot spend the budget, so reaching it
            // means no restore's mark could be proven: the first restore
            // carries the refusal
            let (pc, slot) = ops
                .iter()
                .enumerate()
                .find_map(|(at, inst)| match inst {
                    Inst::Uop(Uop::ArenaRestore { src }) => {
                        Some((u32::try_from(at).expect("pc fits u32"), *src))
                    },
                    _ => None,
                })
                .expect("the early return leaves a body with a restore");
            return Err(ModuleBuildError::ArenaRestoreWithoutMark {
                func: def.name.clone(),
                pc,
                slot,
            });
        }
        let at = usize::try_from(pc).expect("pc fits usize");
        let mut out = [0u64; SLOT_WORDS];
        out[..words].copy_from_slice(&states[at * words..(at + 1) * words]);
        match ops[at] {
            Inst::Uop(Uop::ArenaMark { dst }) => set_mark(&mut out[..words], slots, dst, true),
            Inst::Uop(op) => {
                for &written in op.writes().as_slice() {
                    set_mark(&mut out[..words], slots, written, false);
                }
            },
            Inst::Rc(_) => {},
        }
        let (successors, len) = successors(ops[at], pc);
        for &succ in &successors[..len] {
            let Ok(succ) = usize::try_from(succ) else {
                continue;
            };
            let Some(base) = succ.checked_mul(words).filter(|&base| {
                base.checked_add(words)
                    .is_some_and(|end| end <= states.len())
            }) else {
                continue;
            };
            let mut changed = false;
            for (word, &incoming) in out[..words].iter().enumerate() {
                let narrowed = states[base + word] & incoming;
                changed |= narrowed != states[base + word];
                states[base + word] = narrowed;
            }
            if changed {
                work.push(u32::try_from(succ).expect("a body pc fits u32"));
            }
        }
    }
    for (at, inst) in ops.iter().enumerate() {
        let Inst::Uop(Uop::ArenaRestore { src }) = inst else {
            continue;
        };
        // a source addressing past the frame holds no mark this body
        // could have written, so it refuses under the same rule
        let slot = usize::from(*src);
        if slot < slots && (states[at * words + slot / 64] >> (slot % 64)) & 1 == 1 {
            continue;
        }
        return Err(ModuleBuildError::ArenaRestoreWithoutMark {
            func: def.name.clone(),
            pc: u32::try_from(at).expect("pc fits u32"),
            slot: *src,
        });
    }
    Ok(())
}

/// Sets or clears one frame slot's mark bit in a state word span.
fn set_mark(state: &mut [u64], slots: usize, slot: u8, held: bool) {
    let slot = usize::from(slot);
    if slot >= slots {
        return;
    }
    let bit = 1u64 << (slot % 64);
    if held {
        state[slot / 64] |= bit;
    } else {
        state[slot / 64] &= !bit;
    }
}

/// The pcs one instruction transfers to: the branch target and/or the
/// fallthrough. A return, halt, or tail transfer leaves the body.
fn successors(inst: Inst, pc: u32) -> ([u32; 2], usize) {
    let fallthrough = pc + 1;
    match inst {
        Inst::Uop(Uop::Jmp { target }) => ([target, fallthrough], 1),
        Inst::Uop(Uop::Jmpif { target, .. } | Uop::JmpifNot { target, .. }) => {
            ([target, fallthrough], 2)
        },
        Inst::Uop(
            Uop::Ret { .. }
            | Uop::RetSpan { .. }
            | Uop::Halt { .. }
            | Uop::Callt { .. }
            | Uop::Calltg { .. },
        ) => ([fallthrough, fallthrough], 0),
        _ => ([fallthrough, fallthrough], 1),
    }
}

/// A module version's row in the per-VM version table: the u32 name the hot
/// seams carry — every frame's chain entry, every parked fiber's resume
/// point, every CALL-cache row — in place of a shared handle, so a call or
/// a return moves no reference count. Assigned at install; a row the
/// sweep retired names no frame, parked fiber, or cache entry (the
/// sweep's own proof), so its index reuses at a later install while every
/// live index still names its own version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersionIdx(pub(crate) u32);

#[derive(Clone, Debug)]
pub struct ModuleSlots {
    /// The module id a scalar FuncRef word addresses: this name's
    /// first-install position in the registry's id space.
    id: u32,
    current: VersionIdx,
    retiring: Option<VersionIdx>,
}

impl ModuleSlots {
    /// The version-table row of the version qualified calls resolve
    /// through.
    #[must_use]
    pub fn current_idx(&self) -> VersionIdx {
        self.current
    }

    /// The version-table row of the previous version, if any frames may
    /// still run it.
    #[must_use]
    pub fn retiring_idx(&self) -> Option<VersionIdx> {
        self.retiring
    }
}

/// The module registry: every loaded module's two slots, the version
/// table, and the native modules. The VM owns one and resolves every call
/// through the current slot, so a swap changes the destination of
/// subsequent calls immediately; frames already running a retiring version
/// keep their code and pool until nothing references them — every frame
/// carries a [`VersionIdx`], and the table owns each version's survival
/// until an install-time sweep proves nothing references its row; a swept
/// row's index reuses at a later install, so the table's
/// width tracks live rows, never install count. Native modules ([`NativeFunction`] tables, the
/// builtin mechanism) live in the same name space: a pool FuncRef resolves through
/// the uop tables first, the native tables second, so `CALL` has one
/// resolution path for both callee kinds.
#[derive(Debug, Default)]
pub struct ModuleRegistry {
    modules: BTreeMap<String, ModuleSlots>,
    natives: BTreeMap<String, Arc<Vec<NativeFunction>>>,
    /// The installed platform handlers, by name: the world
    /// surface's capability gate — a world call site's FuncRef resolves
    /// through the platform's table only when the platform serves the
    /// op's capability.
    platforms: BTreeMap<String, Arc<Platform>>,
    /// The installed bound-artifact modules, by manifest artifact name:
    /// one per `[artifacts]` library the run's graph resolved, holding the
    /// exported symbols in enumeration order — the tables pool
    /// `Constant::Bound` callees address. Host-side like the platforms:
    /// the workers' code snapshot never carries them, so a foreign call
    /// inside a pooled child refuses with the standard unresolved-callee
    /// trap.
    bound: BTreeMap<String, Arc<BoundModule>>,
    /// The module-id space scalar FuncRef words address: one id per
    /// module name, assigned at first install and stable across swaps.
    /// Module ids are name-keyed like the pool FuncRef's: a name assigns one
    /// at first install. This vector is the id-to-name direction; the
    /// name-to-id direction rides each slot's own `id`, so a name lookup
    /// is one `modules` descent.
    id_names: Vec<String>,
    /// The per-VM version table: one row per live installed version, plus
    /// the retired rows whose slots wait on reuse. The row holds the one
    /// `Arc` that owns the version's survival — the version's single
    /// home, so immutable code stays `Send + Sync` for worker sharing —
    /// and every other holder of a version is a [`VersionIdx`] naming the
    /// row. A row is dropped only by the install-time sweep, which proves
    /// no live frame or parked fiber names it — the hint and cache
    /// entries never reach a sweep, since the install takes the hint and
    /// empties the cache before it runs — and a dropped row's slot reuses
    /// at a later install, so the table's width stays bounded under
    /// install churn.
    versions: Vec<Option<Arc<ModuleVersion>>>,
    /// The rows no module slot names, in detach order: each install under
    /// a loaded name moves the outgoing retiring row here, and the next
    /// sweep judges the list — a row a live frame or parked fiber still
    /// names stays queued until the next install's sweep retires it.
    detached: Vec<VersionIdx>,
    /// The reuse freelist: the indices of rows the sweep dropped, most
    /// recently retired first. The sweep proved no frame, parked fiber, or
    /// cache names them, so a reused index never aliases a live one.
    retired: Vec<VersionIdx>,
    /// The last run entry [`ModuleRegistry::resolve`] answered, as of
    /// `generation`: a host drive re-entering one entry skips both name
    /// lookups. A hint beside the authoritative lookup, so a miss costs one
    /// full resolution, and a module install clears it.
    entry: RefCell<Option<ResolvedEntry>>,
    /// Bumped by every install (module version or native table): the
    /// version stamp the CALL-site inline cache validates against. Any
    /// swap redirects subsequent calls through the current slot, so one
    /// monotonic counter covering both tables is the whole invalidation
    /// story — a stamped hit is a resolution no install has undone.
    generation: u64,
}

/// One run entry resolution: the names it answered for, the install
/// generation it ran against, and its answer.
#[derive(Debug)]
struct ResolvedEntry {
    module: String,
    func: String,
    stamp: u64,
    version: VersionIdx,
    func_id: u32,
}

/// The `Send + Sync` code snapshot a fork-join drive hands its workers:
/// the registry's read face — the
/// module slots, the native tables, the id space, and `Arc` clones of
/// every version-table row — with the platform handlers stripped, so a
/// pooled child's world call refuses with the standard unresolved-callee
/// trap instead of writing a worker sink (the pool's purity contract).
/// Row indices, module ids, and the generation match the host registry
/// exactly, so a `VersionIdx` or scalar `FuncRef` word staged on the host
/// resolves identically on a worker. Installs happen only on the host
/// between drives, so a snapshot taken at a drive's start stays exact for
/// the drive's duration; a cached worker VM re-snapshots whenever its
/// drive identity disagrees.
#[derive(Debug, Clone)]
pub(crate) struct CodeSnapshot {
    modules: BTreeMap<String, ModuleSlots>,
    natives: BTreeMap<String, Arc<Vec<NativeFunction>>>,
    id_names: Vec<String>,
    versions: Vec<Option<Arc<ModuleVersion>>>,
    generation: u64,
}

impl ModuleRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The workers' code snapshot: the read face above minus the platform
    /// handlers (both their `Arc<Platform>` records and the native tables
    /// installed under their names, so neither the capability gate nor an
    /// op body is reachable on a worker).
    pub(crate) fn code_snapshot(&self) -> CodeSnapshot {
        let mut natives = self.natives.clone();
        for name in self.platforms.keys() {
            natives.remove(name);
        }
        CodeSnapshot {
            modules: self.modules.clone(),
            natives,
            id_names: self.id_names.clone(),
            versions: self.versions.clone(),
            generation: self.generation,
        }
    }

    /// Installs a version: it becomes the module's current slot, the
    /// previous current moves to the retiring slot, and the outgoing
    /// retiring row joins the detached list the next sweep judges (this
    /// method drops nothing). The installed version takes a swept row's
    /// slot when the reuse freelist holds one, else a fresh appended row,
    /// so the table's width tracks live rows instead of install count.
    /// Answers the installed version's table row: the row's `Arc` is the one
    /// owner of the version's survival, and no second home exists to
    /// outlive it — a host inspecting the installed code reads through
    /// [`ModuleRegistry::version`] on this row while it stays live.
    pub fn install(&mut self, version: ModuleVersion) -> VersionIdx {
        let name = version.name().to_owned();
        let installed = Arc::new(version);
        let row = if let Some(row) = self.retired.pop() {
            debug_assert!(self.versions[row.0 as usize].is_none());
            self.versions[row.0 as usize] = Some(installed);
            row
        } else {
            let row = VersionIdx(u32::try_from(self.versions.len()).expect("version rows fit u32"));
            self.versions.push(Some(installed));
            row
        };
        if let Some(slots) = self.modules.get_mut(&name) {
            if let Some(outgoing) = slots.retiring {
                self.detached.push(outgoing);
            }
            slots.retiring = Some(slots.current);
            slots.current = row;
        } else {
            let id = u32::try_from(self.id_names.len()).expect("module count fits u32");
            self.id_names.push(name.clone());
            self.modules.insert(name, ModuleSlots {
                id,
                current: row,
                retiring: None,
            });
        }
        self.generation += 1;
        self.entry.borrow_mut().take();
        row
    }

    /// The install generation: the version stamp inline caches validate
    /// against. Every install (version swap or native-table replacement)
    /// bumps it, so a cache hit whose stamp matches resolved against the
    /// registry's exact current state.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The module id a scalar FuncRef word addresses: assigned at
    /// first install, kept across hot-reload swaps, and answered by the
    /// module's own slot.
    #[must_use]
    pub fn module_id(&self, module: &str) -> Option<u32> {
        self.modules.get(module).map(|slots| slots.id)
    }

    /// The module id a payload FuncRef naming `module` resolves to at
    /// install: the installed name's own id, or the fresh tail id the
    /// name's first install assigns. Ids are one per name in
    /// first-install order and never move, so a pre-install resolve and
    /// the install itself agree; a failed install discards the derived
    /// id and the next attempt derives it again.
    pub(crate) fn id_for_install(&self, module: &str) -> u32 {
        self.modules.get(module).map_or_else(
            || u32::try_from(self.id_names.len()).expect("module count fits u32"),
            |slots| slots.id,
        )
    }

    /// The module name an id addresses, for call-time resolution of
    /// scalar FuncRef words.
    pub(crate) fn module_name(&self, module: u32) -> Option<&str> {
        self.id_names.get(module as usize).map(String::as_str)
    }

    /// The current version a module id addresses: the claim directory's
    /// id-facing read of a foreign hook's own table.
    pub(crate) fn id_version(&self, module: u32) -> Option<&'static ModuleVersion> {
        let name = self.module_name(module)?;
        let slots = self.modules.get(name)?;
        Some(self.pinned(slots.current))
    }

    /// The version a table row names, if the sweep has not retired it:
    /// the host's only read of installed code — no owning handle exists,
    /// the row is the version's single home, so the borrow ends with the
    /// row's life. A retired row's slot reuses at a later install, so an
    /// index held past its retirement answers the reuse's version, never
    /// a stale one.
    #[must_use]
    pub fn version(&self, row: VersionIdx) -> Option<&ModuleVersion> {
        self.versions.get(row.0 as usize).and_then(Option::as_deref)
    }

    /// The strong count of the row a `VersionIdx` names (0 once the sweep
    /// retired it): the single-home invariant's witness for this crate's
    /// own tests — the row's `Arc` is the version's one owner, so a live
    /// row answers 1, and any seam regressing into minting a second home
    /// moves the count.
    #[cfg(test)]
    pub(crate) fn row_arc_count(&self, row: VersionIdx) -> usize {
        self.versions
            .get(row.0 as usize)
            .and_then(Option::as_ref)
            .map_or(0, Arc::strong_count)
    }

    /// The version a table row names, read through the address-stable
    /// pointer its row pins: the row's `Arc` keeps the version's heap
    /// allocation alive and unmoved from install until a sweep retires
    /// the row. The answer carries no borrow, so a dispatch arm may hold
    /// it across the arm's own whole-VM calls.
    ///
    /// Safety of the raw pointer: the sweep retires a row only when no
    /// frame or parked fiber names it, and a sweep runs only inside an
    /// install — a host call on the `!Send`, single-threaded VM, which
    /// also empties every cache entry before the sweep, so no dispatch
    /// is in flight while a row retires and every reference this method
    /// answers is dead before the next install. Nothing that outlives a
    /// dispatch may hold the answer.
    pub(crate) fn pinned(&self, row: VersionIdx) -> &'static ModuleVersion {
        let version = self
            .version(row)
            .expect("a named row stays pinned until a sweep retires it");
        // SAFETY: the row's Arc pins the version's allocation for the
        // method's whole contract (see above), so the pointee is valid.
        unsafe { &*std::ptr::from_ref(version) }
    }

    /// How many rows the version table holds (live, detached, and
    /// reusable): the reachability bitset's width at a swap re-check.
    /// Swept rows recycle, so the width stays bounded under install churn.
    pub(crate) fn version_rows(&self) -> usize {
        self.versions.len()
    }

    /// The install-time sweep's retire half: drops every detached row no
    /// live frame or parked fiber names (`named`, the caller's marking
    /// walk) and answers the retired versions' pool addresses (the KSTR
    /// rows keyed by those pools are dead hints). A dropped row releases
    /// the table's one reference — the row is the version's single home,
    /// so the version's memory frees right there — and its index joins
    /// the reuse freelist, most recently retired first. A named row stays
    /// queued, in detach order, for the next install's sweep. The walk
    /// touches the detached list alone, so the sweep costs O(detached),
    /// never the table's width.
    pub(crate) fn retire_detached_rows(
        &mut self,
        named: impl Fn(VersionIdx) -> bool,
    ) -> Vec<usize> {
        let mut pools = Vec::new();
        let mut kept = 0;
        for at in 0..self.detached.len() {
            let row = self.detached[at];
            if named(row) {
                self.detached.swap(kept, at);
                kept += 1;
            } else {
                if let Some(version) = self.versions[row.0 as usize].take() {
                    pools.extend(version.functions().iter().map(|f| f.pool.as_ptr() as usize));
                }
                self.retired.push(row);
            }
        }
        self.detached.truncate(kept);
        pools
    }

    /// Resolves a function by name through the module's current slot, for
    /// run entries: the version's table row plus the function's table
    /// index. The last answer is kept in the `entry` hint, so a drive
    /// re-entering one entry answers without either name lookup; the
    /// answer names a row, so resolution moves no reference count.
    #[must_use]
    pub fn resolve(&self, module: &str, func: &str) -> Option<(VersionIdx, u32)> {
        {
            let entry = self.entry.borrow();
            if let Some(entry) = entry.as_ref()
                && entry.stamp == self.generation
                && entry.module == module
                && entry.func == func
            {
                return Some((entry.version, entry.func_id));
            }
        }
        let slots = self.modules.get(module)?;
        let version = slots.current;
        let &func_id = self.version(version)?.index.get(func)?;
        *self.entry.borrow_mut() = Some(ResolvedEntry {
            module: module.to_owned(),
            func: func.to_owned(),
            stamp: self.generation,
            version,
            func_id,
        });
        Some((version, func_id))
    }

    /// Resolves a pool FuncRef through the target module's current slot:
    /// `func` is the function-table index (entry word 0). A
    /// swap between a call's issue and its resolution redirects here, and
    /// the answer names a table row, so the resolution mints no handle.
    #[must_use]
    pub fn resolve_indexed(&self, module: &str, func: u32) -> Option<(VersionIdx, u32)> {
        let version = self.modules.get(module)?.current;
        let bounds = |functions: &[_]| usize::try_from(func).is_ok_and(|i| i < functions.len());
        self.version(version)
            .filter(|v| bounds(&v.functions))
            .map(|_| (version, func))
    }

    /// Resolves a function-table index against one named version row: the
    /// teardown pass's drive routing — a dying frame's deinit hook is its
    /// own code's declaration, so the hosted drive resolves the derived
    /// FuncRef against the frame's row (never the module's current slot,
    /// whose swap recompiles the hook body). The row is pinned by the
    /// frame the pass walks (the sweep's own discipline), so the answer
    /// names the same row back.
    pub(crate) fn resolve_indexed_in(
        &self,
        row: VersionIdx,
        func: u32,
    ) -> Option<(VersionIdx, u32)> {
        let bounds = |functions: &[_]| usize::try_from(func).is_ok_and(|i| i < functions.len());
        self.version(row)
            .filter(|v| bounds(&v.functions))
            .map(|_| (row, func))
    }

    /// Whether a uop module under `module`'s current slot would resolve
    /// `func`: the bounds-only existence check, without materializing a
    /// version handle. The generic-call site's shadow check and install-time
    /// FuncRef validation run it.
    #[must_use]
    pub fn has_uop(&self, module: &str, func: u32) -> bool {
        self.modules
            .get(module)
            .and_then(|slots| self.version(slots.current))
            .is_some_and(|version| usize::try_from(func).is_ok_and(|i| i < version.functions.len()))
    }

    /// A module's two slots, if the module is loaded.
    #[must_use]
    pub fn slots(&self, module: &str) -> Option<&ModuleSlots> {
        self.modules.get(module)
    }

    /// The current version's own reference, if the module is loaded: the
    /// slot lookup for hosts inspecting code (the version table's row
    /// indirection).
    #[must_use]
    pub fn current_version(&self, module: &str) -> Option<&ModuleVersion> {
        self.modules
            .get(module)
            .and_then(|slots| self.version(slots.current))
    }

    /// The retiring version's own reference, if the module has one: the
    /// version a pending sweep may still retire.
    #[must_use]
    pub fn retiring_version(&self, module: &str) -> Option<&ModuleVersion> {
        self.modules
            .get(module)
            .and_then(|slots| self.version(slots.retiring?))
    }

    /// Installs a platform handler: the world surface `platform`
    /// serves, under its own name — the module name the source's platform
    /// declaration bakes into the lowered world calls' pool FuncRefs. The
    /// platform's op table installs as a native table (served ops' bodies,
    /// unserved ops as reserved traps), and the registry records the
    /// platform so install-time FuncRef validation can refuse a call site
    /// whose op the platform does not serve. A same-named prior platform
    /// replaces it, exactly like a native table.
    pub fn install_platform(&mut self, platform: Platform) {
        let name = platform.name().to_owned();
        let shared = Arc::new(platform);
        let table = crate::platform::platform_module(&shared);
        self.natives.insert(name.clone(), Arc::new(table));
        self.generation += 1;
        self.platforms.insert(name, shared);
    }

    /// Whether an installed platform named `module` serves the world op
    /// at `index` of the fixed table: `None` when no such platform is
    /// installed (the call site resolves like any uninstalled native
    /// module), `Some(false)` when the platform does not serve the op's
    /// capability.
    #[must_use]
    pub fn platform_serves(&self, module: &str, index: u32) -> Option<bool> {
        let platform = self.platforms.get(module)?;
        Some(platform.serves(index))
    }

    /// Installs a native module: a name plus its function table, whose
    /// indices pool FuncRefs address. A second install under the same name
    /// replaces the table (the same replacement discipline as a uop
    /// version's swap, without the retiring slot — native code holds no
    /// live frames).
    pub fn install_native(&mut self, name: &str, functions: Vec<NativeFunction>) {
        self.natives.insert(name.to_owned(), Arc::new(functions));
        self.generation += 1;
    }

    /// Resolves a pool FuncRef against the native modules: the function
    /// at `func`'s index, if the module is installed, the index is in
    /// range, and the row is not a fence-marked refusal (a marked row
    /// keeps its index for the rows beside it and refuses exactly like an
    /// absent one).
    #[must_use]
    pub fn resolve_native(&self, module: &str, func: u32) -> Option<&NativeFunction> {
        let fns = self.natives.get(module)?;
        fns.get(usize::try_from(func).ok()?)
            .filter(|row| row.refused.is_none())
    }

    /// The native module table a pool FuncRef addresses, if installed: the
    /// shared handle the CALL-site inline cache stores for a native callee.
    #[must_use]
    pub fn native_table(&self, module: &str) -> Option<&Arc<Vec<NativeFunction>>> {
        self.natives.get(module)
    }

    /// Installs a bound-artifact module under its manifest artifact name,
    /// holding the loaded library's exported symbols in enumeration order —
    /// the table a pool `Constant::Bound` callee resolves its symbol
    /// through. A same-named prior module replaces it, the same
    /// replacement discipline a native table takes.
    // the Arc is the CALL-site cache's stable handle, not a thread share:
    // the tier stays host-side (the workers' snapshot strips it), and
    // the loader handle needs no Sync to serve the inline cache
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn install_bound(&mut self, name: &str, module: BoundModule) {
        self.bound.insert(name.to_owned(), Arc::new(module));
        self.generation += 1;
    }

    /// The bound module installed under `name`, if any: the shared
    /// handle the CALL-site inline cache stores for a bound callee.
    #[must_use]
    pub fn bound_table(&self, name: &str) -> Option<&Arc<BoundModule>> {
        self.bound.get(name)
    }
}

impl CodeSnapshot {
    /// A worker VM's registry over the snapshot: identical ids, slots,
    /// rows, and generation, no platforms, and a cold entry hint. The
    /// worker never installs, so its rows never retire and the snapshot's
    /// `Arc`s pin its versions for the worker VM's lifetime.
    pub(crate) fn to_registry(&self) -> ModuleRegistry {
        ModuleRegistry {
            modules: self.modules.clone(),
            natives: self.natives.clone(),
            platforms: BTreeMap::new(),
            bound: BTreeMap::new(),
            id_names: self.id_names.clone(),
            versions: self.versions.clone(),
            entry: RefCell::new(None),
            generation: self.generation,
            detached: Vec::new(),
            retired: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use ds_abi::{
        SlotType,
        uop::{DecodeError, Uop},
    };

    use super::*;
    use crate::program::assemble;

    fn empty_def(name: &str) -> FunctionDef {
        FunctionDef {
            name: name.into(),
            layout: ds_abi::FrameLayout::new(Vec::new(), 0, 0).expect("valid layout"),
            pool: Vec::new(),
            code: Vec::new(),
        }
    }

    #[test]
    fn load_writes_entry_word_zero_once() {
        let version =
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("b")]).expect("valid module");
        for (position, f) in version.functions().iter().enumerate() {
            // word 0 is the table index, immutable after load; word 1 is the
            // null sentinel, so resolve() answers with word 0
            assert_eq!(f.entry.tier(), ds_abi::Tier::Interpreted);
            assert_eq!(f.entry.resolve(), position);
        }
        assert_eq!(version.function("b").map(|f| f.entry.resolve()), Some(1));
    }

    /// The content identity fills on its first read, never at table build:
    /// the load leaves every cell empty, the first identity read hashes the
    /// body into it, and every later read answers that value — the cost a
    /// module swap's re-key pays, not every install.
    #[test]
    fn the_content_identity_fills_on_first_demand() {
        let mut moved = empty_def("m$0");
        moved.layout = ds_abi::FrameLayout::new(vec![SlotType::I64], 0, 0).expect("valid layout");
        moved.pool = vec![Const::I64(7)];
        moved.code = assemble(&[
            Uop::Funcf { frame_slots: 1 },
            Uop::Kimm {
                dst: 0,
                kidx: ds_abi::ConstIdx(0),
            },
            Uop::Ret { src: 0 },
        ])
        .expect("the words encode");
        let version = ModuleVersion::new("m", vec![empty_def("a"), moved]).expect("valid module");
        assert!(
            version
                .functions()
                .iter()
                .all(|f| f.content.get().is_none()),
            "the load hashes no body"
        );
        let row = version.function("m$0").expect("the row resolves");
        let content = row.content_hash();
        assert_eq!(
            row.content_hash(),
            content,
            "the filled cell answers its one value on every later read"
        );
        assert_ne!(
            version
                .function("a")
                .expect("the row resolves")
                .content_hash(),
            content,
            "another body hashes another identity"
        );
        assert_eq!(
            version.content_unique(content),
            Some(1),
            "the content judge finds the one matching row"
        );
        assert_eq!(
            version.content_unique(u64::MAX),
            None,
            "an absent content matches no row"
        );
    }

    #[test]
    fn resolve_answers_the_current_slot_and_follows_a_swap() {
        let mut reg = ModuleRegistry::new();
        let v1_row = reg.install(
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("b")]).expect("valid module"),
        );
        let (first, func_id) = reg.resolve("m", "b").expect("installed");
        assert_eq!(func_id, 1);
        assert_eq!(first, v1_row);
        // the repeat query answers from the hint, and a name the hint does
        // not carry falls back to the full lookup
        assert_eq!(reg.resolve("m", "b").expect("installed").0, first);
        assert!(reg.resolve("m", "nowhere").is_none());
        let v2_row = reg.install(
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("b")]).expect("valid module"),
        );
        // the swap moved v1's row to the retiring slot; the row's own Arc
        // is the version's single home, so its count never left 1
        assert_eq!(reg.row_arc_count(v1_row), 1);
        assert_eq!(
            reg.slots("m").and_then(ModuleSlots::retiring_idx),
            Some(v1_row)
        );
        let (second, _) = reg.resolve("m", "b").expect("installed");
        assert_eq!(second, v2_row);
    }

    #[test]
    fn the_sweep_retires_only_unnamed_rows() {
        let mut reg = ModuleRegistry::new();
        let v1_row = reg.install(
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("b")]).expect("valid module"),
        );
        let v1_arc = reg.versions[v1_row.0 as usize]
            .clone()
            .expect("the fresh row holds its version");
        // two more installs: the third moves v1's row out of every slot
        // onto the detached list
        reg.install(
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("b")]).expect("valid module"),
        );
        reg.install(
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("b")]).expect("valid module"),
        );
        // a parked fiber names v1's row: the sweep keeps it, in detach
        // order, queued for the next install's judgment
        let pools = reg.retire_detached_rows(|row| row == v1_row);
        assert!(pools.is_empty(), "the named row stays");
        assert!(std::ptr::eq(
            reg.version(v1_row).expect("still live"),
            v1_arc.as_ref()
        ));
        assert_eq!(
            reg.row_arc_count(v1_row),
            2,
            "the row plus this test's private probe"
        );
        assert_eq!(reg.detached, [v1_row], "the kept row stays queued");
        // the same sweep with no namer drops the row and answers the
        // retired version's pool addresses; the row was the version's
        // single home, so the drop frees it (this probe keeps the last
        // count here)
        let pools = reg.retire_detached_rows(|_| false);
        assert_eq!(pools.len(), 2, "the two retired functions' pools");
        assert!(reg.version(v1_row).is_none());
        assert_eq!(reg.row_arc_count(v1_row), 0);
        assert!(reg.detached.is_empty(), "the retired row left the queue");
        // the swept row's slot reuses: the freelist answers the retired
        // index back, most recently retired first
        let v4_row = reg.install(
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("b")]).expect("valid module"),
        );
        assert_eq!(v4_row, v1_row);
    }

    /// The bounded-row regression: deep install
    /// churn with nothing naming the outgoing rows recycles swept slots,
    /// so the table's width stays a small constant instead of growing one
    /// row per install.
    #[test]
    fn the_table_stays_bounded_under_deep_install_churn() {
        let mut reg = ModuleRegistry::new();
        for _ in 0..2000 {
            reg.install(ModuleVersion::new("m", vec![empty_def("a")]).expect("valid module"));
            reg.retire_detached_rows(|_| false);
        }
        assert!(
            reg.version_rows() <= 3,
            "recycled, not accumulated: {}",
            reg.version_rows()
        );
    }

    /// The worker-sharing contract the fork-join tier queues on: a
    /// version's immutable code is `Send + Sync`, so the table's rows can
    /// back workers reading code concurrently.
    #[test]
    fn module_version_code_is_send_and_sync() {
        fn assert_shared<T: Send + Sync>() {}
        assert_shared::<ModuleVersion>();
        assert_shared::<Arc<ModuleVersion>>();
    }

    /// The code snapshot a pool drive hands its workers carries the same
    /// `Send + Sync` contract, so the
    /// shared-read half of the ownership-transfer design is
    /// compiler-proved.
    #[test]
    fn the_code_snapshot_is_send_and_sync() {
        fn assert_shared<T: Send + Sync>() {}
        assert_shared::<CodeSnapshot>();
    }

    /// The snapshot answers the host's read face exactly — same ids, same
    /// slots, same rows, same generation — minus the platforms, so a
    /// staged `VersionIdx` or scalar `FuncRef` resolves identically on a
    /// worker while a world call refuses.
    #[test]
    fn the_snapshot_mirrors_the_read_face_minus_platforms() {
        let mut reg = ModuleRegistry::new();
        reg.install_native("builtin", Vec::new());
        let v1 = reg
            .install(ModuleVersion::new("m", vec![empty_def("a")]).expect("valid fixture module"));
        reg.install_platform(Platform::new("std", &[]));
        let snap = reg.code_snapshot();
        let worker = snap.to_registry();
        assert_eq!(worker.generation(), reg.generation());
        assert_eq!(worker.module_id("m"), reg.module_id("m"));
        assert_eq!(worker.resolve_indexed("m", 0), Some((v1, 0)));
        assert!(worker.native_table("builtin").is_some());
        assert!(
            worker.native_table("std").is_none(),
            "the platform's native table never reaches a worker"
        );
        assert!(reg.native_table("std").is_some());
        // the snapshot's rows are Arc clones of the same allocations: a
        // worker reading through `to_registry` sees the host's code, and
        // the host sweep cannot free it under a live drive
        assert!(std::ptr::eq(
            worker.version(v1).expect("the row resolves"),
            reg.version(v1).expect("the host row resolves")
        ));
    }

    #[test]
    fn duplicate_names_are_rejected() {
        assert_eq!(
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("a")]).unwrap_err(),
            ModuleBuildError::DuplicateFunction("a".into())
        );
    }

    #[test]
    fn frames_past_the_slot_space_are_rejected_at_load() {
        // slot operands are u8: a producer bypassing ds-lower's width
        // check fails here, never at a runtime slot conversion
        let mut def = empty_def("wide");
        def.layout =
            ds_abi::FrameLayout::new(vec![SlotType::I64; 257], 0, 0).expect("valid layout");
        assert_eq!(
            ModuleVersion::new("m", vec![def]).unwrap_err(),
            ModuleBuildError::FrameTooWide {
                func: "wide".into(),
                slots: 257,
            }
        );
        // the cap itself (256 slots, u8-indexed 0-255) is the widest
        // addressable frame and loads
        let mut def = empty_def("edge");
        def.layout =
            ds_abi::FrameLayout::new(vec![SlotType::I64; 256], 0, 0).expect("valid layout");
        assert!(ModuleVersion::new("m", vec![def]).is_ok());
    }

    #[test]
    fn non_canonical_body_words_are_rejected_at_load() {
        // reserved major 0xF: decode fails, so the loader refuses the stream
        let mut def = empty_def("bad");
        def.code = vec![0xf0_00_00_00];
        assert_eq!(
            ModuleVersion::new("m", vec![def]).unwrap_err(),
            ModuleBuildError::BodyDecode {
                func: "bad".into(),
                pc: 0,
                cause: InstDecodeError::Uop(DecodeError::UnknownOpcode {
                    major: 0xf,
                    minor: 0
                }),
            }
        );
        // inside the RC major, a noncanonical field bit is the RC error
        let mut def = empty_def("bad");
        def.code = vec![0xe0_00_01_00];
        assert_eq!(
            ModuleVersion::new("m", vec![def]).unwrap_err(),
            ModuleBuildError::BodyDecode {
                func: "bad".into(),
                pc: 0,
                cause: InstDecodeError::Rc(ds_abi::RcDecodeError::ReservedField),
            }
        );
    }

    #[test]
    fn canonical_rc_words_load_beside_the_uops() {
        // the 0xE pair loads as part of the body: no pool operand,
        // no layout fact; the word stream carries both majors
        let mut def = empty_def("rc");
        def.layout = ds_abi::FrameLayout::new(vec![SlotType::Ref], 0, 0).expect("valid layout");
        def.code = assemble(&[
            Inst::Uop(Uop::Funcf { frame_slots: 1 }),
            Inst::Rc(ds_abi::RcOp::Inc { src: 0 }),
            Inst::Rc(ds_abi::RcOp::Dec { src: 0 }),
        ])
        .expect("the words encode");
        let version = ModuleVersion::new("m", vec![def]).expect("the RC words load");
        assert_eq!(version.functions().len(), 1);
    }

    #[test]
    fn funcf_disagreement_with_the_layout_is_rejected_at_load() {
        let mut def = empty_def("bad");
        def.layout = ds_abi::FrameLayout::new(vec![SlotType::I64], 0, 0).expect("valid layout");
        def.code = assemble(&[Uop::Funcf { frame_slots: 2 }]).expect("encodes");
        assert_eq!(
            ModuleVersion::new("m", vec![def]).unwrap_err(),
            ModuleBuildError::FuncfMismatch {
                func: "bad".into(),
                funcef: 2,
                layout: 1,
            }
        );
    }

    #[test]
    fn pool_kind_and_index_disagreements_are_rejected_at_load() {
        // KIMM addressing a bool entry
        let mut def = empty_def("k");
        def.layout = ds_abi::FrameLayout::new(vec![SlotType::Bool], 0, 0).expect("valid layout");
        def.pool = vec![Const::Bool(true)];
        def.code = assemble(&[Uop::Funcf { frame_slots: 1 }, Uop::Kimm {
            dst: 0,
            kidx: ds_abi::ConstIdx(0),
        }])
        .expect("encodes");
        assert_eq!(
            ModuleVersion::new("m", vec![def]).unwrap_err(),
            ModuleBuildError::PoolKind {
                func: "k".into(),
                kidx: 0,
                expected: ConstKind::I64,
                found: ConstKind::Bool,
            }
        );
        // a pool index past the end
        let mut def = empty_def("p");
        def.code = assemble(&[Uop::Kimm {
            dst: 0,
            kidx: ds_abi::ConstIdx(3),
        }])
        .expect("encodes");
        assert_eq!(
            ModuleVersion::new("m", vec![def]).unwrap_err(),
            ModuleBuildError::PoolIndex {
                func: "p".into(),
                kidx: 3,
            }
        );
    }

    #[test]
    fn assemble_and_load_round_trip_the_record_sum_to_body() {
        // the canonical sum_to body, with the executable corrections of
        // the fixture suite: JMPIF exit, separate constant scratch slots
        let body = [
            Uop::Funcf { frame_slots: 5 },
            Uop::Kimm {
                dst: 1,
                kidx: ds_abi::ConstIdx(0),
            },
            Uop::Kimm {
                dst: 3,
                kidx: ds_abi::ConstIdx(0),
            },
            Uop::LeI64 {
                dst: 2,
                lhs: 0,
                rhs: 3,
            },
            Uop::Jmpif { cond: 2, target: 9 },
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 0,
            },
            Uop::Kimm {
                dst: 4,
                kidx: ds_abi::ConstIdx(1),
            },
            Uop::SubI64 {
                dst: 0,
                lhs: 0,
                rhs: 4,
            },
            Uop::Jmp { target: 3 },
            Uop::Ret { src: 1 },
        ];
        let words = assemble(&body).expect("canonical body assembles");
        let version = ModuleVersion::new("mut", vec![FunctionDef {
            name: "sum_to".into(),
            layout: ds_abi::FrameLayout::new(
                vec![
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::Bool,
                    SlotType::I64,
                    SlotType::I64,
                ],
                1,
                0,
            )
            .expect("valid layout"),
            pool: vec![Const::I64(0), Const::I64(1)],
            code: words,
        }])
        .expect("valid module");
        assert_eq!(version.function("sum_to").map(|f| f.pool.len()), Some(2));
    }

    /// The run-entry hint is a hint: a foreign-keyed or previous-generation
    /// entry costs one full slot walk, never an answer. Its key is the
    /// (module, function, install generation) triple, so neither a foreign
    /// name nor a stale stamp can serve the entry it holds.
    #[test]
    fn a_stale_or_foreign_entry_hint_costs_a_miss() {
        let mut reg = ModuleRegistry::new();
        let version = reg.install(
            ModuleVersion::new("m", vec![empty_def("a"), empty_def("b")]).expect("valid module"),
        );
        let other = reg.install(ModuleVersion::new("other", vec![empty_def("a")]).expect("valid"));
        let b = reg.resolve("m", "b").expect("the entry resolves");
        assert_eq!(b, (version, 1), "b sits at table index 1");
        let stamp = reg.generation();

        // a foreign name's entry at the current generation
        *reg.entry.borrow_mut() = Some(ResolvedEntry {
            module: "other".into(),
            func: "a".into(),
            stamp,
            version: other,
            func_id: 0,
        });
        assert_eq!(
            reg.resolve("m", "b"),
            Some(b),
            "a foreign key is a miss, never another entry's answer"
        );

        // a correctly keyed entry the current install never issued a stamp for
        *reg.entry.borrow_mut() = Some(ResolvedEntry {
            module: "m".into(),
            func: "b".into(),
            stamp: stamp.wrapping_sub(1),
            version: other,
            func_id: 0,
        });
        assert_eq!(
            reg.resolve("m", "b"),
            Some(b),
            "a stale generation is a miss, never the retired slot's answer"
        );
    }
}
