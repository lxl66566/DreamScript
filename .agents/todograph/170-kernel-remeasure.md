---
id: 170-kernel-remeasure
description: Re-measure the mutation kernel before/after under the landed count door; measurement-only tail, no dep on the JIT tier
status: done
priority: 2
type: task
tags: [M3, performance]
assignee: lane-kernelmeasure
created_at: 2026-12-03T20:21:14.53130445Z
updated_at: 2026-12-03T23:07:26.168146098Z
done_at: 2026-12-03T23:07:26.168146098Z
---
Split from 170 (2026-12-04). The count-based mutation door landed; the kernel's own before/after re-measurement under the door stays owed (the 2026-11-28 item 178 measurement predates it). Measurement-only: one callgrind pass per face under flock -x, results recorded on the card; no code change expected.
## Measured (2026-12-04, lane kernelmeasure)

One Callgrind pass per face on main at d4030c73 under `flock -x /tmp/myflock.lock` (gungraun lib 0.20.0 needs its matching runner; the installed gungraun-runner 0.20.1 refuses the 0.20.0 lib, so 0.20.0 was installed to a private prefix and passed via `GUNGRAUN_RUNNER`). Deterministic Ir, so a single pass is its own median.
`arena_bypass` beside the 2026-11-28 item-178 row: arena 5.9744G -> 4.9250G Ir (-17.6%), checked reference 7.0978G -> 5.7875G Ir (-18.5%), hand-rolled slab 12.6541G -> 10.9313G Ir (-13.6%); the bypass tax now reads 2.22x the arena face and 1.89x the checked reference (was 2.12x and 1.78x, the gap widening because the container faces improved more than the slab did).
`mutation_kernel`: 327,618,983 Ir, beside the copy-before-write door landing's median 326,394,832 (+0.375%) and the pre-value-semantics baseline 287,304,565 — the standing value-semantics tax reads 1.140x, was 1.136x.
Verdict: the count door's cost is absorbed, not a regression. Every `arena_bypass` face is 14-18% cheaper than the recorded numbers, consistent with the perf round after the door (one-word MOV and arena reads, the store's pool for the growing element span, whole-span slots) swamping the door's per-mutation count read and answer re-store; the mutation path itself is flat within 0.4% of its recorded door number. The question this card owed is answered; no further measurement slice.
