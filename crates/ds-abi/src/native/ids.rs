//! The reserved words the tables share: the result-span discriminants counting down from the top
//! of the tag-id space, the failure classes each a fixed ambient member name at the call site,
//! the module names two surfaces reserve, and the reserved row indices the pool `FuncRef`s
//! address positionally.

// The reserved discriminants, counting down from the top of the tag-id space.

/// The success discriminant of every fallible native's result span: the top of the reservation. One
/// shared value disambiguates nothing, since the caller knows which native it called.
pub const PLATFORM_IO_OK: u8 = u8::MAX;
/// The hook fact's stamp: the trailing word a deinit-carrying hand-off stages after its payload
/// span (the hook's function-table index rides the word before it) — the channel send's payload
/// and the owning container's constructed or stored held value alike. Nothing else writes the
/// value, so the last staged word decides the staging's shape.
pub const HOOK_STAMP: u8 = u8::MAX - 1;
/// The guarded hook fact's stamp: the trailing word a guarded union payload stages after its
/// payload span — the guard band (one packed member word per union nesting level the claim
/// crosses, outermost first, then the window word holding the hook's argument window beside the
/// band's member count) riding the words before the function-index word, which keeps its position
/// directly ahead of the stamp. The window word's spare byte holds the count minus one, so a
/// single-member band stages the pair the stamp was minted at; its top value names a band with no
/// member, the flat fact whose arguments are its own window inside a wider span (a captured claim
/// beside sibling captures), so the window word stands alone ahead of the index. The fire doors
/// test every level's tag word before firing: a payload staged on another arm (the error member)
/// fires nothing and releases its held counts alone.
pub const HOOK_STAMP_GUARDED: u8 = u8::MAX - 2;
/// The shared cell's mint marker: the leading word of a `cell[t](v)` staging, naming the
/// fiber-confined flavor `box_new` allocates. It reuses the guarded stamp's discriminant because
/// the reserved run holds no free id, and the two never read each other's shape: a hook fact's
/// stamp always trails its payload span, so a marker that leads the span cannot be mistaken for
/// one (and no payload word opens with a reserved tag).
pub const CELL_SHARED_STAMP: u8 = HOOK_STAMP_GUARDED;
/// The map store's key-side stamp: the leading word a `map_set` staging writes between the key and
/// the value span when the stored key carries a deinit claim. The reserved run holds no free id, so
/// it reuses the flat stamp's discriminant, and the two never read each other's shape: a hook
/// fact's stamp always trails its payload span, so a marker that leads the key's fact cannot be
/// mistaken for one (and no payload word opens with a reserved tag). The value side's fact still
/// trails the staged span, so the last staged word decides that side's shape — the marker alone
/// names the key.
pub const MAP_KEY_STAMP: u8 = HOOK_STAMP;
/// The parse reader's failure discriminant; the payload word carries the position it gave up at.
pub const PLATFORM_PARSE_ERR: u8 = u8::MAX - 3;
/// The predeclared `none` atom's tag id: every checked read's miss answer and every optional
/// field's absent case.
pub const PLATFORM_NONE: u8 = u8::MAX - 4;
/// The cancel sentinel: the death value a fiber stopped under its nursery's cancel flag delivers to
/// its resumer.
pub const PLATFORM_CANCELLED: u8 = u8::MAX - 5;
/// The nursery boundary span's clean-join discriminant.
pub const NURSERY_BOUNDARY_OK: u8 = u8::MAX - 6;
/// The nursery boundary span's first-failure discriminant; the payload word carries the failing
/// child's error value.
pub const NURSERY_BOUNDARY_ERR: u8 = u8::MAX - 7;
// The failure classes: each a discriminant with a fixed ambient member name at the call site.

/// `net_timeout`.
pub const PLATFORM_NET_TIMEOUT: u8 = u8::MAX - 10;
/// `net_refused`.
pub const PLATFORM_NET_REFUSED: u8 = u8::MAX - 11;
/// `utf8_err`.
pub const PLATFORM_UTF8_ERR: u8 = u8::MAX - 12;
/// `io_not_found`.
pub const PLATFORM_IO_NOT_FOUND: u8 = u8::MAX - 13;
/// `io_permission_denied`.
pub const PLATFORM_IO_PERMISSION_DENIED: u8 = u8::MAX - 14;
/// `io_already_exists`.
pub const PLATFORM_IO_ALREADY_EXISTS: u8 = u8::MAX - 15;
/// `io_timed_out`, and the deadline rows' only class.
pub const PLATFORM_IO_TIMED_OUT: u8 = u8::MAX - 16;
/// `io_unexpected_eof`.
pub const PLATFORM_IO_UNEXPECTED_EOF: u8 = u8::MAX - 17;
/// `io_other`, the io family's floor.
pub const PLATFORM_IO_OTHER: u8 = u8::MAX - 18;
/// `net_addr_in_use`.
pub const PLATFORM_NET_ADDR_IN_USE: u8 = u8::MAX - 19;
/// `net_reset`.
pub const PLATFORM_NET_RESET: u8 = u8::MAX - 20;
/// `net_other`, the net family's floor.
pub const PLATFORM_NET_OTHER: u8 = u8::MAX - 21;

// The module names two surfaces reserve, and the platform default.

/// The builtin core's reserved module name.
pub const BUILTIN_MODULE: &str = "builtin";
/// The comptime reflection module's reserved name.
pub const COMPTIME_MODULE: &str = "comptime";
/// The default platform's name: what a source that declares no platform of its own addresses.
pub const STD_PLATFORM_NAME: &str = "std";
/// The reserved module name a runtime-resolved trait dispatch site inside a generic impl body
/// carries, its `func` field naming the calling frame's evidence slot.
pub const EVIDENCE_MODULE: &str = "$evidence";

// The reserved indices.

/// `str_int(x: int) -> string`.
pub const BUILTIN_STR_INT: u32 = 2;
/// `str_float(x: float) -> string`.
pub const BUILTIN_STR_FLOAT: u32 = 3;
/// `str_bool(x: bool) -> string`.
pub const BUILTIN_STR_BOOL: u32 = 4;
/// `str_show(s: string) -> string` — the string's quoted, escaped text
/// face: Rust's Debug spelling, so the specials and the control
/// characters read back as their escape words. The `show` trait's seat
/// over the string; `str` and the interpolation keep the raw face.
pub const BUILTIN_STR_SHOW: u32 = 5;
/// The generic `len[t] (xs: t) -> int`; CALLG-addressed with one evidence word.
pub const BUILTIN_LEN: u32 = 10;
/// `substring(s: string, start, end: int) -> string | none`: the checked char-indexed slice, every
/// out-of-range request the `none` tag, never clamped.
pub const BUILTIN_SUBSTRING: u32 = 11;
/// `concat(a, b: string) -> string` (the callable face of the STRCAT uop).
pub const BUILTIN_CONCAT: u32 = 12;
/// `to_upper(s: string) -> string`.
pub const BUILTIN_TO_UPPER: u32 = 13;
/// `to_lower(s: string) -> string`.
pub const BUILTIN_TO_LOWER: u32 = 14;
/// `trim(s: string) -> string` (leading and trailing whitespace dropped).
pub const BUILTIN_TRIM: u32 = 15;
/// `parse_int(s: string) -> int | parse_err` (the position the reader gave up at rides the error
/// payload).
pub const BUILTIN_PARSE_INT: u32 = 16;
/// `split(s, sep: string) -> list[string]` (a list object of part refs).
pub const BUILTIN_SPLIT: u32 = 17;
/// `char_at(s: string, i: int) -> char | none`: the checked char read, the miss answer the `none`
/// tag with the rejected index.
pub const BUILTIN_CHAR_AT: u32 = 18;
/// `parse_float(s: string) -> float | parse_err`: `parse_int`'s twin over the float slot.
pub const BUILTIN_PARSE_FLOAT: u32 = 19;
/// `list_new -> list` (the empty list object).
pub const BUILTIN_LIST_NEW: u32 = 20;
/// The generic `list_len[t] (xs: list[t]) -> int`.
pub const BUILTIN_LIST_LEN: u32 = 21;
/// The generic `list_get[t] (xs: list[t], i: int) -> t \| none`.
pub const BUILTIN_LIST_GET: u32 = 22;
/// The generic `list_concat[t] (a, b: list[t]) -> list[t]`.
pub const BUILTIN_LIST_CONCAT: u32 = 23;
/// Reserved: the retired `fiber_yield` slot.
pub const BUILTIN_FIBER_YIELD: u32 = 24;
/// `fiber_resume(fiber: int, value: int) -> int` — the substrate's debug switch: parks the current
/// fiber and enters `fiber` with `value` (a never-started fiber drops the payload); the call
/// answers the value the entered fiber next parks with or completes with. An absent, dead, or self
/// target answers the bare `PLATFORM_NONE` tag (no switch), the checked-read convention of
/// `list_get` at one word.
pub const BUILTIN_FIBER_RESUME: u32 = 25;
/// `nursery_join(nursery: int) -> int` — the nursery boundary's debug face: parks the caller,
/// drives the named nursery's children to death in spawn order (first failure raises the cancel
/// flag for the rest), and answers the failed-children count (0 = all joined). Per-child outcomes
/// union out through `join_nursery`.
pub const BUILTIN_NURSERY_JOIN: u32 = 26;
/// `list_push(xs: list, x: value) -> list` — the construction append list literals lower to: one
/// element word onto a list the constructing frame uniquely owns, the answer the receiver's
/// post-mutation word (its own object at a unique count, a fresh copy at a shared one) under one
/// count the call site re-stores through the receiver's window. The element parameter is `Raw`,
/// the one native whose argument kind varies by call site, so it accepts every kind.
pub const BUILTIN_LIST_PUSH: u32 = 27;
/// `map_new -> map` (the empty map object; the `map[k, v]` constructor's runtime half).
pub const BUILTIN_MAP_NEW: u32 = 28;
/// The generic `map_len[k, v] (m: map[k, v]) -> int`.
pub const BUILTIN_MAP_LEN: u32 = 29;
/// The generic `map_get[k, v] (m: map[k, v], key: k) -> v \| none`.
pub const BUILTIN_MAP_GET: u32 = 30;
/// `map_set(map, key, value: value) -> map` — the one mutation, through the checker's exclusive
/// `mut` window, answering the receiver's post-mutation word (its own object at a unique count, a
/// fresh copy at a shared one) under one count the call site re-stores through the receiver's
/// window. The key and value parameters are `Raw`, their kinds varying by call site like
/// `list_push`'s element.
pub const BUILTIN_MAP_SET: u32 = 31;
/// The generic `cons[t] (x: t, xs: list[t]) -> list[t]`: the head element stages as one whole
/// inline span before the trailing list word.
pub const BUILTIN_CONS: u32 = 32;
/// Reserved: the retired `head` slot; `first` is the one list-front spelling.
pub const BUILTIN_HEAD: u32 = 33;
/// The generic `tail[t] (xs: list[t]) -> list[t]`.
pub const BUILTIN_TAIL: u32 = 34;
/// The generic `collect[t] (xs: list[t]) -> list[t]`.
pub const BUILTIN_COLLECT: u32 = 35;
/// The generic `first[t] (xs: list[t]) -> t \| none`, the checked first-element read.
pub const BUILTIN_FIRST: u32 = 36;
/// The ord-routed generic `max[t: ord] (a, b: t) -> t`.
pub const BUILTIN_MAX: u32 = 37;
/// The generic `map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]`, reentrant.
pub const BUILTIN_MAP: u32 = 38;
/// The generic `filter[t] (xs: list[t], f: fn(t) -> bool) -> list[t]`, reentrant.
pub const BUILTIN_FILTER: u32 = 39;
/// The generic `reduce[t] (xs: list[t], init: t, f: fn(t, t) -> t) -> t`, reentrant.
pub const BUILTIN_REDUCE: u32 = 40;
/// `nursery_open -> int` — the in-language `nursery` block's open seam: opens a fresh block-scoped
/// nursery (not the root) and answers its pool id. Never user-callable: the lowerer synthesizes the
/// call.
pub const BUILTIN_NURSERY_OPEN: u32 = 41;
/// `nursery_spawn(nursery: int, child: fn) -> unit` — the `spawn` expression's seam: the callable
/// word names the synthesized child (a scalar `Fn` word or a closure object's `Ref` whose captures
/// become the entry arguments); the fiber is born ready into the open nursery — the join at the
/// block's exit drives it. Never user-callable.
pub const BUILTIN_NURSERY_SPAWN: u32 = 42;
/// `nursery_boundary(nursery: int, mask: int) -> tag+payload` — the in-language join seam: parks
/// the caller, drives the named nursery's children to death in spawn order (first failure raises
/// the cancel flag for the rest), and answers the boundary result: a two-word span whose word 0 is
/// `NURSERY_BOUNDARY_OK` on a clean join or `NURSERY_BOUNDARY_ERR` on a first failure. A clean
/// join's word 1 is the collected answers list's `Ref` — one element per child, each child's whole
/// answer span in spawn order, the list living in the joiner's own heap; a failure's word 1 begins
/// the failing child's error payload.
pub const BUILTIN_NURSERY_BOUNDARY: u32 = 43;
/// `nursery_cancel(e: word) -> unit` — the `cancel(e)` call's seam: the current fiber dies trapped
/// carrying the payload, the trap path ledgers the outcome and raises its nursery's cancel flag.
/// Never returns; the unit result shape only satisfies the call site's width check.
pub const BUILTIN_NURSERY_CANCEL: u32 = 44;
/// `join (parts: list[string], sep: string) -> string` — the list of strings rendered back to one
/// string, the separator between neighbors. An empty list answers the empty string; the elements
/// and the separator stay borrowed (the `list_len` discipline), the answer one fresh string object.
pub const BUILTIN_JOIN: u32 = 45;
/// The generic `partition[t] (xs: list[t], f: fn(t) -> bool) -> (list[t], list[t])`, reentrant and
/// the tag-less two-word total.
pub const BUILTIN_PARTITION: u32 = 46;
/// The generic `fork_map[t, r]`: the pooled fork-join engine seam.
pub const BUILTIN_PAR_MAP: u32 = 47;
/// The generic `fork_reduce[t]`: the pooled fold's fork-join engine seam.
pub const BUILTIN_PAR_REDUCE: u32 = 48;
/// `total_compare(a: float, b: float) -> int` - the explicit float sort key the `ord` derive orders
/// float parts through : the IEEE-754 total order over f64 (negative NaN least, positive NaN
/// greatest, `-0.0` before `+0.0`), answered as one i64 word of -1, 0, or 1. Every pair is ordered,
/// so it is the one total comparison the op set's trapping `<`/`>` cannot spell.
pub const BUILTIN_TOTAL_COMPARE: u32 = 49;
/// `str_compare(a: string, b: string) -> int` - the string sort key the `ord` derive orders string
/// parts through: the lexicographic order over the UTF-8 bytes (the code-point order), answered as
/// one i64 word of -1, 0, or 1.
pub const BUILTIN_STR_COMPARE: u32 = 50;
/// `char_compare(a: char, b: char) -> int` - the char sort key the `ord` derive orders char parts
/// through: the Unicode scalar order over the two code point words, answered as one i64 word of
/// -1, 0, or 1.
pub const BUILTIN_CHAR_COMPARE: u32 = 51;
/// `byte_compare(a: byte, b: byte) -> int` - the byte sort key the `ord` derive orders byte parts
/// through: the u8 order over the two byte words, answered as one i64 word of -1, 0, or 1.
pub const BUILTIN_BYTE_COMPARE: u32 = 52;
/// `str_hash(s: string) -> int` - the content hash the `hash` derive folds string parts through:
/// FNV-1a over the UTF-8 bytes (offset basis 14695981039346656037, prime 1099511628211, the same
/// pair the derive's fold mixes through), answered as one i64 word. The value is an implementation
/// detail; consistency with structural `==` is the contract.
pub const BUILTIN_STR_HASH: u32 = 53;
/// `float_hash(f: float) -> int` - the content hash the `hash` derive folds float parts through:
/// the FNV-1a over the f64's canonical bits — the fold normalizes `-0.0` to `+0.0` and every NaN
/// payload to the one canonical NaN, so bit-structurally equal floats hash equal.
pub const BUILTIN_FLOAT_HASH: u32 = 54;
/// `char_hash(c: char) -> int` - the content hash the `hash` derive folds char parts through:
/// FNV-1a over the code point's UTF-8 bytes, so a char hashes like its one-character string
/// spells.
pub const BUILTIN_CHAR_HASH: u32 = 55;
/// `repl_park(words...)` — the control seam behind the REPL's resumed frame: no source spelling
/// reaches it, and the only call sites are the ones that module splices into the entry function's
/// body, so the table row exists for the splice's pool reference and the dispatcher's interception.
pub const BUILTIN_REPL_PARK: u32 = 56;
/// `str_fixed(x: float, digits: int) -> string` — the fixed-point float formatter: exactly `digits`
/// fraction digits, half-to-even rounding at the cut, `digits` riding 0..=1074 (the smallest
/// subnormal, `2^-1074`, expands to the 1074th fraction place, the widest any f64 reaches; a
/// negative width clamps to 0, a wider one clamps to 1074). NaN and the infinities answer
/// `str_float`'s own spellings.
pub const BUILTIN_STR_FIXED: u32 = 57;
/// `char_of(code: int) -> char | none` — the codepoint→char reader: the one native seam the @std
/// json parser's `\u` decoding needs.
pub const BUILTIN_CHAR_OF: u32 = 58;
/// The generic `map_keys[k, v] (m: map[k, v]) -> list[k]`.
pub const BUILTIN_MAP_KEYS: u32 = 59;
/// `code_of(c: char) -> int` — the char→codepoint reader, `char_of`'s twin, the one seam the @std
/// json serializer's control-char escaping needs.
pub const BUILTIN_CODE_OF: u32 = 60;
/// `bytes_of(xs: list[byte]) -> bytes` — the byte string's construction seam, the `list[byte]`
/// bridge in: one word per byte element folds into one counted block.
pub const BUILTIN_BYTES_OF: u32 = 61;
/// `byte_list(b: bytes) -> list[byte]` — the bridge back out, one word per byte.
pub const BUILTIN_BYTE_LIST: u32 = 62;
/// `byte_at(b: bytes, i: int) -> byte | none` — the checked indexed read, the ok/none span shape
/// over the one-word byte payload.
pub const BUILTIN_BYTE_AT: u32 = 63;
/// `bytes_eq(a, b: bytes) -> bool` — the bytes collection's structural content compare: equal
/// payloads answer true, a different length or content false. The `==`/`!=` chain over bytes
/// operands dispatches here — the string's EqStr uop reads string objects, so the one Ref word's
/// shape needs its own body over the raw payload.
pub const BUILTIN_BYTES_EQ: u32 = 64;
/// `bytes_compare(a, b: bytes) -> int` — the bytes sort key the `ord` derive orders bytes parts
/// through: the lexicographic order over the payloads, a shorter prefix ordering first, answered as
/// one i64 word of -1, 0, or 1.
pub const BUILTIN_BYTES_COMPARE: u32 = 65;
/// `bytes_hash(b: bytes) -> int` — the content hash the `hash` derive folds bytes parts through:
/// FNV-1a over the payload bytes (the same pair the derive's fold mixes through), answered as one
/// i64 word. The value is an implementation detail; consistency with structural `==` is the
/// contract.
pub const BUILTIN_BYTES_HASH: u32 = 66;
/// `utf8_encode(s: string) -> bytes` — the string→bytes bridge: the string's own UTF-8 bytes become
/// one counted block, no re-encoding.
pub const BUILTIN_UTF8_ENCODE: u32 = 67;
/// `utf8_decode(b: bytes) -> string | utf8_err` — the bytes→string bridge: the payload validates as
/// UTF-8 on the way back, an invalid sequence answering the taxonomy's `utf8_err` tag with the
/// rejection message in the payload word.
pub const BUILTIN_UTF8_DECODE: u32 = 68;
/// `trap(msg: string) -> unit` — the bare trap primitive: the message-bearing deliberate trap a
/// `die` spelling's lowering routes to. Never returns and never prints — the trap carries the
/// message out to the drive, and what a die trap reports (the printing and the exit code) is the
/// host's own policy; the unit result shape only satisfies the call site's width check.
pub const BUILTIN_TRAP: u32 = 69;
/// `list_eq(a, b: list) -> bool` — the list collection's structural content compare: equal lengths
/// and pairwise-equal element words, every nested reference pair compared by its content. The
/// `==`/`!=` chain over list operands dispatches here — the string's EqStr uop reads string objects
/// alone, so the one Ref word's shape needs its own body.
pub const BUILTIN_LIST_EQ: u32 = 70;
/// `map_eq(a, b: map) -> bool` — the map collection's structural content compare: equal row counts
/// and, per key of one side, the same row in the other through the lookup face `map_get` serves
/// (string keys by content, every other word by identity), the value spans pairwise equal. The
/// `==`/`!=` chain over map operands dispatches here.
pub const BUILTIN_MAP_EQ: u32 = 71;
/// `byte_of(n: int) -> byte | none` — the byte width bridge: the in-range number's word under the
/// ok discriminant, none outside 0-255 (the checked-read convention). ds source cannot cross the
/// width (the atom sits outside the int conversion family), so the json face's byte readers build
/// their values through this.
pub const BUILTIN_BYTE_OF: u32 = 72;
/// `int_of_byte(b: byte) -> int` — the byte width bridge read back: the word's 0-255 number, for
/// the json_int construction.
pub const BUILTIN_INT_OF_BYTE: u32 = 73;
/// `u32_of(n: int) -> u32 | none` — the u32 width bridge: the in-range number's word under the ok
/// discriminant, none outside the u32 range. The width carries no literal or constructor, so the
/// json face's u32 readers build their values through this.
pub const BUILTIN_U32_OF: u32 = 74;
/// `int_of_u32(v: u32) -> int` — the u32 width bridge read back: the word's number, for the
/// json_int construction.
pub const BUILTIN_INT_OF_U32: u32 = 75;
/// `sqrt(x: float) -> float` — the float math family's square root: IEEE over the f64 word, total
/// by construction — a negative operand answers NaN, never a trap.
pub const BUILTIN_SQRT: u32 = 76;
/// `sin(x: float) -> float`.
pub const BUILTIN_SIN: u32 = 77;
/// `cos(x: float) -> float`.
pub const BUILTIN_COS: u32 = 78;
/// `atan2(y: float, x: float) -> float` — the two-argument arctangent, the quadrant read off both
/// signs.
pub const BUILTIN_ATAN2: u32 = 79;
/// `floor(x: float) -> float` — the greatest integer not above `x`, as a float.
pub const BUILTIN_FLOOR: u32 = 80;
/// `ceil(x: float) -> float` — the least integer not below `x`, as a float.
pub const BUILTIN_CEIL: u32 = 81;
/// `pow(base: float, exp: float) -> float`.
pub const BUILTIN_POW: u32 = 82;
/// The generic `abs[t] (x: t) -> t` over the numeric instances.
pub const BUILTIN_ABS: u32 = 83;
/// `contains(haystack, needle: string) -> bool` — the string search family's membership read: the
/// needle occurs in the haystack, the empty needle always occurring.
pub const BUILTIN_CONTAINS: u32 = 84;
/// `index_of(haystack, needle: string) -> int | none` — the checked search: the first occurrence's
/// char index under the ok discriminant (`substring`'s indexing), a miss the `none` member with the
/// inert unit word as payload.
pub const BUILTIN_INDEX_OF: u32 = 85;
/// `replace(haystack, needle, with: string) -> string` — every non-overlapping occurrence swapped
/// for `with` in one left-to-right pass, the inserted text never re-scanned; the empty needle
/// inserts `with` at every char boundary.
pub const BUILTIN_REPLACE: u32 = 86;
/// `chan_new(cap: int) -> chan[t]` — the bounded channel's construction seam: a fresh channel
/// object on the calling fiber's store, the one owning heap. Intercepted by the dispatcher like the
/// control natives (the channel step needs the scheduler); the body is the never-run placeholder.
pub const BUILTIN_CHAN_NEW: u32 = 87;
/// `chan_send(ch: mut chan[t], x: t) -> ` — deposit one payload word, parking on full. Intercepted;
/// the body never runs from a `CALL` site.
pub const BUILTIN_CHAN_SEND: u32 = 88;
/// `chan_recv(ch: mut chan[t]) -> t` — take one payload word off the buffer head, parking on empty.
/// Intercepted; the body never runs from a `CALL` site.
pub const BUILTIN_CHAN_RECV: u32 = 89;
/// The generic `sort[t] (xs: list[t], f: fn(t, t) -> int) -> list[t]`, its comparator staged from
/// the solved `ord` instance.
pub const BUILTIN_SORT: u32 = 90;
/// `list_set (xs: list, i: int, x: element words) -> list` — the element replacement at the
/// index, variadic at the element span (`list_push`'s staging shape), the store acquiring one
/// count per incoming `Ref` word and the replaced span releasing its own; a shared-count receiver
/// copies before the store and the answer carries the copy's word. The member tier's `list[t].set`
/// mut-window member routes here; an out-of-range index traps (the store carries no miss answer).
pub const BUILTIN_LIST_SET: u32 = 91;
/// `list_remove (xs: list, i: int) -> list` — the element removal, the removed span releasing one
/// count per `Ref` word; a shared-count receiver copies before the removal and the answer carries
/// the copy's word. The member tier's `list[t].remove` mut-window member routes here; an
/// out-of-range index traps.
pub const BUILTIN_LIST_REMOVE: u32 = 92;
/// `list_insert (xs: list, i: int, x: element words) -> list` — the splice before the index
/// (`index == len` appends), variadic at the element span; a shared-count receiver copies before
/// the splice and the answer carries the copy's word. The member tier's `list[t].insert` mut-window
/// member routes here; an index outside `0..=len` traps.
pub const BUILTIN_LIST_INSERT: u32 = 93;
/// `list_clear (xs: list) -> list` — the emptying, every element word releasing its count; a
/// shared-count receiver copies first, so the other holders keep the emptied-over original. The
/// member tier's `list[t].clear` mut-window member routes here.
pub const BUILTIN_LIST_CLEAR: u32 = 94;
/// `map_remove (m: map, key: value) -> map` — the row removal, the removed key and value span
/// releasing their counts; a shared-count receiver copies before the removal and the answer
/// carries the copy's word. The member tier's `map[k, v].remove` mut-window member routes here; a
/// missing key is a no-op.
pub const BUILTIN_MAP_REMOVE: u32 = 95;
/// `map_contains (m: map, key: value) -> bool` — the membership read, no value handed out. The
/// member tier's `map[k, v].contains` routes here.
pub const BUILTIN_MAP_CONTAINS: u32 = 96;
/// `map_entries (m: map) -> list` — the entry-order pair list: one key word then its value span per
/// row, one count per `Ref` word acquired for the fresh list's edge (the map keeps its own).
/// The member tier's `map[k, v].entries` routes here.
pub const BUILTIN_MAP_ENTRIES: u32 = 97;
/// `arena_new -> arena[t]` — the read-side aliasing container's construction seam: a fresh empty
/// arena object on the calling fiber's store. The element type never reaches the code (every arena
/// one Ref word).
pub const BUILTIN_ARENA_NEW: u32 = 98;
/// `arena_insert(a: mut arena[t], x: element words) -> int` — store one element's whole word span,
/// answer the packed `(index, generation)` handle. The element stages variadic at the span
/// (`list_push`'s staging shape).
pub const BUILTIN_ARENA_INSERT: u32 = 99;
/// `arena_remove(a: mut arena[t], h: int) -> ` — retire the element behind a live handle, the slot
/// tombstoning onto the free list with a generation bump at reuse.
pub const BUILTIN_ARENA_REMOVE: u32 = 100;
/// `arena_at(a: mut arena[t], h: int) -> t` — the element's whole word span behind a live handle,
/// each `Ref` element word answering as one retained count; a dangling handle traps
/// deterministically.
pub const BUILTIN_ARENA_AT: u32 = 101;
/// `round(x: float) -> float` — the nearest integer, the half away from zero, as a float.
pub const BUILTIN_ROUND: u32 = 102;
/// `trunc(x: float) -> float` — the integer-valued float (the fraction discarded).
pub const BUILTIN_TRUNC: u32 = 103;
/// `ln(x: float) -> float` — the natural logarithm (`ln(0.0)` answers negative infinity, a negative
/// operand NaN).
pub const BUILTIN_LN: u32 = 104;
/// `exp(x: float) -> float` — the natural exponential.
pub const BUILTIN_EXP: u32 = 105;
/// `tan(x: float) -> float`.
pub const BUILTIN_TAN: u32 = 106;
/// `timeout(nanos: int, thunk: fn -> t) -> t` — the timer capability's race: the callable runs as
/// the calling fiber's racer while the caller parks on the deadline, the first to finish winning
/// (the two-word platform span delivered at the parked call site: the racer's one answer word under
/// the ok discriminant, the `timed_out` class tag with the inert unit word on expiry, so the call's
/// `t | timed_out` union handles the deadline through the ordinary error machinery). Intercepted at
/// `CALL` sites like the channel natives; the body is the never-run placeholder.
pub const BUILTIN_TIMEOUT: u32 = 107;
/// `chan_send_deadline(ch, nanos, x)`: the bounded channel's deadline send, the loser the io
/// taxonomy's own `timed_out` member.
pub const BUILTIN_CHAN_SEND_DEADLINE: u32 = 108;
/// `chan_recv_deadline(ch, nanos)`: the bounded channel's deadline recv, the loser the same member.
pub const BUILTIN_CHAN_RECV_DEADLINE: u32 = 109;
/// `list_contains (xs: list, x: element words) -> bool` — the list membership read, no element
/// handed out, variadic at the element span. The member tier's `list[t].contains` routes here; the
/// probe compares against every element through the structural content walk (`list_eq`'s judge).
pub const BUILTIN_LIST_CONTAINS: u32 = 110;
/// `str_char(c: char) -> string`: the scalar-to-text conversion, the UTF-8 encoding of the code
/// point (the interpolation hole and the `show` impl stage a char through it, the same seat
/// `str_int` gives the integer width).
pub const BUILTIN_STR_CHAR: u32 = 111;
/// `box_new(x: element words) -> box[t]` — the owning container's construction seam: one heap
/// object holding one value's whole word span inline, one owned count per `Ref` word. The value
/// stages variadic over its whole span; a deinit-carrying value stages the hook fact's stamp
/// after it (the `$deinit` index, then the stamp tag), the dispatcher minting the fact the
/// container's death fires.
pub const BUILTIN_BOX_NEW: u32 = 112;
/// `box_get(b: box[t]) -> t` — the copy-out read: the held value's whole word span handed out
/// under one fresh count per `Ref` word, the container keeping its own.
pub const BUILTIN_BOX_GET: u32 = 113;
/// `box_set(b: mut box[t], x: element words) -> box` — the store: the held words' `Ref`
/// counts release, the incoming span stores under its own counts, and a shared-count receiver
/// copies before the store. A deinit-carrying incoming value stages the hook fact's stamp after
/// its span; the replaced value's fact fires through the store's fire queue, and a claimed
/// container refuses the shared-count copy (a claimed value cannot duplicate). The member tier's
/// `box[t].set` routes here, the answer the receiver's post-mutation word under one count the call
/// site re-stores through the receiver's window.
pub const BUILTIN_BOX_SET: u32 = 114;
/// `sort_by`'s builtin slot, appended after the core run: the
/// comparator-taking sort riding the same stable merge sort body, the
/// callable word staged from the call site's own argument.
pub const BUILTIN_SORT_BY: u32 = 115;
/// The ord-routed generic `min[t: ord] (a, b: t) -> t`.
pub const BUILTIN_MIN: u32 = 116;
/// `box_take(b: box[t]) -> t` — the consuming take: the held value's whole word span moves out.
/// At a unique count the container's own edge counts become the answer's (the emptied container
/// frees at the caller's dying share); at a shared one the value copies out under fresh counts and
/// every holder keeps the container — the value door. The member tier's `box[t].unbox` routes
/// here, the call site specializing to `box_get` whenever the receiver's word survives the call.
pub const BUILTIN_BOX_TAKE: u32 = 117;
/// `box_eq(a, b: box) -> bool` — the owning container's structural content compare: the held
/// spans compared word for word through the walk `list_eq` serves, every nested reference pair
/// descending the same way. The `==`/`!=` chain over box operands dispatches here — the string's
/// EqStr uop reads string objects alone, so the one Ref word's shape needs its own body.
pub const BUILTIN_BOX_EQ: u32 = 118;
/// `arena_ref(a: arena[t], h: int) -> ref[t]` — the checked reference a live handle stands for: the
/// same slot check `arena_at` runs, remembering the arena object's identity mint beside the
/// element's slot path instead of copying the element. The answer is the reference's two plain
/// scalar slots.
pub const BUILTIN_ARENA_REF: u32 = 119;
/// `ref_deref(r: ref[t]) -> t` — the checked read of the element a reference names: resolve the
/// arena id, test the object's kind and its identity mint, then the slot's remembered generation,
/// answering the element's whole word span through the borrowed answer class (no count moved).
pub const BUILTIN_REF_DEREF: u32 = 120;
/// `box_read(b: box[t]) -> t` — the borrowed read over a claimed held value: the held span's
/// words answer with no count moved and no claim registered, the value's hook fact staying
/// anchored in the container (its own death fires the hook). The member tier's `box[t].get`
/// reroutes here whenever the held type carries a deinit claim, where the copy-out read would
/// hand a claimed value's words out with no claim to carry.
pub const BUILTIN_BOX_READ: u32 = 121;
/// `to_float(n: int) -> float` — the int width's float read: the f64 word the conversion itself
/// picks (the nearest double; magnitudes past 2^53 lose their low bits, the semantics of the
/// i64-to-f64 conversion), never failing.
pub const BUILTIN_TO_FLOAT: u32 = 122;
/// `to_int(x: float) -> int | none` — the float width's int read: the value truncated toward
/// zero under the ok discriminant, none for NaN and for magnitudes at or past the 2^63 edge
/// (the checked-read convention, no trapping twin).
pub const BUILTIN_TO_INT: u32 = 123;
/// `list_count(xs: list[t], f: fn(t) -> bool) -> int` — the list combinator's counting twin: the
/// predicate walk without the filtered answer list, one word per accepted element, total and
/// pure.
pub const BUILTIN_LIST_COUNT: u32 = 124;
/// `map_count(m: map[k, v], f: fn(k, v) -> bool) -> int` — the map row walk's counting twin:
/// each row's key and value span through the predicate, the accepted row count the one-word
/// answer, total and pure.
pub const BUILTIN_MAP_COUNT: u32 = 125;
/// `cell_eq(a, b: cell) -> bool` — the shared cell's identity compare: the two reference words
/// naming the same heap object answer true, two distinct objects false, the held values never
/// read. The `==`/`!=` chain over cell operands dispatches here — the equality decision's
/// identity carve-out (a mutable cell compares by identity, never by its held value).
pub const BUILTIN_CELL_EQ: u32 = 126;
/// `list_push_unique(xs: list, x: value) -> list` — the construction append's static door: the
/// receiver is the newborn list the constructing frame uniquely owns, so the append lands in
/// place and the answer is the receiver's own word with no count move — the call site's own
/// claim persisting. No ambient spelling declares it, so no source call resolves it by name;
/// the list literal's construction push synthesizes the pool FuncRef.
pub const BUILTIN_LIST_PUSH_UNIQUE: u32 = 127;
/// `starts_with(haystack, prefix: string) -> bool` — the byte-prefix fact: whether the text
/// opens with the prefix, the empty prefix always.
pub const BUILTIN_STR_STARTS_WITH: u32 = 128;
/// `ends_with(haystack, suffix: string) -> bool` — the byte-suffix fact: whether the text closes
/// with the suffix, the empty suffix always.
pub const BUILTIN_STR_ENDS_WITH: u32 = 129;
/// `byte_len(s: string) -> int` — the stored byte count, O(1) off the object's length word (the
/// char-count read's byte-tier twin).
pub const BUILTIN_STR_BYTE_LEN: u32 = 130;
/// `char_utf8_len(c: char) -> int` — the scalar's UTF-8 width in bytes, 1..4.
pub const BUILTIN_CHAR_UTF8_LEN: u32 = 131;
/// The string walk's one step: `str_char_step(s, offset: int) -> (char, int)` — the char starting
/// at the byte offset and the offset just past it. The blessed for-walk's staging reads the
/// stored UTF-8 bytes directly, never a char-indexed position; the offset an internal lowering
/// fact, so no ambient declaration spells it.
pub const BUILTIN_STR_CHAR_STEP: u32 = 132;
/// `bytes_concat(a, b: bytes) -> bytes` — the two payloads joined into one fresh counted block:
/// both operands borrow shared, the answer's block one allocation holding the receiver's bytes
/// ahead of the argument's. The bytes type's `concat` member lowers here, the byte-string
/// twin of the string face's own `concat` seam.
pub const BUILTIN_BYTES_CONCAT: u32 = 133;
/// `chan_close(ch: chan[t]) -> ()` — the channel's terminal fact: recv drains then answers
/// `none`, parked receivers wake with an element or `none`, send refuses. Intercepted; the body
/// never runs from a `CALL` site.
pub const BUILTIN_CHAN_CLOSE: u32 = 134;
/// `chan_closed(ch: chan[t]) -> bool` — whether `chan_close` landed on the channel.
pub const BUILTIN_CHAN_CLOSED: u32 = 135;
/// `bytes_index_of(haystack, needle: bytes) -> int | none` — the checked search: the first
/// occurrence's byte index under the ok discriminant (the payload's own indexing, so the answer
/// composes with `byte_at`), a miss the `none` member, the empty needle index 0. The bytes type's
/// `index_of` member lowers here, the byte-index twin of the string face's checked search.
pub const BUILTIN_BYTES_INDEX_OF: u32 = 136;
/// `bytes_find(haystack, needle: bytes, from: int) -> int | none` — the windowed checked search:
/// the first occurrence at or after the `from` byte, a from outside the payload's range answering
/// `none` (the checked-API convention: never a clamp and never a trap), the empty needle sitting
/// at `from` itself. The bytes type's `find` member lowers here, the search family's progressive
/// scan.
pub const BUILTIN_BYTES_FIND: u32 = 137;
/// `bytes_join(parts: list[bytes]) -> bytes` — the multi-chunk join: the parts' payloads laid end
/// to end into one fresh counted block, the empty list the empty block, one part a fresh copy of
/// its own bytes (the value semantics never aliasing the part). The exact size reads first, so the
/// answer's buffer allocates once and every byte copies once — the byte cursor's chunk accumulator,
/// where a per-part `concat` copies the whole grown prefix per part.
pub const BUILTIN_BYTES_JOIN: u32 = 138;
/// The builtin table's length: one entry past the highest reserved index.
pub const BUILTIN_TABLE_LEN: u32 = BUILTIN_BYTES_JOIN + 1;

// The comptime reflection module's rows.

/// `fields(t: tag) -> list[field record]`: one record per declared field (or enum case) of the
/// reflected type.
pub const COMPTIME_FIELDS: u32 = 0;
/// `type_name(t: tag) -> string`.
pub const COMPTIME_TYPE_NAME: u32 = 1;

// The platform world-call ABI: the fixed, densely indexed op run.
pub const OP_PRINTLN: u32 = 0;
pub const OP_PRINT: u32 = 1;
pub const OP_READ_FILE: u32 = 2;
pub const OP_WRITE_FILE: u32 = 3;
pub const OP_FILE_EXISTS: u32 = 4;
pub const OP_FS_LIST: u32 = 5;
pub const OP_FILE_SIZE: u32 = 6;
pub const OP_NET_CONNECT: u32 = 7;
pub const OP_NET_SEND: u32 = 8;
pub const OP_NET_RECV: u32 = 9;
pub const OP_NET_CLOSE: u32 = 10;
pub const OP_HTTP_GET: u32 = 11;
pub const OP_OPEN_FILE: u32 = 12;
pub const OP_READ_RAW: u32 = 13;
pub const OP_CLOSE_RAW: u32 = 14;
pub const OP_TIME: u32 = 15;
pub const OP_HTTPS_GET: u32 = 16;
pub const OP_READ_LINE: u32 = 17;
pub const OP_EPRINTLN: u32 = 18;
pub const OP_EPRINT: u32 = 19;
pub const OP_ARGS: u32 = 20;
pub const OP_ENV: u32 = 21;
pub const OP_PROC_RUN: u32 = 22;
pub const OP_EXIT: u32 = 23;
pub const OP_MONO: u32 = 24;
pub const OP_SLEEP: u32 = 25;
pub const OP_NET_LISTEN: u32 = 26;
pub const OP_NET_ACCEPT: u32 = 27;
pub const OP_NET_LISTENER_CLOSE: u32 = 28;
pub const OP_PROC_SPAWN: u32 = 29;
pub const OP_PROC_WRITE: u32 = 30;
pub const OP_PROC_READ: u32 = 31;
pub const OP_PROC_WAIT: u32 = 32;
pub const OP_PROC_CLOSE: u32 = 33;
pub const OP_PROC_CLOSE_IN: u32 = 34;
pub const OP_PROC_READ_ERR: u32 = 35;
pub const OP_PROC_TRY_WAIT: u32 = 36;
pub const OP_NET_LOCAL_ADDR: u32 = 37;
pub const OP_NET_ACCEPT_TLS: u32 = 38;
pub const OP_MKDIR: u32 = 39;
pub const OP_REMOVE: u32 = 40;
pub const OP_UTC_OFFSET: u32 = 41;
/// `net_send_raw(conn: int, data: bytes) -> () | net_err` — the binary
/// send, the payload the bytes as they stand.
pub const OP_NET_SEND_RAW: u32 = 42;
/// `net_recv_raw(conn: int, max_bytes: int) -> bytes | net_err` — the
/// binary read, one read of at most `max_bytes` bytes.
pub const OP_NET_RECV_RAW: u32 = 43;
/// `open_write(path: string) -> file_handle | io_err` — the write-mode
/// open (create or truncate) over the handle face's own table.
pub const OP_OPEN_WRITE: u32 = 44;
/// `write_raw(fd: int, data: bytes) -> () | io_err` — the write drain,
/// the bytes whole at the handle's position.
pub const OP_WRITE_RAW: u32 = 45;
/// `flush_raw(fd: int) -> () | io_err` — the writer's buffer seam.
pub const OP_FLUSH_RAW: u32 = 46;
/// `seek_raw(fd: int, pos: int) -> int | io_err` — the absolute seek,
/// answering the new offset.
pub const OP_SEEK_RAW: u32 = 47;
/// `net_recv_deadline(conn, nanos, max_bytes) -> string | net_err |
/// utf8_err` — the string read under a source-supplied bound, the
/// expiry the net taxonomy's own timeout class.
pub const OP_NET_RECV_DEADLINE: u32 = 48;
/// `net_send_deadline(conn, nanos, data) -> () | net_err` — the send
/// drain under a source-supplied bound.
pub const OP_NET_SEND_DEADLINE: u32 = 49;
/// `net_recv_raw_deadline(conn, nanos, max_bytes) -> bytes | net_err` —
/// the binary read's deadline twin.
pub const OP_NET_RECV_RAW_DEADLINE: u32 = 50;
/// `net_send_raw_deadline(conn, nanos, data) -> () | net_err` — the
/// binary send's deadline twin.
pub const OP_NET_SEND_RAW_DEADLINE: u32 = 51;
/// `net_accept_deadline(lid, nanos) -> net_handle | net_err` — the
/// accept under a source-supplied bound.
pub const OP_NET_ACCEPT_DEADLINE: u32 = 52;

/// `fs_sep() -> string` — the host's path separator, the one platform
/// fact the ds-source path face composes over.
pub const OP_FS_SEP: u32 = 53;

/// `fs_is_dir(path) -> bool | io_err` — the directory probe, the
/// existence check's twin.
pub const OP_FS_IS_DIR: u32 = 54;

/// `fs_rename(from, to) -> () | io_err` — the entry's rename (move).
pub const OP_FS_RENAME: u32 = 55;

/// `fs_cwd() -> string | io_err` — the process's working directory.
pub const OP_FS_CWD: u32 = 56;

/// The platform world-call ABI's width: the fixed op table's length.
pub const OP_COUNT: u32 = 57;
