//! Map payloads: key-class hashes, the row index, and probe resolution.

use super::*;

impl MapData {
    /// Records the row just pushed into `keys`, extending the index to
    /// the next power of two when the load factor would pass one half.
    pub(super) fn index_push(&mut self) {
        let rows = self.keys.len();
        let capacity = if self.slots.len() >= rows * 2 {
            self.slots.len()
        } else {
            (rows * 2).next_power_of_two().max(8)
        };
        if capacity != self.slots.len() {
            self.slots.clear();
            self.slots.resize(capacity, ROW_NONE);
            // a rebuilt index re-places every row, the new one included
            for row in 0..self.hashes.len() {
                let hash = self.hashes[row];
                self.place(row, hash);
            }
            return;
        }
        self.place(rows - 1, self.hashes[rows - 1]);
    }

    /// Claims the first free slot at or past the hash of row `row`.
    pub(super) fn place(&mut self, row: usize, hash: u32) {
        let row = u32::try_from(row).expect("a map row fits the index word");
        let mask = self.slots.len() - 1;
        let mut at = hash as usize & mask;
        while self.slots[at] != ROW_NONE {
            at = (at + 1) & mask;
        }
        self.slots[at] = row;
    }

    /// Re-places every row after a removal shifted the row numbers: the
    /// index is positional, so the cleared rebuild is the removal's own
    /// bookkeeping. The capacity rule stays satisfied (rows only
    /// shrank), so the capacity is kept as is.
    pub(super) fn index_rebuild(&mut self) {
        self.slots.fill(ROW_NONE);
        for row in 0..self.keys.len() {
            self.place(row, self.hashes[row]);
        }
    }
}

/// FNV-1a over `bytes`, continuing `state` (one round per byte).
#[inline]
pub(super) const fn fnv_step(mut state: u32, bytes: &[u8]) -> u32 {
    let mut at = 0;
    while at < bytes.len() {
        state ^= bytes[at] as u32;
        state = state.wrapping_mul(0x0100_0193);
        at += 1;
    }
    state
}

/// A key class's FNV seed: the offset basis folded once with the class
/// byte, so the classes stay apart without a round over that byte.
pub(super) const fn class_seed(class: u8) -> u32 {
    (0x811c_9dc5 ^ class as u32).wrapping_mul(0x0100_0193)
}

/// Key equality classes, one seed each: a text hash, an identity hash, and
/// a scalar hash over the same bytes stay distinguishable.
pub(super) const SEED_TEXT: u32 = class_seed(b't');

pub(super) const SEED_REF: u32 = class_seed(b'r');

pub(super) const SEED_SCALAR: u32 = class_seed(b's');

/// The float scalar class: a float key never equals an int key, so the two
/// kinds never share a hash.
pub(super) const SEED_SCALAR_F64: u32 = class_seed(b'd');

/// The hash of a string key: its content, the text equality class.
pub(super) fn text_hash(text: &str) -> u32 {
    fnv_step(SEED_TEXT, text.as_bytes())
}

/// The hash of an identity key: the reference word's own bits, one word.
pub(super) fn ref_hash(word: RefId) -> u32 {
    let (fiber, id) = (word.fiber().0.to_le_bytes(), word.id().to_le_bytes());
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&fiber);
    bytes[4..].copy_from_slice(&id);
    fnv_step(SEED_REF, &bytes)
}

/// The one word-equality judge the structural `==` family rides:
/// floats compare bit-structurally (reflexive, total, `+0.0` and `-0.0`
/// distinct), every other word by its derived equality. Collection
/// content equality and map key matching answer through this judge, the
/// same one the scalar `==`/`in` chain serves.
pub(super) fn word_eq(a: Value, b: Value) -> bool {
    match (a, b) {
        (Value::F64(x), Value::F64(y)) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

/// The hash of a scalar key: bits that respect word equality — the float
/// word hashes its own bits, so word-equal (bit-structural) floats hash
/// equal and the filter never rejects an equal pair, while `+0.0` and
/// `-0.0` hash apart as the distinct keys they are (every other scalar
/// kind is bits-equal exactly when word-equal; a NaN key matches itself
/// alone, so its payload hashing with the bits is free).
pub(super) fn scalar_hash(word: Value) -> u32 {
    // every scalar word is one 8-byte payload, so the class seed alone
    // carries the kind distinction
    let (payload, seed) = match word {
        Value::I64(n) => (n.to_le_bytes(), SEED_SCALAR),
        Value::F64(x) => (x.to_bits().to_le_bytes(), SEED_SCALAR_F64),
        Value::Bool(b) => (i64::from(b).to_le_bytes(), SEED_SCALAR),
        Value::Tag(t) => (u64::from(t).to_le_bytes(), SEED_SCALAR),
        Value::Arena(h) => (h.raw().to_le_bytes(), SEED_SCALAR),
        Value::Fn(f) => {
            let (module, func) = (f.module().to_le_bytes(), f.func().to_le_bytes());
            let mut bytes = [0; 8];
            bytes[..4].copy_from_slice(&module);
            bytes[4..].copy_from_slice(&func);
            (bytes, SEED_SCALAR)
        },
        // the probe resolution routes a Ref to the text or identity class
        // first; hashing its bits keeps this total for the dead case
        Value::Ref(r) => {
            let (fiber, id) = (r.fiber().0.to_le_bytes(), r.id().to_le_bytes());
            let mut bytes = [0; 8];
            bytes[..4].copy_from_slice(&fiber);
            bytes[4..].copy_from_slice(&id);
            (bytes, SEED_SCALAR)
        },
    };
    fnv_step(seed, &payload)
}

/// A map probe resolved once per lookup or store — the payload-local
/// form the row scan compares against. The probe word's payload is read
/// exactly here (a local word through this store, a foreign word through
/// the router's pre-resolution), so the per-candidate loop never walks
/// the probe's descriptor chain again; the classes mirror the key
/// equality rules exactly.
pub(super) enum ProbeKey<'a> {
    /// A string probe: content equality, the text borrowed from its
    /// object (local) or the router's copy (foreign).
    Text { hash: u32, text: &'a str },
    /// A non-string reference probe: identity equality.
    Identity { hash: u32, word: RefId },
    /// A probe carrying no reference: word equality.
    Scalar { hash: u32, word: Value },
}

impl ProbeKey<'_> {
    /// The row filter hash: equal keys hash equal in every class, so a
    /// mismatch is a certain reject.
    pub(super) fn hash(&self) -> u32 {
        match *self {
            Self::Text { hash, .. } | Self::Identity { hash, .. } | Self::Scalar { hash, .. } => {
                hash
            },
        }
    }
}

impl Objects {
    /// Allocates a fresh empty map object, owned by the caller.
    pub fn alloc_map(&mut self) -> u32 {
        self.alloc(Object::Map(MapData::default()))
    }

    /// Whether map object `obj` carries any hook fact, on either side:
    /// the deep-copy doors' refusal predicate (a claimed map cannot
    /// duplicate — a copy would carry the fact beside the source's own,
    /// one value's death firing twice).
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live map object.
    pub fn map_claimed(&self, obj: u32) -> Result<bool, Trap> {
        match self.payload_of(obj) {
            Some(Object::Map(data)) => Ok(data
                .hooks
                .iter()
                .chain(data.key_hooks.iter())
                .any(Option::is_some)),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Resolves a probe word once per lookup or store, payload-locally:
    /// a local word resolves through this store, a foreign word through
    /// the router's pre-resolution (content and hash carried off the
    /// probe's own heap), a scalar word needs no payload at all. The scan
    /// then never re-reads the probe's payload per candidate.
    pub(super) fn resolve_probe<'a>(
        &'a self,
        key: Value,
        res: &'a ResolvedKey<'a>,
    ) -> ProbeKey<'a> {
        match res {
            ResolvedKey::Text { text, hash } => ProbeKey::Text { hash: *hash, text },
            ResolvedKey::Opaque => match key {
                // the router builds Opaque only from a reference word
                Value::Ref(word) => ProbeKey::Identity {
                    hash: ref_hash(word),
                    word,
                },
                scalar => ProbeKey::Scalar {
                    hash: scalar_hash(scalar),
                    word: scalar,
                },
            },
            ResolvedKey::Word => match key {
                Value::Ref(word) => match self.payload_of(word.id()) {
                    Some(Object::Str(s)) => ProbeKey::Text {
                        hash: s.content_hash(),
                        text: &s.text,
                    },
                    _ => ProbeKey::Identity {
                        hash: ref_hash(word),
                        word,
                    },
                },
                scalar => ProbeKey::Scalar {
                    hash: scalar_hash(scalar),
                    word: scalar,
                },
            },
        }
    }

    /// Whether one stored key word equals the probe — the exact check a
    /// hash hit runs; the classes mirror the key equality rules with no
    /// probe payload read (the resolution already did it).
    pub(super) fn stored_key_matches(&self, stored: Value, probe: &ProbeKey<'_>) -> bool {
        match probe {
            ProbeKey::Text { text, .. } => match stored {
                // the probe names a string: only a stored string key can
                // equal it (mixed kinds never match), by content
                Value::Ref(a) => matches!(
                    self.payload_of(a.id()),
                    Some(Object::Str(s)) if &*s.text == *text
                ),
                _ => false,
            },
            ProbeKey::Identity { word, .. } => match stored {
                // the probe names no string, and a stored string key is a
                // different object by construction, so the word compare
                // answers without reading the candidate's payload
                Value::Ref(a) => a == *word,
                _ => false,
            },
            ProbeKey::Scalar { word, .. } => word_eq(stored, *word),
        }
    }

    /// The row whose key equals the probe, if present: the index narrows
    /// the candidates to the rows sharing the probe's filter hash, so a miss
    /// reads a few dense index words and the exact check runs on the hash
    /// hits alone.
    pub(super) fn map_row_at(&self, data: &MapData, probe: &ProbeKey<'_>) -> Option<usize> {
        if data.slots.is_empty() {
            return None;
        }
        let hash = probe.hash();
        let mask = data.slots.len() - 1;
        let mut at = hash as usize & mask;
        while data.slots[at] != ROW_NONE {
            let row = data.slots[at] as usize;
            if data.hashes[row] == hash && self.stored_key_matches(data.keys[row], probe) {
                return Some(row);
            }
            at = (at + 1) & mask;
        }
        None
    }

    /// Stores one key and its value span into a map object in place: the
    /// `map_set` native and the copy-before-write door's target (the
    /// receiver at a unique count, its fresh copy at a shared one). The
    /// value is the value type's whole inline word span — one word for a
    /// scalar, a tag-plus-region span for a union value — and the first
    /// store onto an empty map fixes the value stride every later store
    /// must repeat. Every stored `Ref` word is acquired for the map
    /// before it enters a row, fresh or overwriting, so the caller's own
    /// count stays the caller's and a later death drops exactly what was
    /// stored. A content-equal key overwrites: the old value span's
    /// counts drop, and a fact-free row keeps its original key word (the
    /// map already owns that count; the caller keeps its own probe word)
    /// while a row whose key side carries a fact swaps in the incoming
    /// key (the displaced key dies with its fire), so the row index keeps
    /// its entry either way. A fresh row's key must be a scalar or a word
    /// of the map's own heap: the content probe reads a stored key's
    /// payload on this store and ids are per-store, so a row under a
    /// foreign word would answer no content probe from any heap — the
    /// store refuses the insert before any count moves, while a
    /// content-equal foreign probe overwriting an existing row stays
    /// legal (the foreign word never lands).
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no map object;
    /// [`Trap::ElementStride`] when the staged span's width disagrees
    /// with the non-empty map's value stride; [`Trap::ForeignMapKey`]
    /// when a fresh row's key word is foreign to this store.
    pub fn set_map(
        &mut self,
        obj: u32,
        key: Value,
        res: &ResolvedKey<'_>,
        value: &[Value],
    ) -> Result<(), Trap> {
        self.set_map_hooked(obj, key, res, value, None, None)
    }

    /// [`Objects::set_map`] with the incoming sides' optional hook facts:
    /// a replaced side's fact fires once (the capture-store contract's
    /// container twin — fire-before-release, the displaced words' counts
    /// held for the drain), the incoming fact arms that side's row.
    ///
    /// # Errors
    ///
    /// [`Objects::set_map`]'s.
    pub(crate) fn set_map_hooked(
        &mut self,
        obj: u32,
        key: Value,
        res: &ResolvedKey<'_>,
        value: &[Value],
        key_hook: Option<ChanHook>,
        hook: Option<ChanHook>,
    ) -> Result<(), Trap> {
        let header = match self.table.get(obj as usize) {
            Some(Slot::Live(header))
                if matches!(self.heap.payload::<Object>(*header), Object::Map(_)) =>
            {
                *header
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        // one probe resolution serves the scan and the fresh row's hash;
        // the borrow ends before the mutation window opens. The displaced
        // row's key fact decides whether the row can keep its key word.
        let (found, hash, stride, key_claimed) = match self.payload_of(obj) {
            Some(Object::Map(data)) => {
                let probe = self.resolve_probe(key, res);
                let found = self.map_row_at(data, &probe);
                let key_claimed =
                    found.is_some_and(|row| data.key_hooks.get(row).is_some_and(Option::is_some));
                (found, probe.hash(), data.vstride, key_claimed)
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        if stride != 0 && stride != value.len() {
            return Err(Trap::ElementStride {
                obj,
                stride,
                given: value.len(),
            });
        }
        if let Some(at) = found {
            // the row's key word swaps when the key side carries a fact on
            // either end: the displaced key dies with its fire, so the row
            // cannot keep naming it
            let swap_key = key_hook.is_some() || key_claimed;
            // the store acquires for the map first, whatever it replaces:
            // a word arriving with its caller's count must not ride that
            // count into the row (a dying caller would free it)
            for word in value {
                if let Value::Ref(word) = *word {
                    self.acquire_stored(word);
                }
            }
            if swap_key && let Value::Ref(word) = key {
                self.acquire_stored(word);
            }
            // only the replaced words' `Ref` words outlive the payload
            // borrow: the incoming span overwrites the rest in place. A
            // displaced side with a fact takes its own span whole (its
            // words stay live for the fire, the held counts releasing
            // after the hook returns), so that side's `Ref` words skip the
            // plain release entirely; a fact-free side releases as before.
            // Each incoming fact arms its own row
            let (key_fire, displaced_key, fire, replaced) =
                match self.heap.payload_mut::<Object>(header) {
                    Object::Map(data) => {
                        let start = at * data.vstride;
                        let stop = start + value.len();
                        let key_fact = data.key_hooks.get_mut(at).and_then(std::mem::take);
                        let fact = data.hooks.get_mut(at).and_then(std::mem::take);
                        let displaced_key = data.keys[at];
                        if swap_key {
                            data.keys[at] = key;
                        }
                        let mut replaced = Vec::new();
                        for word in &data.values[start..stop] {
                            if let Value::Ref(word) = *word {
                                replaced.push(word);
                            }
                        }
                        let fire =
                            fact.map(|displaced| (displaced, data.values[start..stop].to_vec()));
                        data.values[start..stop].copy_from_slice(value);
                        Self::arm_row(&mut data.hooks, data.keys.len(), at, hook);
                        Self::arm_row(&mut data.key_hooks, data.keys.len(), at, key_hook);
                        (key_fact, displaced_key, fire, replaced)
                    },
                    _ => return Err(Trap::UnknownObject { obj }),
                };
            match key_fire {
                Some(displaced) => self.queue_element_fire(displaced, &[displaced_key]),
                // the row took the incoming key word, so the displaced
                // key's count releases plainly; a fact-free replace keeps
                // the stored word and releases nothing
                None if swap_key => {
                    if let Value::Ref(word) = displaced_key {
                        self.release_stored(word);
                    }
                },
                None => {},
            }
            match fire {
                Some((displaced, span)) => self.queue_element_fire(displaced, &span),
                None => {
                    for word in replaced {
                        self.release_stored(word);
                    }
                },
            }
            return Ok(());
        }
        // the fresh row's key must resolve on this store: a foreign word
        // refuses here, before any count moves, so the map is untouched
        // (a content-equal foreign probe found above overwrites instead). The
        // test sits at the store, not the router: only the store knows its own
        // owner, so every direct caller of this seam is covered.
        if let Value::Ref(word) = key
            && word.fiber() != self.owner
        {
            return Err(Trap::ForeignMapKey { obj, key: word });
        }
        // the acquires happen before the store: a bogus reference word
        // leaves the map untouched
        if let Value::Ref(word) = key {
            self.acquire_stored(word);
        }
        for word in value {
            if let Value::Ref(word) = *word {
                self.acquire_stored(word);
            }
        }
        match self.heap.payload_mut::<Object>(header) {
            Object::Map(data) => {
                if data.keys.is_empty() {
                    data.vstride = value.len();
                }
                data.hashes.push(hash);
                data.keys.push(key);
                data.values.extend_from_slice(value);
                let count = data.keys.len();
                Self::arm_row(&mut data.hooks, count, count - 1, hook);
                Self::arm_row(&mut data.key_hooks, count, count - 1, key_hook);
                data.index_push();
            },
            _ => return Err(Trap::UnknownObject { obj }),
        }
        self.charge_span(value.len() + 1);
        Ok(())
    }

    /// The value span stored under `key` in map object `obj`, if present.
    /// The read is a lookup, not a hand-out: the map keeps every count it
    /// owns, so the caller that wants the value acquires its own.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no map object.
    pub fn map_at(
        &self,
        obj: u32,
        key: Value,
        res: &ResolvedKey<'_>,
    ) -> Result<Option<&[Value]>, Trap> {
        let Some(Object::Map(data)) = self.payload_of(obj) else {
            return Err(Trap::UnknownObject { obj });
        };
        // a rowless map has no candidate, so the probe needs no resolution
        if data.slots.is_empty() {
            return Ok(None);
        }
        let probe = self.resolve_probe(key, res);
        Ok(self.map_row_at(data, &probe).map(|at| {
            let at = at * data.vstride;
            &data.values[at..at + data.vstride]
        }))
    }

    /// The row count of map object `obj`.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no map object.
    pub fn map_len(&self, obj: u32) -> Result<usize, Trap> {
        match self.payload_of(obj) {
            Some(Object::Map(data)) => Ok(data.keys.len()),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// The key words of map object `obj`, in entry order — the ordered
    /// key face (`map_keys`), the value spans read back through
    /// [`Objects::map_at`]. A key side carrying a fact refuses the copy:
    /// the fresh key list would hold the claimed words with no row to
    /// fire them.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no map object;
    /// [`Trap::ClaimCopy`] when a key fact rides.
    pub fn map_keys(&self, obj: u32) -> Result<&[Value], Trap> {
        match self.payload_of(obj) {
            Some(Object::Map(data)) if data.key_hooks.iter().any(Option::is_some) => {
                Err(Trap::ClaimCopy { obj })
            },
            Some(Object::Map(data)) => Ok(&data.keys),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// [`Objects::map_keys`] for a walk that reads the key words as probes
    /// alone (the structural content compare): it hands none out and
    /// adopts no count, so a key fact does not refuse here where the
    /// copy-out door must.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no map object.
    pub(crate) fn map_keys_borrowed(&self, obj: u32) -> Result<&[Value], Trap> {
        match self.payload_of(obj) {
            Some(Object::Map(data)) => Ok(&data.keys),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Removes the row stored under `key`, when present: the removed
    /// key and value span release one count per `Ref` word (the map's
    /// rows own their counts, the `set` store's contract), each side's
    /// fact firing once with its own span held for the hook, and the row
    /// index rebuilds over the shifted row numbers. A missing key is a
    /// no-op — the removal has nothing to release, and the caller that
    /// needs to know composes `contains`/`get` first.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no map object.
    pub fn remove_map(&mut self, obj: u32, key: Value, res: &ResolvedKey<'_>) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::Map(_)) {
            return Err(Trap::UnknownObject { obj });
        }
        let at = match self.payload_of(obj) {
            Some(Object::Map(data)) if !data.slots.is_empty() => {
                let probe = self.resolve_probe(key, res);
                self.map_row_at(data, &probe)
            },
            _ => None,
        };
        let Some(at) = at else {
            return Ok(());
        };
        // the row leaves the payload; only its `Ref` words need to escape
        // the borrow. A fact-carrying side's fire takes its own span whole
        // — its words stay live for the hook, the held counts releasing
        // after the fire returns
        let (key, key_fact, removed, fire) = match self.heap.payload_mut::<Object>(header) {
            Object::Map(data) => {
                let key = data.keys.remove(at);
                data.hashes.remove(at);
                let start = at * data.vstride;
                let stop = start + data.vstride;
                let key_fact =
                    if data.key_hooks.is_empty() { None } else { data.key_hooks.remove(at) };
                let fact = if data.hooks.is_empty() { None } else { data.hooks.remove(at) };
                let removed: Vec<Value> = data.values.drain(start..stop).collect();
                data.index_rebuild();
                (key, key_fact, removed, fact)
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        match key_fact {
            Some(hook) => self.queue_element_fire(hook, &[key]),
            None => {
                if let Value::Ref(word) = key {
                    self.release_stored(word);
                }
            },
        }
        match fire {
            Some(hook) => self.queue_element_fire(hook, &removed),
            None => {
                for word in removed {
                    if let Value::Ref(word) = word {
                        self.release_stored(word);
                    }
                }
            },
        }
        Ok(())
    }

    /// Whether a row is stored under `key` — the membership read, no
    /// value handed out.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no map object.
    pub fn contains_map(&self, obj: u32, key: Value, res: &ResolvedKey<'_>) -> Result<bool, Trap> {
        let Some(Object::Map(data)) = self.payload_of(obj) else {
            return Err(Trap::UnknownObject { obj });
        };
        if data.slots.is_empty() {
            return Ok(false);
        }
        let probe = self.resolve_probe(key, res);
        Ok(self.map_row_at(data, &probe).is_some())
    }

    /// The entry words of map object `obj`, in entry order — one key
    /// word then its value span per row, flattened — plus the per-entry
    /// stride (one word wider than the value stride; 0 for a rowless
    /// map, keeping the empty list's stride-0 invariant). The read is a
    /// copy, not a hand-out: the map keeps every count, the caller that
    /// adopts the words acquires its own.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no map object.
    pub fn map_entries(&self, obj: u32) -> Result<(Vec<Value>, usize), Trap> {
        let Some(Object::Map(data)) = self.payload_of(obj) else {
            return Err(Trap::UnknownObject { obj });
        };
        // a claim-carrying side cannot ride the pair list: the fresh list
        // would carry the claimed words with no row to fire them, so the
        // copy's hook would never run (the claimed container's copy rule)
        if data
            .hooks
            .iter()
            .chain(data.key_hooks.iter())
            .any(Option::is_some)
        {
            return Err(Trap::ClaimCopy { obj });
        }
        if data.keys.is_empty() {
            return Ok((Vec::new(), 0));
        }
        let mut words = Vec::with_capacity(data.keys.len() * (1 + data.vstride));
        for (row, key) in data.keys.iter().enumerate() {
            words.push(*key);
            words.extend_from_slice(&data.values[row * data.vstride..(row + 1) * data.vstride]);
        }
        Ok((words, 1 + data.vstride))
    }
}

/// A map's payload: the keys, the flattened value words at a per-map
/// value stride, and the row index over the per-row filter hashes. The
/// stride is the list element stride's exact sibling — the per-map
/// constant taken from `map[k, v]`'s compile-time value shape, fixed by
/// the first store and repeated by every later one — because a map value
/// spans as many words as its type's inline span (a two-word union value
/// rides two words per row). Keys stay one word: the probe resolution and
/// the row index hash whole words, and no faced key type spans words yet.
/// An empty map carries stride 0 (the invariant: stride 0 iff empty), so
/// an empty map is stride-polymorphic until its first store.
#[derive(Debug, Default)]
pub(super) struct MapData {
    /// The filter hash of each row, parallel to `keys`.
    pub(super) hashes: Vec<u32>,
    /// The row index: one row number per slot, [`ROW_NONE`] when free,
    /// probed linearly from the hash. Its length is a power of two and at
    /// least twice the row count, so a probe always meets a free slot; it
    /// is empty until the map holds a row.
    pub(super) slots: Vec<u32>,
    /// The key words, in entry order.
    pub(super) keys: Vec<Value>,
    /// The value words, flattened: row `i`'s value at
    /// `i * vstride .. (i + 1) * vstride`.
    pub(super) values: Vec<Value>,
    /// How many consecutive words one row's value spans; 0 iff the map is
    /// empty.
    pub(super) vstride: usize,
    /// The deinit-carrying values' hook facts, one row per entry in entry
    /// order, in lockstep with `keys` (`None` where no fact rides; rows
    /// exist only from the first fact-carrying store, padded back to the
    /// row count at that store). Empty for maps whose values never carried
    /// a claim — the scalar hot path pays nothing. The fact is code
    /// identity beside the edge counts: no count, no ledger row, no
    /// stride word. It fires at whichever door ends the value's life in a
    /// loss — the removed row, the replaced store, the map's own death
    /// cascade — and a claim-carrying map refuses every deep-copy door
    /// (one row, one fire, one owner).
    pub(super) hooks: Vec<Option<ChanHook>>,
    /// The deinit-carrying keys' hook facts, the value row's exact
    /// sibling: one row per entry in entry order, in lockstep with `keys`,
    /// empty until the first fact-carrying store. A key is one machine
    /// word, so its row fires at the same three doors with the key word
    /// held back from the plain dec.
    pub(super) key_hooks: Vec<Option<ChanHook>>,
}

/// The free-slot marker of a map's row index: `u32::MAX` is past every
/// index's capacity, so it names no row.
pub(super) const ROW_NONE: u32 = u32::MAX;
