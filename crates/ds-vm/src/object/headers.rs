//! The object payloads: one body type per object kind.

use super::*;

/// A capturing lambda's closure object: the header word is the
/// body's FuncRef, then the capture block inline. The object owns the
/// moved-in capture words' counts (affine words move at construction,
/// copyable words copy), so a unique death drops one count per `Ref`
/// capture — the same retain contract a list carries over its elements.
#[derive(Debug)]
pub(super) struct Closure {
    /// The header word: the body's FuncRef, resolved through the two-slot
    /// module table at call time.
    pub(super) func: FuncRef,
    /// The capture block: the moved-in binding words.
    pub(super) captures: Vec<Value>,
    /// The captured deinit-carrying values' hook facts: code identity
    /// beside the capture block, one fact per captured claim in capture
    /// order, no count and no ledger row. The closure's death cascade
    /// fires every fact, its held edge counts releasing after the last
    /// hook returns; each fact's window stages its claim's own words
    /// inside the capture block. Empty for a closure whose captures
    /// carry no claim.
    pub(super) hooks: Vec<ChanHook>,
}

/// A string object's live payload: the text plus the char-boundary map
/// the char-indexed queries (`substring`, `char_at`, the string `len`)
/// build on their first access, and the content hash a map probe filters
/// on. Re-deriving char boundaries costs O(string length) per call, so one
/// map per object serves every later access; interned strings share one
/// object, hence one map and one hash.
#[derive(Debug)]
pub(super) struct Str {
    pub(super) text: Box<str>,
    /// `None` until the first char-indexed query, which records the char
    /// count and (a range query) the boundary offsets.
    pub(super) chars: Option<CharIndex>,
    /// `None` until the first map probe or store hashes the content, which
    /// then answers every later one: the text never changes after
    /// allocation, so the cache cannot go stale. A cell because a probe
    /// holds the store shared.
    pub(super) hash: Cell<Option<u32>>,
}

/// Char-boundary metadata: answers the char count, and maps a char
/// position to its byte offset in O(1) once a range query built the
/// boundary table.
#[derive(Debug)]
pub(super) enum CharIndex {
    /// Pure ASCII: char index == byte index and the char count is the
    /// byte length, so nothing is stored.
    Ascii,
    /// Multi-byte text, where byte offsets diverge from char indexes:
    /// the char count, plus the byte offset of every char boundary
    /// through the end (count + 1 entries, the last at the byte length)
    /// once a range query built it. A count query allocates nothing.
    Utf8 {
        count: usize,
        offsets: Option<Box<[u32]>>,
    },
}

/// One heap object payload: the block body behind a live table id. One
/// payload type serves every kind, so every block shares one layout —
/// one payload offset, one class in ds-rt's reuse pool, one death hook
/// (the payload's own drop glue through [`drop_deinit`]).
#[derive(Debug)]
pub(super) enum Object {
    /// A string: the text plus its lazily built char-boundary map.
    Str(Str),
    /// A bytes value: the immutable byte string, `string`'s shape over
    /// raw bytes — one counted block behind one `Ref` word carrying the
    /// whole payload, never a produced arena temporary. Owns no `Ref`
    /// words, so its death is the plain dec.
    Bytes(Box<[u8]>),
    /// A closure object: one heap object behind one `Ref` word —
    /// the value a capturing lambda's slot holds.
    Closure(Closure),
    /// A list: one heap object — len, capacity, and the element words
    /// inline in a single block payload, at a per-list element stride
    /// (one `Value` word per element word, a multi-word element stored as
    /// its whole inline span). The one in-place mutation is the append
    /// behind list literals ([`Objects::push_list`], the
    /// compiler-disciplined construction append over a freshly built
    /// list); every other mutation stays reserved for the exclusive
    /// windows, and growth is the backing buffer's amortized doubling.
    List(ListData),
    /// A map: one heap object behind one `Ref` word, the list object's
    /// conventions over key-value pairs. The internal shape is an
    /// association vector scanned front to back — the interim the
    /// builder-call construction story needs (no map literal yet), with
    /// no ordering promise and no iteration surface. Key matching:
    /// string keys compare by content (two equal-content string objects
    /// are one key), every other word by identity — so scalar and
    /// reference keys never collide across kinds. Each row carries a
    /// filter hash behind a row index ([`MapData`]) so a probe reads a few
    /// dense index words and loads a candidate key's payload only on a
    /// filter hit.
    Map(MapData),
    /// A bounded channel: one heap object behind one `Ref` word on the creating fiber's store (its
    /// one owning heap), whose payload is the FIFO buffer plus the scheduler's waiter queues. The
    /// buffered payload words own one edge count each exactly like list elements (a foreign
    /// element's inc posts through the pending queue); a parked sender's staged payload owns none
    /// (the parked frame keeps its own count, the parked-send discipline the net send wait set), so
    /// the death cascade decs the buffer alone.
    Chan(ChanData),
    /// The read-side aliasing container: one heap object behind one
    /// `Ref` word on the owning fiber's store, the slot array with its
    /// per-slot generation counters the whole payload. Live element
    /// words own one edge count each exactly like list elements (a
    /// foreign element's inc posts through the pending queue), released
    /// at the remove or by the death cascade.
    Arena(ArenaData),
    /// The owning container (`box[t]`): one heap object behind one
    /// `Ref` word, the held value's whole word span inline. One owned
    /// count per `Ref` word, exactly a list's edge contract; the store
    /// replaces the span in place, releasing the held words' counts,
    /// and the death cascade decs the held words whole.
    Cell(CellData),
}

impl Object {
    /// The payload words this object charges the store's materialized-word
    /// count: one per `Value` the payload holds (a list's elements, a
    /// map's keys and values, a closure's and a channel's spans, a cell's
    /// held span) and a string's or a bytes payload's bytes at one word
    /// per [`Value`], rounded up. An arena charges per inserted element,
    /// so the container itself charges nothing.
    pub(super) fn counted_words(&self) -> u64 {
        let words = |len: usize| u64::try_from(len).unwrap_or(u64::MAX);
        let bytes = |len: usize| words(len.div_ceil(size_of::<Value>()));
        match self {
            Object::Str(data) => bytes(data.text.len()),
            Object::Bytes(payload) => bytes(payload.len()),
            Object::Closure(closure) => words(closure.captures.len()),
            Object::List(data) => words(data.elems.len()),
            Object::Map(data) => words(data.keys.len() + data.values.len()),
            Object::Chan(data) => words(data.elems.len()),
            Object::Arena(_) => 0,
            Object::Cell(data) => words(data.words.len()),
        }
    }
}

/// Whether `words` holds at least one `Ref` word: the list payloads' one
/// derivation of the fact, spent once per general birth and once per
/// staged store span.
pub(crate) fn span_holds_ref(words: &[Value]) -> bool {
    words.iter().any(|word| matches!(word, Value::Ref(_)))
}
