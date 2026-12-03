---
id: err-adopted-union-misread
description: "No repro at 9d034df6: 76-5's kept-arm join exit already fixed the adopted-union .err misread; the 76-4 note is stale; r2g's ds-cli pins cover the doors"
status: done
priority: 1
type: task
tags: [M7, lowering, extraction, correctness]
assignee: lane-e
created_at: 2026-12-02T21:04:42.482899882Z
updated_at: 2026-12-02T21:04:44.376724324Z
done_at: 2026-12-02T21:04:44.376724324Z
---
Current state (audited 2026-12-03, lane-e, tip 9d034df6): the 76-4 "noticed, not opened" note is stale — this misread was already fixed and closed the same day it was noticed. Card 76-5 (priority 0, done 2026-11-28T21:25, lane r1e) carries the miscompile fix: err_value's multi-kept arm loop emitted each kept arm's re-span with no per-arm exit, so the matched arm fell into its sibling's re-span and re-wrote the result behind the tag the dispatch matched (the kept res's payload zeroed, its hook printing 0); the fix gives each arm its own claim re-anchor and jump to the join (`kept_jmps`, `crates/ds-lower/src/func/calls/result.rs:1463-1570`, the dying-set epilogue spliced into every arm's jump), and the respan_exit band hygiene rode along in the same landing (the completed exit spends every re-armed return-temp anchor, `Placement::spend_band`, `crates/ds-lower/src/func/tail.rs:579-584`, `crates/ds-lower/src/place/flow.rs`). Card err-race-adopted-union (r2g, done 2026-11-29) re-derived every original /tmp/r1e-fix fixture green on the merged tree, attributed the notice to 76-5's unpinned door (the real native's handler path had no e2e pin — unpinned, not broken), and landed the pins in `crates/ds-cli/tests/timeout.rs` (`an_err_handler_over_the_adopted_union_keeps_the_deinit_member`, `the_err_and_ok_answers_over_the_adopted_union_cover_both_doors`, commit 78fdfb63, 2026-12-01).

Repro (2026-12-03, tip 9d034df6, private DS_CACHE, probes in err-union-scratch/): re-derived the shape1d spell through `ds run` over the adopted `res | oops` answer — the ambient spelling (`timeout -> t | io_err::timed_out`, `.err((_: io_err::timed_out) => oops)`) and the harness spelling (`--no-ambient`, own `tag timed_out` plus `extern fn timeout`) both read the kept field exactly and fire the hook once at the kept value's death (`kept 7` / `dying 7`). Variants covered: the payloaded handler answer, the closure thunk, the match named-member binder, the `var` re-store, the two-word payload (int + string) reading its field with the hook printing that field, the two-kept-member set (`res | more | oops`, pinned), and the two doors. A direct field read on the un-narrowed union is refused at the checker ("field access needs one struct ... narrow with `is` first"), so the old misread's read spelling cannot lower today.

Verification: the r2g pins run 25/25 green (`cargo nextest run -j 4 -p ds-cli --test timeout`) and the ds-lower race pins 6/6 green, including 76-5's own `an_err_handler_over_the_adopted_race_union_keeps_the_kept_member` and `a_race_over_two_self_deiniting_members_keeps_their_claims`. No code change on this card; no dsmod reseat (no ds-lower source change); no new pins (the door pins already exist from r2g).

Hygiene note (76-4's second improvement item, verified not transcribed): `respan_exit` no longer leaves the return temp's band SET — the re-armed anchors spend at the completed exit per claim (`tail.rs:579-584`), landed with 76-5 itself, so the `respan-exit-band-hygiene` card is not filed.

Next slice: none on this card. Residual: prune the stale note from 76-4's body (twin cards 76-5 and err-race-adopted-union are the record).
