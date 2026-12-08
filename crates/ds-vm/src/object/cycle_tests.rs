//! The cycle collector's store-level suite: buffered candidates over
//! nonzero decs, the shadow-count pass, the garbage-set cascade, and the
//! witnesses that keep survivors alive. Every pass is forced through the
//! real trigger's cadence (`SCAN_ALLOCATIONS` alloc-and-dec iterations of a
//! fresh string, whose unique deaths register nothing, after the
//! episode's own registrations armed the gate), so the tests pin the
//! same cadence production runs.

use super::*;
use crate::fiber::{FIBER_ROOT, Fiber};

/// Forces one collection pass through the real trigger: the allocation
/// cadence gate crossed with a non-empty candidate buffer.
fn force_scan(objects: &mut Objects) {
    for _ in 0..SCAN_ALLOCATIONS {
        let id = objects.alloc_str("scan".to_owned());
        let _ = objects.dec(id);
    }
}

/// The self-referential container: a list pushed onto itself, its
/// binding dropped. Plain counting leaks it — the count rides the self
/// edge forever — and the pass frees it at the first scan.
#[test]
fn a_self_referential_list_collects_at_the_next_scan() {
    let mut current = Objects::new(FIBER_ROOT);
    let cyc = current.alloc_list(vec![]);
    let word = RefId::new(FIBER_ROOT, cyc);
    current
        .push_list(cyc, &[Value::Ref(word)])
        .expect("the self edge stores");
    assert_eq!(current.rc_at(cyc), Ok(2), "birth count plus the self edge");
    current.dec(cyc).expect("the binding drops");
    assert_eq!(
        current.rc_at(cyc),
        Ok(1),
        "the self edge is all that is left"
    );
    assert_eq!(
        current.candidates_buffered(),
        1,
        "the nonzero dec buffered it"
    );
    force_scan(&mut current);
    assert!(
        current.is_empty() && current.queued() == 0,
        "the cycle freed whole and the queues stayed quiet"
    );
}

/// The two-object cycle through the owning container: each cell holds
/// the other's word. Both bindings drop, the pass frees both seeds, and
/// the internal decs skip (a member's slot may already be threaded).
#[test]
fn a_two_object_box_cycle_collects_whole() {
    let mut current = Objects::new(FIBER_ROOT);
    let a = current.alloc_cell(vec![], None);
    current.inc(a).expect("the edge b will hold");
    let b = current.alloc_cell(vec![Value::Ref(RefId::new(FIBER_ROOT, a))], None);
    current
        .set_cell(a, &[Value::Ref(RefId::new(FIBER_ROOT, b))], None)
        .expect("the back edge stores");
    assert_eq!(current.rc_at(a), Ok(2), "birth plus b's edge");
    assert_eq!(current.rc_at(b), Ok(2), "birth plus a's edge");
    current.dec(a).expect("the binding drops");
    current.dec(b).expect("the binding drops");
    force_scan(&mut current);
    assert!(
        current.is_empty() && current.queued() == 0,
        "both members freed whatever the free order"
    );
}

/// The closure-capture cycle: a closure whose capture block names the
/// closure itself. The capture's edge count rides the creation window's
/// acquire, so the object's count stays two past its binding's death.
#[test]
fn a_closure_capturing_itself_collects() {
    let mut current = Objects::new(FIBER_ROOT);
    let f = current.alloc_closure(FuncRef::new(0, 0), vec![Value::I64(0)]);
    let word = RefId::new(FIBER_ROOT, f);
    current.inc(f).expect("the capture's edge acquire");
    current
        .replace_capture(f, 0, Value::Ref(word))
        .expect("the capture block takes the word");
    assert_eq!(current.rc_at(f), Ok(2));
    current.dec(f).expect("the binding drops");
    force_scan(&mut current);
    assert!(current.is_empty(), "the self-capturing closure freed");
}

/// The chan-payload cycle: a channel buffering a list that names the
/// channel back. The payload's fact fires exactly once — one fire, its
/// held span filtered to nothing (the whole set died in the pass), the
/// `collected` mark telling the door to skip the stale-span gate.
#[test]
fn a_chan_payload_cycle_stages_its_fact_fire_once() {
    let mut current = Objects::new(FIBER_ROOT);
    let chan = current.alloc_chan(4);
    current.inc(chan).expect("the list's edge acquire");
    let list = current.alloc_list(vec![Value::Ref(RefId::new(FIBER_ROOT, chan))]);
    let hook = ChanHook {
        version: VersionIdx(0),
        module: 0,
        func: 0,
        width: 1,
        guard: None,
    };
    current
        .chan_deposit(
            chan,
            &[Value::Ref(RefId::new(FIBER_ROOT, list))],
            Some(&hook),
        )
        .expect("the payload deposits");
    assert_eq!(current.rc_at(chan), Ok(2), "birth plus the list's edge");
    assert_eq!(current.rc_at(list), Ok(2), "birth plus the buffer's edge");
    // the send staging's own window flushes its counts, leaving the
    // buffer's edge as the payload's one holder
    current.dec(list).expect("the staging flush drops");
    current.dec(chan).expect("the binding drops");
    assert_eq!(current.rc_at(list), Ok(1), "the buffer's edge");
    force_scan(&mut current);
    assert!(
        current.is_empty() && current.queued() == 0,
        "the chan and its payload freed whole"
    );
    assert!(current.fires_pending(), "the fact survived the pass");
    let fires = current.take_fires();
    assert_eq!(fires.len(), 1, "the fact fires exactly once");
    assert!(
        fires[0].collected,
        "the door learns the pass freed the span"
    );
    assert!(
        fires[0].held.is_empty(),
        "the held span filtered its garbage member out at staging"
    );
    assert!(!current.fires_pending(), "the queue drained with the take");
}

/// The frame-held partial cycle: one member's binding stays live, so its
/// claim is a witness no scan subtracts. Both members survive the pass,
/// and the second drop — the held binding's — re-buffers and collects.
#[test]
fn a_frame_held_cycle_member_survives_the_pass() {
    let mut current = Objects::new(FIBER_ROOT);
    let a = current.alloc_cell(vec![], None);
    current.inc(a).expect("the edge b will hold");
    let b = current.alloc_cell(vec![Value::Ref(RefId::new(FIBER_ROOT, a))], None);
    current
        .set_cell(a, &[Value::Ref(RefId::new(FIBER_ROOT, b))], None)
        .expect("the back edge stores");
    // the frame holds a; b's binding drops
    current.dec(b).expect("the held-free binding drops");
    force_scan(&mut current);
    assert_eq!(current.rc_at(a), Ok(2), "the claim and b's edge kept a");
    assert_eq!(current.rc_at(b), Ok(1), "a's edge kept b");
    assert_eq!(current.len(), 2, "nothing freed while the claim stands");
    // the claim's own release closes the cycle
    current.dec(a).expect("the claim releases");
    force_scan(&mut current);
    assert!(current.is_empty(), "the re-buffered pair collected");
}

/// The cross-fiber boundary: a cycle member also held by another fiber's
/// store. The foreign count is a witness — the pass never subtracts it,
/// never reaches past the store — so the pair survives until the foreign
/// holder's own release.
#[test]
fn a_foreign_held_member_keeps_its_cycle_alive() {
    let other = FiberId(1);
    let mut current = Objects::new(FIBER_ROOT);
    let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
    let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
    let a = current.alloc_cell(vec![], None);
    current.inc(a).expect("the edge b will hold");
    let b = current.alloc_cell(vec![Value::Ref(RefId::new(FIBER_ROOT, a))], None);
    current
        .set_cell(a, &[Value::Ref(RefId::new(FIBER_ROOT, b))], None)
        .expect("the back edge stores");
    let a_word = RefId::new(FIBER_ROOT, a);
    let b_word = RefId::new(FIBER_ROOT, b);
    {
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        heaps
            .inc_for(other, a_word)
            .expect("the foreign holder acquires");
        heaps.dec(a_word).expect("the local binding drops");
        heaps.dec(b_word).expect("the local binding drops");
    }
    force_scan(&mut current);
    assert_eq!(
        current.rc_at(a),
        Ok(2),
        "the foreign count and the cycle edge kept a"
    );
    assert_eq!(current.rc_at(b), Ok(1));
    assert_eq!(current.queued(), 0, "the pass queues nothing");
    // the foreign holder's release closes the cycle
    {
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        heaps.dec(a_word).expect("the foreign holder releases");
    }
    force_scan(&mut current);
    assert!(
        current.is_empty() && current.queued() == 0,
        "the pair freed once the last witness let go"
    );
}

/// A live binding's object is never touched: a reachable list stands
/// beside a true garbage cycle and answers after the pass.
#[test]
fn a_live_binding_reachable_object_survives_collection() {
    let mut current = Objects::new(FIBER_ROOT);
    let kept = current.alloc_list(vec![Value::I64(7)]);
    let cyc = current.alloc_list(vec![]);
    let word = RefId::new(FIBER_ROOT, cyc);
    current
        .push_list(cyc, &[Value::Ref(word)])
        .expect("the self edge stores");
    current.inc(kept).expect("the churn acquire");
    current
        .dec(kept)
        .expect("the churn release registers the bystander");
    current.dec(cyc).expect("the cycle's binding drops");
    force_scan(&mut current);
    assert_eq!(current.len(), 1, "only the cycle went");
    assert_eq!(
        current.rc_at(kept),
        Ok(1),
        "the live binding kept its object"
    );
    let (elems, stride) = current.list_parts(kept).expect("the list reads");
    assert_eq!(elems, &[Value::I64(7)]);
    assert_eq!(stride, 1);
}

/// The opt-out: a store with the collector off buffers nothing and never
/// runs the pass, so the cycle leaks exactly as before; re-enabling
/// collects it at the next forced scan.
#[test]
fn the_opt_out_buffers_without_collecting() {
    let mut current = Objects::new(FIBER_ROOT);
    current.set_cycle_collection(false);
    let cyc = current.alloc_list(vec![]);
    let word = RefId::new(FIBER_ROOT, cyc);
    current
        .push_list(cyc, &[Value::Ref(word)])
        .expect("the self edge stores");
    current.dec(cyc).expect("the binding drops");
    force_scan(&mut current);
    assert_eq!(current.len(), 1, "the cycle leaked with the collector off");
    assert_eq!(
        current.rc_at(cyc),
        Ok(1),
        "the leaked object kept its self edge"
    );
    // re-enabling recovers nothing retroactively: registration rides the
    // nonzero decs, and an empty buffer never triggers — but a cycle
    // built under the collector again collects normally
    current.set_cycle_collection(true);
    force_scan(&mut current);
    assert_eq!(current.len(), 1, "the stale cycle stays unregistered");
    let fresh = current.alloc_list(vec![]);
    let fresh_word = RefId::new(FIBER_ROOT, fresh);
    current
        .push_list(fresh, &[Value::Ref(fresh_word)])
        .expect("the self edge stores");
    current.dec(fresh).expect("the binding drops");
    force_scan(&mut current);
    assert_eq!(
        current.len(),
        1,
        "the fresh cycle collected, the stale one leaked on"
    );
}

/// A stale registration cannot hurt its id's reuse: the buffered id
/// freed through a unique death, a fresh object takes the id, and the
/// pass finds no mark on the newcomer and leaves it alone.
#[test]
fn a_stale_candidate_id_never_hurts_its_reuse() {
    let mut current = Objects::new(FIBER_ROOT);
    let x = current.alloc_list(vec![Value::I64(1)]);
    current.inc(x).expect("the churn acquire");
    current.dec(x).expect("the churn release registers");
    current.dec(x).expect("the unique death frees the id");
    let y = current.alloc_str("reused".to_owned());
    assert_eq!(y, x, "the free list handed the same id back");
    force_scan(&mut current);
    assert_eq!(current.len(), 1, "only the newcomer lives");
    assert_eq!(current.str_at(y), Ok("reused"), "the newcomer untouched");
}

/// A cycle holding an external value releases exactly the edge: the
/// collected container dies, the value it pointed at survives with the
/// count its own claim holds.
#[test]
fn a_cycle_releases_its_external_edges_exactly() {
    let mut current = Objects::new(FIBER_ROOT);
    let kept = current.alloc_str("kept".to_owned());
    current.inc(kept).expect("the cycle's edge acquire");
    let cyc = current.alloc_list(vec![Value::Ref(RefId::new(FIBER_ROOT, kept))]);
    let word = RefId::new(FIBER_ROOT, cyc);
    current
        .push_list(cyc, &[Value::Ref(word)])
        .expect("the self edge stores");
    assert_eq!(current.rc_at(kept), Ok(2), "the claim and the cycle's edge");
    current.dec(cyc).expect("the binding drops");
    force_scan(&mut current);
    assert_eq!(current.len(), 1, "only the external value lives");
    assert_eq!(
        current.rc_at(kept),
        Ok(1),
        "the cycle's edge released, the claim's count stayed"
    );
}

/// The nested cycle: a self-edge under a shared outer list — the outer
/// list holds one member of a two-cell cycle, everything unbound. The
/// whole unreachable subgraph frees as one garbage set.
#[test]
fn an_unreachable_subgraph_frees_as_one_set() {
    let mut current = Objects::new(FIBER_ROOT);
    let a = current.alloc_cell(vec![], None);
    current.inc(a).expect("the edge b will hold");
    let b = current.alloc_cell(vec![Value::Ref(RefId::new(FIBER_ROOT, a))], None);
    current
        .set_cell(a, &[Value::Ref(RefId::new(FIBER_ROOT, b))], None)
        .expect("the back edge stores");
    current.inc(a).expect("the outer list's edge acquire");
    let outer = current.alloc_list(vec![Value::Ref(RefId::new(FIBER_ROOT, a))]);
    current.dec(outer).expect("the outer binding drops");
    current
        .dec(a)
        .expect("the outer list's edge stays, a's binding drops");
    current.dec(b).expect("b's binding drops");
    // counts: a rides only b's edge, b only a's edge — the freed outer
    // list released its edge through the cascade, leaving pure cycle
    force_scan(&mut current);
    assert!(
        current.is_empty() && current.queued() == 0,
        "the list and its cycle freed as one set"
    );
}

/// The pressure-scale pass: 512 self-referential lists buffered at once,
/// collected as one garbage set at the next forced scan — the pass's
/// pause rides the buffered set's size, and the toy faces above hold it
/// at one to three members, so this face pins the shape the cadence
/// actually runs (a buffer approaching `MAX_CANDIDATES` pressure).
#[test]
fn a_512_member_cycle_set_collects_whole() {
    let mut current = Objects::new(FIBER_ROOT);
    for _ in 0..512 {
        let cyc = current.alloc_list(vec![]);
        let word = RefId::new(FIBER_ROOT, cyc);
        current
            .push_list(cyc, &[Value::Ref(word)])
            .expect("the self edge stores");
        current.dec(cyc).expect("the binding drops");
    }
    assert_eq!(
        current.candidates_buffered(),
        512,
        "every binding drop buffered its list"
    );
    force_scan(&mut current);
    assert!(
        current.is_empty() && current.queued() == 0,
        "the whole buffered set freed as one pass"
    );
}

/// Two passes back to back: the second runs on the buffers the first
/// grew and handed back, so no stale id from the first set may surface
/// in the second's scan, alive closure, or garbage cascade.
#[test]
fn back_to_back_passes_keep_their_buffers_clean() {
    let mut current = Objects::new(FIBER_ROOT);
    let first = current.alloc_list(vec![]);
    let word = RefId::new(FIBER_ROOT, first);
    current
        .push_list(first, &[Value::Ref(word)])
        .expect("the self edge stores");
    current.dec(first).expect("the first binding drops");
    force_scan(&mut current);
    assert!(current.is_empty(), "the first pass freed its set whole");
    // the second episode buffers onto the retained capacity and points
    // its cycle at an external survivor, so the alive closure, the
    // garbage set, and the skip set all refill with fresh ids
    let kept = current.alloc_str("kept".to_owned());
    current.inc(kept).expect("the second cycle's edge acquire");
    let second = current.alloc_list(vec![Value::Ref(RefId::new(FIBER_ROOT, kept))]);
    let word = RefId::new(FIBER_ROOT, second);
    current
        .push_list(second, &[Value::Ref(word)])
        .expect("the self edge stores");
    current.dec(second).expect("the second binding drops");
    force_scan(&mut current);
    assert_eq!(current.len(), 1, "only the external value lives");
    assert_eq!(
        current.rc_at(kept),
        Ok(1),
        "the survivor keeps its own claim only"
    );
}

/// A container that survives a garbage-collecting pass leaves the pass
/// unmarked: the buffer drained whole, so a survivor keeping the candidate
/// bit would never re-buffer (the registration dedups on the mark) and every
/// later scan would skip it as an already-in-scan member — the cycle it
/// forms next would leak past every pass.
#[test]
fn a_pass_survivor_re_buffers_and_collects_its_later_cycle() {
    let mut current = Objects::new(FIBER_ROOT);
    // the frame holds the survivor; the two-cell cycle holds it too, so
    // the pass scans it beside the garbage and frees only the cycle
    let survivor = current.alloc_list(vec![Value::I64(7)]);
    current.inc(survivor).expect("the cycle's edge acquire");
    let a = current.alloc_cell(vec![], None);
    current.inc(a).expect("the edge b will hold");
    let b = current.alloc_cell(
        vec![
            Value::Ref(RefId::new(FIBER_ROOT, a)),
            Value::Ref(RefId::new(FIBER_ROOT, survivor)),
        ],
        None,
    );
    current
        .set_cell(a, &[Value::Ref(RefId::new(FIBER_ROOT, b))], None)
        .expect("the back edge stores");
    current.dec(a).expect("the binding drops");
    current.dec(b).expect("the binding drops");
    force_scan(&mut current);
    assert_eq!(current.len(), 1, "only the survivor lives");
    assert_eq!(
        current.rc_at(survivor),
        Ok(1),
        "the frame claim alone kept it"
    );
    // the survivor's own cycle: the push's acquire takes the self edge,
    // the claim's dec leaves it — and the nonzero dec re-buffers it
    let word = RefId::new(FIBER_ROOT, survivor);
    current
        .push_list(survivor, &[Value::Ref(word)])
        .expect("the self edge stores");
    current.dec(survivor).expect("the claim drops");
    assert_eq!(
        current.candidates_buffered(),
        1,
        "the survivor's nonzero dec re-buffered it"
    );
    force_scan(&mut current);
    assert!(
        current.is_empty() && current.queued() == 0,
        "the later cycle collected"
    );
}
