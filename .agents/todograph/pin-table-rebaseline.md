---
id: pin-table-rebaseline
description: pin_bake fails at clean main - the committed PINS table drifted as merged rounds changed codegen; re-baseline under the exclusive lock
status: done
priority: 1
type: task
tags: [review-2026-12-01, perf, pins]
assignee: lane-ac
created_at: 2026-11-30T23:14:14.478672253Z
updated_at: 2026-12-01T02:57:42.193491239Z
done_at: 2026-12-01T02:57:42.193491239Z
---
Found by lane r2-vmhot (2026-12-01 round): the committed pin table fails pin_bake at clean main independent of any lane - strcat serving +2.60%, string_temp borrowing +2.31%, loop_claims reset +1.83% and more; the PINS baseline drifted as the merged rounds changed codegen shape. Re-baseline through the house flow: flock -x /tmp/myflock.lock timeout 3600 cargo test -p ds-pins --release --profile bench -j 4 (the exclusive benchmark lock; schedule when the machine is quiet), regenerate the table, review each kernel's delta against its last recorded number, and record any delta beyond noise in the commit message. The V2 native-table restructure reverted by the vmhot lane (wall -5.2% but +19 Ir/native-call with two pins +8.52%) should be judged against the re-baselined table afterwards - its working state is preserved at /tmp/vmhot-final on the host.
INTERRUPTED 2026-12-01 (emergency stop) - resume here: all 9 kernels already measured twice on clean aa4e87b3 under the exclusive lock (record run /tmp/pins-record.log; two runs agree within 331 Ir); toolchain did NOT roll since baseline 74209f66 so every delta is codegen from merged rounds (4 big positives all land on 8c429662's unpinned-KSTR-borrow fallback, negatives on dispatch-neighbor relowering from 66dd983a/d64be71a; no unexplained (c) items; rename-artifact ruled out - fixtures are hand-assembled bytecode with zero stdlib calls); remaining: swap PINS to the 9 fresh numbers, exclusive-lock gate confirm, judgment commit, done note - exact rerun commands (note --release conflicts with --profile bench on cargo 1.102, use --profile bench alone) and the full old/new/classification table are in wt/r3-pins/RESUME.md (tmp commit 9e70aaba).Done 2026-12-01 (lane pins, commit c96f7e1c over the rebased tree): the nine-kernel Ir table re-baselined from the double-locked measurement (record run and a first gate run agreeing within 331 Ir); the exclusive gate confirmed all nine at 0.1% tolerance on the rebased tree. Judgment carried in the commit body: the four large positives land on 8c429662's unpinned-KSTR-borrow fallback (correctness cost, predictable from its semantics), the negatives on dispatch-neighbor relowering (66dd983a/d64be71a); no unexplained items. /tmp/vmhot-final still owes the V2 native-table re-judgment against this table.
