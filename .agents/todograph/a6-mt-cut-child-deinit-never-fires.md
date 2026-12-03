---
id: a6-mt-cut-child-deinit-never-fires
description: A cut child's minted extern handle fires its deinit exactly once on both drives; the pre-open cut is the spawn order's containment, not a lost fire
status: done
priority: 2
type: task
tags: [ffi, handles, multithread-executor]
created_at: 2026-12-02T23:08:03.888875812Z
updated_at: 2026-12-03T08:30:00.000000Z
done_at: 2026-12-03T08:30:00.000000Z
---
## Verdict (settled 2026-12-03, lane/mt-cut, base 0d553a5a)

The minted-handle cut drain is reachable and fires exactly once on both drives. `a_cut_child_fires_its_minted_handles_deinit_on_both_drives` (`crates/ds-cli/tests/multithread_executor_run.rs`) spawns a child that opens a bound extern's `~Copyable` handle and parks in `sleep(2s)`, then a sibling whose `cancel(net_err::timeout)` raises the flag; the fixture's own open/close statics answer the verdict, so an unclosed or a twice-closed handle reads apart. Both the plain and the `--multithread-executor` run print `opened 1 closed 1` and neither prints the child's post-sleep line, so the cut — never the deadline — ended the child.

The original "the handle is never minted" observation is the order's: with the canceller spawned first the same program re-measured here prints `opened 1 closed 1` on the plain drive and `opened 0 closed 0` under the executor. The plain drive lands a Ready first entry's straight-line work under a raised flag, while the batch parks every rider at its first host-owned seam — a bound callee included — and the flag's cut then takes it at that resume point before the call runs.

## Why a worker never mints (the invariant)

`shadow_bounce` answers true for every `Resolved::Bound` (`crates/ds-vm/src/vm/site.rs`), so a worker parks the instruction Preempted before any foreign call runs and the host re-executes it at the same pc. An extern handle's key word therefore mints host-side on both drives, the receiving `~Copyable` binding's claim is established by host-side code, and the cut drain (`cancel_current` → `teardown_fiber`) is the sequential drive's own. The `ClaimTable` a cargo carries never holds a claim either: a riding child is a never-entered first entry. A cut can lose only what a cut before the first foreign call never created.

## Next slice

The deinit door owes nothing. The ordering artifact stays open as its own question: an executor-flagged run answers `opened 0` where the plain run answers `opened 1` for a child a preceding sibling cancels, so "the flagged run answers the plain bytes" holds for a cut child only once its first host-owned seam ran. Whoever owns the executor's containment contract decides whether the pre-open cut should let the child's straight-line work land first (the plain drive's shape) or the divergence is the executor's documented semantics.
