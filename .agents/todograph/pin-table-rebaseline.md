---
id: pin-table-rebaseline
description: pin_bake fails at clean main - the committed PINS table drifted as merged rounds changed codegen; re-baseline under the exclusive lock
status: in_progress
priority: 1
type: task
tags: [review-2026-12-01, perf, pins]
assignee: lane-ac
created_at: 2026-11-30T23:14:14.478672253Z
updated_at: 2026-12-01T00:17:31.593124139Z
---
Found by lane r2-vmhot (2026-12-01 round): the committed pin table fails pin_bake at clean main independent of any lane - strcat serving +2.60%, string_temp borrowing +2.31%, loop_claims reset +1.83% and more; the PINS baseline drifted as the merged rounds changed codegen shape. Re-baseline through the house flow: flock -x /tmp/myflock.lock timeout 3600 cargo test -p ds-pins --release --profile bench -j 4 (the exclusive benchmark lock; schedule when the machine is quiet), regenerate the table, review each kernel's delta against its last recorded number, and record any delta beyond noise in the commit message. The V2 native-table restructure reverted by the vmhot lane (wall -5.2% but +19 Ir/native-call with two pins +8.52%) should be judged against the re-baselined table afterwards - its working state is preserved at /tmp/vmhot-final on the host.
