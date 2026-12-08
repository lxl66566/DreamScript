---
id: borrow-window-anchor-marking
description: Three front doors mark a borrowed value's base word and claim anchors by hand; a fourth door that marks the base alone repeats the double fire
status: done
priority: 3
type: task
tags: [lowering, deinit]
assignee: lane-borrow
created_at: 2026-12-05T00:00:00Z
updated_at: 2026-12-06T19:41:23.000141557Z
done_at: 2026-12-06T19:41:23.000141557Z
---
The borrow window's anchor discipline is spelled three times: `rc_bind_borrowed` (`crates/ds-lower/src/func/ownership.rs:128`) walks the type's claims and marks each anchor not inside a claim this frame owns, the capture block marks its base plus every claim offset (`crates/ds-lower/src/func/params.rs:258-261`), and the borrowed native answer does the same (`crates/ds-lower/src/func/calls/result.rs:167-169`). A fourth front door that marks only `Placement::borrowed_answer(base)` (`crates/ds-lower/src/place/resolve.rs:153`) repeats the double fire this round fixed: a guarded union's claim anchors at its member's payload word, so a base-only mark leaves the anchor anchorable and a later const alias or discard arms a second claim beside the owner's (`a_const_alias_over_a_borrowed_union_field_fires_the_owners_hook_once` in `crates/ds-lower/tests/deinit_e2e.rs`). One helper — mark the base and every claim anchor the type carries, subject to the owned-interior guard — would make the next claim-bearing type's front door correct by construction; it is omitted here because a refactor across the three existing sites widens the fix's scope.
Landed (2026-12-07, lane/borrow): the three hand-rolled anchor walks consolidated into one shared marking helper. `FnLower::rc_mark_borrowed(base, ty, span)` (`crates/ds-lower/src/func/ownership.rs`) marks the base and every claim anchor the type carries, each subject to the owned-interior guard; the guard itself now lives in `Placement::borrowed_window_word` (`crates/ds-lower/src/place/resolve.rs`), which replaces and deletes the base-alone `Placement::borrowed_answer` primitive, and `bound_borrowed` marks its base through the same guarded mark. All three doors call the helper: `rc_bind_borrowed` (the borrowing binder), the capture block (`crates/ds-lower/src/func/params.rs`), and the borrowed native answer (`crates/ds-lower/src/func/calls/result.rs`).

Behavior is unchanged for the three doors: the binder door's guard set is identical, and the capture block and native answer allocate fresh words beyond every registered claim, so the owned-interior guard they lacked is vacuously true for them. Verified by the full ds-lower package suite (1066 passed, 1 skipped) with the card's named pin `a_const_alias_over_a_borrowed_union_field_fires_the_owners_hook_once` green unmodified, plus `cargo fmt` and clippy `-D warnings` on ds-lower.

No fourth door is reachable today: every caller of the old base-alone primitive already paired the claim walk, so the new pin lands at the unit level — `a_borrowed_window_mark_skips_an_owned_interior_and_borrows_a_free_word` (`crates/ds-lower/src/place/tests.rs`) pins the helper's guard contract (an owned claim's anchor and covered interior stay anchorable, a free word joins the borrowed set). Residual: a future front door must still call `rc_mark_borrowed`, but the unguarded base-alone primitive no longer exists to misuse.
