//! The Perceus dup/drop placement pass: decides, per heap-referenced
//! word of one function frame, where `rc_inc`/`rc_dec` go — replacing the
//! placeholders (nothing emitted) with placed RC ops in the symbolic
//! buffer.
//!
//! # Model
//!
//! The walk in [`super::func`] is the forward pass over the linear
//! dataflow; this module is its reference-counting state machine. A
//! `Ref`-typed body word that holds a live reference is *owned* by the
//! frame and must be accounted for exactly once, on every path. Ownership
//! moves through the buffer:
//!
//! * a production (KSTR, STRCAT, a call result copied out of the overlay, a zero-init of a dead Ref
//!   payload word) makes the word owned;
//! * a binder naming a word is an alias, not a copy — `const t = s` and the initializer's temp are
//!   the same owner;
//! * a word copy (`Mov` between body slots) is a transfer when its source dies there (the value's
//!   death use, per the checker's last-use facts), else a duplication: `RCINC` on the source, the
//!   copy owns the new count;
//! * a read (EQSTR/STRCAT operands, a discarded statement value) drops at the use when the use is
//!   the value's death, else ownership survives to a later death;
//! * staging into the overlay: a local callee's borrow parameter owns its word (the callee balances
//!   with its own exit drops), so a dying source forwards its count and a live source dups; a
//!   consuming (`move`-mode) parameter's staging is the hand-off — the count and any deinit claim
//!   ride into the callee, whose bind-time claim fires the hook at its own death sites; a native is
//!   a transient borrow window — never a dup, and a dying source drops right after the call. The
//!   window opens before the call's operand evaluation and pins every word its CALL reads: a death
//!   firing inside that window (a later operand's own last-use dec) defers to the window's flush,
//!   so the object survives the CALL; nested windows flush LIFO, and a word several nested calls
//!   read dies at the outermost reading window's flush;
//! * exits (RET/RETSPAN/CALLT) transfer the returned words and drop every other still-owned word,
//!   in ascending slot order; HALT ends the program, where the heap dies whole — no drops.
//!
//! # The temporary classification (stage three's KSTR slice)
//!
//! A KSTR-produced word whose count never moves inside its frame — no dup,
//! no call-staging forward, no foreign count written into its slot, no exit
//! transfer, no loop carry, no claim fold — is a designated temporary: its
//! only count traffic is the load's intern acquire and the terminal dec, so
//! the pass deletes both (the emission rewrites the load to `KstrBorrow`,
//! whose word borrows the intern map's canonical copy). The pass proves it
//! by elimination: every count-moving site marks the slot as transited, and
//! a slot qualifies exactly when it survives to finalization with only
//! `produced_kstr` productions. The proof is path-insensitive by
//! construction — the rewrite happens once per frame after the whole walk,
//! so a transition on any branch keeps the acquire for every path. Frames
//! bump-allocate slots, so a slot's decs in the emitted stream all belong to
//! the words it hosted, and a qualifying slot hosted only borrow loads.
//!
//! Branches fork the ownership map per arm and rejoin by intersection: a
//! word stays owned after the join exactly when every non-diverging arm
//! kept it, and an arm keeping a word the join does not keep decs it at
//! its own flow end (the balanced join: a count produced or kept on one
//! arm's path dies inside that arm), so each runtime path drops each
//! count once. The deinit hook rides the value's base word: when
//! the dying value's concrete type declares a `deinit`, the drop first
//! stages the value's whole word span, calls the synthesized deinit
//! function while the fields are still live, then emits the `RCDEC` on
//! the count words.
//!
//! Every claim also owns an *establishment band*: one dedicated frame
//! word holding [`super::shape::CLAIM_BAND_SET`] from the claim's birth
//! to its death — a fact the VM's teardown doors read straight off the
//! dying frame, independent of any `Ref` word the claim ledger counts
//! (a Ref-free span never enters the ledger, and a dead claim's counts
//! can survive it on an outstanding borrow). The band sets at
//! registration, clears at every death path and every consuming move
//! (a moved claim's hook fires where it lands, never twice), and rides
//! the drop shape out of the body: the clear op immediately after the
//! hook call is what the VM's claim directory decodes the band word
//! from. A union claim's band is conditioned on the tag word at its
//! registration: another member spends it on the spot, so the doors
//! fire only the member's own hook. Band tags live below every
//! user-mintable tag id, so a stale word in a recycled frame region can
//! never read as a set band.
//!
//! # Conservative corners (dup or defer rather than risk a premature free)
//!
//! * A use inside a loop of a reference produced outside it never drops at the use (the use
//!   re-executes per iteration); the count dies at the frame exit or the owning binder's scope end.
//! * A word owned at a loop entry is loop-carried: no in-body death site kills it (the claim exists
//!   once but the body replays, so an in-body death would dec once per iteration — the head-reset
//!   word re-stamped by its own overwrite defeated the depth guard above). An overwrite inside the
//!   body rolls the slot's content over — the store's dec consumes the previous content's count
//!   while the word stays owned for the back-edge join — and the final content dies where the
//!   carried claim dies, past the loop.
//! * A second copy of a word whose count already forwarded at this same use (`f(s, s)`) dups: the
//!   callee drops each parameter once, so every handed word needs a count of its own.
//! * A word still owned at a loop back-edge with no binder left inside the body leaks until frame
//!   exit — placement never decs on a path that did not produce the count.
//! * Native calls never dup their staged Ref arguments: a staged word is a borrow. A native that
//!   retains what it reads (list_push storing an element, list_concat copying one, list_get handing
//!   a payload out) acquires its own count inside the call, so the borrow discipline stays
//!   balanced: a dying staged word drops its count right after the call, and the retained copy
//!   holds the native's acquired one.

use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

use ds_diag::Span;
use rustc_hash::{FxHashMap, FxHashSet};

// The impl blocks below moved beside their concerns; their bodies still
// resolve Slot through super::func, which this alias keeps working.
use crate::func;

mod claims;
mod flow;
mod resolve;
mod staging;
#[cfg(test)]
mod tests;

/// One declared deinit hook: the pool index of the struct's
/// synthesized deinit function, the word width of the value it stages
/// at the death, and the span's `Ref` word offsets — the claim decs
/// each at the value's death, so a multi-`Ref` span dies as one unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hook {
    /// The pool index of the `Constant::FuncRef` naming the deinit.
    pub(crate) pool: u16,
    /// The hook's own module in the FuncRef dep encoding: 0 the
    /// enclosing module, a linked dep's list position plus one
    /// otherwise. The container mints stamp this encoding beside the
    /// table index in the fact's index word, so a linked producer's
    /// hook resolves through its declaring module's own table — the
    /// scope-death claim's foreign FuncRef transfer, one spelling for
    /// every door.
    pub(crate) module: u32,
    /// The function-table index of the synthesized `$deinit` body: the
    /// channel hook fact's identity — the send's staging hands it to the
    /// channel native, whose loss doors fire it where no frame drop
    /// shape exists.
    pub(crate) func: u32,
    /// How many words the dying value stages; the hook stages them all.
    pub(crate) width: u8,
    /// Offset of the staged span from the claim's base word: 0 for a
    /// bare deinit value, the member's payload offset inside a union
    /// whose claim anchors at the union base.
    pub(crate) span: u8,
    /// Offsets of the span's `Ref` words from the claim's base word.
    pub(crate) refs: Rc<[u8]>,
    /// The tag guards the claim's region tests, outermost first: each
    /// union member's tag id beside the words back from the claim's
    /// anchor to that member's tag word. The registration arms the band
    /// and the death fires the hook only while every guard's tag holds,
    /// so a union value carrying another member — at any nesting depth —
    /// fires nothing. A bare deinit value holds none.
    pub(crate) guards: Rc<[(u8, u8)]>,
}

impl Hook {
    /// The stamp's module-scoped index word: the synthesized `$deinit`
    /// body's function-table index beside this hook's own module in the
    /// FuncRef dep encoding, packed into one i64 (the dep word in the
    /// high half). A local hook packs zero high bits — the bare index
    /// the minting-module spelling stages — so a local mint's bytes are
    /// unchanged; a linked producer's hook names its declaring module
    /// the way the scope-death claim's FuncRef names it, and the
    /// container fire doors resolve the hook through that module's own
    /// table.
    pub(crate) fn stamp_index(&self) -> i64 {
        // the packed word's halves reinterpreted beside each other: the
        // wrapping is the packing itself, the decode splits the halves
        // back apart
        #[allow(clippy::cast_possible_wrap)]
        let packed = ((u64::from(self.module) << 32) | u64::from(self.func)).cast_signed();
        packed
    }
}

/// One outstanding reference count this frame must account for.
#[derive(Clone, Debug)]
pub(crate) struct Owned {
    /// The deinit hook of the dying value this word anchors. A
    /// hook rides the value's base word only: a scalar base word owns
    /// the hook without any `Ref` count, and the span's other `Ref`
    /// words fold into the claim (their decs fire with the hook's).
    hook: Option<Hook>,
    /// The establishment band word of the claim `hook` names: the
    /// teardown doors' liveness witness, set at registration and cleared
    /// at every death path. `None` exactly when `hook` is.
    band: Option<u8>,
    /// Whether the band word reads SET at runtime right now: a
    /// registration sets it, an intra-frame transfer spends it (the
    /// claim moves with its word, the band word staying behind), and a
    /// re-registration at the moved site sets it again — the frame's
    /// doors must read every live claim's band set wherever the claim
    /// currently sits.
    band_live: bool,
    /// Whether the word carries a `Ref` count alongside any hook. A
    /// claimed base word keeps this clear — its decs are the hook's.
    count: bool,
    /// A deinit value's word: its uses are borrows and never kill it,
    /// so the value stays live to its drop site; only a consuming move, the
    /// scope end, an assignment, or the frame exit may fire the drop.
    pinned: bool,
    /// The loop nesting depth at the production site.
    depth: usize,
}

/// The per-function ownership map snapshot fork/join passes around.
pub(crate) type State = BTreeMap<u8, Owned>;

/// One fork's full placement snapshot: the owned map plus the
/// borrow-classification sets the finalize rewrite reads. Branch arms
/// fork and rejoin the classification with the map — a slot keeps its
/// borrow spelling when every arm's path either classified it or never
/// produced or count-moved it, so no arm's counted copy loses its dec
/// to another arm's constant load on the same slot.
#[derive(Clone)]
pub(crate) struct Fork {
    pub(super) owned: State,
    kstr: FxHashSet<u8>,
    strcat: FxHashSet<u8>,
    touched: FxHashSet<u8>,
}

impl Fork {
    /// The owned words of the snapshot, ascending slot order.
    pub(crate) fn owned_keys(&self) -> impl Iterator<Item = u8> + '_ {
        self.owned.keys().copied()
    }
}

/// One open native-call borrow window: the words its CALL reads (each
/// staged Ref argument and the body words its already-evaluated operands
/// resolved to) plus the deaths deferred to the window's flush. The
/// emitter pushes one window before a native call's operand evaluation
/// and pops it at the call's flush, so windows nest LIFO — an inner
/// call's flush runs before the outer CALL reads.
#[derive(Default)]
struct Window {
    /// Words the window's CALL reads or will read.
    readers: FxHashSet<u8>,
    /// Words whose death decs fire at this window's flush, in
    /// first-deferral order; `seen` dedupes a word both staged and dying
    /// at one call so the count dies exactly once.
    deferred: Vec<u8>,
    seen: FxHashSet<u8>,
    /// Body words whose plain count dec fires at this window's flush
    /// with no drop shape of their own: a channel send's staged payload
    /// span — the claim spent at the staging (the hook fact rides into
    /// the channel), the frame's counts still dying after the CALL
    /// returns. The root's tail transfer abandons them like the
    /// deferred deaths.
    bare_decs: Vec<u8>,
}

/// The checker's affine facts one package's lowerings share: the
/// last-use and move rows sorted by binder span, binary-searched per
/// lookup. One table serves every function's placement, so a package
/// of F functions over U tracked bindings pays F lookups instead of
/// building F copies of the rows — and a frame registering a binder
/// outside its own body (a synthesized lambda's captured enclosing
/// binding) still finds its row, exactly as a whole-table copy did.
pub(crate) struct AffineFacts {
    /// (binder, (final use, borrowed)) rows, ordered by binder span.
    last_uses: Vec<(Span, (Span, bool))>,
    /// (binder, consuming use) rows, ordered by (binder, use) span.
    moves: Vec<(Span, Span)>,
}

impl AffineFacts {
    /// The checker's affine rows, sorted for lookup.
    pub(crate) fn from_linearity(lin: &ds_check::Linearity) -> Self {
        Self::from_rows(
            lin.last_uses
                .iter()
                .map(|u| (u.binder, (u.at, u.borrowed)))
                .collect(),
            lin.moves.iter().map(|m| (m.binder, m.at)).collect(),
        )
    }

    /// Sorts row lists into the lookup order.
    pub(crate) fn from_rows(
        mut last_uses: Vec<(Span, (Span, bool))>,
        mut moves: Vec<(Span, Span)>,
    ) -> Self {
        last_uses.sort_unstable_by(|a, b| span_order(&a.0, &b.0));
        moves.sort_unstable_by(|a, b| span_order(&a.0, &b.0).then_with(|| span_order(&a.1, &b.1)));
        Self { last_uses, moves }
    }

    /// The final use recorded for `binder`, if any.
    fn last_use(&self, binder: Span) -> Option<(Span, bool)> {
        let at = self
            .last_uses
            .partition_point(|(b, _)| span_order(b, &binder).is_lt());
        self.last_uses
            .get(at)
            .filter(|(b, _)| *b == binder)
            .map(|(_, u)| *u)
    }

    /// Whether `at` is one of `binder`'s consuming uses.
    fn is_move(&self, binder: Span, at: Span) -> bool {
        let mut i = self
            .moves
            .partition_point(|(b, _)| span_order(b, &binder).is_lt());
        while let Some(&(b, a)) = self.moves.get(i) {
            if b != binder {
                return false;
            }
            if a == at {
                return true;
            }
            i += 1;
        }
        false
    }
}

/// The placement state machine over one function's walk.
pub(crate) struct Placement {
    /// The checker's affine facts, shared by every function's walk:
    /// the final use per binder span and the consuming uses (a move
    /// forces the death test true at exactly that use — a rebinding in
    /// value position, or a `move`-mode parameter's argument).
    /// Consumed as a shared table so a linear surface slots in without
    /// re-deriving affine facts.
    facts: Rc<AffineFacts>,
    /// Owned words, ascending slot order (every emission iterates it, so
    /// output is deterministic).
    owned: State,
    /// The binder spans naming each word (alias sets).
    binders: FxHashMap<u8, FxHashSet<Span>>,
    /// The words each binder names (for use notification).
    binder_words: FxHashMap<Span, Vec<u8>>,
    /// Every binder's words at registration, never removed by a scope
    /// pop: the session-long placement record the REPL's `:drop` seam
    /// reads (unlike `binder_words`, which scope ends consume).
    registered: HashMap<Span, Vec<u8>>,
    /// The resumed-frame session's pin rule: every binder's words pin
    /// (their death never derives from a last use — a session-live value
    /// must survive to the frame's teardown, since a later submission may
    /// still read it). Words registered before their production wait in
    /// `pin_later`.
    pin_bound: bool,
    pin_later: FxHashSet<u8>,
    /// The death use of each word: the latest last-use among its binders,
    /// or the forced move site. `None`-keyed absence means no binder death
    /// is known (anonymous temps die at first consumption; unused binders
    /// die at scope end).
    death: FxHashMap<u8, Span>,
    /// The most recent use span seen for each word.
    seen: FxHashMap<u8, Span>,
    /// Words whose count forwarded into a callee at the current use (the
    /// `f(s, s)` corner).
    forwarded: FxHashSet<u8>,
    /// Words a borrowed registration names (a borrow parameter, a
    /// handler member alias, a pattern field): the binder aliases the
    /// owner's value, so the frame never anchors its deinit claim
    /// there — the owner's own drop site fires the hook.
    borrowed: FxHashSet<u8>,
    /// The body words of a callable's capture block: the frame's copy
    /// carries the counts alone, the captured death belonging to the
    /// closure object's hook fact. A claim transfer onto one spends
    /// instead of parking, and the slot's own count entry keeps its
    /// exit dec.
    capture_slots: FxHashSet<u8>,
    /// The words a checked-reference mint read (`arena.ref`): the reference
    /// aliases that arena object at every later use, so the word stays live
    /// to the frame exit — its release defers past the last source use the
    /// checker recorded, the conservative reach of an alias the frame may
    /// hold in a field, a tuple, or a collection. Keyed by slot, since a
    /// mut window re-stores the receiver's word there.
    aliases: FxHashSet<u8>,
    /// Loop nesting depth of the current walk position.
    loop_depth: usize,
    /// The words owned at each enclosing loop's entry: a loop-carried
    /// word's claim survives the whole body (every in-body death site is
    /// suppressed), its content rolls over at in-body overwrites, and the
    /// final content dies past the join.
    loop_claims: Vec<FxHashSet<u8>>,
    /// The open native-call borrow windows, outermost first.
    windows: Vec<Window>,
    /// The establishment band each claim site anchors: keyed by the
    /// site's base word, so every branch arm landing a claim at that
    /// destination writes the same one — the join's intersection
    /// compares the owned entries whole, and a band varying by arm would
    /// drop the claim there.
    site_bands: FxHashMap<u8, u8>,
    /// The words one value block's tail answer stages past its own
    /// scope end: the block's consumer claims them outside, so the
    /// leaving binders' release must not spend their counts first.
    /// Staged right before the block's scope pop and retired right
    /// after it.
    tail_staged: Vec<u8>,
    /// Whether the walk's current path exited the frame since the last
    /// fork (an arm that exits never reaches the join, so its state
    /// must not constrain what the join keeps).
    diverged: bool,
    /// The answer hand-offs staged since the last frame exit: each claim
    /// the answer's words carried out of the frame, as (source slot, hook,
    /// establishment band). The exit emits each one a band-guarded
    /// directory site staging from the source slot — the completed exit's
    /// spent band skips it, a cut frame's drain fires it once from where
    /// the value still sits.
    handoff_stage: Vec<(u8, Hook, u8)>,
    /// The slots whose productions so far are all KSTR loads and whose
    /// counts never moved: a slot qualifies for the borrow rewrite
    /// exactly when it is still here at finalization (see the module
    /// docs' temporary classification).
    kstr_slots: FxHashSet<u8>,
    /// The slots the walk produced or count-moved at any position so far:
    /// a fork's classification rule disqualifies exactly the slots its
    /// own path touched without classifying (see the module docs'
    /// temporary classification).
    touched: FxHashSet<u8>,
    /// The slots whose sole production so far is a fresh concatenation
    /// and whose counts never moved: the arena-serving candidates, the
    /// STRCAT slice of the same classification. A slot stays only when
    /// its word also dies inside the loop it was born in — loop_exit
    /// drops every still-owned word of the loop's own depth, because a
    /// word alive across the back edge would outlive the back-edge
    /// restore that reclaims its arena bytes.
    strcat_slots: FxHashSet<u8>,
}

impl Placement {
    /// Builds the pass from the checker's affine facts (the lowerer never
    /// re-derives last-use or move information): every function's walk
    /// shares the one sorted table the package's lowering built.
    pub(crate) fn new(facts: Rc<AffineFacts>) -> Self {
        Self {
            facts,
            owned: BTreeMap::new(),
            site_bands: FxHashMap::default(),
            binders: FxHashMap::default(),
            binder_words: FxHashMap::default(),
            registered: HashMap::default(),
            pin_bound: false,
            pin_later: FxHashSet::default(),
            death: FxHashMap::default(),
            seen: FxHashMap::default(),
            forwarded: FxHashSet::default(),
            borrowed: FxHashSet::default(),
            capture_slots: FxHashSet::default(),
            aliases: FxHashSet::default(),
            loop_depth: 0,
            loop_claims: Vec::new(),
            windows: Vec::new(),
            tail_staged: Vec::new(),
            diverged: false,
            handoff_stage: Vec::new(),
            kstr_slots: FxHashSet::default(),
            touched: FxHashSet::default(),
            strcat_slots: FxHashSet::default(),
        }
    }
}

/// Source order over spans: (file, start, end). The walk visits in source
/// order, so the latest last-use is the maximal span.
fn span_order(a: &Span, b: &Span) -> std::cmp::Ordering {
    (a.file.as_u32(), a.start, a.end).cmp(&(b.file.as_u32(), b.start, b.end))
}
