---
id: tier2-root-entry-pin
description: The ds-pins real-module differential rides the degraded path; with granularity and root entry landed it should arm tier 2 and pin the compiled root
status: done
priority: 2
type: task
tags: [perf, jit, pins]
assignee: lane-rootleg
created_at: 2026-12-08T22:33:03.984034047Z
updated_at: 2026-12-08T22:42:57.460316252Z
done_at: 2026-12-08T22:42:57.460316252Z
---
## Closure (lane-rootleg, 2026-12-09, commit 6de4caa6)

The leg upgrades from the degraded-identity route to the granular install (`crates/ds-pins/tests/real_module_diff.rs`), armed at VM creation with the CLI `--tier2` timing. Measured shape of the merged fib module (179 functions) behind the switch: 87 slots lower, 26 std-face leaves flip their descriptors (clone/ord/hash/default scalar leaves, view_len, list[int]#sum, max/min, is_ws, keys, rand_next, day_floor); the leg names `clone#int#clone` as its engaged pin, gated on `ds_jit::word1::available()`, off which every descriptor stays interpreted. The kernel's own functions refuse on recorded faces: `fib` lowers to SSA but its plain-call recursion cycle refuses the writer (word1 None, descriptor interpreted); `main` refuses the lowering itself — `LowerError::NoAnswerPath`, its println world-call ending opens no answer path. The kernel's drive calls none of the compiled leaves, so the root entry never enters a page in this module under today's coverage; the leg pins that boundary (descriptor-level engaged per the 64dc8804 seam line) instead of a root ride — the seam row covers runtime engagement. No correctness bug surfaced: every tier pair (fib matrix, main answer, golden bytes, leftover liveness) answered identically before and after the upgrade. Suite: 986 ds-pins/ds-jit/ds-vm dev tests green, release-profile main drive green, clippy -D warnings clean, fmt clean.

## Residual

When std coverage reaches main's world-call answer face or the writer learns plain-call recursion, the leg's kernel-functions-stay-interpreted assertions go red and force the upgrade to a root-entry engaged ride — that is the leg's own escalation trigger, recorded in its doc comment.