---
id: audit-claims-fires
description: "The claim-path audit's near-misses: worker-VM chan_fires never ride home, the REPL teardown's hook-literal pins, and the audit's clean verdicts"
status: done
priority: 3
type: task
tags: [audit, vm, deinit]
assignee: lane-fires-misses
created_at: 2026-12-05T23:14:48.717649118Z
updated_at: 2026-12-05T23:51:28.894205239Z
done_at: 2026-12-05T23:51:28.894205239Z
---
The 2026-12-06 fresh-eyes audit of the claim and hook-fire path (lane audit-claims, worktree branch lane/audit-claims, main 12191043): the checker's claim spend, the lowering's anchoring and `refuse_unowned_claim`, every staging seam's refusal arms, the fires queues, the settle funnel, every death/trap/completion door, the sweep's judge, and the collector's staging filter — read end to end and probed through `.ds` fixtures and a targeted VM test.

Fixed in this round's landing (no separate card): the retirement sweep's `names_version` judged the chan's fact rows alone, so a hot swap detaching the minting row while a list, map, cell, closure, or arena fact still rode a live container freed the row and the later fire resolved through it (panic at `pinned`, or a wrong-module hook after a row reuse). `names_version` now judges every fact carrier; pin `a_list_fact_surviving_a_row_retirement_resolves_a_freed_row` (crates/ds-vm/tests/sweep_fact_rows.rs) fails on the freed-row panic without the fix.

## Near-misses worth tracking (not landed)

1. Worker-VM fires never ride home: `ForkReturn` carries the fiber and its claims but not the worker VM's `chan_fires`, and the worker VM is cached per thread per drive. A fire queued worker-side (a staging refusal, the span-too-wide call-site refusal — the shapes the shadow bounce keeps checked code off, so only hand-assembled or fuzz code reaches them) strands in the cached VM; its held counts leak in the home store, and a later cargo on the same thread gates the stale fire out against a replaced slot instead of releasing anything. A fuzz harness driving the pooled executor over refusal shapes would settle whether a door owes the return a fires lane.
2. The REPL teardown's hook-literal pins: hooks firing at the session-end teardown re-pin canonical string copies no second `release_pins` reclaims (one pinned literal per hook that fired after the drain; bounded, dies with the store). `drain_completed_fires` runs the idempotent second release; `repl_teardown` does not.
3. `sweep_chan_leases`' fires skip the shared `gated_out` gate by door order (taken before the drain, the spans owned by the parked frame, the gate would pass anyway). Fine today; the exception deserves a comment-consistency glance if the sweep ever moves behind the drain.

## Clean verdicts (do not re-derive without a change in the audited sites)

- Both fire doors (`drain_chan_fires`, `fire_teardown_hooks_past`) read the one `gated_out` gate; the deadline-loss and cancel-cut loss doors queue into the gated queue; `word_live` routes by the RefId's owner axis, so a takeover's gate reads the right store.
- Double fire: `collect_teardown_drives` clears the establishment band at collection time, before any hook runs, so the trap drain and the recycle-door pass cannot fire one stamp twice; bandless sites fall back to the drained ledger.
- Every collector cascade staging site filters against the garbage set (`stage_fire` for list, map both sides, cell, chan buffer, arena; `held_ref_words` plus the `collected` mark for the closure arm and the parked senders); the unfiltered staging sites are store-path doors whose words are live by construction.
- Every hooked store's refusal arm queues the minted fact: list set/insert/push, map set (both sides), arena insert, cell set and the shared-cell refusal, the chan deposit/park/deadline arms, the closure build, and the call-site `queue_refused_call_fact`. The cell construction queues none by design: its claim spend rides the post-call window flush, so the frame still owns the claim on the trap path.
- Cross-fiber decs settle through the one funnel onto the decing side's queue (the loss queue under a walk, the live store mid-body), and the completion doors — root death, host resume, the pump, the sentinel delivery, the nursery drive, the REPL drives, the worker homecoming — all drain (pinned by completion_fires.rs and crossstore_fires.rs).
- Probes clean: `--par` par_map over deinit-minting bodies fires each fact once, byte-identical with the pool off; a lambda's mut-captured deinit value fires the displaced value's hook once at the store and the capture fact once at the object's death; a never-called lambda's capture fact fires once at the closure's death; union captures and catchall binders fire once.

## Landed (2026-12-06, lane fires-misses, branch lane/fires-misses, main 12191043)

1. The worker-VM fires ride home now: `ForkReturn` carries the worker VM's queued `chan_fires` (the extraction takes the loss queue in `run_on_worker`), and both homecomings merge the cargo's fires into the host's loss queue only once every slot stands reinserted (`ship_frame_batch`'s homecoming split into the two passes the fork pool's already ran), so no fire strands in the cached worker context and a same-drive cargo never gates a stale fire out against a replaced slot. The settle question answered with a caveat: the lane alone is not enough, because the only reachable producer — a resolution refusal queuing before the OP_CALL shadow bounce — meets a host redo that mints the same fact from the same staged span, so the transported duplicate would fire twice; the two `resolve_site_full` arity arms therefore skip the mint under `shadow_dispatch` (the dispatch-site arm at the tier-1 dispatch keeps minting: it traps worker-side and drains there, no strand). Pins: `the_worker_return_carries_the_queued_fires` (crates/ds-vm/src/forkpool.rs), `a_shadow_refused_resolution_mints_no_fact_the_host_redo_mints` (crates/ds-vm/src/vm/site.rs), `a_refused_stamped_call_fires_its_fact_once_across_the_opt_in` (crates/ds-vm/tests/multithread_executor.rs). Commit cc9361cc.
2. The REPL teardown runs the completion door's idempotent second `release_pins` now (beside `reclaim_fiber_kstr_rows`), on whichever store holds the root's context after the teardown pass, so a hook that fired after the drain no longer leaves its literal pinned until the store dies. Pin `a_sessions_teardown_releases_the_passes_its_hooks_repinned` (crates/ds-vm/tests/repl_entries.rs): a parked session whose claim hook displaces a hooked value queues a store fire only the pass behind the claims drain can fire; without the release the repinned literal strands (verified by reverting), with it the root store drains whole. Commit c9ecc12f.
3. Stays as audited: `sweep_chan_leases`' fires skipping the shared `gated_out` gate by door order is fine today; the sweep did not move, no comment change.
No interaction with the audit-claims round's `names_version` widening: this branch carries neither that change nor `sweep_fact_rows.rs`, and both fixes here leave `rc.rs` untouched. Test evidence: the fires/repl/completion/fork/teardown/chan/executor/claim filters plus the touched test binaries and the fuzz suites run green (123 + 215 + 383 + 16 tests).
