//! The store's unit tests.

use super::*;
use crate::fiber::{FIBER_ROOT, Fiber};

/// The cross-heap queue: a dying list whose element lives on another
/// fiber's heap queues its release on the dying store, and the router's
/// drain lands it on the element's own heap. Both queues end empty, so
/// every later routed call answers on the zero-length fast path.
#[test]
fn a_cross_heaps_death_drains_the_queued_release() {
    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    // the element's birth count is the adopting list's edge
    let elem = pool[other.index()].objects.alloc_str("elem".to_owned());
    let word = RefId::new(other, elem);
    let list = current.alloc_list(vec![Value::Ref(word)]);
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    heaps
        .dec(RefId::new(FIBER_ROOT, list))
        .expect("the list's owner drops");
    assert!(
        current.is_empty() && current.queued() == 0,
        "the dying store queued the release and drained it"
    );
    assert!(
        pool[other.index()].objects.is_empty() && pool[other.index()].objects.queued() == 0,
        "the element's own heap took the release"
    );
}

/// The construction span's settle: a fresh cell over a foreign word
/// queues the span's inc on the store the construction allocates on,
/// and the same settle drains it onto the word's own heap — the edge
/// count lands on the foreign store, the queues end quiet, and the
/// cell births with its one birth count on the running store.
#[test]
fn a_construction_span_settles_the_store_it_queued_on() {
    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let foreign = pool[other.index()].objects.alloc_str("held".to_owned());
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    let word = Value::Ref(RefId::new(other, foreign));
    let cell = heaps
        .alloc_cell(&[word], None)
        .expect("the live context constructs over the foreign word");
    let Value::Ref(cell_word) = cell else {
        panic!("a fresh cell answers its reference word");
    };
    assert_eq!(
        cell_word.fiber(),
        FIBER_ROOT,
        "the cell births on the runner"
    );
    assert_eq!(
        pool[other.index()].objects.rc_at(foreign),
        Ok(2),
        "the foreign store took the span's edge count"
    );
    assert_eq!(
        current.rc_at(cell_word.id()),
        Ok(1),
        "the cell's birth count is the caller's claim"
    );
    assert_eq!(current.queued(), 0, "the queued inc drained");
    assert_eq!(
        pool[other.index()].objects.queued(),
        0,
        "the foreign store's queue stayed quiet"
    );
}

/// The parked form refuses a construction: the walk router's context
/// store is the scratch, so a span over a foreign word would strand its
/// inc there while the settle probes the owner's pool slot — the fast
/// path would answer quiet and the fresh cell would adopt the foreign
/// edge without ever taking its count. The door refuses instead, in
/// release too (debug builds panic at the contract assert first), and
/// no store holds a stranded op, a taken count, or a born container.
#[test]
fn a_parked_form_refuses_a_construction() {
    let other = FiberId(1);
    let mut scratch = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let foreign = pool[other.index()].objects.alloc_str("held".to_owned());
    let mut heaps = Heaps::new(FIBER_ROOT, &mut scratch, &mut pool, &mut claims, false);
    let word = Value::Ref(RefId::new(other, foreign));
    #[cfg(debug_assertions)]
    {
        let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = heaps.alloc_cell(&[word], None);
        }))
        .is_err();
        assert!(
            refused,
            "the parked form's contract assert pins the misuse in debug"
        );
    }
    #[cfg(not(debug_assertions))]
    {
        assert_eq!(
            heaps.alloc_cell(&[word], None),
            Err(Trap::ParkedConstruction)
        );
    }
    assert_eq!(scratch.queued(), 0, "no op stranded on the scratch");
    assert_eq!(
        pool[other.index()].objects.queued(),
        0,
        "the foreign store's queue stayed quiet"
    );
    assert_eq!(
        pool[other.index()].objects.rc_at(foreign),
        Ok(1),
        "no edge count moved"
    );
    assert!(scratch.is_empty(), "no container born on the scratch");
}

/// The structural content compare: equal content answers true
/// behind distinct objects — nested lists, a map's rows through the
/// lookup face (string keys by content), strings and bytes by payload
/// — a mismatch at any depth answers false, mixed object kinds never
/// compare equal, and a cyclic structure answers instead of looping
/// (the in-progress pair memo's assumed-equal rule).
#[test]
fn the_content_compare_walks_nested_collections_and_cycles() {
    let mut current = Objects::new(FIBER_ROOT);
    let s1 = current.intern("a");
    let s2 = current.alloc_str("a".to_owned());
    let b1 = current.alloc_bytes(b"x".to_vec().into_boxed_slice());
    let b2 = current.alloc_bytes(b"x".to_vec().into_boxed_slice());
    let inner1 = current.alloc_list(vec![Value::I64(1), Value::Ref(RefId::new(FIBER_ROOT, s1))]);
    let inner2 = current.alloc_list(vec![Value::I64(1), Value::Ref(RefId::new(FIBER_ROOT, s2))]);
    let inner_short = current.alloc_list(vec![Value::I64(1)]);
    let nest1 = current.alloc_list(vec![
        Value::Ref(RefId::new(FIBER_ROOT, inner1)),
        Value::Ref(RefId::new(FIBER_ROOT, b1)),
    ]);
    let nest2 = current.alloc_list(vec![
        Value::Ref(RefId::new(FIBER_ROOT, inner2)),
        Value::Ref(RefId::new(FIBER_ROOT, b2)),
    ]);
    let map1 = current.alloc_map();
    let map2 = current.alloc_map();
    let map_miss = current.alloc_map();
    for (obj, key) in [(map1, s1), (map2, s2)] {
        current
            .set_map(
                obj,
                Value::Ref(RefId::new(FIBER_ROOT, key)),
                &ResolvedKey::Word,
                &[Value::I64(7), Value::Ref(RefId::new(FIBER_ROOT, inner1))],
            )
            .expect("the row stores");
    }
    current
        .set_map(
            map_miss,
            Value::Ref(RefId::new(FIBER_ROOT, s2)),
            &ResolvedKey::Word,
            &[Value::I64(8), Value::Ref(RefId::new(FIBER_ROOT, inner2))],
        )
        .expect("the row stores");
    let mut pool = vec![Fiber::empty(FIBER_ROOT)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT)];
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    let (w, m) = (
        |id: u32| RefId::new(FIBER_ROOT, id),
        |heaps: &mut Heaps, x: RefId, y: RefId| heaps.content_eq(x, y),
    );
    assert_eq!(m(&mut heaps, w(nest1), w(nest2)), Ok(true));
    assert_eq!(m(&mut heaps, w(nest1), w(nest1)), Ok(true));
    assert_eq!(m(&mut heaps, w(inner1), w(inner_short)), Ok(false));
    assert_eq!(m(&mut heaps, w(s1), w(b1)), Ok(false), "mixed kinds");
    assert_eq!(m(&mut heaps, w(map1), w(map2)), Ok(true));
    assert_eq!(m(&mut heaps, w(map1), w(map_miss)), Ok(false));
    // a self-referential list in both operands: the pair memo assumes
    // the re-encountered pair equal, so the walk answers instead of
    // looping
    let Value::Ref(cyc1) = heaps.new_list(vec![]) else {
        unreachable!("a fresh list is its reference word")
    };
    heaps
        .push_list(cyc1, &[Value::Ref(cyc1)])
        .expect("the self edge stores");
    let Value::Ref(cyc2) = heaps.new_list(vec![]) else {
        unreachable!("a fresh list is its reference word")
    };
    heaps
        .push_list(cyc2, &[Value::Ref(cyc2)])
        .expect("the self edge stores");
    assert_eq!(m(&mut heaps, cyc1, cyc2), Ok(true));
    assert_eq!(
        m(&mut heaps, cyc1, w(inner1)),
        Ok(false),
        "a list and a one-word list of distinct content"
    );
}

/// Float words ride the scalar `==` chain's bit-structural judge
/// through the content walk too: a NaN element equals its copy behind
/// distinct objects (the judge is reflexive over floats), a distinct
/// NaN payload never equals the canonical one, and the two zeros
/// compare unequal — the same answers the scalar `==` prints.
#[test]
fn float_elements_compare_bit_structurally_through_the_content_walk() {
    let mut current = Objects::new(FIBER_ROOT);
    let nan = current.alloc_list(vec![Value::F64(f64::NAN)]);
    let nan_copy = current.alloc_list(vec![Value::F64(f64::NAN)]);
    let payloaded = current.alloc_list(vec![Value::F64(f64::from_bits(0x7ff8_0000_0000_0001))]);
    let zero = current.alloc_list(vec![Value::F64(0.0)]);
    let zero_copy = current.alloc_list(vec![Value::F64(0.0)]);
    let neg_zero = current.alloc_list(vec![Value::F64(-0.0)]);
    let mut pool = vec![Fiber::empty(FIBER_ROOT)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT)];
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    let w = |id: u32| RefId::new(FIBER_ROOT, id);
    assert_eq!(
        heaps.content_eq(w(nan), w(nan_copy)),
        Ok(true),
        "a NaN element equals its copy"
    );
    assert_eq!(
        heaps.content_eq(w(nan), w(payloaded)),
        Ok(false),
        "a distinct NaN payload is a distinct word"
    );
    assert_eq!(
        heaps.content_eq(w(zero), w(zero_copy)),
        Ok(true),
        "equal zero spellings compare equal"
    );
    assert_eq!(
        heaps.content_eq(w(zero), w(neg_zero)),
        Ok(false),
        "the two zeros are distinct words"
    );
}

/// The list compare reads the element shape before any word: two lists
/// over a different element stride hold the same word count but no
/// comparable pair — a stride-1 `[1, 2]` against a one-element stride-2
/// `[(1, 2)]` answers unequal instead of pairing the first list's tag
/// word against the other's payload word.
#[test]
fn differently_strided_lists_never_compare_equal() {
    let mut current = Objects::new(FIBER_ROOT);
    let flat = current.alloc_list(vec![Value::I64(1), Value::I64(2)]);
    let wide = current.alloc_list_strided(vec![Value::I64(1), Value::I64(2)], 2);
    let wide_copy = current.alloc_list_strided(vec![Value::I64(1), Value::I64(2)], 2);
    let mut pool = vec![Fiber::empty(FIBER_ROOT)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT)];
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    let w = |id: u32| RefId::new(FIBER_ROOT, id);
    assert_eq!(
        heaps.content_eq(w(flat), w(wide)),
        Ok(false),
        "the word count agrees, the element shape does not"
    );
    assert_eq!(
        heaps.content_eq(w(wide), w(flat)),
        Ok(false),
        "and reversed"
    );
    assert_eq!(
        heaps.content_eq(w(wide), w(wide_copy)),
        Ok(true),
        "the same element shape compares word for word"
    );
}

/// The map compare reads keys as probes alone, so a key side carrying a
/// deinit fact does not refuse it: the copy-out `map_keys` door still
/// answers `ClaimCopy`, while `==` walks both maps' rows and moves no
/// count and no fire.
#[test]
fn the_map_compare_walks_claimed_keys() {
    let hook = |func: u32| ChanHook {
        version: VersionIdx(0),
        module: 0,
        func,
        width: 1,
        guard: None,
    };
    let mut current = Objects::new(FIBER_ROOT);
    let key = current.alloc_list(Vec::new());
    let other_key = current.alloc_list(Vec::new());
    let (word, other_word) = (
        RefId::new(FIBER_ROOT, key),
        RefId::new(FIBER_ROOT, other_key),
    );
    let fill = |objects: &mut Objects, key: RefId, value: i64, func: u32| -> u32 {
        let map = objects.alloc_map();
        objects
            .set_map_hooked(
                map,
                Value::Ref(key),
                &ResolvedKey::Word,
                &[Value::I64(value)],
                Some(hook(func)),
                None,
            )
            .expect("the claimed key stores");
        map
    };
    let (a, b) = (
        fill(&mut current, word, 1, 7),
        fill(&mut current, word, 1, 8),
    );
    let (swapped, distinct) = (
        fill(&mut current, word, 2, 7),
        fill(&mut current, other_word, 1, 7),
    );
    let mut pool = vec![Fiber::empty(FIBER_ROOT)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT)];
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    let w = |id: u32| RefId::new(FIBER_ROOT, id);
    assert_eq!(
        heaps.content_eq(w(a), w(b)),
        Ok(true),
        "one claimed key and one value span compare equal"
    );
    assert_eq!(heaps.content_eq(w(b), w(a)), Ok(true), "symmetric");
    assert_eq!(
        heaps.content_eq(w(a), w(swapped)),
        Ok(false),
        "a swapped value answers unequal"
    );
    assert_eq!(
        heaps.content_eq(w(a), w(distinct)),
        Ok(false),
        "a distinct claimed key names another row"
    );
    assert_eq!(
        heaps.map_keys(w(a)),
        Err(Trap::ClaimCopy { obj: a }),
        "the copy-out door keeps its refusal"
    );
    assert_eq!(
        current.rc_at(key),
        Ok(1 + 3),
        "the caller's and the three rows'"
    );
    assert!(!current.fires_pending(), "the compare fires nothing");
}

/// The shared-borrow reads route cross-heap: a string borrowed from
/// one heap compares by content against another heap's through the
/// live door, the parked door serves a pool-resident word, and the
/// compare queues no cross-heap operation (every store ends the walk
/// with a quiet pending queue).
#[test]
fn shared_string_reads_compare_cross_heap() {
    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let local = current.alloc_str("cross heap text".to_owned());
    let foreign = pool[other.index()]
        .objects
        .alloc_str("cross heap text".to_owned());
    let wrong = pool[other.index()]
        .objects
        .alloc_str("different".to_owned());
    let (lw, fw, ww) = (
        RefId::new(FIBER_ROOT, local),
        RefId::new(other, foreign),
        RefId::new(other, wrong),
    );
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    assert_eq!(heaps.str_ref(lw), Ok("cross heap text"));
    assert_eq!(heaps.str_ref(fw), Ok("cross heap text"));
    assert_eq!(heaps.str_ref(ww), Ok("different"));
    assert_eq!(heaps.content_eq(lw, fw), Ok(true));
    assert_eq!(heaps.content_eq(lw, ww), Ok(false));
    assert_eq!(heaps.content_eq(fw, ww), Ok(false));
    assert_eq!(
        current.queued() + pool[other.index()].objects.queued(),
        0,
        "the reads and the compare queue no cross-heap operation"
    );
    // the parked door: the context store is the scratch, so every
    // word routes through the pool, the local fiber's own slot
    // included
    let pooled = pool[FIBER_ROOT.index()]
        .objects
        .alloc_str("pooled text".to_owned());
    let mut scratch = Objects::new(FIBER_ROOT);
    let heaps = Heaps::new(FIBER_ROOT, &mut scratch, &mut pool, &mut claims, false);
    assert_eq!(
        heaps.str_ref(RefId::new(FIBER_ROOT, pooled)),
        Ok("pooled text")
    );
    assert_eq!(heaps.str_ref(fw), Ok("cross heap text"));
}

/// The map rows' scratch reuse: two content-equal maps over many
/// rows — fresh string-key and list-value objects each, so no pair
/// shares identity — compare true, and a value swapped in one row,
/// a row missing on the right, and a longer value span each answer
/// false.
#[test]
fn the_map_compare_walks_many_rows_through_the_scratch() {
    const ROWS: i64 = 100;
    let mut current = Objects::new(FIBER_ROOT);
    let fill = |objects: &mut Objects, rows: i64, swap_last: bool| -> u32 {
        let map = objects.alloc_map();
        for i in 0..rows {
            let key = objects.alloc_str(format!("key {i}"));
            let text = objects.alloc_str(format!("value {i}"));
            let word = RefId::new(FIBER_ROOT, text);
            let list = objects.alloc_list(vec![Value::I64(i), Value::Ref(word)]);
            let value = if swap_last && i + 1 == rows {
                objects.alloc_list(vec![Value::I64(i), Value::Ref(word), Value::I64(9)])
            } else {
                list
            };
            objects
                .set_map(
                    map,
                    Value::Ref(RefId::new(FIBER_ROOT, key)),
                    &ResolvedKey::Word,
                    &[Value::Ref(RefId::new(FIBER_ROOT, value))],
                )
                .expect("the row stores");
        }
        map
    };
    let (map_a, map_b) = (
        fill(&mut current, ROWS, false),
        fill(&mut current, ROWS, false),
    );
    let short = fill(&mut current, ROWS - 1, false);
    let swapped = fill(&mut current, ROWS, true);
    let mut pool = vec![Fiber::empty(FIBER_ROOT)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT)];
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    let w = |id: u32| RefId::new(FIBER_ROOT, id);
    assert_eq!(heaps.content_eq(w(map_a), w(map_b)), Ok(true));
    assert_eq!(heaps.content_eq(w(map_a), w(map_a)), Ok(true));
    assert_eq!(
        heaps.content_eq(w(map_a), w(short)),
        Ok(false),
        "a missing row"
    );
    assert_eq!(
        heaps.content_eq(w(map_a), w(swapped)),
        Ok(false),
        "one swapped value"
    );
}

/// The shared-borrow bytes reads route cross-heap: a payload
/// borrowed from one heap compares by content against another heap's
/// through the live door, the parked door serves a pool-resident
/// word, and the reads queue no cross-heap operation.
#[test]
fn shared_bytes_reads_compare_cross_heap() {
    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let local = current.alloc_bytes(b"cross heap bytes".to_vec().into_boxed_slice());
    let foreign = pool[other.index()]
        .objects
        .alloc_bytes(b"cross heap bytes".to_vec().into_boxed_slice());
    let wrong = pool[other.index()]
        .objects
        .alloc_bytes(b"different".to_vec().into_boxed_slice());
    let (lw, fw, ww) = (
        RefId::new(FIBER_ROOT, local),
        RefId::new(other, foreign),
        RefId::new(other, wrong),
    );
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    assert_eq!(heaps.bytes_ref(lw), Ok(&b"cross heap bytes"[..]));
    assert_eq!(heaps.bytes_ref(fw), Ok(&b"cross heap bytes"[..]));
    assert_eq!(heaps.bytes_ref(ww), Ok(&b"different"[..]));
    assert_eq!(heaps.content_eq(lw, fw), Ok(true));
    assert_eq!(heaps.content_eq(lw, ww), Ok(false));
    assert_eq!(heaps.content_eq(fw, ww), Ok(false));
    assert_eq!(
        current.queued() + pool[other.index()].objects.queued(),
        0,
        "the reads and the compare queue no cross-heap operation"
    );
    // the parked door: the context store is the scratch, so every
    // word routes through the pool, the local fiber's own slot
    // included
    let pooled = pool[FIBER_ROOT.index()]
        .objects
        .alloc_bytes(b"pooled bytes".to_vec().into_boxed_slice());
    let mut scratch = Objects::new(FIBER_ROOT);
    let heaps = Heaps::new(FIBER_ROOT, &mut scratch, &mut pool, &mut claims, false);
    assert_eq!(
        heaps.bytes_ref(RefId::new(FIBER_ROOT, pooled)),
        Ok(&b"pooled bytes"[..])
    );
    assert_eq!(heaps.bytes_ref(fw), Ok(&b"cross heap bytes"[..]));
}

/// The map compare's cross-heap rows: two content-equal maps on
/// different heaps, each keyed by its own local strings — every row
/// of the walk resolves the left map's key against the right map's
/// heap, borrowing the probe text (no owned copy per row) — answer
/// true in both directions, a swapped value and a missing row
/// answer false, the read funnel serves a foreign probe, and every
/// queue ends the walk quiet.
#[test]
fn the_map_compare_resolves_foreign_keys_by_borrowing() {
    const ROWS: usize = 50;
    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let fill = |objects: &mut Objects, rows: usize, swap_last: bool| -> u32 {
        let map = objects.alloc_map();
        for i in 0..rows {
            let key = objects.alloc_str(format!("key {i}"));
            let last = swap_last && i + 1 == rows;
            let at = i64::try_from(i).expect("the row index fits");
            objects
                .set_map(
                    map,
                    Value::Ref(RefId::new(objects.owner(), key)),
                    &ResolvedKey::Word,
                    &[Value::I64(if last { 9 } else { at })],
                )
                .expect("the row stores");
        }
        map
    };
    let (map_a, map_b) = (fill(&mut current, ROWS, false), {
        let store = &mut pool[other.index()].objects;
        fill(store, ROWS, false)
    });
    let foreign_key = pool[other.index()].objects.alloc_str("key 3".to_owned());
    let short = fill(&mut current, ROWS - 1, false);
    let swapped = fill(&mut current, ROWS, true);
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    let (a, b) = (RefId::new(FIBER_ROOT, map_a), RefId::new(other, map_b));
    assert_eq!(heaps.content_eq(a, b), Ok(true));
    assert_eq!(heaps.content_eq(b, a), Ok(true));
    assert_eq!(
        heaps.content_eq(a, RefId::new(FIBER_ROOT, short)),
        Ok(false),
        "a missing row"
    );
    assert_eq!(
        heaps.content_eq(a, RefId::new(FIBER_ROOT, swapped)),
        Ok(false),
        "one swapped value"
    );
    // the read funnel resolves a probe foreign to the map through
    // the same borrowed face: the left map's key finds the right
    // map's equal-content row
    assert_eq!(
        heaps.map_at(a, Value::Ref(RefId::new(other, foreign_key))),
        Ok(Some(MapHit::One(Value::I64(3))))
    );
    assert_eq!(
        current.queued() + pool[other.index()].objects.queued(),
        0,
        "the walk queues no cross-heap operation"
    );
}

/// The store seam's key-localness gate: a fresh row under a word
/// foreign to the map's heap refuses before any count moves — the
/// stored key's payload is readable only on the map's own store, so
/// the row would answer no content probe from any heap. Both foreign
/// classes refuse (a string, the content class, and a list, the
/// identity class), the map stays empty, the foreign words keep
/// their birth counts, and no queue holds a pending operation.
#[test]
fn a_fresh_row_refuses_a_key_word_foreign_to_the_maps_heap() {
    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let map = current.alloc_map();
    let foreign_str = pool[other.index()].objects.alloc_str("key".to_owned());
    let foreign_list = pool[other.index()].objects.alloc_list(vec![Value::I64(1)]);
    let (str_word, list_word) = (
        RefId::new(other, foreign_str),
        RefId::new(other, foreign_list),
    );
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    for key in [Value::Ref(str_word), Value::Ref(list_word)] {
        assert_eq!(
            heaps.set_map(RefId::new(FIBER_ROOT, map), key, &[Value::I64(1)]),
            Err(Trap::ForeignMapKey {
                obj: map,
                key: match key {
                    Value::Ref(word) => word,
                    _ => unreachable!("the fixture stages reference words"),
                },
            }),
            "the fresh row refuses the foreign key word"
        );
    }
    assert_eq!(
        heaps.map_len(RefId::new(FIBER_ROOT, map)),
        Ok(0),
        "no row landed"
    );
    assert_eq!(
        pool[other.index()].objects.rc_at(foreign_str),
        Ok(1),
        "the refused key kept its birth count"
    );
    assert_eq!(
        current.queued() + pool[other.index()].objects.queued(),
        0,
        "the refusals queue no cross-heap operation"
    );
}

/// What the gate leaves legal: a content-equal foreign probe
/// overwrites an existing row (the row keeps its local key word, so
/// every later probe finds it), a foreign value word stores into a
/// fresh row (values carry no probe, counts route cross-heap), a
/// local identity key's own word finds its row, and the read funnel
/// keeps serving foreign probes by content.
#[test]
fn foreign_probes_overwrite_and_foreign_values_stay_storable() {
    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let map = current.alloc_map();
    let local_key = current.alloc_str("key 3".to_owned());
    let local_word = RefId::new(FIBER_ROOT, local_key);
    current
        .set_map(map, Value::Ref(local_word), &ResolvedKey::Word, &[
            Value::I64(3),
        ])
        .expect("the local row stores");
    let foreign_eq = pool[other.index()].objects.alloc_str("key 3".to_owned());
    let foreign_val = pool[other.index()].objects.alloc_list(vec![Value::I64(7)]);
    let second_key = current.alloc_str("row two".to_owned());
    let identity_key = current.alloc_list(vec![Value::I64(5)]);
    let identity_word = RefId::new(FIBER_ROOT, identity_key);
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    let map_word = RefId::new(FIBER_ROOT, map);
    // the foreign equal-content probe overwrites: the row keeps its
    // local key word
    heaps
        .set_map(map_word, Value::Ref(RefId::new(other, foreign_eq)), &[
            Value::I64(9),
        ])
        .expect("the content-equal foreign probe overwrites");
    assert_eq!(
        heaps.map_at(map_word, Value::Ref(local_word)),
        Ok(Some(MapHit::One(Value::I64(9))))
    );
    assert_eq!(
        heaps.map_keys(map_word),
        Ok(vec![Value::Ref(local_word)]),
        "the row kept its original local key"
    );
    // a foreign value word stores into a fresh row under a local key
    heaps
        .set_map(map_word, Value::Ref(RefId::new(FIBER_ROOT, second_key)), &[
            Value::Ref(RefId::new(other, foreign_val)),
        ])
        .expect("a foreign value word stores");
    assert_eq!(heaps.map_len(map_word), Ok(2));
    // the read funnel keeps serving the foreign probe by content
    assert_eq!(
        heaps.map_at(map_word, Value::Ref(RefId::new(other, foreign_eq))),
        Ok(Some(MapHit::One(Value::I64(9))))
    );
    // a local identity key's own word finds its row
    heaps
        .set_map(map_word, Value::Ref(identity_word), &[Value::Bool(true)])
        .expect("the local identity key stores");
    assert_eq!(
        heaps.map_at(map_word, Value::Ref(identity_word)),
        Ok(Some(MapHit::One(Value::Bool(true))))
    );
    assert_eq!(heaps.map_len(map_word), Ok(3));
    assert_eq!(
        pool[other.index()].objects.rc_at(foreign_val),
        Ok(2),
        "the stored foreign value gained the map's count"
    );
}

/// A checked map read answers by the stored value's width: a one-word
/// value rides the plain-word arm, a wider one its owned span, and the
/// read moves no count — the map keeps its own and the checked-read
/// native mints the reader's one per `Ref` word, exactly a list read's
/// shape.
#[test]
fn a_map_read_answers_one_word_and_wider_values_by_their_own_arms() {
    let mut objects = Objects::new(FIBER_ROOT);
    let held = objects.intern("h");
    let held_word = RefId::new(FIBER_ROOT, held);
    let key = objects.alloc_str("held".to_owned());
    let key_word = RefId::new(FIBER_ROOT, key);
    let one = objects.alloc_map();
    objects
        .set_map(one, Value::Ref(key_word), &ResolvedKey::Word, &[
            Value::Ref(held_word),
        ])
        .expect("the one-word row stores");
    let pair = objects.alloc_map();
    let pair_key = objects.alloc_str("pair".to_owned());
    objects
        .set_map(
            pair,
            Value::Ref(RefId::new(FIBER_ROOT, pair_key)),
            &ResolvedKey::Word,
            &[Value::I64(7), Value::Bool(true)],
        )
        .expect("the two-word row stores");
    let mut pool = vec![Fiber::empty(FIBER_ROOT)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT)];
    let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut pool, &mut claims, true);
    // the hit answers the stored word itself, owned, with the map's
    // edge still standing
    assert_eq!(
        heaps.map_at(RefId::new(FIBER_ROOT, one), Value::Ref(key_word)),
        Ok(Some(MapHit::One(Value::Ref(held_word))))
    );
    assert_eq!(
        heaps.str_at(held_word),
        Ok("h"),
        "the answer names the stored object"
    );
    // a wider value's whole span answers as one owned buffer
    assert_eq!(
        heaps.map_at(
            RefId::new(FIBER_ROOT, pair),
            Value::Ref(RefId::new(FIBER_ROOT, pair_key)),
        ),
        Ok(Some(MapHit::Span(vec![Value::I64(7), Value::Bool(true)])))
    );
    assert_eq!(
        objects.rc_at(held),
        Ok(3),
        "the read moves no count: the map keeps its edge (claim, pin, map)"
    );
}

#[test]
fn intern_shares_by_content_and_alloc_does_not() {
    let mut objects = Objects::new(FIBER_ROOT);
    let a = objects.intern("localhost");
    let b = objects.intern("local");
    let c = objects.alloc_str("host".to_owned());
    let d = objects.concat(b, c).expect("both strings live");
    assert_eq!(
        objects.intern("localhost"),
        a,
        "interning shares one object and acquires a count"
    );
    assert_eq!(objects.rc_at(a), Ok(3), "two claims plus the row's pin");
    assert_ne!(
        d, a,
        "concatenation never interns: identity differs, content matches"
    );
    assert_eq!(objects.str_at(d), Ok("localhost"));
    assert_eq!(objects.len(), 4);
}

#[test]
fn bogus_references_name_no_string() {
    let mut objects = Objects::new(FIBER_ROOT);
    let id = objects.intern("x");
    assert_eq!(
        objects.str_at(id + 1),
        Err(Trap::UnknownObject { obj: id + 1 })
    );
    assert_eq!(
        objects.concat(id, id + 1),
        Err(Trap::UnknownObject { obj: id + 1 })
    );
    assert_eq!(
        objects.inc(id + 1),
        Err(Trap::UnknownObject { obj: id + 1 })
    );
}

/// A count query records the char count alone; a range query then builds
/// the boundary table the char indexes read through, and the table
/// answers the multi-byte offsets.
#[test]
fn a_char_count_leaves_the_boundary_table_unbuilt() {
    let mut objects = Objects::new(FIBER_ROOT);
    let word = objects.alloc_str("héllo".to_owned());
    assert_eq!(objects.char_count(word), Ok(5));
    match objects.payload_of(word) {
        Some(Object::Str(s)) => match &s.chars {
            Some(CharIndex::Utf8 { count, offsets }) => {
                assert_eq!(*count, 5);
                assert!(offsets.is_none(), "the count query allocated no table");
            },
            other => panic!("a multi-byte index, got {other:?}"),
        },
        other => panic!("a string object, got {other:?}"),
    }
    assert_eq!(objects.char_byte_range(word, 1, 3), Ok((1, 4)));
    match objects.payload_of(word) {
        Some(Object::Str(s)) => match &s.chars {
            Some(CharIndex::Utf8 { offsets, .. }) => {
                assert_eq!(offsets.as_deref(), Some([0, 1, 3, 4, 5, 6].as_slice()));
            },
            other => panic!("a multi-byte index, got {other:?}"),
        },
        other => panic!("a string object, got {other:?}"),
    }
    // pure ASCII needs no table at all, and both answers follow the bytes
    let ascii = objects.alloc_str("hello".to_owned());
    assert_eq!(objects.char_count(ascii), Ok(5));
    assert_eq!(objects.char_byte_range(ascii, 1, 3), Ok((1, 3)));
    match objects.payload_of(ascii) {
        Some(Object::Str(s)) => assert!(matches!(s.chars, Some(CharIndex::Ascii))),
        other => panic!("a string object, got {other:?}"),
    }
}

#[test]
fn lists_hold_any_value_words_and_concat_shares_elements() {
    let mut objects = Objects::new(FIBER_ROOT);
    let a = objects.alloc_str("a".to_owned());
    let scalars = objects.alloc_list(vec![Value::I64(1), Value::Bool(false)]);
    let strings = objects.alloc_list(vec![Value::Ref(RefId::new(FIBER_ROOT, a))]);
    let joined = objects
        .concat_lists(scalars, strings)
        .expect("both lists live");
    assert_eq!(
        objects.list_at(joined),
        Ok(&[
            Value::I64(1),
            Value::Bool(false),
            Value::Ref(RefId::new(FIBER_ROOT, a))
        ][..]),
        "element words copied in order, any kind"
    );
    // the joined list owns one acquired count of its shared element
    assert_eq!(objects.rc_at(a), Ok(2));
    // a string read over a list object names the wrong kind
    assert_eq!(
        objects.str_at(joined),
        Err(Trap::UnknownObject { obj: joined })
    );
    // a list read over a string object does too
    assert_eq!(objects.list_at(a), Err(Trap::UnknownObject { obj: a }));
    // concat over a non-list reports the bogus side
    assert_eq!(
        objects.concat_lists(scalars, a),
        Err(Trap::UnknownObject { obj: a })
    );
}

/// The payload's holds-a-`Ref` fact: the general door derives it, the
/// store doors OR the incoming span in, and no door ever clears it — a
/// stale `false` there would leave a stored count unreleased.
#[test]
fn a_lists_holds_ref_fact_is_derived_at_birth_and_only_ever_set() {
    let mut objects = Objects::new(FIBER_ROOT);
    let held = objects.alloc_str("held".to_owned());
    let held_word = RefId::new(FIBER_ROOT, held);
    let scalars = objects.alloc_list(vec![Value::I64(1)]);
    assert_eq!(objects.list_holds_ref(scalars), Ok(false), "a scalar span");
    let strings = objects.alloc_list(vec![Value::Ref(held_word)]);
    assert_eq!(objects.list_holds_ref(strings), Ok(true), "a held span");
    // a scalar append never flips the fact, a held one always does
    objects
        .push_list(scalars, &[Value::I64(2)])
        .expect("a scalar appends");
    assert_eq!(objects.list_holds_ref(scalars), Ok(false));
    objects
        .push_list(scalars, &[Value::Ref(held_word)])
        .expect("a held element appends");
    assert_eq!(objects.list_holds_ref(scalars), Ok(true));
    assert_eq!(objects.rc_at(held), Ok(2), "the append acquired the edge");
    // the in-place span doors OR their incoming span in as well
    let replaced = objects.alloc_list(vec![Value::I64(9)]);
    objects
        .set_list(replaced, 0, &[Value::Ref(held_word)])
        .expect("the stored span replaces");
    assert_eq!(objects.list_holds_ref(replaced), Ok(true));
    let spliced = objects.alloc_list(vec![Value::I64(9)]);
    objects
        .insert_list(spliced, 0, &[Value::Ref(held_word)])
        .expect("a held element splices");
    assert_eq!(objects.list_holds_ref(spliced), Ok(true));
    // a removal releases the edge it stored but leaves the fact
    // standing: over-reporting costs one walk, a cleared fact a count
    objects
        .remove_list(spliced, 0)
        .expect("the held element leaves");
    assert_eq!(objects.list_holds_ref(spliced), Ok(true), "never cleared");
}

/// The insert's `0..=len` window over the empty list: an index past it
/// traps at the same door a non-empty list's does, never splicing at 0
/// whatever index a hand-assembled frame staged.
#[test]
fn an_insert_past_the_empty_list_s_window_traps_at_the_index_door() {
    let mut objects = Objects::new(FIBER_ROOT);
    let list = objects.alloc_list(Vec::new());
    for index in [-1_i64, 1, 100] {
        assert_eq!(
            objects.insert_list(list, index, &[Value::I64(1)]),
            Err(Trap::ListIndex {
                obj: list,
                index,
                len: 0
            }),
        );
        assert_eq!(
            objects.list_parts(list),
            Ok((&[][..], 0)),
            "the refused insert stores"
        );
    }
    objects
        .insert_list(list, 0, &[Value::I64(1)])
        .expect("the one legal index");
    assert_eq!(objects.list_parts(list), Ok((&[Value::I64(1)][..], 1)));
}

/// A list death walks its span only when the payload says it holds a
/// `Ref` word: a scalar span owes no walk, a held word releases exactly
/// the one edge the list owned, and a held container's death cascades
/// through the edge of its own.
#[test]
fn a_list_death_releases_one_edge_per_held_word_and_none_over_a_scalar_span() {
    let mut objects = Objects::new(FIBER_ROOT);
    let scalars = objects.alloc_list(vec![Value::I64(1), Value::Bool(true)]);
    assert_eq!(objects.list_holds_ref(scalars), Ok(false));
    objects.dec(scalars).expect("the scalar list's owner drops");
    assert!(objects.is_empty(), "a ref-free span leaves no count behind");
    // the held shape: one count per `Ref` element word (the adopting
    // list's edge, acquired here), the container's own word inside it
    let a = objects.alloc_str("a".to_owned());
    let b = objects.alloc_str("b".to_owned());
    let a_word = RefId::new(FIBER_ROOT, a);
    let b_word = RefId::new(FIBER_ROOT, b);
    objects.inc(a).expect("the list's edge on a");
    objects.inc(b).expect("the list's edge on b");
    let held = objects.alloc_str("held".to_owned());
    let cell = objects.alloc_cell(vec![Value::Ref(RefId::new(FIBER_ROOT, held))], None);
    objects.inc(cell).expect("the list's edge on the container");
    let held_list = objects.alloc_list(vec![
        Value::Ref(a_word),
        Value::Ref(RefId::new(FIBER_ROOT, cell)),
        Value::Ref(b_word),
    ]);
    assert_eq!(objects.list_holds_ref(held_list), Ok(true));
    assert_eq!(objects.rc_at(a), Ok(2), "the caller's count and the edge");
    objects.dec(held_list).expect("the held list's owner drops");
    assert_eq!(objects.rc_at(a), Ok(1), "each held word released its edge");
    assert_eq!(objects.rc_at(b), Ok(1), "each held word released its edge");
    assert_eq!(
        objects.rc_at(cell),
        Ok(1),
        "the container kept its own count"
    );
    objects.dec(cell).expect("the container's owner drops");
    assert_eq!(
        objects.len(),
        2,
        "the held container's death cascaded into its own held word"
    );
}

/// The borrow intern's pin: KSTR_BORROW claims no count, so the map
/// owns the canonical one — an acquiring claimant's dec-to-zero churn
/// never frees the object, the intern row never unbinds, and both
/// load spellings serve the one id.
#[test]
fn a_borrow_intern_pins_the_canonical_copy_through_claimant_churn() {
    let mut objects = Objects::new(FIBER_ROOT);
    let borrowed = objects.intern_borrow("held");
    assert_eq!(objects.rc_at(borrowed), Ok(1), "the map owns the pin alone");
    // an acquiring load of the same content serves the pinned object
    let acquired = objects.intern("held");
    assert_eq!(acquired, borrowed, "one object per distinct content");
    assert_eq!(objects.rc_at(borrowed), Ok(2), "the pin plus the claimant");
    // the claimant's death leaves the pin holding the object
    objects.dec(acquired).expect("the claimant drops");
    assert_eq!(
        objects.str_at(borrowed),
        Ok("held"),
        "the pin kept the object live"
    );
    assert_eq!(objects.len(), 1, "nothing else was born");
    // a second borrow load serves the same pinned id, claim-free
    let again = objects.intern_borrow("held");
    assert_eq!(again, borrowed);
    assert_eq!(
        objects.rc_at(borrowed),
        Ok(1),
        "a borrow load claims nothing"
    );
}

/// The pin over already-interned content: a claiming intern's row is
/// born pinned, so the borrow serves the pinned entry with no count
/// of its own and the claimant's dec leaves exactly the pin.
#[test]
fn a_first_borrow_pins_an_already_interned_entry() {
    let mut objects = Objects::new(FIBER_ROOT);
    let claimed = objects.intern("shared");
    assert_eq!(
        objects.rc_at(claimed),
        Ok(2),
        "the claimant plus the row's birth pin"
    );
    let borrowed = objects.intern_borrow("shared");
    assert_eq!(borrowed, claimed, "the borrow serves the live entry");
    assert_eq!(
        objects.rc_at(claimed),
        Ok(2),
        "a borrow adds nothing past the pinned entry"
    );
    // the claimant's dec leaves the pin: the object stays serving
    objects.dec(claimed).expect("the claimant drops");
    assert_eq!(objects.str_at(borrowed), Ok("shared"));
    assert_eq!(objects.rc_at(borrowed), Ok(1));
}

/// The death doors release the pins: a last pin decs to zero, frees,
/// and unbinds the row (the next intern starts fresh), and a pin
/// with a live claimant survives the release by exactly the
/// claimant's count.
#[test]
fn release_pins_frees_last_pins_and_respects_claimants() {
    let mut objects = Objects::new(FIBER_ROOT);
    let a = objects.intern_borrow("solo");
    let b = objects.intern_borrow("kept");
    let claimant = objects.intern("kept");
    assert_eq!(objects.rc_at(b), Ok(2));
    objects.release_pins();
    assert_eq!(
        objects.str_at(a),
        Err(Trap::UnknownObject { obj: a }),
        "the last pin freed"
    );
    assert_eq!(
        objects.rc_at(b),
        Ok(1),
        "the claimant's count survives the release"
    );
    // the freed row unbound: a fresh borrow of the same content
    // allocates a new object — the freed id reuses for it (the
    // dec-to-alloc pairing), and the new pin holds the new block
    let fresh = objects.intern_borrow("solo");
    assert_eq!(fresh, a, "the freed slot is claimed by the next allocation");
    assert_eq!(objects.str_at(fresh), Ok("solo"));
    assert_eq!(
        objects.rc_at(fresh),
        Ok(1),
        "the fresh object carries the new pin"
    );
    // the claimant's death now frees the object and unbinds the row;
    // the re-interned pin needs its own door, and the drained store
    // proves the ledger of pins closed exactly
    objects.dec(claimant).expect("the claimant drops");
    assert!(
        !objects.is_empty(),
        "the re-interned pin still holds one object"
    );
    objects.release_pins();
    assert!(
        objects.is_empty(),
        "the store drains once every door released"
    );
}

/// A count reaching zero frees the object and the id reuses on the
/// next allocation; a freed reference names no object. An interned
/// string's claim is not its only count — the row's pin outlives the
/// claimant's dec and only the release door frees and unbinds the
/// row, so the reborn literal of the same content reuses the freed
/// id (the dec-to-alloc pairing).
#[test]
fn a_unique_death_frees_and_the_slot_reuses() {
    let mut objects = Objects::new(FIBER_ROOT);
    let owned = objects.alloc_str("gone".to_owned());
    assert_eq!(objects.rc_at(owned), Ok(1));
    objects.dec(owned).expect("the one owner drops");
    assert_eq!(
        objects.str_at(owned),
        Err(Trap::UnknownObject { obj: owned })
    );
    assert!(objects.is_empty(), "the heap drains");
    assert_eq!(objects.dec(owned), Err(Trap::UnknownObject { obj: owned }));
    // the interned literal's claim decs away but the row's pin holds
    // it live past the frame
    let a = objects.intern("held");
    assert_eq!(objects.rc_at(a), Ok(2), "the claim plus the pin");
    objects.dec(a).expect("the claimant drops");
    assert_eq!(objects.str_at(a), Ok("held"), "the pin kept the object");
    objects.release_pins();
    assert_eq!(
        objects.str_at(a),
        Err(Trap::UnknownObject { obj: a }),
        "the door freed what the pin alone held"
    );
    // the reborn literal is a fresh object — but the freed id reuses
    // for it (the dec-to-alloc pairing)
    let b = objects.intern("held");
    assert_eq!(a, b, "the freed id is claimed by the next allocation");
    assert_eq!(objects.str_at(b), Ok("held"));
}

/// The claiming row's pin across claimant churn: a claimant's
/// dec-to-zero churn never frees the object or unbinds the row — the
/// churn reuses the one id with the content fixed — the release door
/// frees what the pin alone holds, and the freed id's next claim
/// revalidates through a fresh intern (a recycled id never serves a
/// stranger).
#[test]
fn a_claiming_row_pins_through_churn_and_the_drain_reclaims_it() {
    let mut objects = Objects::new(FIBER_ROOT);
    let first = objects.intern("churn");
    // the claimant churn: claim and dec repeatedly, the pin holds the
    // object and the row, every claim serves the one id
    for _ in 0..3 {
        let claim = objects.intern("churn");
        assert_eq!(claim, first, "the pinned row serves the one id");
        objects.dec(claim).expect("the claim drops");
    }
    assert_eq!(objects.rc_at(first), Ok(2), "the first claim plus the pin");
    objects.dec(first).expect("the first claim drops");
    assert_eq!(objects.rc_at(first), Ok(1), "the pin alone");
    assert_eq!(
        objects.str_at(first),
        Ok("churn"),
        "the pin holds the object"
    );
    objects.release_pins();
    assert_eq!(
        objects.str_at(first),
        Err(Trap::UnknownObject { obj: first }),
        "the drain freed what the pin alone held"
    );
    assert!(objects.is_empty(), "the store drains once the door ran");
    // the recycled id's second claim revalidates: a fresh intern mints
    // the object anew (the freed id reuses) with its own fresh pin
    let reborn = objects.intern("churn");
    assert_eq!(
        reborn, first,
        "the freed id is claimed by the next allocation"
    );
    assert_eq!(objects.str_at(reborn), Ok("churn"));
    assert_eq!(objects.rc_at(reborn), Ok(2), "the claim plus the fresh pin");
}

/// The death cascade runs on a work stack, not native recursion: a
/// chain nested far deeper than any thread stack dies completely from
/// one dropped count.
#[test]
fn a_deeply_nested_death_does_not_recurse_on_the_native_stack() {
    const DEPTH: usize = 500_000;
    let mut objects = Objects::new(FIBER_ROOT);
    // each level's birth count becomes its parent's stored count (the
    // list adopts the Ref word as-is), so the outermost's single count
    // owns the whole chain
    let mut node = objects.alloc_list(Vec::new());
    for _ in 1..DEPTH {
        node = objects.alloc_list(vec![Value::Ref(RefId::new(FIBER_ROOT, node))]);
    }
    objects.dec(node).expect("the outermost drops");
    assert!(objects.is_empty(), "the whole cascade died");
}

/// The cascade hands its working buffers back empty, so the next death
/// reuses their capacity instead of allocating.
#[test]
fn the_death_cascade_hands_its_buffers_back_empty() {
    let mut objects = Objects::new(FIBER_ROOT);
    let map = objects.alloc_map();
    for i in 0..4 {
        let key = objects.alloc_str(format!("key{i}"));
        let value = objects.alloc_str(format!("value{i}"));
        objects
            .set_map(
                map,
                Value::Ref(RefId::new(FIBER_ROOT, key)),
                &ResolvedKey::Word,
                &[Value::Ref(RefId::new(FIBER_ROOT, value))],
            )
            .expect("the map accepts the pair");
        objects.dec(key).expect("the caller drops the key");
        objects.dec(value).expect("the caller drops the value");
    }
    let pairs = objects.map_len(map).expect("the map is live");
    objects.dec(map).expect("the map's owner drops");
    assert!(objects.is_empty(), "the pairs died with the map");
    assert!(
        objects.scratch.dying.is_empty()
            && objects.scratch.zeros.is_empty()
            && objects.scratch.words.is_empty(),
        "the cascade hands its buffers back empty"
    );
    assert!(
        objects.scratch.words.capacity() >= pairs * 2,
        "the spill buffer kept the drained pairs' capacity"
    );
}

/// A map stores and looks up by content keys: two equal-content
/// string objects are one key, a scalar key never matches a string,
/// and an overwrite replaces the value while keeping the entry count.
#[test]
fn maps_store_and_lookup_by_content_keys() {
    let mut objects = Objects::new(FIBER_ROOT);
    let interned = objects.intern("host");
    let fresh = objects.alloc_str("host".to_owned());
    assert_ne!(interned, fresh, "the fresh word is a distinct object");
    let map = objects.alloc_map();
    objects
        .set_map(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, interned)),
            &ResolvedKey::Word,
            &[Value::I64(80)],
        )
        .expect("the map object accepts the pair");
    // the fresh object's content names the interned key's entry
    assert_eq!(
        objects.map_at(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, fresh)),
            &ResolvedKey::Word
        ),
        Ok(Some(&[Value::I64(80)][..])),
        "string keys match by content, not object identity"
    );
    assert_eq!(
        objects.map_at(map, Value::I64(80), &ResolvedKey::Word),
        Ok(None)
    );
    // a scalar key of its own
    objects
        .set_map(map, Value::I64(1), &ResolvedKey::Word, &[Value::Bool(true)])
        .expect("the map accepts scalars");
    assert_eq!(
        objects.map_at(map, Value::I64(1), &ResolvedKey::Word),
        Ok(Some(&[Value::Bool(true)][..]))
    );
    assert_eq!(objects.map_len(map), Ok(2));
    // the overwrite keeps one entry and drops the old value's count
    objects
        .set_map(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, fresh)),
            &ResolvedKey::Word,
            &[Value::I64(8080)],
        )
        .expect("the content-equal key overwrites");
    assert_eq!(objects.map_len(map), Ok(2));
    assert_eq!(
        objects.map_at(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, interned)),
            &ResolvedKey::Word
        ),
        Ok(Some(&[Value::I64(8080)][..]))
    );
    // wrong-kind reads name no object
    assert_eq!(objects.list_at(map), Err(Trap::UnknownObject { obj: map }));
    assert_eq!(objects.str_at(map), Err(Trap::UnknownObject { obj: map }));
    // a set over a non-map reports the bogus side
    assert_eq!(
        objects.set_map(interned, Value::I64(1), &ResolvedKey::Word, &[Value::I64(
            2
        )]),
        Err(Trap::UnknownObject { obj: interned })
    );
}

/// The value channel carries whole word spans: a two-word value (the
/// tag-plus-payload shape of a union value) stores, reads back, and
/// overwrites one span per row, the first store fixing the stride a
/// disagreeing later store traps on, and the map's death dropping one
/// count per `Ref` word of every stored span.
#[test]
fn maps_carry_two_word_value_spans() {
    let mut objects = Objects::new(FIBER_ROOT);
    let map = objects.alloc_map();
    // a two-word union-shaped span: tag word plus one Ref payload
    let text = objects.alloc_str("payload".to_owned());
    let span = [Value::Tag(3), Value::Ref(RefId::new(FIBER_ROOT, text))];
    objects
        .set_map(map, Value::I64(1), &ResolvedKey::Word, &span)
        .expect("the first store fixes the two-word stride");
    assert_eq!(objects.map_len(map), Ok(1));
    assert_eq!(
        objects.map_at(map, Value::I64(1), &ResolvedKey::Word),
        Ok(Some(&span[..])),
        "the read hands back the whole span"
    );
    // the map's own count plus one per stored Ref word
    assert_eq!(objects.rc_at(text), Ok(2));
    // a disagreeing width traps, leaving the map untouched
    assert_eq!(
        objects.set_map(map, Value::I64(2), &ResolvedKey::Word, &[Value::I64(9)]),
        Err(Trap::ElementStride {
            obj: map,
            stride: 2,
            given: 1,
        })
    );
    assert_eq!(objects.map_len(map), Ok(1));
    // the overwrite trades the span's counts: the old payload drops,
    // the new one gains
    let other = objects.alloc_str("next".to_owned());
    let next = [Value::Tag(4), Value::Ref(RefId::new(FIBER_ROOT, other))];
    objects
        .set_map(map, Value::I64(1), &ResolvedKey::Word, &next)
        .expect("the stride agrees");
    assert_eq!(objects.rc_at(text), Ok(1), "the old span's count dropped");
    assert_eq!(objects.rc_at(other), Ok(2));
    // the death cascade drops one count per stored Ref word
    objects.dec(map).expect("the map's owner drops");
    assert_eq!(
        objects.rc_at(other),
        Ok(1),
        "only the caller's count remains"
    );
    objects
        .dec(text)
        .expect("the caller drops the first payload");
    objects
        .dec(other)
        .expect("the caller drops the stored payload");
    assert!(objects.is_empty(), "the span's payload died with the map");
}

/// The channel buffer carries whole word spans at a per-channel
/// element stride: a multi-word payload deposits and pops as one
/// element, the stride the first deposit fixes staying in force
/// across the drain, a disagreeing width refusing before any count
/// moves, and the death cascade dec'ing one count per stored `Ref`
/// word of the buffer.
#[test]
fn channels_carry_multi_word_element_spans() {
    let mut objects = Objects::new(FIBER_ROOT);
    let text = objects.alloc_str("payload".to_owned());
    let chan = objects.alloc_chan(2);
    // the first deposit fixes the two-word stride and takes the
    // buffer's edge count per Ref word
    objects
        .chan_deposit(
            chan,
            &[Value::I64(1), Value::Ref(RefId::new(FIBER_ROOT, text))],
            None,
        )
        .expect("the first deposit fixes the stride");
    assert_eq!(
        objects.rc_at(text),
        Ok(2),
        "the buffer's edge count per stored Ref word"
    );
    // a disagreeing width refuses before any count moves
    assert_eq!(
        objects.chan_deposit(chan, &[Value::I64(9)], None),
        Err(Trap::ElementStride {
            obj: chan,
            stride: 2,
            given: 1
        })
    );
    assert_eq!(objects.rc_at(text), Ok(2));
    // the pop hands back the whole span, its count staying with the
    // words (the receiving frame's claim)
    assert_eq!(
        objects.chan_pop(chan),
        Ok(Some(ChanPop::Span(vec![
            Value::I64(1),
            Value::Ref(RefId::new(FIBER_ROOT, text))
        ])))
    );
    // the receiving frame consumes its claimed word: the buffer's
    // edge count became its backing, so its dec releases here
    objects
        .dec(text)
        .expect("the receiver consumes the claimed word");
    // the stride survives the drain: a narrower element still refuses
    assert_eq!(objects.chan_pop(chan), Ok(None));
    assert_eq!(
        objects.chan_deposit(chan, &[Value::I64(4)], None),
        Err(Trap::ElementStride {
            obj: chan,
            stride: 2,
            given: 1
        })
    );
    // the one-word element rides the allocation-free pop arm
    let one = objects.alloc_chan(1);
    objects
        .chan_deposit(one, &[Value::I64(5)], None)
        .expect("a one-word channel takes its own stride");
    assert_eq!(objects.chan_pop(one), Ok(Some(ChanPop::One(Value::I64(5)))));
    objects
        .dec(one)
        .expect("the drained one-word channel drops");
    // the death cascade decs one count per stored Ref word
    objects
        .chan_deposit(
            chan,
            &[Value::I64(2), Value::Ref(RefId::new(FIBER_ROOT, text))],
            None,
        )
        .expect("the same stride deposits again");
    assert_eq!(objects.rc_at(text), Ok(2));
    objects.dec(chan).expect("the channel's owner drops");
    assert_eq!(
        objects.rc_at(text),
        Ok(1),
        "only the caller's count remains"
    );
    objects.dec(text).expect("the caller drops its word");
    assert!(
        objects.is_empty(),
        "the span's payload died with the channel"
    );
}

/// The arena's slot discipline: insert answers packed
/// `(index, generation)` handles, the read answers the stored span
/// with no count move, remove retires the slot (its edge counts
/// releasing with it), reuse takes the retired slot first with the
/// generation bumped — so a stale handle traps instead of naming the
/// reused element — and the death cascade drops one count per live
/// element word.
#[test]
fn arena_slots_retire_and_reuse_with_generation_bumps() {
    let mut objects = Objects::new(FIBER_ROOT);
    let text = objects.alloc_str("payload".to_owned());
    let arena = objects.alloc_arena().expect("the arena allocates");
    let first = objects
        .arena_insert(arena, &[Value::Ref(RefId::new(FIBER_ROOT, text))])
        .expect("the first element stores");
    assert_eq!(first, 0, "slot 0, generation 0");
    assert_eq!(
        objects.rc_at(text),
        Ok(2),
        "the arena's edge count beside the caller's word"
    );
    assert_eq!(objects.arena_len(arena), Ok(1), "one live element");
    assert_eq!(
        objects.arena_words(arena, first),
        Ok(ElementSpan::One(Value::Ref(RefId::new(FIBER_ROOT, text))))
    );
    // a second insert takes a fresh slot, the index packing one past
    let second = objects
        .arena_insert(arena, &[Value::I64(9)])
        .expect("the scalar element stores");
    assert_eq!(second >> 32, 0, "generation 0 again, a fresh slot");
    // the removal retires the first slot and releases its edge count
    objects
        .arena_remove(arena, first)
        .expect("the live handle removes");
    assert_eq!(objects.rc_at(text), Ok(1), "the edge count released");
    assert_eq!(objects.arena_len(arena), Ok(1));
    // the retired slot's stale handle traps with its own halves
    assert_eq!(
        objects.arena_words(arena, first),
        Err(Trap::DanglingArenaHandle {
            index: 0,
            generation: 0
        })
    );
    assert_eq!(
        objects.arena_remove(arena, first),
        Err(Trap::DanglingArenaHandle {
            index: 0,
            generation: 0
        })
    );
    // a never-held index traps the same deterministic trap
    assert_eq!(
        objects.arena_words(arena, (i64::from(7u32) << 32) | 0x63),
        Err(Trap::DanglingArenaHandle {
            index: 99,
            generation: 7
        })
    );
    // the reuse takes the retired slot first, its generation bumped
    let third = objects
        .arena_insert(arena, &[Value::I64(11)])
        .expect("the reuse stores");
    assert_eq!(third, 1 << 32, "slot 0, generation 1");
    assert_eq!(
        objects.arena_words(arena, third),
        Ok(ElementSpan::One(Value::I64(11)))
    );
    // a wider element answers its whole span
    let wide = objects
        .arena_insert(arena, &[Value::I64(1), Value::I64(2)])
        .expect("the two-word element stores");
    assert_eq!(
        objects.arena_words(arena, wide),
        Ok(ElementSpan::Span(vec![Value::I64(1), Value::I64(2)]))
    );
    // the death cascade drops one count per live element word, the
    // retired slot holding nothing
    objects.dec(arena).expect("the arena's owner drops");
    objects.dec(text).expect("the caller drops its word");
    assert!(
        objects.is_empty(),
        "the arena's payload died with its elements"
    );
}

/// Foreign probe resolution holds through the pre-resolved forms: a
/// foreign string probe (the router resolved its content on the
/// probe's own heap) finds a local string key by content and misses
/// on different content, while a foreign non-string probe never
/// matches a string or scalar key.
#[test]
fn foreign_probes_resolve_through_their_pre_resolution() {
    let mut objects = Objects::new(FIBER_ROOT);
    let key = objects.alloc_str("host".to_owned());
    let map = objects.alloc_map();
    objects
        .set_map(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, key)),
            &ResolvedKey::Word,
            &[Value::I64(80)],
        )
        .expect("the local key stores");
    let foreign_text: Box<str> = "host".into();
    let hash = text_hash(&foreign_text);
    assert_eq!(
        objects.map_at(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, key)),
            &ResolvedKey::Text {
                text: &foreign_text,
                hash
            }
        ),
        Ok(Some(&[Value::I64(80)][..])),
        "a foreign string probe matches a local key by content"
    );
    let other_text: Box<str> = "port".into();
    let other_hash = text_hash(&other_text);
    assert_eq!(
        objects.map_at(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, key)),
            &ResolvedKey::Text {
                text: &other_text,
                hash: other_hash
            }
        ),
        Ok(None),
        "different content never matches"
    );
    let foreign_word = RefId::new(FiberId(7), key);
    assert_eq!(
        objects.map_at(map, Value::Ref(foreign_word), &ResolvedKey::Opaque),
        Ok(None),
        "an opaque foreign probe matches no string or scalar key"
    );
}

/// Word equality is the bit-structural scalar key rule, so `+0.0`
/// and `-0.0` are two distinct keys: each spelling stores its own
/// row, finds itself, and never finds the other, while an int and a
/// float over equal-looking bytes stay distinct keys.
#[test]
fn signed_zero_scalar_keys_are_two_distinct_rows() {
    let mut objects = Objects::new(FIBER_ROOT);
    let map = objects.alloc_map();
    objects
        .set_map(map, Value::F64(0.0), &ResolvedKey::Word, &[Value::Bool(
            true,
        )])
        .expect("the positive zero stores");
    objects
        .set_map(map, Value::F64(-0.0), &ResolvedKey::Word, &[Value::Bool(
            false,
        )])
        .expect("the negative zero stores its own row");
    assert_eq!(objects.map_len(map), Ok(2), "the two zeros are two rows");
    assert_eq!(
        objects.map_at(map, Value::F64(0.0), &ResolvedKey::Word),
        Ok(Some(&[Value::Bool(true)][..])),
        "the positive zero finds its own row"
    );
    assert_eq!(
        objects.map_at(map, Value::F64(-0.0), &ResolvedKey::Word),
        Ok(Some(&[Value::Bool(false)][..])),
        "the negative zero finds its own row"
    );
    assert_eq!(
        objects.map_at(map, Value::I64(0), &ResolvedKey::Word),
        Ok(None),
        "an int key never matches a float key"
    );
}

/// A NaN scalar key is reflexive: one NaN payload stores one row, a
/// second store over the same payload overwrites that row (the count
/// stays one), the row reads back, and a distinct NaN payload is a
/// different key with its own row.
#[test]
fn a_nan_scalar_key_round_trips_through_its_own_row() {
    let mut objects = Objects::new(FIBER_ROOT);
    let nan = f64::NAN;
    let payloaded = f64::from_bits(0x7ff8_0000_0000_0001);
    let map = objects.alloc_map();
    objects
        .set_map(map, Value::F64(nan), &ResolvedKey::Word, &[Value::I64(1)])
        .expect("the NaN key stores");
    objects
        .set_map(map, Value::F64(nan), &ResolvedKey::Word, &[Value::I64(2)])
        .expect("the same NaN payload overwrites its row");
    assert_eq!(objects.map_len(map), Ok(1), "the overwrite kept one row");
    assert_eq!(
        objects.map_at(map, Value::F64(nan), &ResolvedKey::Word),
        Ok(Some(&[Value::I64(2)][..])),
        "the NaN key finds its overwritten row"
    );
    objects
        .set_map(map, Value::F64(payloaded), &ResolvedKey::Word, &[
            Value::I64(3),
        ])
        .expect("the payloaded NaN stores its own row");
    assert_eq!(
        objects.map_len(map),
        Ok(2),
        "a distinct NaN payload is a distinct key"
    );
    assert_eq!(
        objects.map_at(map, Value::F64(payloaded), &ResolvedKey::Word),
        Ok(Some(&[Value::I64(3)][..])),
        "the payloaded NaN finds its own row"
    );
}

/// A string object hashes its content once for its whole life: the
/// first probe builds the cache the later ones (and a store) answer
/// from, and the cached value is the content's own hash, so a fresh
/// equal-content object still finds the row.
#[test]
fn a_string_object_caches_its_content_hash() {
    let mut objects = Objects::new(FIBER_ROOT);
    let key = objects.alloc_str("cached".to_owned());
    let cached = |objects: &Objects| match objects.payload_of(key) {
        Some(Object::Str(s)) => s.hash.get(),
        other => panic!("a string object, got {other:?}"),
    };
    assert_eq!(cached(&objects), None, "nothing hashed the text yet");
    let map = objects.alloc_map();
    objects
        .set_map(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, key)),
            &ResolvedKey::Word,
            &[Value::I64(1)],
        )
        .expect("the map accepts the string key");
    assert_eq!(
        cached(&objects),
        Some(text_hash("cached")),
        "the first probe cached the content hash"
    );
    // a second map answers from the same cache, and the fresh
    // equal-content object finds the row it stored
    let other = objects.alloc_map();
    let fresh = objects.alloc_str("cached".to_owned());
    objects
        .set_map(
            other,
            Value::Ref(RefId::new(FIBER_ROOT, fresh)),
            &ResolvedKey::Word,
            &[Value::I64(2)],
        )
        .expect("the second map accepts the same content");
    assert_eq!(
        objects.map_at(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, fresh)),
            &ResolvedKey::Word
        ),
        Ok(Some(&[Value::I64(1)][..]))
    );
    assert_eq!(
        objects.map_at(
            other,
            Value::Ref(RefId::new(FIBER_ROOT, key)),
            &ResolvedKey::Word
        ),
        Ok(Some(&[Value::I64(2)][..]))
    );
    assert_eq!(cached(&objects), Some(text_hash("cached")));
}

/// A non-string reference key matches by identity, and the kinds never
/// mix: the same word finds its row, another reference object misses,
/// and neither class matches a key of the other.
#[test]
fn a_reference_key_matches_by_identity_alone() {
    let mut objects = Objects::new(FIBER_ROOT);
    let map = objects.alloc_map();
    let identity = objects.alloc_list(Vec::new());
    let text = objects.alloc_str("5".to_owned());
    objects
        .set_map(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, identity)),
            &ResolvedKey::Word,
            &[Value::I64(9)],
        )
        .expect("the map accepts a reference key");
    objects
        .set_map(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, text)),
            &ResolvedKey::Word,
            &[Value::I64(5)],
        )
        .expect("the map accepts a string key");
    assert_eq!(
        objects.map_at(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, identity)),
            &ResolvedKey::Word
        ),
        Ok(Some(&[Value::I64(9)][..])),
        "the same reference word names its row"
    );
    let other_identity = objects.alloc_list(Vec::new());
    assert_eq!(
        objects.map_at(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, other_identity)),
            &ResolvedKey::Word
        ),
        Ok(None),
        "another object of the same kind is a different key"
    );
    assert_eq!(
        objects.map_at(map, Value::I64(5), &ResolvedKey::Word),
        Ok(None),
        "a scalar key never matches a reference key"
    );
    // the identity probe over the string key misses: the classes never
    // mix, whatever the filter says
    let opaque = ResolvedKey::Opaque;
    assert_eq!(
        objects.map_at(map, Value::Ref(RefId::new(FIBER_ROOT, text)), &opaque),
        Ok(None),
        "an identity probe never matches a stored string key"
    );
}

/// The row index keeps every row reachable as the map grows: 80 rows
/// pass the rebuilds, each answers through the index (a fresh
/// equal-content string object included), the neighbouring keys miss,
/// and a repeated key overwrites in place without a second row.
#[test]
fn the_row_index_holds_every_row_across_growth_and_overwrites() {
    let mut objects = Objects::new(FIBER_ROOT);
    let map = objects.alloc_map();
    for i in 0..40i64 {
        objects
            .set_map(map, Value::I64(i), &ResolvedKey::Word, &[Value::I64(i * 2)])
            .expect("the map accepts a scalar key");
        let key = objects.alloc_str(format!("key{i}"));
        objects
            .set_map(
                map,
                Value::Ref(RefId::new(FIBER_ROOT, key)),
                &ResolvedKey::Word,
                &[Value::I64(i)],
            )
            .expect("the map accepts a string key");
        objects.dec(key).expect("the caller drops its key count");
    }
    let shape = match objects.payload_of(map) {
        Some(Object::Map(data)) => {
            assert_eq!(data.keys.len(), 80);
            assert!(data.slots.len().is_power_of_two());
            assert!(
                data.slots.len() >= data.keys.len() * 2,
                "the load factor stays at most one half"
            );
            assert_eq!(
                data.slots.iter().filter(|slot| **slot != ROW_NONE).count(),
                data.keys.len(),
                "every row claims exactly one index slot"
            );
            data.slots.len()
        },
        _ => panic!("the map is live"),
    };
    assert!(shape >= 160, "the index grew with the rows");
    for i in 0..40i64 {
        assert_eq!(
            objects.map_at(map, Value::I64(i), &ResolvedKey::Word),
            Ok(Some(&[Value::I64(i * 2)][..]))
        );
        assert_eq!(
            objects.map_at(map, Value::I64(i + 1000), &ResolvedKey::Word),
            Ok(None),
            "a key absent from the map misses"
        );
        // a fresh object of the same content names the stored row
        let hit = objects.alloc_str(format!("key{i}"));
        assert_eq!(
            objects.map_at(
                map,
                Value::Ref(RefId::new(FIBER_ROOT, hit)),
                &ResolvedKey::Word
            ),
            Ok(Some(&[Value::I64(i)][..]))
        );
        objects.dec(hit).expect("the caller drops its probe count");
        let miss = objects.alloc_str(format!("missing{i}"));
        assert_eq!(
            objects.map_at(
                map,
                Value::Ref(RefId::new(FIBER_ROOT, miss)),
                &ResolvedKey::Word
            ),
            Ok(None)
        );
        objects.dec(miss).expect("the caller drops its probe count");
    }
    // the repeated keys overwrite: the row count and the index hold
    for i in 0..40i64 {
        objects
            .set_map(map, Value::I64(i), &ResolvedKey::Word, &[Value::I64(-i)])
            .expect("the content-equal key overwrites");
    }
    assert_eq!(objects.map_len(map), Ok(80));
    assert_eq!(
        objects.map_at(map, Value::I64(9), &ResolvedKey::Word),
        Ok(Some(&[Value::I64(-9)][..])),
        "the overwrite answers under the original key"
    );
}

/// A shared list decs to zero without freeing; the unique death frees
/// the list and drops its acquired element counts (a list of lists
/// dies recursively).
#[test]
fn a_list_death_drops_its_element_counts() {
    let mut objects = Objects::new(FIBER_ROOT);
    // a fresh element whose birth count is the adopting list's (the
    // producer-native construction rule)
    let s = objects.alloc_str("elem".to_owned());
    let inner = objects.alloc_list(vec![Value::Ref(RefId::new(FIBER_ROOT, s))]);
    assert_eq!(objects.rc_at(s), Ok(1), "the adoption keeps the one count");
    let outer = objects.concat_lists(inner, inner).expect("both lists live");
    // the outer list acquired one count per copied element word
    assert_eq!(objects.rc_at(s), Ok(3));
    objects.dec(inner).expect("one owner of inner drops");
    assert_eq!(objects.rc_at(s), Ok(2), "inner still lives in outer");
    objects.dec(outer).expect("the outer's owner drops");
    assert!(objects.is_empty(), "the recursive death drains the heap");
}

/// A closure object carries its header FuncRef plus the moved-in
/// capture block: a shared copy incs one count, the unique death
/// drops one count per `Ref` capture, and wrong-kind reads name no
/// object.
#[test]
fn closures_carry_the_header_and_retain_their_captures() {
    let mut objects = Objects::new(FIBER_ROOT);
    let id = objects.alloc_closure(FuncRef::new(3, 4), vec![Value::I64(9)]);
    assert_eq!(
        objects.closure_at(id),
        Ok((FuncRef::new(3, 4), &[Value::I64(9)][..])),
        "the header word and the capture block read back"
    );
    // a closure is not a string or a list
    assert_eq!(objects.str_at(id), Err(Trap::UnknownObject { obj: id }));
    assert_eq!(objects.list_at(id), Err(Trap::UnknownObject { obj: id }));
    // a string is not a closure
    let s = objects.intern("cap");
    assert_eq!(objects.closure_at(s), Err(Trap::UnknownObject { obj: s }));
    // the shared copy is one count on the closure itself
    objects.inc(id).expect("a shared lambda copy incs once");
    assert_eq!(objects.rc_at(id), Ok(2));
    objects.dec(id).expect("the shared copy drops");
    assert_eq!(objects.rc_at(id), Ok(1));
}

/// A closure's unique death frees the object and drops the moved-in
/// capture counts: a `Ref` capture's object dies with it, the same
/// retain contract a list carries.
#[test]
fn a_closure_death_drops_its_capture_counts() {
    let mut objects = Objects::new(FIBER_ROOT);
    let s = objects.alloc_str("cap".to_owned());
    // the moved-in word keeps its count: the closure owns it now
    let id = objects.alloc_closure(FuncRef::new(0, 0), vec![Value::Ref(RefId::new(
        FIBER_ROOT, s,
    ))]);
    assert_eq!(objects.rc_at(s), Ok(1));
    objects.dec(id).expect("the unique owner drops");
    assert_eq!(objects.rc_at(s), Err(Trap::UnknownObject { obj: s }));
    assert!(objects.is_empty(), "the capture died with the closure");
}

/// A map death drops one count per stored `Ref` word — keys and
/// values both, the retain contract the list carries: the map's own
/// acquired counts die with it, and the heap drains once the
/// caller's counts drop too.
#[test]
fn a_map_death_drops_its_pair_counts() {
    let mut objects = Objects::new(FIBER_ROOT);
    let map = objects.alloc_map();
    let key = objects.alloc_str("host".to_owned());
    let value = objects.alloc_str("localhost".to_owned());
    objects
        .set_map(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, key)),
            &ResolvedKey::Word,
            &[Value::Ref(RefId::new(FIBER_ROOT, value))],
        )
        .expect("the map accepts the pair");
    // the store acquired one count per stored Ref word, on top of the
    // caller's own
    assert_eq!(objects.rc_at(key), Ok(2));
    assert_eq!(objects.rc_at(value), Ok(2));
    // the overwrite drops the replaced value's acquired count and
    // keeps the key's
    objects
        .set_map(
            map,
            Value::Ref(RefId::new(FIBER_ROOT, key)),
            &ResolvedKey::Word,
            &[Value::I64(8080)],
        )
        .expect("the content-equal key overwrites");
    assert_eq!(objects.rc_at(value), Ok(1));
    assert_eq!(objects.rc_at(key), Ok(2));
    let other = objects.alloc_str("port".to_owned());
    objects
        .set_map(map, Value::I64(1), &ResolvedKey::Word, &[Value::Ref(
            RefId::new(FIBER_ROOT, other),
        )])
        .expect("the second entry adopts the scalar key");
    assert_eq!(objects.rc_at(other), Ok(2));
    // the death drops exactly the map's acquired counts, both pairs'
    // Ref words
    objects.dec(map).expect("the map's owner drops");
    assert_eq!(objects.rc_at(key), Ok(1));
    assert_eq!(objects.rc_at(value), Ok(1));
    assert_eq!(objects.rc_at(other), Ok(1));
    // the caller's own counts drop last: the heap drains
    objects.dec(key).expect("the caller drops the key");
    objects
        .dec(value)
        .expect("the caller drops the replaced value");
    objects
        .dec(other)
        .expect("the caller drops the second value");
    assert!(objects.is_empty(), "the pair words died with the map");
}

/// A concat over disagreeing non-empty strides names the right operand
/// with its own stride and the width the left side staged -- lowered
/// code cannot build the shape (the checker holds one element type
/// per list value), so the trap is the hand-assembled frame's
/// diagnostic and this pins what it says. The in-place pair runs
/// first; the routed cross-store pair answers the same attribution.
#[test]
fn a_concat_of_disagreeing_strides_names_the_right_operand() {
    let mut objects = Objects::new(FIBER_ROOT);
    let one = objects.alloc_list(vec![Value::I64(1)]);
    let pair = objects.alloc_list_strided(vec![Value::I64(2), Value::I64(3)], 2);
    assert_eq!(
        objects.concat_lists(one, pair),
        Err(Trap::ElementStride {
            obj: pair,
            stride: 2,
            given: 1,
        })
    );

    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let front = current.alloc_list(vec![Value::I64(1)]);
    let back = pool[other.index()]
        .objects
        .alloc_list_strided(vec![Value::I64(2), Value::I64(3)], 2);
    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    assert_eq!(
        heaps.concat_lists(RefId::new(FIBER_ROOT, front), RefId::new(other, back)),
        Err(Trap::ElementStride {
            obj: back,
            stride: 2,
            given: 1,
        })
    );
}

/// The span pool's retention: only buffers up to its widest class are
/// kept, one bucket per class, each bucket capped, the retained words
/// capped, and a buffer wider than the pool frees normally.
#[test]
fn the_span_pool_caps_its_retention() {
    let mut pool = SpanPool::default();
    for _ in 0..SPAN_POOL_PER_BUCKET + 4 {
        pool.release(Vec::with_capacity(4));
    }
    assert_eq!(pool.len(), SPAN_POOL_PER_BUCKET, "a bucket keeps its cap");
    for _ in 0..SPAN_POOL_PER_BUCKET + 4 {
        pool.release(Vec::with_capacity(SPAN_POOL_MAX_CAPACITY + 1));
    }
    assert_eq!(
        pool.len(),
        SPAN_POOL_PER_BUCKET,
        "a span wider than the pool is not kept"
    );
    // a request takes its own class's buffer, and a class with none
    // left answers a fresh span of that class
    assert_eq!(pool.take(3).capacity(), 4);
    assert_eq!(
        pool.take(2).capacity(),
        2,
        "another class allocates its own"
    );
    assert_eq!(
        pool.take(SPAN_POOL_MAX_CAPACITY + 1).capacity(),
        SPAN_POOL_MAX_CAPACITY + 1,
        "past the widest class a builder allocates exactly"
    );
    assert_eq!(pool.len(), SPAN_POOL_PER_BUCKET - 1);
}

/// A released span is widened to its class, so the buffer answers any
/// request the class covers, and the retained words stay under the
/// pool's total cap however many classes fill up.
#[test]
fn a_released_span_widens_to_its_class_and_the_pool_caps_its_words() {
    let mut pool = SpanPool::default();
    pool.release(Vec::with_capacity(3));
    assert_eq!(pool.take(4).capacity(), 4, "class 2 serves four words");
    for class in 0..SPAN_POOL_CLASSES {
        for _ in 0..SPAN_POOL_PER_BUCKET {
            pool.release(Vec::with_capacity(SpanPool::class_capacity(class)));
        }
    }
    assert!(
        pool.retained_words() <= SPAN_POOL_MAX_RETAINED_WORDS,
        "the retained words stay under the pool's cap"
    );
}

/// A list whose span grows a word per build keeps taking the buffer
/// its own predecessor returned: the store maps one span per class for
/// the whole ladder, so the growing copy never pays the OS a fresh
/// span it then hands back on the displaced list's death.
#[test]
fn a_growing_list_reuses_the_span_its_predecessor_returned() {
    let mut current = Objects::new(FIBER_ROOT);
    let mut live = current.alloc_list(Vec::new());
    for width in 1..=600 {
        let mut elems = current.span_buffer(width);
        assert!(
            elems.capacity() >= width,
            "the pooled span has room for the build"
        );
        elems.resize(width, Value::I64(1));
        let fresh = current.alloc_list(elems);
        current.dec(live).expect("the displaced list's owner drops");
        live = fresh;
        assert!(
            current.spans_buffered() <= 2 * SPAN_POOL_CLASSES,
            "the ladder keeps at most two spans per class, not one per build"
        );
    }
    assert_eq!(current.dec(live), Ok(()));
    assert!(current.is_empty(), "the ladder died whole");
    assert!(
        current.spans_buffered() > 0,
        "the ladder's spans wait in the store's pool"
    );
    assert_eq!(
        Objects::new(FIBER_ROOT).spans_buffered(),
        0,
        "the pool belongs to the store and a fresh store keeps nothing"
    );
}

/// A dead list's span returns to the pool cleared: the next builder
/// that takes it cannot read its previous owner's words.
#[test]
fn a_dead_lists_span_returns_to_the_pool_cleared() {
    let mut current = Objects::new(FIBER_ROOT);
    let list = current.alloc_list(vec![Value::I64(7), Value::I64(8)]);
    current.dec(list).expect("the list's owner drops");
    assert!(current.is_empty(), "the list freed whole");
    assert_eq!(current.spans_buffered(), 1, "its span returned to the pool");
    let mut buffer = current.span_buffer(2);
    assert!(buffer.is_empty(), "a pooled span arrives cleared");
    buffer.push(Value::I64(9));
    assert_eq!(buffer, vec![Value::I64(9)]);
}

/// A guarded fact's band tests every level's tag word: the member arm
/// answers the innermost member's window, and a mismatch on either the
/// outer or the inner level answers none (the error arm releases its
/// held counts alone).
#[test]
fn a_nested_guard_band_tests_every_level() {
    let fact = ChanHook {
        version: VersionIdx(0),
        module: 0,
        func: 0,
        width: 3,
        guard: Some(HookGuard {
            members: vec![(4, 0), (7, 1)],
            span: 2,
            width: 1,
        }),
    };
    let member = [Value::Tag(4), Value::Tag(7), Value::I64(1)];
    assert_eq!(
        fact.member_args(&member),
        Some(&[Value::I64(1)][..]),
        "both levels hold"
    );
    let outer = [Value::Tag(4), Value::Tag(9), Value::I64(1)];
    assert_eq!(fact.member_args(&outer), None, "the inner level misses");
    let inner = [Value::Tag(9), Value::Tag(7), Value::I64(1)];
    assert_eq!(fact.member_args(&inner), None, "the outer level misses");
}

/// The mutating list members' count rule over the door: a unique count
/// answers the receiver's own word and the append lands in place, a
/// shared count answers a fresh copy the append lands on (the sibling's
/// span staying as it was). Either answer carries exactly one count, the
/// word the member's re-store adopts, so the heap drains once the
/// replaced word's claim dies.
#[test]
fn the_list_mutation_door_copies_at_a_shared_count_and_reuses_at_a_unique_one() {
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT)];
    let word = |id: u32| RefId::new(FIBER_ROOT, id);
    let unique = word(current.alloc_list(vec![Value::I64(1)]));
    let (target, unique_answer) = {
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        let (target, answer) = heaps
            .list_mutation_word(unique)
            .expect("the unique-count door answers");
        heaps
            .push_list(target, &[Value::I64(2)])
            .expect("the append lands");
        (target, answer)
    };
    let Value::Ref(unique_answer) = unique_answer else {
        unreachable!("the door answers a reference word");
    };
    assert_eq!(target, unique, "the unique receiver mutates in place");
    assert_eq!(
        unique_answer, unique,
        "the answer is the receiver's own word"
    );
    assert_eq!(
        current.rc_at(unique.id()),
        Ok(2),
        "the birth count and the answer's"
    );
    assert_eq!(
        current.list_at(unique.id()),
        Ok(&[Value::I64(1), Value::I64(2)][..]),
        "the append landed in place"
    );

    let shared = word(current.alloc_list(vec![Value::I64(1)]));
    let (copy, shared_answer) = {
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        heaps.inc(shared).expect("the second alias claims a share");
        let (copy, answer) = heaps
            .list_mutation_word(shared)
            .expect("the shared-count door answers");
        heaps
            .push_list(copy, &[Value::I64(2)])
            .expect("the append lands");
        (copy, answer)
    };
    let Value::Ref(shared_answer) = shared_answer else {
        unreachable!("the door answers a reference word");
    };
    assert_ne!(copy, shared, "the shared receiver's answer is a fresh copy");
    assert_eq!(shared_answer, copy, "the answer is the copy's own word");
    assert_eq!(
        current.rc_at(shared.id()),
        Ok(2),
        "the receiver and its alias"
    );
    assert_eq!(
        current.rc_at(copy.id()),
        Ok(1),
        "the copy's birth count is the answer's"
    );
    assert_eq!(
        current.list_at(shared.id()),
        Ok(&[Value::I64(1)][..]),
        "the sibling never sees the write"
    );
    assert_eq!(
        current.list_at(copy.id()),
        Ok(&[Value::I64(1), Value::I64(2)][..]),
        "the copy took the write"
    );

    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    heaps.dec(unique_answer).expect("the answer drops");
    heaps.dec(unique).expect("the receiver drops");
    heaps.dec(shared_answer).expect("the copy's answer drops");
    heaps.dec(shared).expect("the alias drops");
    heaps.dec(shared).expect("the receiver drops");
    assert!(
        current.is_empty(),
        "the door leaves no count behind on either path"
    );
}

/// [`the_list_mutation_door_copies_at_a_shared_count_and_reuses_at_a_unique_one`]'s
/// map shape: the row store behind `map_mutation_word` lands on the
/// receiver at a unique count and on a fresh copy at a shared one, the
/// sibling's rows untouched.
#[test]
fn the_map_mutation_door_copies_at_a_shared_count_and_reuses_at_a_unique_one() {
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT)];
    let word = |id: u32| RefId::new(FIBER_ROOT, id);
    let unique = word(current.alloc_map());
    let (target, unique_answer) = {
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        heaps
            .set_map(unique, Value::I64(1), &[Value::I64(10)])
            .expect("the row stores");
        let (target, answer) = heaps
            .map_mutation_word(unique)
            .expect("the unique-count door answers");
        heaps
            .set_map(target, Value::I64(2), &[Value::I64(20)])
            .expect("the row stores");
        (target, answer)
    };
    let Value::Ref(unique_answer) = unique_answer else {
        unreachable!("the door answers a reference word");
    };
    assert_eq!(target, unique, "the unique receiver mutates in place");
    assert_eq!(
        unique_answer, unique,
        "the answer is the receiver's own word"
    );
    assert_eq!(
        current.rc_at(unique.id()),
        Ok(2),
        "the birth count and the answer's"
    );
    assert_eq!(
        current.map_len(unique.id()),
        Ok(2),
        "the row landed in place"
    );

    let shared = word(current.alloc_map());
    let (copy, shared_answer) = {
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        heaps
            .set_map(shared, Value::I64(1), &[Value::I64(10)])
            .expect("the row stores");
        heaps.inc(shared).expect("the second alias claims a share");
        let (copy, answer) = heaps
            .map_mutation_word(shared)
            .expect("the shared-count door answers");
        heaps
            .set_map(copy, Value::I64(2), &[Value::I64(20)])
            .expect("the row stores");
        (copy, answer)
    };
    let Value::Ref(shared_answer) = shared_answer else {
        unreachable!("the door answers a reference word");
    };
    assert_ne!(copy, shared, "the shared receiver's answer is a fresh copy");
    assert_eq!(shared_answer, copy, "the answer is the copy's own word");
    assert_eq!(
        current.rc_at(shared.id()),
        Ok(2),
        "the receiver and its alias"
    );
    assert_eq!(
        current.rc_at(copy.id()),
        Ok(1),
        "the copy's birth count is the answer's"
    );
    assert_eq!(
        current.map_len(shared.id()),
        Ok(1),
        "the sibling never sees the write"
    );
    assert_eq!(current.map_len(copy.id()), Ok(2), "the copy took the write");

    let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
    heaps.dec(unique_answer).expect("the answer drops");
    heaps.dec(unique).expect("the receiver drops");
    heaps.dec(shared_answer).expect("the copy's answer drops");
    heaps.dec(shared).expect("the alias drops");
    heaps.dec(shared).expect("the receiver drops");
    assert!(
        current.is_empty(),
        "the door leaves no count behind on either path"
    );
}

/// The store's materialized-word count: every allocation path charges its
/// payload, every payload growth charges the words it adds, and a free
/// credits nothing back — the count bounds the live payload from above,
/// which is what a capped drive reads. One word per `Value`, a string's
/// or a bytes payload's bytes at one word per `Value`, rounded up.
#[test]
fn every_allocation_path_charges_its_payload_words() {
    let mut current = Objects::new(FIBER_ROOT);
    assert_eq!(current.materialized_words(), 0);

    // a list charges one word per element, the in-place append its span
    let list = current.alloc_list(vec![Value::I64(1), Value::I64(2)]);
    assert_eq!(current.materialized_words(), 2);
    current
        .push_list(list, &[Value::I64(3)])
        .expect("the append");
    assert_eq!(current.materialized_words(), 3);
    current
        .insert_list(list, 0, &[Value::I64(4)])
        .expect("the insert");
    assert_eq!(current.materialized_words(), 4);

    // a map charges each fresh row's key and value words, never the
    // replaced row
    let map = current.alloc_map();
    current
        .set_map(map, Value::I64(1), &ResolvedKey::Word, &[Value::I64(2)])
        .expect("the row stores");
    assert_eq!(current.materialized_words(), 6);
    current
        .set_map(map, Value::I64(1), &ResolvedKey::Word, &[Value::I64(3)])
        .expect("the row replaces");
    assert_eq!(current.materialized_words(), 6);

    // a string or a bytes payload charges its bytes at one word per
    // `Value`, rounded up (17 bytes is two words)
    let text = current.alloc_str("abcdefghijklmnopq".to_owned());
    assert_eq!(current.materialized_words(), 8);
    let bytes = current.alloc_bytes(vec![0_u8; 17].into_boxed_slice());
    assert_eq!(current.materialized_words(), 10);

    // a channel charges its buffer, a container its held span (a replace
    // charges only a wider span's extra words), a closure its captures,
    // an arena each inserted element
    let chan = current.alloc_chan(4);
    current
        .chan_deposit(chan, &[Value::I64(1)], None)
        .expect("the deposit");
    assert_eq!(current.materialized_words(), 11);
    let cell = current.alloc_cell(vec![Value::I64(1)], None);
    current
        .set_cell(cell, &[Value::I64(1), Value::I64(2)], None)
        .expect("the store");
    assert_eq!(current.materialized_words(), 13);
    let closure = current.alloc_closure(FuncRef::new(0, 0), vec![Value::I64(1)]);
    assert_eq!(current.materialized_words(), 14);
    let arena = current.alloc_arena().expect("the arena allocates");
    current
        .arena_insert(arena, &[Value::I64(1)])
        .expect("the insert");
    assert_eq!(current.materialized_words(), 15);

    // a free credits nothing back: the count stands as the whole heap's
    // materialized payload
    for word in [list, map, text, bytes, chan, cell, closure, arena] {
        current.dec(word).expect("the object drops");
    }
    assert!(current.is_empty(), "every object died with its count");
    assert_eq!(
        current.materialized_words(),
        15,
        "the frees credit nothing back"
    );
}

/// A `Ref` word naming an object this store already freed: the hand-built
/// span a typed source can never stage, the seam's own refusal probe.
fn dead_word(objects: &mut Objects) -> RefId {
    let id = objects.alloc_str("gone".to_owned());
    objects.dec(id).expect("the probe's word frees");
    RefId::new(FIBER_ROOT, id)
}

/// Every hooked store acquires one count per `Ref` word of the span it is
/// about to adopt, so a word naming no live object refuses the whole span
/// and the counts the earlier words took release: the refused store leaves
/// no edge behind for the span it never adopts, and its payload stays as
/// it was.
#[test]
fn a_refused_list_store_releases_the_counts_the_span_already_took() {
    let mut objects = Objects::new(FIBER_ROOT);
    let held = objects.alloc_str("held".to_owned());
    let held_word = RefId::new(FIBER_ROOT, held);
    let appended = objects.alloc_list(Vec::new());
    let replaced = objects.alloc_list_strided(vec![Value::I64(1), Value::I64(2)], 2);
    let spliced = objects.alloc_list(Vec::new());
    let dead = dead_word(&mut objects);
    let refused = [Value::Ref(held_word), Value::Ref(dead)];
    let trap = Err(Trap::UnknownObject { obj: dead.id() });
    assert_eq!(objects.push_list(appended, &refused), trap);
    assert_eq!(objects.rc_at(held), Ok(1), "the append released its edge");
    assert_eq!(
        objects.list_at(appended),
        Ok(&[][..]),
        "the refused span never stored"
    );
    assert_eq!(objects.set_list(replaced, 0, &refused), trap);
    assert_eq!(objects.rc_at(held), Ok(1), "the replace released its edge");
    assert_eq!(
        objects.list_at(replaced),
        Ok(&[Value::I64(1), Value::I64(2)][..]),
        "the replaced span stays"
    );
    assert_eq!(objects.insert_list(spliced, 0, &refused), trap);
    assert_eq!(objects.rc_at(held), Ok(1), "the insert released its edge");
    assert_eq!(
        objects.list_at(spliced),
        Ok(&[][..]),
        "the refused span never spliced"
    );
}

/// [`a_refused_list_store_releases_the_counts_the_span_already_took`]
/// over the owning container's whole-span store.
#[test]
fn a_refused_cell_store_releases_the_counts_the_span_already_took() {
    let mut objects = Objects::new(FIBER_ROOT);
    let held = objects.alloc_str("held".to_owned());
    let cell = objects.alloc_cell(vec![Value::I64(1)], None);
    let dead = dead_word(&mut objects);
    assert_eq!(
        objects.set_cell(
            cell,
            &[Value::Ref(RefId::new(FIBER_ROOT, held)), Value::Ref(dead)],
            None
        ),
        Err(Trap::UnknownObject { obj: dead.id() })
    );
    assert_eq!(objects.rc_at(held), Ok(1), "the store released its edge");
    assert_eq!(
        objects.cell_words(cell),
        Ok(ElementSpan::One(Value::I64(1))),
        "the refused span never stored"
    );
}

/// [`a_refused_list_store_releases_the_counts_the_span_already_took`]
/// over the arena's element store.
#[test]
fn a_refused_arena_insert_releases_the_counts_the_span_already_took() {
    let mut objects = Objects::new(FIBER_ROOT);
    let held = objects.alloc_str("held".to_owned());
    let arena = objects.alloc_arena().expect("the arena allocates");
    let dead = dead_word(&mut objects);
    assert_eq!(
        objects.arena_insert(arena, &[
            Value::Ref(RefId::new(FIBER_ROOT, held)),
            Value::Ref(dead)
        ]),
        Err(Trap::UnknownObject { obj: dead.id() })
    );
    assert_eq!(objects.rc_at(held), Ok(1), "the insert released its edge");
    assert_eq!(
        objects.arena_len(arena),
        Ok(0),
        "the slot never took a span"
    );
}

/// [`a_refused_list_store_releases_the_counts_the_span_already_took`]
/// over the channel's deposit seam.
#[test]
fn a_refused_chan_deposit_releases_the_counts_the_span_already_took() {
    let mut objects = Objects::new(FIBER_ROOT);
    let held = objects.alloc_str("held".to_owned());
    let chan = objects.alloc_chan(2);
    let dead = dead_word(&mut objects);
    assert_eq!(
        objects.chan_deposit(
            chan,
            &[
                Value::I64(1),
                Value::Ref(RefId::new(FIBER_ROOT, held)),
                Value::Ref(dead)
            ],
            None
        ),
        Err(Trap::UnknownObject { obj: dead.id() })
    );
    assert_eq!(objects.rc_at(held), Ok(1), "the deposit released its edge");
    assert_eq!(objects.chan_pop(chan), Ok(None), "the buffer never took it");
}

/// The arena identity mint saturates into a refusal, never a wrap: the
/// last identity below the ceiling still mints, the counter's saturated
/// word refuses the next allocation (a wrapped mint would reuse a live
/// arena's identity and a stale reference would pass the deref check),
/// and the refusal leaves the word saturated.
#[test]
fn the_arena_mint_saturates_into_a_refusal_never_a_wrap() {
    let mut objects = Objects::new(FIBER_ROOT);
    objects.arena_mint = u32::MAX - 1;
    let arena = objects.alloc_arena().expect("the last identity mints");
    assert_eq!(objects.arena_mint, u32::MAX, "the counter sits saturated");
    assert_eq!(
        objects.alloc_arena(),
        Err(Trap::ArenaMintExhausted),
        "a further mint would reuse a live identity, so it refuses"
    );
    assert_eq!(
        objects.arena_mint,
        u32::MAX,
        "the refusal keeps the word saturated"
    );
    objects.dec(arena).expect("the arena drops");
    assert!(objects.is_empty(), "nothing outlives the store word");
}
