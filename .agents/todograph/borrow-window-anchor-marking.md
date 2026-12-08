---
id: borrow-window-anchor-marking
description: Three front doors mark a borrowed value's base word and claim anchors by hand; a fourth door that marks the base alone repeats the double fire
status: in_progress
priority: 3
type: task
tags: [lowering, deinit]
assignee: lane-borrow
created_at: 2026-12-05T00:00:00Z
updated_at: 2026-12-06T19:23:39.683547169Z
---
The borrow window's anchor discipline is spelled three times: `rc_bind_borrowed` (`crates/ds-lower/src/func/ownership.rs:128`) walks the type's claims and marks each anchor not inside a claim this frame owns, the capture block marks its base plus every claim offset (`crates/ds-lower/src/func/params.rs:258-261`), and the borrowed native answer does the same (`crates/ds-lower/src/func/calls/result.rs:167-169`). A fourth front door that marks only `Placement::borrowed_answer(base)` (`crates/ds-lower/src/place/resolve.rs:153`) repeats the double fire this round fixed: a guarded union's claim anchors at its member's payload word, so a base-only mark leaves the anchor anchorable and a later const alias or discard arms a second claim beside the owner's (`a_const_alias_over_a_borrowed_union_field_fires_the_owners_hook_once` in `crates/ds-lower/tests/deinit_e2e.rs`). One helper — mark the base and every claim anchor the type carries, subject to the owned-interior guard — would make the next claim-bearing type's front door correct by construction; it is omitted here because a refactor across the three existing sites widens the fix's scope.
