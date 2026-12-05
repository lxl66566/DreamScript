//! The fork-entry staging box's payload face: the fork boundary copies a
//! fresh child's foreign `Ref` entry words into the child's own store (the
//! store rides the cargo, so the copies route worker-side), and this module
//! is the copy's two halves over one object. The snapshot clones a foreign
//! object's payload out pure — no count moves, nothing queued; the mint
//! builds the copy over it on the staging store, the mints' birth counts
//! being the staging frame's own edges. A shape the copy cannot answer
//! soundly refuses and the frame keeps the sequential drive: the
//! identity-bearing kinds (a chan, a shared cell, an arena payload — a
//! copy is not the same carrier), every hook-fact-carrying payload (a copy
//! would fire one element's death twice, the deep-copy doors' own
//! `ClaimCopy` rule), and any id that names no live object.

use super::*;

/// Why one object refuses its staging copy: the shape's identity or its
/// death facts do not duplicate.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum StageRefuse {
    /// A chan, a shared cell, or an arena payload: a copy is not the same
    /// carrier (the channel's waiter queues, the cell's shared domain, the
    /// arena's slot identity stay on the owning store).
    Identity,
    /// A hook-fact-carrying payload (a claimed list, map, cell, or
    /// closure): the copy would fire one element's death twice.
    Claimed,
}

/// One object's payload, cloned out pure: the staging copy's source shape.
pub(crate) enum PayloadSnapshot {
    Str(String),
    Bytes(Box<[u8]>),
    List {
        /// The element words, flattened at `stride`.
        elems: Vec<Value>,
        stride: usize,
    },
    Map {
        /// The key words in entry order.
        keys: Vec<Value>,
        /// The value words, flattened at `vstride`.
        values: Vec<Value>,
        vstride: usize,
    },
    Cell {
        /// The held word span (the box flavor only).
        words: Vec<Value>,
    },
    Closure {
        func: FuncRef,
        captures: Vec<Value>,
    },
}

impl Objects {
    /// Object `id`'s payload snapshot, cloned out with no count moved.
    /// `Ok(None)` names no live object (a dangling word — the staging walk
    /// refuses it); `Err` names the refused shape.
    pub(crate) fn payload_snapshot(&self, id: u32) -> Result<Option<PayloadSnapshot>, StageRefuse> {
        let Some(object) = self.payload_of(id) else {
            return Ok(None);
        };
        match object {
            Object::Str(s) => Ok(Some(PayloadSnapshot::Str(s.text.to_string()))),
            Object::Bytes(payload) => Ok(Some(PayloadSnapshot::Bytes(payload.clone()))),
            Object::List(data) => {
                if data.hooks.iter().any(Option::is_some) {
                    return Err(StageRefuse::Claimed);
                }
                Ok(Some(PayloadSnapshot::List {
                    elems: data.elems.clone(),
                    stride: data.stride,
                }))
            },
            Object::Map(data) => {
                if data
                    .hooks
                    .iter()
                    .chain(data.key_hooks.iter())
                    .any(Option::is_some)
                {
                    return Err(StageRefuse::Claimed);
                }
                Ok(Some(PayloadSnapshot::Map {
                    keys: data.keys.clone(),
                    values: data.values.clone(),
                    vstride: data.vstride,
                }))
            },
            Object::Cell(data) if data.shared => Err(StageRefuse::Identity),
            Object::Cell(data) if data.hook.is_some() => Err(StageRefuse::Claimed),
            Object::Cell(data) => Ok(Some(PayloadSnapshot::Cell {
                words: data.words.clone(),
            })),
            Object::Closure(closure) if !closure.hooks.is_empty() => Err(StageRefuse::Claimed),
            Object::Closure(closure) => Ok(Some(PayloadSnapshot::Closure {
                func: closure.func,
                captures: closure.captures.clone(),
            })),
            Object::Chan(_) | Object::Arena(_) => Err(StageRefuse::Identity),
        }
    }

    /// Mints the staging copy over `snap` on this store: a fresh object of
    /// the same shape and content, no hook facts (the walk refused the
    /// claimed shapes), the birth count the staging frame's own edge.
    pub(crate) fn mint_snapshot(&mut self, snap: PayloadSnapshot) -> u32 {
        match snap {
            PayloadSnapshot::Str(text) => self.alloc_str(text),
            PayloadSnapshot::Bytes(payload) => self.alloc_bytes(payload),
            PayloadSnapshot::List { elems, stride } => {
                let holds_ref = span_holds_ref(&elems);
                self.alloc_list_strided_holding(elems, stride, holds_ref)
            },
            PayloadSnapshot::Map {
                keys,
                values,
                vstride,
            } => self.alloc_map_staged(keys, &values, vstride),
            PayloadSnapshot::Cell { words } => self.alloc_cell(words, None),
            PayloadSnapshot::Closure { func, captures } => self.alloc_closure(func, captures),
        }
    }

    /// A fresh map over staged rows: the store path's own incremental
    /// construction (each row's filter hash computed over the staged key
    /// word, the index pushed row by row), no acquires — the staged words'
    /// birth counts are the map's edges.
    fn alloc_map_staged(&mut self, keys: Vec<Value>, values: &[Value], vstride: usize) -> u32 {
        let hashes: Vec<u32> = keys.iter().map(|key| self.staged_key_hash(*key)).collect();
        let mut data = MapData {
            hashes: Vec::with_capacity(keys.len()),
            slots: Vec::new(),
            keys: Vec::with_capacity(keys.len()),
            values: Vec::with_capacity(values.len()),
            vstride,
            hooks: Vec::new(),
            key_hooks: Vec::new(),
        };
        for (row, key) in keys.into_iter().enumerate() {
            data.hashes.push(hashes[row]);
            data.keys.push(key);
            let start = row * vstride;
            let stop = start + vstride;
            data.values
                .extend_from_slice(&values[start..stop.min(values.len())]);
            data.index_push();
        }
        self.alloc(Object::Map(data))
    }

    /// The row filter hash of a staged key word: the exact classes the
    /// store path resolves — a string key by content, a reference key by
    /// its word's identity, a scalar by its bits.
    fn staged_key_hash(&self, key: Value) -> u32 {
        match key {
            Value::Ref(word) => match self.payload_of(word.id()) {
                Some(Object::Str(s)) => text_hash(&s.text),
                _ => ref_hash(word),
            },
            scalar => scalar_hash(scalar),
        }
    }
}
