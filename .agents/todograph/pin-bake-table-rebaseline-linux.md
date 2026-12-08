---
id: pin-bake-table-rebaseline-linux
description: The nine committed pin rows re-record from a Linux build under the pinned 1.100.1 toolchain, verified by the pinned job going green
status: done
priority: 2
type: task
deps: [pin-bake-table-host-drift]
tags: [M8, pin-bake, ci]
assignee: lane-pin-rebaseline
created_at: 2026-12-05T23:01:46.233324975Z
updated_at: 2026-12-05T23:38:39.303456053Z
done_at: 2026-12-05T23:38:39.303456053Z
---
Re-record the nine committed pin-bake rows from a Linux build under the gate job's pinned toolchain, per the ruling on pin-bake-table-host-drift: on a pristine tree with a clean private target dir, `cargo +stable nextest run --cargo-profile bench -p ds-pins --test pin_bake` with `PIN_BAKE_RECORD=1` (rustc 1.100.1, the toolchain ci.yml's pin-bake job pins), paste the printed table into `PINS`, and name the recording environment (host OS, rustc, valgrind) in the commit message. Verification is the pinned pin-bake job's next green run — until that run passes, the job is expected red. Any source change between the recording and the merge re-records again; the recording host must be Linux (host-vs-CI agreement measured at 0.006%), never a foreign-OS target.

## Landed here

Re-recorded from a pristine Linux build under the pinned toolchain: NixOS x86_64-linux (kernel 7.2.11-zen1, 32 cores), rustc/cargo stable = 1.100.1 (the ci.yml pin-bake pin), valgrind 3.27.1 (callgrind --cache-sim=no), with PIN_BAKE_RECORD=1 via cargo +stable nextest run --cargo-profile bench -p ds-pins --test pin_bake on a private target dir at lane/pin-drift 646e5c2d. All nine rows moved off the phantom table (-0.45%..+5.11%); scalar_loop lands at 4,971,277,130 against the drift card's stable-1.100.1 host measurement of 4,971,135,681 at main (0.003%). The gate (no RECORD, PIN_BAKE_REQUIRE=1) answered all-nine green twice on this host; the pinned CI job is expected green on its next run after this lands. Residual: one gate observation of claiming_cats at +40,000,115 Ir (+0.27%, a whole-run slow-path flip never reproduced across the record pass, two direct solo measurements, and the second gate run) — if the pinned job ever flakes on that kernel alone, suspect a nondeterministic slow path in the claim-ledger acquire, not the table.
