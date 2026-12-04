---
id: bench-pin-gate-skip
description: The pin-bake gate skips green on a debug profile or a valgrind-less host, and the PINS/KERNELS parity assertion sits behind the skip
status: done
priority: 3
type: task
tags: [M9, performance]
created_at: 2026-12-04T09:57:28.38215894Z
updated_at: 2026-12-04T10:02:51.269812491Z
done_at: 2026-12-04T10:02:51.269812491Z
---
`crates/ds-pins/tests/pin_bake.rs` skips green in two cases: a debug-profile run (`cfg!(debug_assertions)`) and a host without valgrind. The `KERNELS.len() == PINS.len()` parity assertion — every kernel carries a pin and every pin a kernel — sits behind both skips, so the workspace gate (`cargo nextest run --workspace`, a debug profile) never checks the table's shape, and a pin added without its kernel (or the reverse) reads green there. The `pin-bake` CI job runs the bench profile and would catch it, but only on the pull request that lands it.

The fix is a `crates/` edit: assert the table's shape and name every kernel before the profile and valgrind guards, keeping the measurement itself behind them. Also worth a line: with a missing valgrind the gate's green says nothing about the counts, so a leg that *requires* the measurement (the release push path) needs the skip to be an error rather than a note.
