---
id: cancel-fairness-starvation
description: "No scheduler fairness: a CPU-bound child starved the single-thread executor and delayed a 1 ms cancel by 21.9 s; latency rides spawn order and park structure"
status: in_progress
priority: 2
type: task
tags: [vm, executor]
assignee: lane-fair
created_at: 2026-12-10T20:32:00.587496591Z
updated_at: 2026-12-10T22:10:47.571732199Z
---
Review finding #17 (lane, /tmp/dsprobe-conc/p7_spin*.ds): a CPU-bound child starved the single-thread executor and delayed a 1 ms cancel by 21.9 s; only a pre-entry cancel flag cut the spinner, so cancellation latency depends on spawn order and park structure rather than the cancel call. The multi-thread executor (card 164, done) is opt-in and does not change the default drive; when slicing, judge the single-thread cadence against 170-jit-elision's page-resident back-edge door analysis. P2.
