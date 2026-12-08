//! The placement tests: the drop shapes, the claim bands, the staging
//! and window flushes, and the branch joins, exercised over emitted op
//! streams.

use super::*;
use crate::{
    func::{GuardJump, Op, Slot},
    shape::{CLAIM_BAND_CLEAR, CLAIM_BAND_SET},
};

fn binder_span(start: u32) -> Span {
    Span::new(ds_diag::FileId::new(0), start, start + 1)
}

fn placement() -> Placement {
    Placement::new(Rc::new(AffineFacts::from_rows(Vec::new(), Vec::new())))
}

/// A placement whose shared facts carry the given last-use rows.
fn placement_with_last_uses(rows: &[(Span, (Span, bool))]) -> Placement {
    Placement::new(Rc::new(AffineFacts::from_rows(rows.to_vec(), Vec::new())))
}

fn hook(pool: u16, width: u8, refs: &[u8]) -> Hook {
    Hook {
        pool,
        module: 0,
        func: 9,
        width,
        span: 0,
        refs: Rc::from(refs),
        guards: Rc::from([]),
    }
}

/// The deinit hook: a dying value's claim stages its whole word
/// span, calls the synthesized deinit, clears its establishment band
/// (the op the VM's claim directory reads the band word from), then
/// decs every `Ref` word of the span — the structure every drop site
/// routes through.
#[test]
fn a_deinit_death_calls_the_hook_before_the_decs() {
    let mut rc = placement();
    let mut code = Vec::new();
    // a span with Refs at both words: the second word's independent
    // count folds into the claim, both dec behind the hook
    rc.produced(3);
    rc.produced(4);
    rc.claimed(&mut code, 3, hook(42, 2, &[0, 1]), 9, &[3, 4]);
    assert_eq!(
        code,
        vec![Op::TagNew {
            dst: Slot::body(9),
            tag: CLAIM_BAND_SET,
        }],
        "registration lands the establishment band"
    );
    let mut code = Vec::new();
    rc.drop_word(&mut code, 3);
    assert_eq!(
        code,
        vec![
            Op::Mov {
                dst: Slot::overlay(0),
                src: Slot::body(3),
            },
            Op::Mov {
                dst: Slot::overlay(1),
                src: Slot::body(4),
            },
            Op::Call {
                callee: 42,
                nargs: 2,
            },
            Op::TagNew {
                dst: Slot::body(9),
                tag: CLAIM_BAND_CLEAR,
            },
            Op::RcDec { src: Slot::body(3) },
            Op::RcDec { src: Slot::body(4) },
        ],
        "the hook stages the span, calls, clears the band, then decs every Ref word"
    );
    assert!(
        !rc.owned.contains_key(&4),
        "the folded word rides the claim"
    );
    // a scalar base word: the hook fires alone, nothing decs
    let mut rc = placement();
    let mut code = Vec::new();
    rc.claimed(&mut code, 7, hook(42, 1, &[]), 8, &[]);
    let mut code = Vec::new();
    rc.drop_word(&mut code, 7);
    assert_eq!(
        code,
        vec![
            Op::Mov {
                dst: Slot::overlay(0),
                src: Slot::body(7),
            },
            Op::Call {
                callee: 42,
                nargs: 1,
            },
            Op::TagNew {
                dst: Slot::body(8),
                tag: CLAIM_BAND_CLEAR,
            },
        ],
        "a scalar claim never decs; its band still clears"
    );
}

/// The guarded registration arms the band for the deinit member's
/// value and disarms it for every other member: the tag test jumps
/// over the band clear on the member's tag, so a teardown door
/// reading the band fires the hook only while the deinit member's
/// value lives in the slot. The drop's own guard runs the hook for
/// that member alone.
#[test]
fn a_guarded_registration_arms_the_band_and_disarms_it_for_other_members() {
    let guarded = Hook {
        guards: Rc::from([(4, 0)]),
        ..hook(42, 1, &[0])
    };
    let mut rc = placement();
    let mut code = Vec::new();
    rc.claimed(&mut code, 3, guarded.clone(), 9, &[3]);
    assert_eq!(
        code,
        vec![
            Op::TagNew {
                dst: Slot::body(9),
                tag: CLAIM_BAND_SET,
            },
            Op::TagGuard {
                src: Slot::body(3),
                tag: 4,
                jump: GuardJump::Equal,
            },
            Op::TagNew {
                dst: Slot::body(9),
                tag: CLAIM_BAND_CLEAR,
            },
            Op::LocalLabel,
        ],
        "the registration sets the band, then disarms it only when the base word carries another \
         member"
    );
    // the re-registration over the live band emits no second SET;
    // the disarm re-runs for the value's current member
    let mut code = Vec::new();
    rc.claimed(&mut code, 3, guarded, 9, &[3]);
    assert_eq!(
        code,
        vec![
            Op::TagGuard {
                src: Slot::body(3),
                tag: 4,
                jump: GuardJump::Equal,
            },
            Op::TagNew {
                dst: Slot::body(9),
                tag: CLAIM_BAND_CLEAR,
            },
            Op::LocalLabel,
        ],
        "the band sets once per site; the disarm re-runs per landing"
    );
    // the drop fires the hook for the guard's member alone: every
    // other member's value skips the staging, the call and the clear
    let mut code = Vec::new();
    rc.drop_word(&mut code, 3);
    assert_eq!(
        code,
        vec![
            Op::TagGuard {
                src: Slot::body(3),
                tag: 4,
                jump: GuardJump::NotEqual,
            },
            Op::Mov {
                dst: Slot::overlay(0),
                src: Slot::body(3),
            },
            Op::Call {
                callee: 42,
                nargs: 1,
            },
            Op::TagNew {
                dst: Slot::body(9),
                tag: CLAIM_BAND_CLEAR,
            },
            Op::LocalLabel,
            Op::RcDec { src: Slot::body(3) },
        ],
        "another member's value jumps over the hook; the member's fires once"
    );
}

/// A claim guarded at two tag words (a nested union field) tests the
/// chain outermost first: the registration clears the band on the
/// first failing guard and only a value carrying every member tag skips
/// the clears, while the death and the hand-off share one marker so a
/// failed guard skips the whole guarded region.
#[test]
fn a_two_guard_claim_tests_the_chain_outermost_first() {
    let nested = Hook {
        guards: Rc::from([(4, 2), (7, 1)]),
        ..hook(42, 1, &[0])
    };
    let mut rc = placement();
    let mut code = Vec::new();
    rc.claimed(&mut code, 3, nested.clone(), 9, &[3]);
    let band = |set: bool| Op::TagNew {
        dst: Slot::body(9),
        tag: if set { CLAIM_BAND_SET } else { CLAIM_BAND_CLEAR },
    };
    assert_eq!(
        code,
        vec![
            band(true),
            Op::TagGuard {
                src: Slot::body(1),
                tag: 4,
                jump: GuardJump::Equal,
            },
            band(false),
            Op::LocalLabel,
            Op::TagGuard {
                src: Slot::body(2),
                tag: 7,
                jump: GuardJump::Equal,
            },
            band(false),
            Op::LocalLabel,
        ],
        "each guard's failure clears the band on the spot; only the member path skips every clear"
    );
    let mut code = Vec::new();
    rc.drop_word(&mut code, 3);
    assert_eq!(
        code,
        vec![
            Op::TagGuard {
                src: Slot::body(1),
                tag: 4,
                jump: GuardJump::NotEqual,
            },
            Op::TagGuard {
                src: Slot::body(2),
                tag: 7,
                jump: GuardJump::NotEqual,
            },
            Op::Mov {
                dst: Slot::overlay(0),
                src: Slot::body(3),
            },
            Op::Call {
                callee: 42,
                nargs: 1,
            },
            band(false),
            Op::LocalLabel,
            Op::RcDec { src: Slot::body(3) },
        ],
        "both guards jump over the staging, the call and the band clear; the region has one marker"
    );
}

/// A hand-off fires the covering claim: the hook stages the whole
/// span while the escaping words stay live, and the span's `Ref`
/// words the hand-off does not carry dec behind the hook.
#[test]
fn a_hand_off_fires_the_covering_claim_and_decs_the_rest() {
    let mut rc = placement();
    let mut code = Vec::new();
    rc.claimed(&mut code, 3, hook(42, 3, &[0, 2]), 6, &[3, 5]);
    // a folded word answers its claim's base (the anchor included)
    assert_eq!(rc.claim_base_of(5), Some(3));
    assert_eq!(rc.claim_base_of(3), Some(3));
    assert_eq!(rc.claim_base_of(9), None);
    // the word at offset 1 escapes (a scalar field read of the span)
    let mut code = Vec::new();
    rc.fire_claim(&mut code, 3, &[4]);
    assert_eq!(
        code,
        vec![
            Op::Mov {
                dst: Slot::overlay(0),
                src: Slot::body(3),
            },
            Op::Mov {
                dst: Slot::overlay(1),
                src: Slot::body(4),
            },
            Op::Mov {
                dst: Slot::overlay(2),
                src: Slot::body(5),
            },
            Op::Call {
                callee: 42,
                nargs: 3,
            },
            Op::TagNew {
                dst: Slot::body(6),
                tag: CLAIM_BAND_CLEAR,
            },
            Op::RcDec { src: Slot::body(3) },
            Op::RcDec { src: Slot::body(5) },
        ],
        "the claim decs the Ref words the hand-off leaves behind"
    );
}

/// A fire on an entry missing its band (or its hook) fires nothing
/// and restores the entry whole: a claim always registers its band
/// beside its hook, so a half-registered entry is no claim, and the
/// fire must not strand a half-taken entry the exit still walks.
#[test]
fn a_fire_on_a_half_registered_claim_restores_the_entry() {
    let mut rc = placement();
    let mut code = Vec::new();
    rc.owned.insert(5, Owned {
        hook: Some(hook(42, 1, &[0])),
        band: None,
        band_live: true,
        count: false,
        pinned: true,
        depth: 0,
    });
    rc.fire_claim(&mut code, 5, &[]);
    assert!(code.is_empty(), "no hook stages without the band");
    assert!(rc.has_claim(5), "the hook restores");
    let owned = rc.owned.get(&5).expect("the entry stays");
    assert!(owned.hook.is_some() && owned.band.is_none());
    assert!(owned.band_live && owned.pinned, "the entry keeps its shape");
    // the symmetric half: a band without a hook restores too
    let mut rc = placement();
    let mut code = Vec::new();
    rc.owned.insert(6, Owned {
        hook: None,
        band: Some(7),
        band_live: false,
        count: true,
        pinned: false,
        depth: 0,
    });
    rc.fire_claim(&mut code, 6, &[]);
    assert!(code.is_empty(), "no hook stages without the hook");
    let owned = rc.owned.get(&6).expect("the entry stays");
    assert!(owned.hook.is_none() && owned.band == Some(7));
    assert!(!owned.band_live && owned.count, "the entry keeps its shape");
}

/// The establishment band's lifecycle: one band word per site, set
/// once at registration (a re-registration at the binder writes
/// nothing), spent by a consuming staging, and a plain word's claim
/// mints its own.
#[test]
fn the_establishment_band_sets_once_and_spends_at_the_consuming_move() {
    let mut rc = placement();
    let mut code = Vec::new();
    rc.claimed(&mut code, 3, hook(42, 1, &[0]), 7, &[3]);
    assert_eq!(rc.claim_band(3), Some(7));
    // the binder's re-registration of the same site: silent
    rc.claimed(&mut code, 3, hook(42, 1, &[0]), 7, &[3]);
    assert_eq!(code.len(), 1, "the band sets exactly once per site");
    // the consuming staging spends it: the value lives in the callee
    let mut code = Vec::new();
    rc.staged_move(&mut code, 3);
    assert_eq!(
        code,
        vec![Op::TagNew {
            dst: Slot::body(7),
            tag: CLAIM_BAND_CLEAR,
        }],
        "the consuming move clears the band this frame's doors read"
    );
    assert_eq!(rc.claim_band(3), None, "the claim left with the word");
}

/// An intra-frame transfer spends the runtime band (the claim moves
/// with its word, the band word staying behind), and the
/// re-registration at the moved site sets it again: the frame's
/// doors must read every live claim's band set wherever the claim
/// currently sits — the var-slot shape (a bound temp's claim moved
/// into its slot, a store's replacement moved into the var).
#[test]
fn a_moved_claims_re_registration_re_sets_its_spent_band() {
    let mut rc = placement();
    let mut code = Vec::new();
    rc.claimed(&mut code, 3, hook(42, 1, &[0]), 7, &[3]);
    assert_eq!(code.len(), 1, "the first registration sets the band");
    // the transfer into the var's slot: the band clears, the claim
    // rides the word
    let mut code = Vec::new();
    rc.copied(&mut code, 5, 3);
    assert_eq!(
        code,
        vec![Op::TagNew {
            dst: Slot::body(7),
            tag: CLAIM_BAND_CLEAR,
        }],
        "the pinned transfer spends the site's establishment"
    );
    assert_eq!(rc.claim_band(5), Some(7), "the claim anchors the slot");
    // the re-registration at the moved site: the band sets again
    let mut code = Vec::new();
    rc.claimed(&mut code, 5, hook(42, 1, &[0]), 7, &[5]);
    assert_eq!(
        code,
        vec![Op::TagNew {
            dst: Slot::body(7),
            tag: CLAIM_BAND_SET,
        }],
        "the doors read the moved claim live at its slot"
    );
    // and a further re-registration over the live band stays silent
    let mut code = Vec::new();
    rc.claimed(&mut code, 5, hook(42, 1, &[0]), 7, &[5]);
    assert_eq!(code, Vec::new(), "the band sets exactly once per landing");
}

/// A transfer into a slot already anchoring a claim adopts the
/// anchor's band word: the directory's drop sites for the base name
/// that word (a var's slot re-stored by an assignment — the loop
/// rollover's carried claim keeping one band across the join), so
/// the moved claim's own band retires with its move.
#[test]
fn a_transfer_into_an_anchored_slot_adopts_its_band() {
    let mut rc = placement();
    let mut code = Vec::new();
    rc.claimed(&mut code, 5, hook(9, 1, &[]), 6, &[5]);
    rc.claimed(&mut code, 3, hook(9, 1, &[]), 7, &[3]);
    let mut code = Vec::new();
    rc.copied(&mut code, 5, 3);
    assert_eq!(
        code,
        vec![Op::TagNew {
            dst: Slot::body(7),
            tag: CLAIM_BAND_CLEAR,
        }],
        "the moved claim's own band spends; the anchor's stays"
    );
    assert_eq!(rc.claim_band(5), Some(6), "the slot keeps its band word");
    let mut code = Vec::new();
    rc.claimed(&mut code, 5, hook(9, 1, &[]), 6, &[5]);
    assert_eq!(
        code,
        vec![Op::TagNew {
            dst: Slot::body(6),
            tag: CLAIM_BAND_SET,
        }],
        "the re-registration re-establishes the anchor's band"
    );
}

/// A copy of a word folded into a claim borrows: the destination owns
/// a fresh inc'd count (the claim keeps its own for the hook), and a
/// copy into the claim's own moved span rides silently.
#[test]
fn a_folded_word_copies_as_a_borrow() {
    let mut rc = placement();
    rc.produced(4);
    let mut code = Vec::new();
    rc.claimed(&mut code, 3, hook(9, 2, &[1]), 6, &[4]);
    let mut code = Vec::new();
    rc.copied(&mut code, 8, 4);
    assert_eq!(
        code,
        vec![Op::RcInc { src: Slot::body(4) }],
        "the field-read copy incs and owns its count"
    );
    assert!(rc.owned.contains_key(&8));
    // a whole-value move lands inside the moved claim's span: silent
    // (the span-transfer branch clears the band into the old buffer)
    let mut rc = placement();
    rc.produced(4);
    let mut scratch = Vec::new();
    rc.claimed(&mut scratch, 3, hook(9, 2, &[1]), 6, &[4]);
    rc.copied(&mut code, 10, 3);
    let mut code = Vec::new();
    rc.copied(&mut code, 11, 4);
    assert_eq!(code, Vec::new(), "the claim's own span carries the bits");
    // a staged folded word borrows with an inc (the callee decs it)
    let mut rc = placement();
    rc.produced(4);
    let mut scratch = Vec::new();
    rc.claimed(&mut scratch, 3, hook(9, 2, &[1]), 6, &[4]);
    let mut code = Vec::new();
    rc.staged_local(&mut code, 4);
    assert_eq!(
        code,
        vec![Op::RcInc { src: Slot::body(4) }],
        "the staged borrow incs; the claim keeps its count"
    );
}

/// A pinned deinit word never dies at a use: borrows keep it alive
/// to the scope end, where the last alias leaving kills it once.
#[test]
fn a_pinned_claim_survives_its_uses() {
    let b = binder_span(10);
    let use_at = binder_span(60);
    let mut rc = placement_with_last_uses(&[(b, (use_at, true))]);
    let mut establishment = Vec::new();
    rc.claimed(&mut establishment, 7, hook(9, 1, &[]), 10, &[7]);
    rc.bound(b, &[7]);
    rc.use_of(b, use_at);
    let mut code = Vec::new();
    rc.read(&mut code, &[7]);
    assert!(code.is_empty(), "the borrowed use is not the death");
    // a copy is the consuming move: the claim transfers, no dup, and
    // the site's band clears — the hook fires at the destination's
    // own death, never at a door on this frame
    let mut code = Vec::new();
    rc.copied(&mut code, 8, 7);
    assert_eq!(
        code,
        vec![Op::TagNew {
            dst: Slot::body(10),
            tag: CLAIM_BAND_CLEAR,
        }],
        "a pinned copy transfers the claim and spends its band"
    );
    assert!(!rc.owned.contains_key(&7) && rc.owned.contains_key(&8));
    let mut code = Vec::new();
    rc.exit(&mut code, &[]);
    assert_eq!(
        code,
        vec![
            Op::Mov {
                dst: Slot::overlay(0),
                src: Slot::body(8),
            },
            Op::Call {
                callee: 9,
                nargs: 1,
            },
            Op::TagNew {
                dst: Slot::body(10),
                tag: CLAIM_BAND_CLEAR,
            },
        ],
        "the exit fires the transferred claim exactly once"
    );
}

/// A copy off the death use transfers; a copy before it dups.
#[test]
fn copies_transfer_at_the_death_and_dup_before_it() {
    let b = binder_span(50);
    let use_at = binder_span(90);
    let mut rc = placement_with_last_uses(&[(b, (use_at, true))]);
    let mut code = Vec::new();
    rc.produced(1);
    // no binders: the temp dies at first consumption
    rc.copied(&mut code, 2, 1);
    assert!(matches!(code.as_slice(), []), "a transfer emits nothing");
    assert!(!rc.owned.contains_key(&1));
    assert!(rc.owned.contains_key(&2));

    // a bound word with a later death dups at the copy
    rc.bound(b, &[2]);
    rc.use_of(b, binder_span(60));
    let mut code = Vec::new();
    rc.copied(&mut code, 5, 2);
    assert_eq!(
        code,
        vec![Op::RcInc { src: Slot::body(2) }],
        "a live source dups"
    );
    assert!(rc.owned.contains_key(&2) && rc.owned.contains_key(&5));

    // reaching the death use turns the next read into the drop
    rc.use_of(b, use_at);
    let mut code = Vec::new();
    rc.read(&mut code, &[2]);
    assert_eq!(
        code,
        vec![Op::RcDec { src: Slot::body(2) }],
        "the last use drops"
    );
}

/// Alias sets: the death widens to the latest alias's last use.
#[test]
fn an_alias_widens_the_death_span() {
    let s = binder_span(10);
    let t = binder_span(30);
    let s_use = binder_span(20);
    let t_use = binder_span(40);
    let mut rc = placement_with_last_uses(&[(s, (s_use, true)), (t, (t_use, true))]);
    rc.produced(7);
    rc.bound(s, &[7]);
    rc.bound(t, &[7]);
    rc.use_of(s, s_use);
    let mut code = Vec::new();
    rc.read(&mut code, &[7]);
    assert!(code.is_empty(), "s's use is not the death while t lives");
    rc.use_of(t, t_use);
    rc.read(&mut code, &[7]);
    assert_eq!(code.len(), 1, "the latest alias's use drops once");
}

/// Loop rule: a use one loop deeper than the production never drops.
#[test]
fn a_loop_use_of_an_outer_production_never_drops() {
    let b = binder_span(10);
    let in_loop = binder_span(60);
    let mut rc = placement_with_last_uses(&[(b, (in_loop, true))]);
    rc.produced(4);
    rc.bound(b, &[4]);
    rc.loop_enter();
    rc.use_of(b, in_loop);
    let mut code = Vec::new();
    rc.read(&mut code, &[4]);
    assert!(
        code.is_empty(),
        "the use re-executes per iteration; the exit drops instead"
    );
    rc.loop_exit();
    rc.use_of(b, in_loop);
    let mut code = Vec::new();
    rc.read(&mut code, &[4]);
    assert_eq!(code.len(), 1, "outside the loop the same use is the death");
}

/// A loop-carried word (owned at loop entry, overwritten in-body): the
/// overwrite's dec rolls the slot's content over while the claim
/// survives for the back-edge join, no other in-body death site fires,
/// and the exit decs the final content exactly once.
#[test]
fn a_loop_carried_word_rolls_over_without_dying_in_the_body() {
    let b = binder_span(10);
    let use_at = binder_span(50);
    let mut rc = placement_with_last_uses(&[(b, (use_at, true))]);
    rc.produced(4);
    rc.bound(b, &[4]);
    rc.loop_enter();
    // the head overwrite: one dec for the previous content, claim kept
    let mut code = Vec::new();
    rc.store_over(&mut code, &[4]);
    assert_eq!(
        code,
        vec![Op::RcDec { src: Slot::body(4) }],
        "the overwrite still decs the content it replaces"
    );
    assert!(
        rc.owned.contains_key(&4),
        "the carried claim survives the overwrite for the join"
    );
    // the in-body re-production re-stamps the slot at the body depth
    rc.produced(4);
    // the binder's textual last use inside the body is NOT a death
    rc.use_of(b, use_at);
    let mut code = Vec::new();
    rc.read(&mut code, &[4]);
    assert!(code.is_empty(), "a carried word never dies in-body");
    // past the loop the surviving claim drops exactly once
    rc.loop_exit();
    let mut code = Vec::new();
    rc.exit(&mut code, &[]);
    assert_eq!(
        code,
        vec![Op::RcDec { src: Slot::body(4) }],
        "the final content dies at the frame exit"
    );
}

/// The borrow-window stack: a death firing inside an open native
/// window whose CALL still reads the word defers to that window's
/// flush — the read emits nothing, the staging does not re-kill the
/// word (the deferred dec and the staged borrow's own dec are the
/// same count, deduped), and the flush decs exactly once.
#[test]
fn an_open_window_defers_a_staged_word_death_to_its_flush() {
    let b = binder_span(10);
    let death = binder_span(60);
    let mut rc = placement_with_last_uses(&[(b, (death, true))]);
    rc.produced(4);
    rc.bound(b, &[4]);
    rc.native_open();
    rc.native_reads([4]);
    // a later operand's own use fires the binder's last-use dec
    rc.use_of(b, death);
    let mut code = Vec::new();
    rc.read(&mut code, &[4]);
    assert!(code.is_empty(), "the window pins the word past the read");
    assert!(rc.owned.contains_key(&4), "the deferred word stays owned");
    // the staging of the same word is the same death, not a second one
    rc.staged_native(4, false);
    rc.native_done(&mut code);
    assert_eq!(
        code,
        vec![Op::RcDec { src: Slot::body(4) }],
        "the flush decs the deferred count exactly once, after the CALL"
    );
    assert!(!rc.owned.contains_key(&4));
}

/// Nested windows flush LIFO, and a word several nested calls read
/// dies at the outermost reading window's flush: the inner window's
/// flush leaves it alone so the outer CALL still reads a live
/// object.
#[test]
fn nested_windows_flush_the_outermost_reader_last() {
    let b = binder_span(10);
    let death = binder_span(60);
    let mut rc = placement_with_last_uses(&[(b, (death, true))]);
    rc.produced(4);
    rc.bound(b, &[4]);
    rc.native_open();
    rc.native_reads([4]);
    rc.native_open();
    rc.use_of(b, death);
    rc.staged_native(4, false);
    let mut code = Vec::new();
    rc.read(&mut code, &[4]);
    assert!(code.is_empty(), "the death defers past the inner window");
    rc.native_done(&mut code);
    assert!(
        code.is_empty(),
        "the inner flush leaves the outer window's word alive"
    );
    assert!(rc.owned.contains_key(&4));
    rc.native_done(&mut code);
    assert_eq!(
        code,
        vec![Op::RcDec { src: Slot::body(4) }],
        "the outermost reading window's flush decs it once"
    );
}

/// A local callee staged inside a native window dups instead of
/// forwarding when an enclosing window still reads the word: the
/// callee consumes the fresh count inside its CALL, the frame's
/// count dies at the window's flush, and a word no window reads
/// still forwards untouched.
#[test]
fn a_local_staging_dups_under_an_enclosing_window() {
    let b = binder_span(10);
    let death = binder_span(60);
    let mut rc = placement_with_last_uses(&[(b, (death, true))]);
    rc.produced(4);
    rc.bound(b, &[4]);
    rc.native_open();
    rc.native_reads([4]);
    rc.native_open();
    rc.use_of(b, death);
    let mut code = Vec::new();
    rc.staged_local(&mut code, 4);
    assert_eq!(
        code,
        vec![Op::RcInc { src: Slot::body(4) }],
        "the handing dups; the frame keeps its count for the flush"
    );
    assert!(rc.owned.contains_key(&4), "the window's word stays owned");
    // the inner window closes empty; the enclosing window then stages
    // the same word and its flush decs the frame's count
    rc.native_done(&mut code);
    rc.staged_native(4, false);
    rc.native_done(&mut code);
    assert_eq!(
        code,
        vec![Op::RcInc { src: Slot::body(4) }, Op::RcDec {
            src: Slot::body(4)
        },],
        "the flush decs the frame's count after both CALLs"
    );
    // outside every window the same staging forwards as always
    let mut rc = placement_with_last_uses(&[(b, (death, true))]);
    rc.produced(4);
    rc.bound(b, &[4]);
    rc.use_of(b, death);
    let mut code = Vec::new();
    rc.staged_local(&mut code, 4);
    assert!(code.is_empty(), "a forward emits nothing");
    assert!(!rc.owned.contains_key(&4));
}

/// The tail transfer abandons its window's deferred deaths: the
/// staged words ride the CALLT with their counts, so no dec exists.
#[test]
fn a_tail_transfer_rides_the_callt_with_deferred_counts() {
    let b = binder_span(10);
    let death = binder_span(60);
    let mut rc = placement_with_last_uses(&[(b, (death, true))]);
    rc.produced(4);
    rc.bound(b, &[4]);
    rc.native_open();
    rc.native_reads([4]);
    rc.use_of(b, death);
    let mut code = Vec::new();
    rc.read(&mut code, &[4]);
    assert!(code.is_empty(), "the death deferred into the window");
    rc.native_tail_transfer();
    assert!(!rc.owned.contains_key(&4), "the count rode the transfer");
    rc.exit(&mut code, &[]);
    assert!(code.is_empty(), "nothing decs after the transfer");
}

/// Fork/join: words owned on every arm survive the join; one-arm words
/// do not (their counts died inside the arm).
#[test]
fn branches_keep_what_every_arm_keeps() {
    let mut rc = placement();
    rc.produced(1);
    let base = rc.save();
    // arm A also produces 2
    rc.produced(2);
    let arm_a = rc.take();
    rc.restore(base.clone());
    // arm B produces nothing
    let arm_b = rc.take();
    rc.join(&[arm_a, arm_b]);
    assert!(rc.owned.contains_key(&1), "kept by both arms");
    assert!(!rc.owned.contains_key(&2), "arm-A-only word left the state");

    // exits drop the survivors once, in ascending slot order, and end
    // the path: the map clears so nothing re-drops
    let mut code = Vec::new();
    rc.exit(&mut code, &[]);
    assert_eq!(
        code,
        vec![Op::RcDec { src: Slot::body(1) }],
        "exactly one dec for the surviving count"
    );
    assert!(rc.owned.is_empty(), "the frame ended on this path");
}

/// The balanced join: an arm owning a word the join does not keep
/// reports it, so its epilogue decs the count its path owns; an arm
/// that exited the frame constrains nothing.
#[test]
fn a_branch_arm_reports_what_it_owns_beyond_the_join() {
    let mut rc = placement();
    rc.produced(1);
    let base = rc.save();
    // arm A also produces 2 and keeps both words
    rc.produced(2);
    let arm_a = rc.take();
    rc.restore(base);
    // arm B keeps only the base word
    let arm_b = rc.take();
    let dying = rc.reconcile(&[(arm_a, false), (arm_b, false)]);
    assert!(rc.owned.contains_key(&1), "the shared word survives");
    assert!(
        !rc.owned.contains_key(&2),
        "the one-arm word leaves the state"
    );
    let [a, b] = &dying[..] else {
        panic!("one dying list per arm: {dying:?}");
    };
    let [(word, owned)] = a.as_slice() else {
        panic!("arm A owns exactly the one-arm word: {a:?}");
    };
    assert_eq!(*word, 2, "arm A's epilogue decs the one-arm word");
    assert!(owned.hook.is_none() && owned.count);
    assert!(b.is_empty(), "arm B owns nothing beyond the join");
    // the epilogue carries the dec for the arm's own count
    let mut code = Vec::new();
    Placement::emit_drops(&mut code, a);
    assert_eq!(
        code,
        vec![Op::RcDec { src: Slot::body(2) }],
        "the arm's epilogue is exactly the dec it owes"
    );

    // a diverging arm (an exit cleared its state) never constrains
    // the join: what the surviving arm owns flows past unchanged
    let mut rc = placement();
    rc.produced(1);
    let base = rc.save();
    let mut code = Vec::new();
    rc.exit(&mut code, &[]);
    let exit_div = rc.diverged();
    let arm_exit = rc.take();
    rc.restore(base);
    rc.produced(2);
    let arm_live = rc.take();
    let dying = rc.reconcile(&[(arm_exit, exit_div), (arm_live, false)]);
    assert!(rc.owned.contains_key(&1) && rc.owned.contains_key(&2));
    assert!(
        dying[0].is_empty() && dying[1].is_empty(),
        "the exiting arm owes nothing and the live arm keeps all"
    );
}

/// The shared borrowed-window mark: a free word joins the borrowed set
/// so no binder re-establishes this frame's claim over it, while a word
/// inside a claim this frame owns — the claim's own anchor or a covered
/// interior word — stays anchorable, so a later store re-arms the claim
/// there instead of finding it borrowed and skipping the registration.
#[test]
fn a_borrowed_window_mark_skips_an_owned_interior_and_borrows_a_free_word() {
    let mut rc = placement();
    let mut code = Vec::new();
    rc.produced(3);
    rc.produced(4);
    rc.claimed(&mut code, 3, hook(42, 2, &[0, 1]), 9, &[3, 4]);
    // the claim's anchor and a word its span covers stay anchorable
    rc.borrowed_window_word(3);
    rc.borrowed_window_word(4);
    // a word beyond the claim's span joins the borrowed set
    rc.borrowed_window_word(8);
    assert!(
        rc.anchors_claim(3),
        "the owned claim's anchor stays anchorable"
    );
    assert!(
        rc.anchors_claim(4),
        "a word the claim covers stays anchorable"
    );
    assert!(!rc.anchors_claim(8), "a free word joins the borrowed set");
    assert_eq!(
        rc.claim_base_of(4),
        Some(3),
        "the covered word answers its claim's base"
    );
}
