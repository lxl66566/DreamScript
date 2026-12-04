---
id: implementation-plan-no-gc-stale
description: implementation-plan scope guard still says no GC in v0 beyond the two-hook interface; the cycle collector landed 2026-11-30
status: done
priority: 3
type: task
tags: [docs, memory, plan]
created_at: 2026-12-04T08:11:00.15574274Z
updated_at: 2026-12-04T08:27:08.9993974Z
done_at: 2026-12-04T08:27:07.581003538Z
---
## Current state

`docs/en/implementation-plan.md`'s scope guard still says "no GC in v0 beyond the committed two-hook interface". The cycle-candidate half of that interface landed 2026-11-30 (card `rev-b6-impl`, `docs/en/status.md` M4, `docs/en/design-decisions.md` H4): a store runs a shadow-count trial deletion over buffered nonzero-dec candidates at the allocation cadence or the candidate pressure, with `Vm::set_cycle_collection` the host opt-out. The guard now contradicts the landed memory face.

## Fix

Restate the guard as "no GC beyond reference counting and the cycle collector" (or the H4 ruling's final wording), and keep the weak-ref hook named as the remaining growth path. The file is outside docsaudit2's edit scope this round.

Landed (2026-12-04, lane planfix, commit 9ee175e1): the scope guard now reads "no GC beyond reference counting and the bounded cycle collector (the weak-ref hook stays the growth path)", the H4 ruling's own wording; the cycle-candidate half's landing record stays in `docs/en/design-decisions.md` H4 and `docs/en/status.md` M4.
