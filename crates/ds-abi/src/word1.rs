//! The word-1 heap context: the per-entry faces a compiled page reaches
//! through the trap record's context word.
//!
//! A compiled page is built once per module version and entered by every
//! fiber that runs it, so the page itself bakes no fiber id, object id, or
//! heap address. The entering call seam stamps the record's context word
//! with a pointer to one [`Ctx`], built from the running fiber's faces and
//! the entered function's pool, whose frame outlives the whole compiled
//! chain the entry starts. Every heap stencil loads that word and calls
//! the one shim its operation names through the table, and a page-to-page
//! call forwards the word beside the staged arguments, so a chain of pages
//! rides the one entry's context.
//!
//! The layout is an opaque word array with named indices: this crate owns
//! the spelling, the writer bakes the table offsets as stencil immediates,
//! and the VM builds and reads the words, so the three cannot drift. The
//! shim table holds one function pointer per operation in fixed order —
//! never a kind-dispatching entrypoint — and a new operation appends its
//! pointer, keeping every baked offset stable. The native call-out rides
//! the same discipline per builtin row: one shim slot past the faces per
//! page-covered row, the slot the writer bakes and the VM stamps. Faces
//! discovered later append past the row slots, so a slot baked before the
//! appends never moves.

/// The context's word indices. The shim pointers come first; the faces
/// follow; the covered rows' call-out slots and the later mint faces
/// close the layout.
pub mod ctx {
    /// The borrow-intern shim (`KSTR_BORROW`'s op).
    pub const INTERN_BORROW: usize = 0;
    /// The string-equality shim (`EQSTR`'s op).
    pub const EQ_STR: usize = 1;
    /// The string-inequality shim (`NEQSTR`'s op).
    pub const NEQ_STR: usize = 2;
    /// The count-increment shim (`RCINC`'s op).
    pub const RC_INC: usize = 3;
    /// The count-decrement shim (`RCDEC`'s op).
    pub const RC_DEC: usize = 4;
    /// The string-concatenation shim (`STRCAT`'s op): it interns the
    /// operands' joined bytes and spends the produced row's claim through
    /// the claims face, so the answer's count is the producer's own.
    pub const STR_CAT: usize = 5;
    /// The stop-door observation shim: the back-edge door's one call. It
    /// runs the interpreter's own quanta door family over the driving VM
    /// (the `VM` face) and answers a stop record kind code, zero meaning
    /// the run continues.
    pub const STOP_DOOR: usize = 6;
    /// The entered function's constant pool base: the `Const` slice the
    /// string loads index, carried here because the lowering's module
    /// carries no pool and the writer stays pool-agnostic.
    pub const POOL: usize = 7;
    /// The entered function's constant pool length.
    pub const POOL_LEN: usize = 8;
    /// The fiber pool base, the cross-heap routing table a word's owner
    /// half indexes.
    pub const FIBERS: usize = 9;
    /// The fiber pool length; the claim ledgers run parallel to it, so it
    /// sizes the claim slice too.
    pub const FIBERS_LEN: usize = 10;
    /// The running fiber's object store, the intern face's receiver.
    pub const OBJECTS: usize = 11;
    /// The running fiber's id.
    pub const CURRENT: usize = 12;
    /// Whether the store face is live (the seam runs only while it is).
    pub const CTX_LIVE: usize = 13;
    /// The claim ledgers' base, parallel to the fiber pool: the count
    /// moves' bookkeeping — the row an inc enters, the row a dec leaves,
    /// the gated foreign-dec check's reading, and the concatenation's
    /// spent claim.
    pub const CLAIMS: usize = 14;
    /// The driving VM, the observation shim's receiver: the stop door is
    /// the interpreter's own door family run whole, so the shim holds the
    /// same `&mut` the dispatch loop holds. Opaque here; the VM spells
    /// the reconstruction.
    pub const VM: usize = 15;
    /// The driving VM's output sink, the covered native rows' `out` face:
    /// a call-out body receives the same `&mut` the interpreted CALL arm
    /// hands its bodies, so a sink-writing row stays a covered-row audit
    /// fact, never a silently swallowed write.
    pub const OUT: usize = 16;
    /// The seam scratch buffer's one-past-end address: the bound the
    /// native call-out's answer write checks, so a runtime answer wider
    /// than the solved span trips the record instead of running past the
    /// buffer the entry stages.
    pub const SCRATCH_END: usize = 17;
    /// The covered builtin rows' shim slots' base, past the faces. One
    /// slot per row of [`super::native_call::ROWS`], in the same order.
    pub const NATIVE_BASE: usize = 18;
    /// The entered function's version row, the mutation rows' hook-fact
    /// mint owner: the fire drive runs the minted hook's body through it,
    /// exactly the calling frame's own version the interpreted store arm
    /// stamps.
    pub const VERSION: usize = super::native_call::WORDS;
    /// The entered function's module install id, the mint's second owner
    /// word: the fire resolves the hook's body through it, the same id the
    /// interpreted arm reads off the calling frame's version.
    pub const MODULE: usize = super::native_call::WORDS + 1;
    /// The covered generic rows' shim slots' base, past the mint faces:
    /// the generic call-out appends one slot per [`super::generic_call::ROWS`]
    /// row, in the same order.
    pub const GENERIC_BASE: usize = MODULE + 1;
    /// The running fiber's frame arena, the bracket trio's receiver: the
    /// mark reads the cursor off it, the restore rewinds it, and the arena
    /// concat allocates its bytes from it. The same `ds_rt::Arena` the
    /// interpreted arena ops run, so a mark taken on either tier restores
    /// on the other with no translation.
    pub const ARENA: usize = super::generic_call::WORDS;
    /// The loop-head mark shim (`ARENA_MARK`'s op): answers the packed
    /// cursor raw bits, a pack-field code as the trap kind on refusal.
    pub const ARENA_MARK: usize = ARENA + 1;
    /// The back-edge restore shim (`ARENA_RESTORE`'s op): rewinds the
    /// arena to the cursor word; a misuse class code rides the answer
    /// word on refusal.
    pub const ARENA_RESTORE: usize = ARENA + 2;
    /// The arena-concat shim (`STRCAT_ARENA`'s op): joins the operands'
    /// bytes into the running fiber's frame arena and answers the packed
    /// handle. The calling stencil parks lhs, rhs, and the site's domain
    /// byte into consecutive scratch words and passes the window's base
    /// address, the same shape the span call-outs ride.
    pub const STRCAT_ARENA: usize = ARENA + 3;
    /// The mixed-domain concat shim (`STRCAT` over an arena operand): the
    /// interpreter's mixed arm whole — contents read through both string
    /// domains, the joined text allocated on the running fiber's store,
    /// the fresh row's claim entered on its ledger. The same parked-window
    /// calling shape as [`STRCAT_ARENA`].
    pub const STRCAT_DOMAIN: usize = ARENA + 4;
    /// The guarded self-call's trip shim (`rec_gate`'s op): past the
    /// depth bound it runs the callee interpreted through the hosted
    /// call seam and answers the raw answer word, a hosted-trap kind
    /// code naming the kept reentry rows on refusal.
    pub const REC_TRIP: usize = ARENA + 5;
    /// The closure-construction shim (`CLOSURE_NEW`'s op): allocates the
    /// fresh closure object off the parked window (the header word, the
    /// capture block, the trailing kinds word naming each capture's
    /// domain), adopts the block with one count per `Ref` capture, and
    /// answers the fresh Ref. The same parked-window calling shape as
    /// [`STRCAT_ARENA`].
    pub const CLOSURE_NEW: usize = ARENA + 6;
    /// The callable-word call trip shim (`Ins::Calls`'s op, the CALLS
    /// dynamic-dispatch point): the parked window holds the callee word
    /// then the staged arguments with a trailing kinds word (the generic
    /// rows' own convention, the callee word's kind at nibble 0), and the
    /// shim drives the resolved callee through the hosted call seam —
    /// a scalar mint word directly, a closure word through its staged
    /// capture block — marshaling the answer over the site's overlay
    /// under the packed immediate's width bound. A trapped drive rides
    /// the hosted-trap face, the guarded trip's own report shape.
    pub const CALLS_TRIP: usize = ARENA + 7;
    /// The installed platform's native table, the covered platform rows'
    /// serving face: the shim slots below route their bodies through the
    /// entry at their own op index. Zero when the host installed no
    /// platform under the reserved name — the loader then refuses a std
    /// pool callee at install, so a page reaching a slot reads the zero
    /// as the corrupted-module class it names.
    pub const PLATFORM_TABLE: usize = ARENA + 8;
    /// The covered platform rows' shim slots' base, past the platform
    /// face: one slot per row of [`super::platform_call::ROWS`], in the
    /// same order. Unconditional stamps: the shims exist whether or not
    /// a platform serves the row, the table word naming the runtime
    /// truth.
    pub const PLATFORM_BASE: usize = PLATFORM_TABLE + 1;
    /// The claiming-intern shim (`KSTR`'s op): the pool text interned on
    /// the running fiber's store, the produced word's claim entered on
    /// the running fiber's ledger row — the interpreter's own claiming
    /// load arm. Appended past the platform slots, so every baked offset
    /// stays stable; the borrow load's stencil shares the row, the SHIM
    /// hole naming the op.
    pub const INTERN: usize = super::platform_call::WORDS;
    /// The queued-fire stamp's address: the word the fire funnels bump at
    /// every queued hook fire, the pages' fires doors test at their call
    /// boundaries, and the drains clear — the interpreter's OP_CALL
    /// boundary check, carried to the compiled call sites through one
    /// tested word. The address outruns the page: the store lives while
    /// the fiber does, the seam frame holding only the pointer.
    pub const FIRES_STAMP: usize = INTERN + 1;
    /// The fires-drain shim: the pages' call-boundary door call. It runs
    /// the same body the interpreted boundary drain runs over the driving
    /// VM and answers zero, or the kind code of a trap it stashed whole
    /// on the VM — the record's one payload word cannot spell a refusal's
    /// door.
    pub const FIRES_DRAIN: usize = INTERN + 2;
    /// The context's word count: the faces, the two call-out faces, the
    /// covered rows' shim slots, the mint faces, the generic rows'
    /// slots, the arena face with its bracket pair and the domain
    /// concat shims, the guarded self-call's trip shim, the closure
    /// construction, the callable-word call trip, the platform face,
    /// the covered platform rows' slots, the claiming-intern shim, and
    /// the fires face pair appended past them.
    pub const WORDS: usize = FIRES_DRAIN + 1;
}

/// The builtin rows a compiled page calls out to, and the context slots
/// their shims occupy. A row here is the whole coverage contract: builtin
/// core, a served body, and a total, checked, or fallible result shape
/// whose honest answers flatten to one and two word spans. The rows split
/// into two calling classes: the register rows stage at most two
/// fixed-kind words through the shim class's two registers (no dispatch
/// marker intercepts them), and the window rows stage their whole
/// argument list — one element's whole inline word span beside the
/// receiver for the hooked stores (the list pushes and the map store,
/// whose hook fact mint runs through the context's version and module
/// faces), the fixed operand list the two registers cannot carry for the
/// str rows — parking the staged words into consecutive scratch words
/// with a trailing kinds word the writer packs. The VM stamps one shim
/// pointer per row and the writer refuses any `Callee::Native` site whose
/// row misses the list, so the two can only drift apart by a function
/// staying interpreted.
///
/// The register rows' audit: every row's body raises at most
/// `Trap::UnknownObject` over a corrupted word (the scalar and float rows
/// raise nothing at all; the char row's out-of-range arm names the
/// hand-assembled frame's word, an honest char slot always holding a
/// valid scalar), so the record's one payload word carries the trap
/// verbatim — the arms outside it ride the zero-payload tripwire the
/// window rows' audit names. The checked and fallible rows the class serves
/// (`parse_int`, `char_at`, `index_of`) answer honest tag spans — the ok
/// or `none`/`parse_err` discriminant beside the payload — and raise the
/// same single trap over a corrupted receiver, the arg-read mismatch arms
/// unreachable behind the writer's static kinds.
///
/// The window rows' audit: the hooked stores raise `UnknownObject` over a
/// corrupted receiver in every honest program, the claimed map's
/// copy-before-write refusal the `ClaimCopy` record beside it — the
/// remaining arms (`ElementStride`, `MalformedHookStamp`, the arity
/// mismatch) name corrupted bytecode alone, the stride, the stamp, and
/// the arity being lowering-proven facts — and those arms ride the
/// shim's zero-payload tripwire rather than a silent answer. The fixed
/// str rows raise `UnknownObject` over a corrupted receiver and answer
/// honest tag spans or one word (the checked slice, the char read, the
/// search's miss, the parse failure, the split, the replacement).
/// The store rows that trap at runtime over honest input (`list_set`'s
/// and `list_insert`'s `ListIndex`, whose payload carries the index and
/// length beside the object id) stay off the list until the record's
/// payload spelling grows, as do the dispatch rows that park (the
/// control, channel, and timer seams), the hooked stores outside the
/// list and map families (the box and arena seams), the quoted string
/// render (its `Ref` operand's borrowed read over the page boundary is
/// its own slice), and the windowed bytes search (every caller today
/// sits behind a park-capable platform row; the window class carries it
/// the day a caller compiles).
///
/// The world-op slice's rows: the compare and hash families answer one
/// i64 word over scalars or borrowed `Ref` reads (`UnknownObject` over
/// a corrupted receiver, the payload riding the answer word), the
/// scalar width bridges and checked constructions answer one word or
/// the honest ok/none tag span (the miss payload the rejected number),
/// the bytes family's pure members answer fresh `Ref` words whose
/// counts the shim's marshal keeps, and the bare trap primitive never
/// answers: its body raises the Die trap, the shim stashing the trap
/// whole on the VM (the hosted-trap face, no kept rows) and answering
/// the record's `HostedTrap` kind -- the message a String the record's
/// one payload word cannot spell, the seam raising it with the page
/// report naming the call site.
pub mod native_call {
    use crate::native;

    /// The covered rows, builtin-table order. The VM's shim stamping and
    /// the writer's slot lookup read the same list; a row added here
    /// needs its ds-vm audit pin and its differential leg together.
    /// Appends only: a row's slot is its position, and pages bake it.
    const ROW_IDS: &[u32] = &[
        native::BUILTIN_CONCAT,
        native::BUILTIN_LIST_NEW,
        native::BUILTIN_LIST_EQ,
        native::BUILTIN_SQRT,
        native::BUILTIN_ATAN2,
        native::BUILTIN_FLOOR,
        native::BUILTIN_BOX_EQ,
        native::BUILTIN_BOX_READ,
        native::BUILTIN_TO_FLOAT,
        native::BUILTIN_CELL_EQ,
        native::BUILTIN_STR_STARTS_WITH,
        native::BUILTIN_STR_ENDS_WITH,
        native::BUILTIN_STR_BYTE_LEN,
        native::BUILTIN_LIST_PUSH,
        native::BUILTIN_LIST_PUSH_UNIQUE,
        // the str rows and the map make/set pair: the register class
        // gains the checked and fallible reads whose fixed operands fit
        // the two registers, the window class the str rows' wider fixed
        // operand lists and the map store's hooked span (the strings and
        // maps kernels' named faces)
        native::BUILTIN_PARSE_INT,
        native::BUILTIN_CHAR_AT,
        native::BUILTIN_INDEX_OF,
        native::BUILTIN_MAP_NEW,
        native::BUILTIN_SUBSTRING,
        native::BUILTIN_REPLACE,
        native::BUILTIN_SPLIT,
        native::BUILTIN_MAP_SET,
        // the scalar show rows: every interpolation hole's conversion
        // (int, float, bool, char) rides one register word in and one
        // fresh owned `Ref` word out, the producer claim the shim's body
        // spends exactly like the concatenation's. The quoted string
        // render (`str_show`) stays off the list: its `Ref` operand's
        // borrowed read over the page boundary is its own later slice
        native::BUILTIN_STR_INT,
        native::BUILTIN_STR_FLOAT,
        native::BUILTIN_STR_BOOL,
        native::BUILTIN_STR_CHAR,
        // the world-op slice's native face: the compare and hash
        // families (the ord/hash derive members' own rows), the scalar
        // width bridges and checked constructions (char_of, byte_of,
        // u32_of, byte_at, code_of, int_of_byte, int_of_u32), the bytes
        // family's pure members (bytes_of, byte_list, bytes_concat,
        // bytes_index_of, bytes_join), the trim/case pair, the utf8
        // bridges, and the bare trap primitive (whose body raises the
        // Die trap -- the stash face serves it, the record's one word
        // cannot spell a message)
        native::BUILTIN_TO_LOWER,
        native::BUILTIN_TRIM,
        native::BUILTIN_TOTAL_COMPARE,
        native::BUILTIN_STR_COMPARE,
        native::BUILTIN_CHAR_COMPARE,
        native::BUILTIN_BYTE_COMPARE,
        native::BUILTIN_STR_HASH,
        native::BUILTIN_FLOAT_HASH,
        native::BUILTIN_CHAR_HASH,
        native::BUILTIN_CHAR_OF,
        native::BUILTIN_CODE_OF,
        native::BUILTIN_BYTES_OF,
        native::BUILTIN_BYTE_LIST,
        native::BUILTIN_BYTE_AT,
        native::BUILTIN_BYTES_COMPARE,
        native::BUILTIN_BYTES_HASH,
        native::BUILTIN_TRAP,
        native::BUILTIN_BYTE_OF,
        native::BUILTIN_INT_OF_BYTE,
        native::BUILTIN_U32_OF,
        native::BUILTIN_INT_OF_U32,
        native::BUILTIN_BYTES_CONCAT,
        native::BUILTIN_UTF8_ENCODE,
        native::BUILTIN_BYTES_INDEX_OF,
        native::BUILTIN_UTF8_DECODE,
        native::BUILTIN_BYTES_JOIN,
    ];

    /// The covered rows' builtin-table indices, the list the VM's shim
    /// stamping iterates and the audit pin reads.
    pub const ROWS: &[u32] = ROW_IDS;

    /// The call-out slots' base: [`crate::word1::ctx::NATIVE_BASE`].
    pub const BASE: usize = crate::word1::ctx::NATIVE_BASE;

    /// The context's word count through the rows' slots: the faces and
    /// call-out faces, then one shim slot per covered row. The mint faces
    /// append past this.
    pub const WORDS: usize = BASE + ROW_IDS.len();

    /// Whether the row stages its whole argument list through the window
    /// calling stencil rather than the two-register calling stencil: the
    /// hooked stores (the list pushes and the map store, whose hook fact
    /// mint needs the context's version and module faces) and the str
    /// rows whose fixed operand lists the two registers cannot carry
    /// (`substring`, `replace`, `split`). The writer picks the stencil,
    /// packs the kinds word, and checks the fixed rows' operand kinds
    /// against the row table by this answer.
    #[must_use]
    pub const fn window_row(row: u32) -> bool {
        matches!(
            row,
            native::BUILTIN_LIST_PUSH
                | native::BUILTIN_LIST_PUSH_UNIQUE
                | native::BUILTIN_MAP_SET
                | native::BUILTIN_SUBSTRING
                | native::BUILTIN_REPLACE
                | native::BUILTIN_SPLIT
        )
    }

    /// The context slot the row's shim pointer occupies, or `None` when
    /// the row is not page-covered and the writer refuses the site.
    #[must_use]
    pub const fn slot(row: u32) -> Option<usize> {
        let mut at = 0;
        while at < ROW_IDS.len() {
            if ROW_IDS[at] == row {
                return Some(BASE + at);
            }
            at += 1;
        }
        None
    }
}

/// The covered platform rows a compiled page calls out to, and the
/// context slots their shims occupy. A row here rides the same register
/// coverage contract as the builtin rows' plain list — the caller
/// stages at most two fixed-kind words through the shim class's two
/// registers — with one difference the layout owns: the shim cannot
/// bake the row's body, because the platform's table is the host's
/// runtime choice, so the row's slot holds a routing shim that reads
/// the installed table's entry at the row's own op index through the
/// context's platform face. The VM stamps one routing shim per row and
/// the writer refuses any `Callee::Platform` site whose row misses the
/// list, so the two can only drift apart by a function staying
/// interpreted.
///
/// The covered rows' audit: the console pair answers one total i64 word
/// (the unit word the tail contract returns); the never-park world ops
/// answer one total word (the idempotent closes' inert unit, the local
/// address and separator's fresh string) or the honest two-word tag
/// span (the raw file trio and the process write's ok-or-io-class
/// union), every payload a word the marshal spells. The bodies raise
/// `UnknownObject` over a corrupted receiver whose payload rides the
/// answer word; over honest input the console pair's only other trap
/// is a failed sink write — a class the record names by its variant
/// alone, the one-word payload too narrow to spell an io error's own
/// kind. The loader's serving fence keeps an unserved row's call sites
/// from ever loading, so a page reaching its slot reads a served
/// entry; the park-shaped rows (the net send/recv/accept families and
/// the proc read twins, whose bodies answer the park request under a
/// bridge or parking reactor) stay off the list behind the shim
/// invariant: the park delivery re-enters at an interpreted position
/// the page does not own.
pub mod platform_call {
    use crate::native;

    /// The covered rows, platform-table order. The VM's shim stamping
    /// and the writer's slot lookup read the same list; a row added
    /// here needs its ds-vm audit pin and its differential leg
    /// together. Appends only: a row's slot is its position, and pages
    /// bake it.
    const ROW_IDS: &[u32] = &[
        native::OP_PRINTLN,
        native::OP_PRINT,
        // the never-park world ops: the synchronous local faces whose
        // bodies answer on every path -- the raw file trio (read, write,
        // seek), the idempotent close pair (connection, listener), the
        // process write and its two closes, the local-addr query, the
        // path separator, and the raw close. The park-capable rows (the
        // net send/recv/accept families and the proc read twins, whose
        // bodies answer `NativeResult::Park` under a bridge or parking
        // reactor) stay off the list: a shim stands inside the page's
        // frames with the fiber mid-page, and the park delivery
        // re-enters at an interpreted position the page does not own --
        // the parked-site face, not a shim's
        native::OP_NET_CLOSE,
        native::OP_READ_RAW,
        native::OP_CLOSE_RAW,
        native::OP_NET_LISTENER_CLOSE,
        native::OP_PROC_WRITE,
        native::OP_PROC_CLOSE,
        native::OP_PROC_CLOSE_IN,
        native::OP_NET_LOCAL_ADDR,
        native::OP_WRITE_RAW,
        native::OP_SEEK_RAW,
        native::OP_FS_SEP,
    ];

    /// The covered rows' platform-table indices, the list the VM's shim
    /// stamping iterates and the audit pin reads.
    pub const ROWS: &[u32] = ROW_IDS;

    /// The call-out slots' base: [`crate::word1::ctx::PLATFORM_BASE`].
    pub const BASE: usize = crate::word1::ctx::PLATFORM_BASE;

    /// The context's word count through the rows' slots: the platform
    /// face, then one routing-shim slot per covered row.
    pub const WORDS: usize = BASE + ROW_IDS.len();

    /// The context slot the row's routing shim occupies, or `None` when
    /// the row is not page-covered and the writer refuses the site.
    #[must_use]
    pub const fn slot(row: u32) -> Option<usize> {
        let mut at = 0;
        while at < ROW_IDS.len() {
            if ROW_IDS[at] == row {
                return Some(BASE + at);
            }
            at += 1;
        }
        None
    }
}

/// The covered generic rows a compiled page re-enters, and the context
/// slots their shims occupy. The re-entry contract: the row's body is one
/// of the pure generic bodies (no `Fn` parameter, so it never reenters the
/// dispatcher through the hosted seam; never a fork-join row, so it never
/// parks the site), and it runs inside the shim exactly the interpreted
/// CALLG arm runs it — the whole VM reconstructed off the context's faces,
/// the staged words decoded by their packed kinds, the dispatch's own
/// staging and kind checks ahead of the call. The page bakes no fiber,
/// heap, or VM state: the row's shim pointer rides a per-row context slot
/// past the mint faces (`slot`), stamped per entry like the builtin rows'.
///
/// The covered rows' audit: the honest-input trap surface is exactly
/// `UnknownObject` (a corrupted reference), `ClaimCopy` (a claimed
/// container refusing the copy its producer body makes), and
/// `UnknownInstance` (a corrupted evidence word) — each payload one word,
/// riding the record the seam maps exhaustively. The writers' staged words
/// stay inside the kinds word's twelve nibbles. The checked reads
/// (`list_get`, `list_first`, `map_get`) are covered answer-span rows: their
/// misses are honest answer words (the `none` discriminant
/// beside the index, key, or inert word — the record never grows), and the
/// hit's width is a site fact the pool's `NativeCall` record carries, so
/// the site's overlay and the writer's packed width solve it and the
/// `Span` arm flattens as the discriminant plus the payload words, the
/// same spelling the interpreted arm's overlay write answers. `num_abs` is
/// a covered answer-kind row: its `TotalByInstance` answer
/// word's kind follows the instance, so the shim marshals it by the word's
/// own spelling and the page carries it in the `Raw` wildcard register
/// exactly as tier 1 does — no kind agreement exists to check at the
/// boundary — while a function whose answer register is that wildcard
/// refuses at the writer (the boundary answers raw bits and no static kind
/// spells them), and its honest trap surface adds the zero-payload
/// `IntegerOverflow` beside the audit's three. The callable rows run
/// their bodies through the hosted seam (`Vm::call_hosted`, the guarded
/// reentry frame the dispatch loop drives to its return): the covered
/// callable staging is a scalar mint the body baked (`LoadFunc`), a
/// staged callable word a body did not mint — a callable-defaulted
/// parameter slot, whose runtime word may be a closure `Ref` — refuses
/// the function; the fork-join pair (`fork_map`, `fork_reduce`) parks
/// its site and stays off the list, and the interior fold (`list_reduce`)
/// stages the init span the staging contract names `Interior`: the
/// leading named words and the final named word check by the dispatch's
/// own kind check's arm, the span words between the call's own fact the
/// kinds word carries. A callable body's
/// trap rides the hosted-trap face: the shim stashes the full trap plus
/// the kept reentry rows and answers the record's `HostedTrap` kind, the
/// seam raising the stash through the page report so the backtrace
/// renders tier 1's rows.
pub mod generic_call {
    use crate::{SlotType, native};

    /// The covered rows, builtin-table order. The VM's shim stamping and
    /// the writer's slot lookup read the same list; a row added here needs
    /// its ds-vm audit pin and its differential leg together. Appends
    /// only: a row's slot is its position, and pages bake it. The ord
    /// pair (`max`, `min`) joins the covered list as the first callable
    /// rows: their bodies drive the staged comparator through the hosted
    /// seam, the callable-word face the hosted-drive ruling owns.
    const ROW_IDS: &[u32] = &[
        native::BUILTIN_LEN,
        native::BUILTIN_LIST_LEN,
        native::BUILTIN_MAP_LEN,
        native::BUILTIN_LIST_CONCAT,
        native::BUILTIN_TAIL,
        native::BUILTIN_COLLECT,
        native::BUILTIN_MAP_KEYS,
        native::BUILTIN_CONS,
        native::BUILTIN_ABS,
        native::BUILTIN_LIST_GET,
        native::BUILTIN_FIRST,
        native::BUILTIN_MAP_GET,
        native::BUILTIN_MAX,
        native::BUILTIN_MIN,
        native::BUILTIN_MAP,
        native::BUILTIN_FILTER,
        native::BUILTIN_LIST_COUNT,
        native::BUILTIN_MAP_COUNT,
        native::BUILTIN_PARTITION,
        native::BUILTIN_SORT,
        native::BUILTIN_SORT_BY,
        // the interior fold: the staged init span rides between the
        // leading named words and the final named word, the site's own
        // fact the kinds word carries; the fork pair stays off the list
        native::BUILTIN_REDUCE,
    ];

    /// The covered rows' builtin-table indices, the list the VM's shim
    /// stamping iterates and the audit pin reads.
    pub const ROWS: &[u32] = ROW_IDS;

    /// The call-out slots' base: [`crate::word1::ctx::GENERIC_BASE`].
    pub const BASE: usize = crate::word1::ctx::GENERIC_BASE;

    /// The context's word count through the generic rows' slots.
    pub const WORDS: usize = BASE + ROW_IDS.len();

    /// The context slot the row's shim pointer occupies, or `None` when
    /// the row is not page-covered and the writer refuses the site.
    #[must_use]
    pub const fn slot(row: u32) -> Option<usize> {
        let mut at = 0;
        while at < ROW_IDS.len() {
            if ROW_IDS[at] == row {
                return Some(BASE + at);
            }
            at += 1;
        }
        None
    }

    /// One staged word's kind nibble for the generic rows' window: the
    /// span coding's five kinds plus the callable word (code 5), whose
    /// raw spelling is the baked mint — the module id in the high half,
    /// the function-table index in the low half. The span rows' coding
    /// stays closed: a callable or raw word stages no element span.
    #[must_use]
    pub const fn kind_code(ty: SlotType) -> Option<u64> {
        match ty {
            SlotType::Fn => Some(5),
            other => crate::word1::span::kind_code(other),
        }
    }

    /// The kind a nibble names, or `None` for a code no staged word
    /// carries — the shim's decode tripwire.
    #[must_use]
    pub const fn kind_of(code: u64) -> Option<SlotType> {
        match code {
            5 => Some(SlotType::Fn),
            other => crate::word1::span::kind_of(other),
        }
    }
}

/// The span calling convention's staging facts: the parked window's
/// trailing kinds word packs one nibble per staged word, and the span's
/// word count is the writer's own site constant. The writer packs and the
/// shim decodes through these two fns, so one spelling owns the codes.
pub mod span {
    use crate::SlotType;

    /// The widest staged span the kinds word encodes: twelve nibbles
    /// inside one machine word. A wider element refuses the function (the
    /// span shape stays the interpreter's) rather than packing past the
    /// word.
    pub const MAX_WORDS: usize = 12;

    /// One word's kind nibble, or `None` for a kind the span convention
    /// does not carry (a callable or raw word stages no element span).
    #[must_use]
    pub const fn kind_code(ty: SlotType) -> Option<u64> {
        match ty {
            SlotType::I64 => Some(0),
            SlotType::F64 => Some(1),
            SlotType::Bool => Some(2),
            SlotType::Tag => Some(3),
            SlotType::Ref => Some(4),
            _ => None,
        }
    }

    /// The kind a nibble names, or `None` for a code no staged word
    /// carries — the shim's decode tripwire.
    #[must_use]
    pub const fn kind_of(code: u64) -> Option<SlotType> {
        match code {
            0 => Some(SlotType::I64),
            1 => Some(SlotType::F64),
            2 => Some(SlotType::Bool),
            3 => Some(SlotType::Tag),
            4 => Some(SlotType::Ref),
            _ => None,
        }
    }

    /// One word's nibble shift.
    #[must_use]
    pub const fn nibble(at: usize) -> u64 {
        4 * at as u64
    }
}

/// The span answer's boundary convention: the widest span one compiled
/// function may answer. The ret paste writes the words through the entry
/// pair's answer address, the seam stages a buffer of this width, and the
/// writer refuses a wider span (the shape stays tier 1's), so one
/// constant owns the cap. The kernel census's widest span answers eight
/// words; the headroom is the convention's own.
pub mod ret_span {
    /// The widest span answer a compiled body carries.
    pub const MAX_WORDS: usize = 12;
}

/// The back-edge stop door's threshold, in taken back edges per
/// observation. The door's per-edge cost is one increment and one
/// predicted-not-taken compare against the compiled edge's own body; the
/// observation's full door family (the deadline poll's walk, the shutdown
/// reads, the interrupt and cargo loads, the fuel and heap charge) rides
/// once per this many edges, so its whole cost divides by 4096 — noise
/// at any loop body, and the stop disciplines' cut latency inside a
/// page-resident loop stays a few thousand compiled edges, tighter than
/// the interpreted cadence's own quanta window.
pub const STOP_DOOR_QUANTA: u64 = 4_096;

/// The guarded self-call's depth bound, in plain self-call hops per
/// compiled entry chain. The chain's frames live below the host stack
/// pointer (~0.6 KB per hop), so the bound keeps the hosted reentry
/// seam's own nesting limit (40 drives) times the bound inside the
/// 8 MiB host stack; past the bound the `rec_gate` stencil trips to the
/// interpreted drive, and a run deep enough to nest the bound's drives
/// answers the seam's reentry trap where the interpreted drive answers
/// the value-stack overflow — the compiled-chain ruling's divergence.
/// The bound rides the `rec_gate` stencil's `BOUND` hole, baked by the
/// writer.
pub const REC_DEPTH_BOUND: u64 = 128;

/// The guarded self-call's staged-word packing: the `rec_gate` paste
/// passes the window base and one packed word through the trip shim's
/// operand pair, the low byte the staged argument count, the rest the
/// callee's function-table index.
pub mod rec_call {
    /// The staged argument count's bit width in the packed word.
    pub const COUNT_BITS: u64 = 8;
    /// The widest argument list a guarded self-call site stages: the
    /// trip shim builds the interpreted arguments into one fixed row,
    /// so a wider site keeps the function interpreted.
    pub const MAX_ARGS: usize = 16;

    /// Packs the site's count and callee for the trip shim.
    #[must_use]
    pub fn pack(count: usize, func: u32) -> u64 {
        debug_assert!(count <= MAX_ARGS);
        (count as u64) | (u64::from(func) << COUNT_BITS)
    }

    /// The packed word's staged argument count.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn count(packed: u64) -> usize {
        (packed & ((1 << COUNT_BITS) - 1)) as usize
    }

    /// The packed word's callee function-table index.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn func(packed: u64) -> u32 {
        // the writer packs the table index above the count byte, the
        // table itself u32, so the masked word fits
        (packed >> COUNT_BITS) as u32
    }
}

/// One heap shim: the context pointer, the answer word's address, two
/// operand words, and the returned kind code. Zero answers a clean op with
/// the result word in the answer word; a nonzero return names a trap
/// record kind code with the trap's payload in the answer word, and the
/// calling stencil writes the record and takes the page's trap exit. The
/// operands' meanings are the op's own (a pool index, a raw word): this
/// crate spells the calling convention, the VM spells each shim's face.
pub type Shim = unsafe extern "C" fn(*const Ctx, *mut u64, u64, u64) -> u64;

/// The per-entry context a compiled page's heap stencils reach through the
/// record's context word. Opaque words at the named indices: the VM builds
/// it on the seam's frame, the writer patches only the table offsets.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Ctx {
    words: [u64; ctx::WORDS],
}

impl Ctx {
    /// A zeroed context, ready for the seam's stamping.
    #[must_use]
    pub const fn zeroed() -> Self {
        Self {
            words: [0; ctx::WORDS],
        }
    }

    /// Writes one face word.
    #[must_use]
    pub const fn with_word(mut self, at: usize, word: u64) -> Self {
        self.words[at] = word;
        self
    }

    /// Reads one face word.
    #[must_use]
    pub const fn word(&self, at: usize) -> u64 {
        self.words[at]
    }

    /// Writes one shim pointer into the table.
    #[must_use]
    pub fn with_shim(mut self, at: usize, shim: Shim) -> Self {
        self.words[at] = shim as usize as u64;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::{Ctx, Shim, ctx, generic_call, native_call, platform_call, span};
    use crate::{SlotType, native};

    /// A shim round-trips through the word array at its named index, so
    /// the writer's baked offsets and the VM's table stay one spelling.
    #[test]
    fn a_shim_round_trips_at_its_index() {
        /// A no-op probe: the body answers code zero without touching any
        /// word (all parameters ignored), so the round-trip pins only the
        /// table's index arithmetic.
        ///
        /// # Safety
        ///
        /// The body dereferences nothing, so every contract holds.
        unsafe extern "C" fn probe(_ctx: *const Ctx, _out: *mut u64, _a: u64, _b: u64) -> u64 {
            0
        }
        let shim: Shim = probe;
        let built = Ctx::zeroed().with_shim(ctx::EQ_STR, shim);
        assert_eq!(built.word(ctx::EQ_STR), probe as *const () as usize as u64);
        assert_eq!(
            built.word(ctx::INTERN_BORROW),
            0,
            "unwritten words stay zero"
        );
        let word_ctx = built.with_word(ctx::CURRENT, 7);
        assert_eq!(word_ctx.word(ctx::CURRENT), 7);
        assert_eq!(
            word_ctx.word(ctx::EQ_STR),
            probe as *const () as usize as u64
        );
    }

    /// The RC pair appends past the string table: indices 0-2 are the
    /// spellings every earlier page baked (the writer patches byte
    /// offsets `index * 8` as stencil immediates), the two count shims
    /// take 3 and 4, and the faces follow.
    #[test]
    fn the_rc_shims_append_past_the_string_table() {
        assert_eq!(ctx::INTERN_BORROW, 0);
        assert_eq!(ctx::EQ_STR, 1);
        assert_eq!(ctx::NEQ_STR, 2);
        assert_eq!(ctx::RC_INC, 3, "the increment shim rides index 3");
        assert_eq!(ctx::RC_DEC, 4, "the decrement shim rides index 4");
        assert_eq!(
            ctx::POOL,
            ctx::STOP_DOOR + 1,
            "the faces follow the table's tail"
        );
        assert_eq!(ctx::CLAIMS, ctx::VM - 1);
    }

    /// The concatenation shim appends past the RC pair: indices 0-4 are
    /// the spellings every earlier page baked, the concat shim takes 5,
    /// and the faces follow — the table only ever appends, so a baked
    /// offset never moves.
    #[test]
    fn the_str_cat_shim_appends_past_the_rc_pair() {
        assert_eq!(ctx::INTERN_BORROW, 0);
        assert_eq!(ctx::EQ_STR, 1);
        assert_eq!(ctx::NEQ_STR, 2);
        assert_eq!(ctx::RC_INC, 3);
        assert_eq!(ctx::RC_DEC, 4, "the five spellings the pages baked stay");
        assert_eq!(ctx::STR_CAT, 5, "the concat shim rides index 5");
        assert_eq!(ctx::STOP_DOOR, 6, "the observation shim rides index 6");
        assert_eq!(ctx::POOL, ctx::STOP_DOOR + 1, "the faces follow the table");
        assert_eq!(ctx::VM, 15, "the driving VM is the last face word");
        assert_eq!(ctx::CLAIMS, 14, "the claim ledgers' face stays");
    }

    /// The native call-out's faces and slots: the sink and scratch-end
    /// faces append past the driving VM, the covered rows' slots follow,
    /// every covered row answers its own slot, and the mint faces append
    /// past the rows — the appends-only discipline keeping every baked
    /// offset stable.
    #[test]
    fn the_native_call_slots_follow_the_faces() {
        assert_eq!(ctx::OUT, ctx::VM + 1);
        assert_eq!(ctx::SCRATCH_END, ctx::OUT + 1);
        assert_eq!(ctx::NATIVE_BASE, ctx::SCRATCH_END + 1);
        assert_eq!(native_call::BASE, ctx::NATIVE_BASE);
        assert_eq!(ctx::VERSION, native_call::WORDS);
        assert_eq!(ctx::MODULE, ctx::VERSION + 1);
        assert_eq!(
            native_call::slot(native::BUILTIN_CONCAT),
            Some(ctx::NATIVE_BASE)
        );
        let last = native_call::ROWS[native_call::ROWS.len() - 1];
        assert_eq!(
            native_call::slot(last),
            Some(ctx::GENERIC_BASE - 3),
            "the last row's slot closes the rows' run, the mint faces past it"
        );
        for (at, &row) in native_call::ROWS.iter().enumerate() {
            assert_eq!(
                native_call::slot(row),
                Some(ctx::NATIVE_BASE + at),
                "row {row}'s slot is its list position"
            );
        }
    }

    /// The generic rows' slots: the face appends past the mint faces, every
    /// covered generic row answers its own slot, and the arena face closes
    /// past the rows' run — the appends-only discipline keeping every
    /// baked offset stable.
    #[test]
    fn the_generic_slots_follow_the_mint_faces() {
        assert_eq!(ctx::GENERIC_BASE, ctx::MODULE + 1);
        assert_eq!(generic_call::BASE, ctx::GENERIC_BASE);
        assert_eq!(ctx::ARENA, generic_call::WORDS);
        assert_eq!(
            generic_call::slot(native::BUILTIN_LEN),
            Some(ctx::GENERIC_BASE)
        );
        for (at, &row) in generic_call::ROWS.iter().enumerate() {
            assert_eq!(
                generic_call::slot(row),
                Some(ctx::GENERIC_BASE + at),
                "generic row {row}'s slot is its list position"
            );
        }
        assert_eq!(
            generic_call::slot(native::BUILTIN_MAP),
            Some(ctx::GENERIC_BASE + 14),
            "the callable combinator re-enters through the hosted seam"
        );
        assert_eq!(
            generic_call::slot(native::BUILTIN_PAR_MAP),
            None,
            "the fork-join pair is not page-covered"
        );
        assert_eq!(
            generic_call::slot(native::BUILTIN_REDUCE),
            Some(ctx::GENERIC_BASE + generic_call::ROWS.len() - 1),
            "the interior fold closes the rows' run, the fork pair stays off"
        );
        let last = generic_call::ROWS[generic_call::ROWS.len() - 1];
        assert_eq!(
            generic_call::slot(last),
            Some(ctx::GENERIC_BASE + generic_call::ROWS.len() - 1),
            "the last row's slot is the run's end"
        );
        assert_eq!(ctx::ARENA_MARK, ctx::ARENA + 1);
        assert_eq!(ctx::ARENA_RESTORE, ctx::ARENA + 2);
        assert_eq!(ctx::STRCAT_ARENA, ctx::ARENA + 3);
        assert_eq!(ctx::STRCAT_DOMAIN, ctx::ARENA + 4);
        assert_eq!(ctx::REC_TRIP, ctx::STRCAT_DOMAIN + 1);
        assert_eq!(
            ctx::CLOSURE_NEW,
            ctx::REC_TRIP + 1,
            "the closure construction appends past the guarded trip, the baked offsets stable"
        );
        assert_eq!(
            ctx::CALLS_TRIP,
            ctx::CLOSURE_NEW + 1,
            "the callable-word call trip appends past the closure construction"
        );
        assert_eq!(
            ctx::PLATFORM_TABLE,
            ctx::CALLS_TRIP + 1,
            "the platform face appends past the callable trip, the baked offsets stable"
        );
        assert_eq!(ctx::PLATFORM_BASE, ctx::PLATFORM_TABLE + 1);
        assert_eq!(ctx::PLATFORM_BASE, ctx::PLATFORM_TABLE + 1);
        assert_eq!(platform_call::BASE, ctx::PLATFORM_BASE);
        for (at, &row) in platform_call::ROWS.iter().enumerate() {
            assert_eq!(
                platform_call::slot(row),
                Some(ctx::PLATFORM_BASE + at),
                "platform row {row}'s slot is its list position"
            );
        }
        assert_eq!(
            platform_call::slot(native::OP_NET_SEND),
            None,
            "the park-shaped world ops are not page-covered"
        );
        assert_eq!(
            platform_call::slot(native::OP_PROC_READ),
            None,
            "the proc read twins park under a parking reactor"
        );
        assert_eq!(
            platform_call::slot(native::OP_FS_SEP),
            Some(ctx::PLATFORM_BASE + platform_call::ROWS.len() - 1),
            "the zero-arg query closes the never-park rows' run"
        );
        assert_eq!(
            ctx::INTERN,
            ctx::PLATFORM_BASE + platform_call::ROWS.len(),
            "the claiming-intern shim appends past the platform slots"
        );
        assert_eq!(
            ctx::FIRES_STAMP,
            ctx::INTERN + 1,
            "the fires stamp appends past the claiming-intern shim"
        );
        assert_eq!(
            ctx::WORDS,
            ctx::FIRES_DRAIN + 1,
            "the context closes over the fires face pair"
        );
    }

    /// The window rows' classification: the hooked stores and the str
    /// rows' wider fixed operand lists ride the window calling stencil
    /// (their hook fact mint and fixed staging decode need the parked
    /// window), the register rows answer false, and an uncovered row is
    /// neither.
    #[test]
    fn the_window_rows_name_the_hooked_stores_and_the_str_rows() {
        assert!(native_call::window_row(native::BUILTIN_LIST_PUSH));
        assert!(native_call::window_row(native::BUILTIN_LIST_PUSH_UNIQUE));
        assert!(native_call::window_row(native::BUILTIN_MAP_SET));
        assert!(native_call::window_row(native::BUILTIN_SUBSTRING));
        assert!(native_call::window_row(native::BUILTIN_REPLACE));
        assert!(native_call::window_row(native::BUILTIN_SPLIT));
        assert!(!native_call::window_row(native::BUILTIN_PARSE_INT));
        assert!(!native_call::window_row(native::BUILTIN_CHAR_AT));
        assert!(!native_call::window_row(native::BUILTIN_INDEX_OF));
        assert!(!native_call::window_row(native::BUILTIN_MAP_NEW));
        assert_eq!(
            native_call::slot(native::BUILTIN_LIST_PUSH),
            Some(ctx::NATIVE_BASE + 13),
            "the pushes append past the register rows"
        );
        assert_eq!(
            native_call::slot(native::BUILTIN_MAP_SET),
            Some(ctx::NATIVE_BASE + 22),
            "the map store closes the str and map rows' run"
        );
        // the scalar show rows append past it: every interpolation hole's
        // conversion, int through char, rides the register class
        assert_eq!(
            native_call::slot(native::BUILTIN_STR_INT),
            Some(ctx::NATIVE_BASE + 23),
        );
        assert_eq!(
            native_call::slot(native::BUILTIN_STR_CHAR),
            Some(ctx::NATIVE_BASE + 26),
            "the show rows close the covered register run"
        );
        // the world-op slice's native rows append past the show rows, the
        // bytes join closing the whole covered run
        assert_eq!(
            native_call::slot(native::BUILTIN_BYTES_JOIN),
            Some(ctx::NATIVE_BASE + native_call::ROWS.len() - 1),
            "the bytes join closes the rows' run"
        );
        for &row in native_call::ROWS {
            if !native_call::window_row(row) {
                let served = native::NATIVES
                    .iter()
                    .find(|r| r.module == crate::NativeModule::Builtin && r.index == row)
                    .expect("a covered row is a builtin row");
                assert!(
                    !served.variadic && served.params.len() <= 2,
                    "a register row stages a fixed span through the two registers"
                );
            }
        }
    }

    /// The span answer's cap: one constant owns the widest span a
    /// compiled body answers, and the writer's refusal and the seam's
    /// buffer read it together.
    #[test]
    fn the_span_answer_cap_is_one_constant() {
        assert_eq!(super::ret_span::MAX_WORDS, 12);
    }

    /// The kinds nibbles round-trip through the pack's two fns, a kind
    /// the span convention does not carry answers `None` on both sides,
    /// and the widest span stays inside one machine word.
    #[test]
    fn the_span_kinds_pack_into_one_word() {
        const _: () = assert!(span::MAX_WORDS <= 16, "the nibbles stay inside the word");
        let kinds = [
            SlotType::I64,
            SlotType::F64,
            SlotType::Bool,
            SlotType::Tag,
            SlotType::Ref,
        ];
        for (at, &ty) in kinds.iter().enumerate() {
            let code = span::kind_code(ty).expect("the staged kinds encode");
            assert_eq!(span::kind_of(code), Some(ty), "code {code} round-trips");
            assert_eq!(
                span::kind_of(code + 5),
                None,
                "a past-the-codes nibble decodes to nothing"
            );
            assert_eq!(span::nibble(at), 4 * at as u64);
        }
        for ty in [SlotType::I32, SlotType::Fn, SlotType::Raw] {
            assert_eq!(span::kind_code(ty), None, "{ty:?} stages no span word");
        }
        for code in 5..16 {
            assert_eq!(span::kind_of(code), None, "nibble {code} names no kind");
        }
    }
}
