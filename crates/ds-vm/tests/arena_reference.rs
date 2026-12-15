//! The checked reference over the arena store: a live handle mints a reference
//! (the arena's identity mint riding beside the slot path), the deref runs the
//! O(1) check and answers the element's span with no count moved. The pins
//! here are: a mint reads back, a removal deads the reference and the check
//! names the slot's new generation, the arena's death answers `UnknownObject`,
//! a freed-and-reused arena id answers a reused cause, and the one-word
//! element policy stays unchanged.

use ds_vm::{
    FIBER_ROOT, RefId, StaleReferenceCause, Trap, Value,
    object::{ElementSpan, Objects},
};

#[test]
fn a_mint_reads_back_and_the_deref_moves_no_count() {
    let mut objects = Objects::new(FIBER_ROOT);
    let text = objects.alloc_str("payload".to_owned());
    let arena = objects.alloc_arena().expect("the arena allocates");
    let handle = objects
        .arena_insert(arena, &[Value::Ref(RefId::new(FIBER_ROOT, text))])
        .expect("the element stores");
    let reference = objects
        .arena_ref(arena, handle)
        .expect("a live handle mints");
    assert_eq!(
        (reference.arena(), reference.slot(), reference.generation()),
        (arena, 0, 0)
    );
    // the mint names the arena object: a second arena mints its own identity
    let second = objects.alloc_arena().expect("the arena allocates");
    let second_handle = objects
        .arena_insert(second, &[Value::I64(0)])
        .expect("the scalar element stores");
    let second_ref = objects
        .arena_ref(second, second_handle)
        .expect("the second arena mints too");
    assert_ne!(
        reference.mint(),
        second_ref.mint(),
        "one store's arenas carry distinct identities"
    );
    // the deref reads the element and moves no count: the arena's edge stands
    assert_eq!(
        objects.arena_deref(reference),
        Ok(ElementSpan::One(Value::Ref(RefId::new(FIBER_ROOT, text))))
    );
    assert_eq!(
        objects.rc_at(text),
        Ok(2),
        "the caller's share and the arena's"
    );
    objects.dec(second).expect("the second arena drops");
    objects.dec(arena).expect("the arena's owner drops");
    assert_eq!(objects.rc_at(text), Ok(1), "the arena's edge released");
    objects.dec(text).expect("the caller drops its word");
    assert!(objects.is_empty(), "nothing outlives the two store words");
}

#[test]
fn a_removal_retires_the_reference_and_names_the_new_generation() {
    let mut objects = Objects::new(FIBER_ROOT);
    let arena = objects.alloc_arena().expect("the arena allocates");
    let handle = objects
        .arena_insert(arena, &[Value::I64(11)])
        .expect("the element stores");
    let reference = objects
        .arena_ref(arena, handle)
        .expect("the live handle mints");
    assert_eq!(
        objects.arena_deref(reference),
        Ok(ElementSpan::One(Value::I64(11)))
    );
    objects
        .arena_remove(arena, handle)
        .expect("the live handle retires the slot");
    let stale = |current| {
        Err(Trap::StaleReference {
            arena,
            slot: 0,
            mint: reference.mint(),
            generation: 0,
            cause: StaleReferenceCause::Retired { current },
        })
    };
    assert_eq!(objects.arena_deref(reference), stale(1));
    // the reuse inserts under the bumped generation: the stale reference
    // still remembers generation 0 and the check names the standing one
    let reused = objects
        .arena_insert(arena, &[Value::I64(12)])
        .expect("the retired slot takes the reuse");
    assert_eq!(reused >> 32, 1, "slot 0, the bumped generation");
    assert_eq!(objects.arena_deref(reference), stale(1));
    let fresh = objects
        .arena_ref(arena, reused)
        .expect("the reused slot mints");
    assert_eq!(
        (fresh.slot(), fresh.generation()),
        (0, 1),
        "the fresh reference remembers the bumped generation"
    );
    assert_eq!(
        objects.arena_deref(fresh),
        Ok(ElementSpan::One(Value::I64(12)))
    );
}

#[test]
fn the_arenas_death_answers_unknown_object() {
    let mut objects = Objects::new(FIBER_ROOT);
    let arena = objects.alloc_arena().expect("the arena allocates");
    let handle = objects
        .arena_insert(arena, &[Value::I64(1)])
        .expect("the element stores");
    let reference = objects
        .arena_ref(arena, handle)
        .expect("the live handle mints");
    objects.dec(arena).expect("the arena's only share dies");
    assert_eq!(
        objects.arena_deref(reference),
        Err(Trap::UnknownObject { obj: arena })
    );
}

#[test]
fn a_freed_and_reused_arena_id_answers_reused() {
    let mut objects = Objects::new(FIBER_ROOT);
    let arena = objects.alloc_arena().expect("the arena allocates");
    let handle = objects
        .arena_insert(arena, &[Value::I64(1)])
        .expect("the element stores");
    let reference = objects
        .arena_ref(arena, handle)
        .expect("the live handle mints");
    objects.dec(arena).expect("the arena's only share dies");
    let reused = objects.alloc_arena().expect("the arena allocates");
    assert_eq!(reused, arena, "the freed id comes back first");
    let fresh_handle = objects
        .arena_insert(reused, &[Value::I64(2)])
        .expect("the later arena takes elements");
    let fresh = objects
        .arena_ref(reused, fresh_handle)
        .expect("the later arena mints");
    assert_ne!(
        fresh.mint(),
        reference.mint(),
        "the id reuse keeps the identities apart"
    );
    assert_eq!(
        objects.arena_deref(reference),
        Err(Trap::StaleReference {
            arena,
            slot: 0,
            mint: reference.mint(),
            generation: 0,
            cause: StaleReferenceCause::Reused,
        })
    );
    assert_eq!(
        objects.arena_deref(fresh),
        Ok(ElementSpan::One(Value::I64(2)))
    );
}

#[test]
fn the_one_word_element_policy_stands() {
    let mut objects = Objects::new(FIBER_ROOT);
    let arena = objects.alloc_arena().expect("the arena allocates");
    let text = objects.alloc_str("payload".to_owned());
    let scalar = objects
        .arena_insert(arena, &[Value::I64(5)])
        .expect("the scalar element stores");
    let shared = objects
        .arena_insert(arena, &[Value::Ref(RefId::new(FIBER_ROOT, text))])
        .expect("the reference word element stores");
    for (handle, span) in [
        (scalar, Value::I64(5)),
        (shared, Value::Ref(RefId::new(FIBER_ROOT, text))),
    ] {
        let reference = objects
            .arena_ref(arena, handle)
            .expect("the live handle mints");
        assert_eq!(
            objects.arena_deref(reference),
            Ok(ElementSpan::One(span)),
            "one element word, read through the check"
        );
        assert_eq!(
            objects.arena_words(arena, handle),
            Ok(ElementSpan::One(span)),
            "the plain read answers the same one-word span"
        );
    }
    assert_eq!(objects.rc_at(text), Ok(2), "the arena's edge stands");
}
