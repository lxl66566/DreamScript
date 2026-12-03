---
id: a6-mt-cut-child-deinit-never-fires
description: A nursery-cancelled child's deinit-carrying handle never closes under --multithread-executor; the sequential drive closes it once at the cut drain
status: open
priority: 1
type: task
tags: [ffi, handles, multithread-executor]
created_at: 2026-12-02T23:08:03.888875812Z
updated_at: 2026-12-02T23:08:03.888875812Z
---
## Current state (tip f76de7b2)

Under `--multithread-executor`, a spawn child holding a deinit-carrying handle (the FFI opaque-handle shape: `~Copyable` struct, one int field, `deinit { dsx_close(self.key) }`) that is CUT by a sibling's `cancel` never fires its deinit anywhere in the process lifetime. The sequential drive fires it exactly once at the cut drain. Same shape with a completing child closes once in both executors (n5), so the miss is specific to the cut child's kept claims on the MT path.

Verified at HEAD with a C fixture whose `dsx_close` appends to a log file: canceller's close present, cut sibling's close absent, deterministic 9/9 runs across three probe shapes (sibling parked in a blocking foreign call; sibling parked in `sleep(nanos)`; main sleeping 300ms past the sibling's completion window before reading the counter). The counter read and the C-side log agree: the close never happens, it is not merely late.

Repro (scratch /root/programs/DreamScript-wt/audit-ffi-scratch, pkgs/probe_n2..n4, runpkg.sh):
`ds run --multithread-executor pkgs/probe_n2/app.ds` prints 1; the same run sequential prints 2; closes.log shows one "closed 77" line under MT, two under sequential.

## Cause / owning site

The MT executor's first-failure cut path drops a parked/pinned child without running the kept-deinit drain that the sequential teardown drive runs (status.md's "a cut loser's kept deinit firing at the teardown drain" is pinned on the sequential path; the MT wake-boundary note "a world-parked orphan wakes only under the next host executor loop" matches the abandoned-parked-fiber behavior). Owning surface: crates/ds-vm/src/forkpool.rs + the host executor loop's cut/batch doors (vm/execute.rs), interacting with the bound-call fiber pin (vm/call.rs invoke_bound) — though the sleep-only probe shows the pin is not required, the plain parked-fiber cut loses the claims too.

Note: this sits beside the in-flight MT lanes (audit-mt/audit-mt2); the leak was found from the FFI handle-contract direction (the deinit is the only close a foreign resource gets), so the card records the FFI-facing repro. If the MT round already owns the cut-drain sweep, fold this card into it.

## Next slice

Make the MT cut/batch teardown run the same kept-deinit drain the sequential drive runs at first-failure cancellation, and pin it with the n2/n3 shape under `--multithread-executor` (close counter reads 2, log shows both closes, deterministically).
