//! The store's in-place writes over an existing span: the incoming span
//! overwrites the payload word for word and the store releases exactly
//! the replaced span's `Ref` counts, one per held word. The pins are the
//! counts around each store — the incoming word's own count stays the
//! caller's, the displaced one drops by the store's release — plus the
//! payload the write leaves behind and the heap draining once the last
//! owner drops.

use ds_vm::{
    FIBER_ROOT, Value,
    object::{Objects, ResolvedKey},
    value::RefId,
};

/// One held word naming object `id` in the root store.
fn held(id: u32) -> Value {
    Value::Ref(RefId::new(FIBER_ROOT, id))
}

#[test]
fn a_list_set_releases_only_the_replaced_held_word() {
    let mut objects = Objects::new(FIBER_ROOT);
    let a = objects.alloc_str("a".to_owned());
    let b = objects.alloc_str("b".to_owned());
    objects.inc(a).expect("the list's edge on a");
    let list = objects.alloc_list(vec![held(a)]);
    assert_eq!(objects.rc_at(a), Ok(2), "the caller's count and the edge");
    objects
        .set_list(list, 0, &[held(b)])
        .expect("the span replaces");
    assert_eq!(objects.rc_at(b), Ok(2), "the store's edge on the new word");
    assert_eq!(objects.rc_at(a), Ok(1), "the replaced edge released");
    assert_eq!(
        objects.list_at(list),
        Ok(&[held(b)][..]),
        "the incoming span landed in place"
    );
    assert_eq!(objects.list_holds_ref(list), Ok(true));
    objects.dec(list).expect("the list's owner drops");
    assert_eq!(objects.rc_at(b), Ok(1), "the list's edge died with it");
    objects.dec(a).expect("the caller drops a");
    objects.dec(b).expect("the caller drops b");
    assert!(objects.is_empty(), "the replaced word leaves no count");
}

#[test]
fn a_map_overwrite_and_its_removal_release_the_displaced_row() {
    let mut objects = Objects::new(FIBER_ROOT);
    let key = objects.alloc_str("host".to_owned());
    let value = objects.alloc_str("localhost".to_owned());
    let map = objects.alloc_map();
    objects
        .set_map(map, held(key), &ResolvedKey::Word, &[held(value)])
        .expect("the map accepts the row");
    assert_eq!(objects.rc_at(key), Ok(2), "the caller's count and the row");
    assert_eq!(
        objects.rc_at(value),
        Ok(2),
        "the caller's count and the row"
    );
    let current = objects.alloc_str("example".to_owned());
    objects
        .set_map(map, held(key), &ResolvedKey::Word, &[held(current)])
        .expect("the content-equal key overwrites");
    assert_eq!(
        objects.rc_at(value),
        Ok(1),
        "the replaced row's edge released"
    );
    assert_eq!(objects.rc_at(current), Ok(2), "the incoming row acquired");
    assert_eq!(objects.rc_at(key), Ok(2), "the key's row stands");
    assert_eq!(
        objects.map_at(map, held(key), &ResolvedKey::Word),
        Ok(Some(&[held(current)][..])),
        "the overwrite landed in place"
    );
    objects
        .remove_map(map, held(key), &ResolvedKey::Word)
        .expect("the row leaves");
    assert_eq!(objects.rc_at(key), Ok(1), "the removed key released");
    assert_eq!(objects.rc_at(current), Ok(1), "the removed value released");
    assert_eq!(objects.map_len(map), Ok(0));
    objects.dec(map).expect("the map's owner drops");
    objects.dec(key).expect("the caller drops the key");
    objects
        .dec(value)
        .expect("the caller drops the replaced value");
    objects
        .dec(current)
        .expect("the caller drops the removed value");
    assert!(objects.is_empty(), "the removed row leaves no count");
}

#[test]
fn a_map_overwrite_releases_every_held_word_of_a_wider_span() {
    let mut objects = Objects::new(FIBER_ROOT);
    let map = objects.alloc_map();
    let a = objects.alloc_str("a".to_owned());
    let b = objects.alloc_str("b".to_owned());
    objects
        .set_map(map, Value::I64(1), &ResolvedKey::Word, &[
            Value::I64(7),
            held(a),
        ])
        .expect("the two-word row lands");
    assert_eq!(objects.rc_at(a), Ok(2), "the caller's count and the row");
    objects
        .set_map(map, Value::I64(1), &ResolvedKey::Word, &[
            Value::I64(8),
            held(b),
        ])
        .expect("the wider span overwrites");
    assert_eq!(
        objects.rc_at(a),
        Ok(1),
        "the replaced span's held word released"
    );
    assert_eq!(objects.rc_at(b), Ok(2), "the incoming span acquired");
    assert_eq!(
        objects.map_at(map, Value::I64(1), &ResolvedKey::Word),
        Ok(Some(&[Value::I64(8), held(b)][..])),
        "both words of the incoming span landed in place"
    );
    objects.dec(map).expect("the map's owner drops");
    assert_eq!(objects.rc_at(b), Ok(1), "the row's edge died with the map");
    objects.dec(a).expect("the caller drops the replaced word");
    objects.dec(b).expect("the caller drops the stored word");
    assert!(objects.is_empty(), "the wider span leaves no count");
}
