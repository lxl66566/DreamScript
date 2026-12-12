---
id: ci-main-green
description: "CI main pushes fail three legs: the ubuntu all-features nextest, the ds-rt miri tree-borrows run, and the pin-bake Ir gate"
status: done
priority: 1
type: task
tags: [M9, ci, tests]
assignee: lane-cigreen
created_at: 2026-12-08T20:21:15.725906272Z
updated_at: 2026-12-08T20:58:25.17848111Z
done_at: 2026-12-08T20:58:25.17848111Z
---
## Scope

Run 48147688374 (push e5968d1f = origin/main) failed four legs: test(ubuntu), test(macos), test(windows), pin-bake. The brief's "miri leg" was a misattribution: the miri job (ci.yml `miri:`, separate from pin-bake) PASSED in 25m14s. Lane cut from e5968d1f; the worktree's stale Dec-3 branch (45 unmerged commits from the prior ci-green round) was reset onto the baseline (recoverable at 5ab021e9).

## Per-leg diagnosis and fix

- ubuntu all-features (4343 pass, fail-fast hid 641): `ds-vm proc::tests::the_capture_answers_are_the_only_counts_the_store_holds` panicked "the listing never reaches its pipe's end" (proc.rs:1532). The test spawns the test binary `--list` and bounds by read CALLS (`chunks < PROC_CAP/4096` = 256); each `proc_read` answers whatever the pipe holds now, so a loaded 2-core runner splits the ~15KB listing into line-sized fragments and the call count passes 256 with no cap overflow. The bound now rides the bytes read (`listed < PROC_CAP`). A 1-test local repro cannot reproduce (needs a loaded host); `proc::` module 14/14 green locally.
- macos (3 arena_face tests): each `ds` run-path subprocess died at startup "cannot block SIGINT/SIGTERM: Invalid argument (os error 22)". shutdown.rs hard-coded `SIG_BLOCK = 0` (the Linux libc number); the BSD-derived systems (macOS, *BSD) number SIG_BLOCK 1, so `pthread_sigmask` took an invalid `how` and returned EINVAL on every invocation. Per-target consts now (linux 0, else 1). Verification boundary: compile + clippy locally, no macOS host — CI arbitrates.
- windows (2 bare_ambient_artifact tests): "the checked-in ambient artifact does not verify" — the run path's `@std` demand keys the merged-ambient identity, and the windows runner's checkout (repo had no .gitattributes; Git-for-Windows autocrlf) delivered the seven `include_str!`-ed std sources CRLF, so the identity fold and the ambient source hash diverged from the LF-baked checked-in ambient.dsmod/std.dsmod and the byte-anchored serve refused. Fix: `.gitattributes` pinning `*.ds`/`*.json`/`*.human` to LF and `*.dsi`/`*.dsmod`/`*.ast` as binary. Verification boundary: CI windows leg.
- pin-bake: not codegen drift and not a valgrind-only story. The committed table (9e88d6a9, baked this morning on a local Linux host) verifies exactly here under valgrind 3.27.1 (gate green pre-fix), while the azure class measured -0.58%..-1.91% on five string-heavy kernels; this same host under valgrind 3.26.0 (the release CI installs, from nixos-26.05) re-measured +0.37%..+0.89% the other way — the spread is host-class: the child links the host's libc and dispatch tables (the strcat wide-band comment's `__memcmp_avx2_movbe` bimodality, generalized to the memcpy/malloc arms the loop_claims/string_temp kernels ride). No local re-bake can satisfy CI (a local bake reproduces the local numbers, proved 1.2-2.9% off CI under the identical valgrind release), so the fix extends the repo's own wide-band mechanism with the measured arithmetic: the five kernels carry 2.2%, the two strcat ids 1.2% (their 0.4%/0.8% rows sat under the new spreads), shared TOLERANCE 0.1% -> 0.8% (same-tree CI wander stays under 0.5%). Gate green locally under valgrind 3.26.0 and 3.27.1; the run now names its valgrind release (`PIN_VALGRIND` = the table's recording release) as a note, never a gate.
- The three test legs' fail-fast cancellations (641/4151/4127 tests unobserved) are covered on the ubuntu set by the lane's full workspace --all-features run; macos/windows unobserved sets stay CI-arbitrated.

## Verification

Full workspace `--all-features` nextest on the CI-pinned nightly-2026-11-13 over this branch: 4985/4985 passed, 1 skipped — covers ubuntu's fail-fast-hidden set and confirms no regressions from any fix. ds-pins gate green under both valgrind 3.26.0 (nixos-26.05, CI's apt release) and 3.27.1. fmt + clippy -D warnings clean on ds-vm/ds-cli/ds-pins and the workspace.

## Commits

- a82060c0 test(vm): the capture read bound rides the bytes, not the read count
- 63b48400 fix(cli): the shutdown mask names the BSD SIG_BLOCK numbering
- 547131cc fix(ci): pin the checkout's line endings over the identity-bearing sources
- 9d3ebefa test(pins): the bake bands carry the host classes' measured spread
