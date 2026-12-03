---
id: chan-send-staging-inconsistency
description: A wide-payload ch.send hits DS3001 move-of-ch in one staging shape where the honest DS4009 refuses in another; affine staging inconsistent across spellings
status: done
priority: 2
type: task
tags: [M3, lowering, diagnostics]
assignee: lane-s
created_at: 2026-12-02T20:35:00.58113764Z
updated_at: 2026-12-02T20:52:23.992023509Z
done_at: 2026-12-02T20:52:23.992023509Z
---
Observation from the 2026-12-03 multithread audit lane (unfiled by that lane, front-end scope): `ch.send` with a two-word payload reached a DS3001 move-of-`ch` refusal in one staging shape before the honest DS4009 (a deinit-carrying channel payload) refused in another spelling. The wide-payload send's affine staging is inconsistent across spellings — the same program shape should refuse uniformly with the payload-class error, not trip an incidental move-of-binding error first.

Current state: observed during audit probes at bea40b5b; probes under /root/programs/DreamScript-wt/audit-mt-scratch/probes/ (chan round-trip probes). Not yet minimized.

Next slice: minimize both spellings, decide which refusal is honest for the shape, align the staging order so the diagnostic is stable across spellings, and pin both goldens.

## Landed (2026-12-03, lane-s @ d6c1bbd8)

Verdict: the card's premise is wrong — DS3001 is the honest first refusal for the shape that produces it, and the wide-payload send's own refusal is already spelling-stable. No code change; the stable behavior is pinned instead.

Minimized spellings. (1) DS3001 shape: `const ch = chan[outcome](1)` outside a nursery; the spawned child uses `ch` twice (send then recv). The affine pass refuses `DS3001 value ch is no longer usable` with moved-here at the first in-child use and used-again at the second — checker tier, before any lowering. It fires even when the payload itself stages perfectly (the annotated union const twin lowers and fires its hook once), so the payload contract is not the trigger. (2) DS4009 shape: the same send wherever the checker is clean — inline bare-member construction, un-annotated const or var binding, borrowed parameter, captured single use — refuses uniformly at crates/ds-lower/src/func/calls/stage.rs:930 (a deinit-carrying channel payload, the element span re-spans into a staging temp no claim contract covers); a borrowed place refuses at refuse_unowned_claim (sent out of a borrow) instead, same payload class.

Why DS3001 wins for shape (1). The Apply copyability rule makes `chan[t]` over a non-copyable `t` itself non-copyable (a container of linear values is linear), and the affine capture rule moves an owned non-copyable binding at its capture by a lambda or spawn body; the binding dies at its first in-child use, so a second in-child use is a genuine use-after-move. The move lands at whichever call is the first use — recv-first fires identically with the spans swapped — so the send is not the cause and the two refusals never apply to the same call: DS3001 names the second use's call, DS4009 names the send. Re-ordering send staging could not move the diagnostic (the lowerer never runs past a linear-use violation), and reclassifying captured handles or re-typing constructions would be new vocabulary beyond this card's scope.

Pins (crates/ds-lower/tests/chan_e2e.rs, 4 tests): a_member_typed_wide_payload_refuses_at_the_staging_re_span (inline + un-annotated const, DS4009 re-span), a_captured_channels_send_refuses_at_the_payload_seam (captured single use, same DS4009), a_captured_channel_delivers_an_annotated_payload (captured chan + union-typed const runs, hook fires once), a_captured_channels_second_use_refuses_at_the_check (the DS3001 golden, one diagnostic, two spans naming ch). Red-before-fix does not apply: no behavior changed, the pins pin measured HEAD behavior (each probe independently verified through `ds run`).

Tests: chan_e2e 25/25 (4 new), deinit_e2e 144/144; fmt + clippy `-p ds-lower --all-targets -D warnings` clean. Commit d6c1bbd8 (test-only) rebased linear onto main 557979cc; no dsmod reseat (no ds-lower src change).

Residuals. (a) A member-typed payload place keeps the DS4009 re-span refusal until the per-span claim seam lifts the no-widening rule or the checker types constructions at their expected union — both queued seams, untouched here. (b) Usability observation worth its own card if it bites: under the Apply rule a captured `chan[~Copyable-elem]` handle is single-use inside one spawned child (send and recv in the same child is a use-after-move), while `chan[Copyable-elem]` copies and round-trips freely.
