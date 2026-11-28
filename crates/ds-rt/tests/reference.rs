//! The checked reference's word layout: the two `I64` slots pack four 32-bit
//! halves in a fixed order, every accessor reads its own half back, and the
//! halves stay independent (one field at its maximum never bleeds into its
//! neighbour).

use ds_rt::Reference;

#[test]
fn the_layout_round_trips_through_the_two_slots() {
    let reference = Reference::pack(7, 3, 0xdead_beef, 2);
    assert_eq!(
        (
            reference.arena(),
            reference.slot(),
            reference.mint(),
            reference.generation()
        ),
        (7, 3, 0xdead_beef, 2)
    );
    // word 0 holds `arena: u32 | slot: u32`, word 1 `mint: u32 | generation: u32`
    assert_eq!(reference.words(), [
        7 | (3_i64 << 32),
        0xdead_beef | (2_i64 << 32)
    ]);
    assert_eq!(Reference::from_words(reference.words()), reference);
}

#[test]
fn the_halves_stay_independent() {
    // each half at its maximum: the other half of its slot stays zero
    let high = Reference::pack(0, u32::MAX, 0, u32::MAX);
    assert_eq!((high.arena(), high.mint()), (0, 0));
    let low = Reference::pack(u32::MAX, 0, u32::MAX, 0);
    assert_eq!((low.slot(), low.generation()), (0, 0));
    // every field reads back at the full 32-bit width
    let full = Reference::pack(u32::MAX, u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(
        (full.arena(), full.slot(), full.mint(), full.generation()),
        (u32::MAX, u32::MAX, u32::MAX, u32::MAX)
    );
    // a field's maximum rides its own slot half alone
    assert_eq!(high.words(), [
        i64::from(u32::MAX) << 32,
        i64::from(u32::MAX) << 32
    ]);
    assert_eq!(low.words(), [i64::from(u32::MAX), i64::from(u32::MAX)]);
}
