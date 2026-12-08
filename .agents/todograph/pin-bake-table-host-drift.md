---
id: pin-bake-table-host-drift
description: "The committed pin-bake table does not reproduce on a fresh private-target build of this host: every row drifts 1-3% past the 0.1% band at pristine HEAD"
status: done
priority: 2
type: task
tags: [M8, pin-bake, ci]
assignee: lane-pin-drift
created_at: 2026-12-05T22:20:26.79561808Z
updated_at: 2026-12-05T23:01:53.110811395Z
done_at: 2026-12-05T23:01:53.110811395Z
---
## Findings

The committed table reproduces nowhere measurable. CI's pin-bake job has failed every run since at least the 2026-11-20 run (timeouts first, then divergence failures — run 47410968395 red with -2.71%..+2.66% ten minutes after the table landed, run 47553022362 red with -0.46%..+5.10%), so the presumed-green gate has been permanently red: nobody reads it, and the job pins nothing while every other build floats (no `rust-toolchain.toml`; the job uses `dtolnay/rust-toolchain@stable`, which bumped 1.100.0 to 1.100.1 mid-window with unchanged source; dev hosts float their own default — this host's is nightly 1.102.0-nightly (2026-12-01)).

scalar_loop::scalar_dispatch, measured on this host by lane pin-drift (private target dirs, pristine sources, valgrind 3.27.1) against CI runs 47410968395 (source 6e28b8b8) and 47553022362 (source 12191043):

| source | CI stable 1.100.1 | here stable 1.100.1 | here nightly 1.102.0 | committed table |
|---|---|---|---|---|
| 6e28b8b8 | 4,858,319,245 | 4,858,615,913 | 4,858,608,423 | 4,993,568,629 |
| 12191043 (main) | 4,970,823,900 | 4,971,135,681 | 4,861,123,510 | 4,993,568,629 |

Three load-bearing facts. (1) Same toolchain, same source, host vs CI agrees to 0.006%: Linux builds of one source reproduce each other inside the band, so CI and a Linux dev host can share one table and recording does not need CI itself. (2) Cross-toolchain jitter is source-dependent, not single-digit: stable vs nightly agree to 0.0002% at 6e28b8b8 and diverge 2.26% at 12191043 (the batch's vm/jit changes re-inlined only under stable), which falsifies the harness doc's blanket single-digit claim and defeats any ruling that only pins a toolchain while leaving the table floating over sources. (3) The committed table sits 0.46%–2.86% from every Linux build measured and matches none — it was recorded in some foreign environment (another-OS target, plausibly the author's Windows tree, or a stale-artifact build), a phantom baseline the gate can never assert.

## Ruling proposal

Machine-proposed by lane pin-drift, awaiting author ratification. Option (b) alone — tighten the toolchain pin — is refuted by (3): pinning cannot make the committed table assert anywhere because the table is not a Linux number. Option (c) — per-host tables — is unnecessary given (1). Adopt option (a) with a pinned gate: CI is the table's source of truth; the pin-bake job runs a dated toolchain pin (landed here: 1.100.1, chosen to equal this host's stable so re-recording is locally reproducible and verified against CI within 0.006%), and every re-baseline records with `PIN_BAKE_RECORD=1` from a Linux build under the job's pinned toolchain, the pin move and the table landing in one commit with the recording environment (host OS, rustc, valgrind) named in its message. A repo-wide `rust-toolchain.toml` (dev builds equal CI binaries everywhere) stays open as its own deliberate change — it drags the miri and fmt jobs' overrides with it.

## Landed here

ci.yml pins the pin-bake job to 1.100.1 with the deliberate-change comment; the harness's measurement-model doc corrects the jitter claim (single-digit within one host, band across Linux hosts, percents across a foreign target) and the divergence message names the gate's Linux toolchain.

## Next slice

See pin-bake-table-rebaseline-linux: re-record all nine rows on a pristine tree under the pinned toolchain and let the job's next green run verify the table.
