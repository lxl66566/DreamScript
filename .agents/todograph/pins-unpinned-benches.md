---
id: pins-unpinned-benches
description: Four of the eight gungraun bench files carry no committed Ir row, so their measured costs have no drift gate
status: done
priority: 3
type: task
tags: [M9, performance]
assignee: r19bench
created_at: 2026-12-04T10:02:49.6436249Z
updated_at: 2026-12-14T21:39:16.934587933Z
done_at: 2026-12-14T21:39:16.934587933Z
---
`crates/ds-pins` carries eight gungraun bench files but the committed `PINS` table pins kernels from four of them (`scalar_loop`, `strcat_temp`, `string_temp`, `loop_claims`). `arena_bypass`, `ref_deref`, `mutation_kernel`, and `reentry_kernel` have measured costs recorded in prose only (the reference read's 3,532 against 9,425 Ir, the collection door's 1.136x mutation tax, the arena bypass's 3.47x), so a codegen change that moves them is caught by no gate — only by re-reading the prose.

Adding them is a measurement, not an edit: each new kernel needs a harness entry naming its gungraun bench, a `drive()`-shaped entry point (the four current kernels' benches expose one; the others drive through fixture builders), and a `PIN_BAKE_RECORD=1` bake on the CI-pinned runner to record the row. The `KERNELS`/`PINS` pairing check now fails loudly the moment a kernel is added without its row, so the edit cannot land half-done.

## Partial finding 2026-12-04 (lane cihygiene)

The rows cannot be produced from the dev host: the committed table is CI-runner-relative (all nine pinned kernels drift +0.45%..+4.51% here while pristine main drifts identically), so a `PIN_BAKE_RECORD=1` run here bakes counts the `pin-bake` leg then measures past its 0.1% band and fails. The edit and the record land together on the runner class, in this order:

1. `crates/ds-pins/benches/{arena_bypass,ref_deref,mutation_kernel,reentry_kernel}.rs` spell their `drive` and fixture builders `pub(crate)` (`arena_bypass::drive` already is): `tests/pin_bake.rs` reaches them through `#[path]` modules, where a private item is invisible.
2. `KERNELS` gains the seven rows the four files' bench ids name: `arena_bypass::arena_bypass::{arena,reference,bypass}` over `drive(arena_module())`, `drive(reference_module())`, `drive(slab_module())`; `ref_deref::ref_deref::{deref,guard}` over `ref_module()` and `slab_module()`; `mutation_kernel::mutation_kernel::mutation` and `reentry_kernel::reentry_kernel::reentry` over their `kernel_module()`.
3. `PIN_BAKE_RECORD=1 cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake` prints one `("<id>", <count>)` per kernel; paste them into `PINS` in the same commit, since `the_pin_table_names_every_kernel_exactly_once` now reds a kernel without a row on every host and every profile.

The prose counts in those four files are `cargo bench` medians, never rows: the bake measures whole-process Callgrind Ir of its own test binary, so a kernel's row has to come from the record mode above.

## Parked 2026-12-07 (lane benchpins, two-environment measurement, author ruling pending)

The lane's harness edits are complete on branch `lane/benchpins` (tmp commit 92628962, unmerged): the four bench files expose `pub(crate)` drive/builders and `tests/pin_bake.rs` names all 16 KERNELS rows. The branch cannot merge: the 7 new kernels have no PINS row, and no reachable environment qualifies to record one — the committed nine-row table was measured under a runner environment that no longer exists (the CI leg floats on `ubuntu-latest`), and both reachable environments sit outside the band against it: the NixOS host -0.8%..-3.9%, the ubuntu:26.04 + rustc 1.100.1 + valgrind 3.26 + nextest 0.9.146 container likewise (scalar_dispatch 4,778,443,575 container / 4,779,045,760 host against the committed 4,971,277,130, -3.87%). The two environments agree with each other to ~0.01-0.5%, so the baseline drifted, not the measurement. Recording locally would fake-green the pairing gate; the merge verdict waits on the author's ruling: re-baseline all 16 rows on a runner-class environment and pin the CI leg to the same fixed image (the floating `ubuntu-latest` guarantees recurrence), or record the 7 rows wherever the nine-row oracle still reproduces. Measured Ir, two rounds each, committed table for cross-check:

| kernel | container | host | vs committed |
|---|---|---|---|
| scalar_loop::scalar_dispatch | 4,778,443,575 | 4,779,045,760 | -3.87% |
| strcat_temp::serving_cats | 7,375,894,113 | 7,376,546,750 | -2.5% |
| strcat_temp::claiming_cats | 14,615,938,376 | 14,701,535,741 | -2.1% |
| string_temp::borrowing_loads | 3,800,930,928 | 3,801,515,684 | -3.1% |
| string_temp::claiming_loads | 17,520,936,481 | 17,861,534,190 | -2.7% |
| loop_claims::reset_held_to_overwrite | 4,180,775,961 | 4,181,434,377 | -3.4% |
| loop_claims::reset_released_at_use | 9,110,926,293 | 9,281,522,982 | -3.3% |
| loop_claims::rebuild_held_to_overwrite | 10,495,932,159 | 10,581,547,189 | -2.6% |
| loop_claims::rebuild_released_at_use | 10,495,932,333 | 10,581,547,590 | -2.6% |
| arena_bypass::arena | 5,190,328,189 | 5,212,853,761 | new |
| arena_bypass::reference | 6,021,915,278 | 6,059,391,140 | new |
| arena_bypass::bypass | 11,022,628,116 | 11,185,074,650 | new |
| ref_deref::deref | 864,838,548 | 877,291,538 | new |
| ref_deref::guard | 1,892,127,482 | 1,917,674,833 | new |
| mutation_kernel::mutation | 616,079,035 | 620,977,027 | new |
| reentry_kernel::reentry | 428,728,326 | 430,850,416 | new |
Parked on the author ruling: both reachable environments sit outside the nine-row oracle's band (the recording environment is gone; CI floats ubuntu-latest), so the 7 new rows can record nowhere honest locally; branch lane/benchpins holds the complete harness edits, unmerged.

Landed 2026-12-14 on lane/r18-pins 15268eea: the four unpinned bench files' kernels joined the bake gate and the whole 20-row table re-baselined on this dev host as the pinned oracle (dev-host-relative, nix-pinned toolchain); ci.yml's pin-bake toolchain pin moved to nightly-2026-12-08 with it. Next slice: the 7 new rows ride the shared 0.8% band and their CI runner-class spread is unmeasured (benchpins' container-vs-host deltas predict up to ~1.5%) — if the first ubuntu-latest run reds one of them, widen those rows from that measurement; the kache and CI-runner wall residuals stay on their own cards.


## Ruling 2026-12-14 (machine-made, coordinator r18)

The committed table's oracle is unreproducible: the CI leg floats on `ubuntu-latest`, and both reachable environments (the NixOS dev host, the ubuntu:26.04 + rustc 1.100.1 + valgrind 3.26 container) sit outside its band against it while agreeing with each other to 0.01-0.5% — the baseline drifted, not the measurement. The whole table re-baselines on this dev host as the new pinned oracle, and the table is dev-host-relative (nix-pinned toolchain). The pin-bake job's environment statement pins to the same class: ci.yml's toolchain pin moves 1.100.1 -> nightly-2026-12-08, the compiler the oracle rode; the runner's apt valgrind floats and its release shift rides the bands as a note.

## Bake 2026-12-14 (lane r18pins)

Recording environment: NixOS x86_64-linux, nix rustc 1.102.0-nightly (3839a756d 2026-12-08), valgrind 3.27.1 (callgrind --cache-sim=no), nextest 0.9.146, whole-process Ir of the harness's own test binary, `PIN_BAKE_RECORD=1 PIN_BAKE_JOBS=4` under `flock -x /tmp/myflock.lock`, private target dir, 108s cell. `PIN_VALGRIND` moves 3.26 -> 3.27 with the table. The 20-row table replaces the 13-row one wholesale; the drift column is against the committed pre-rebaseline rows and carries the 12-13/12-14 vm/jit landings plus the nix nightly bump 12-01 -> 12-08 (whole-percent re-inlines, the season's normal drift scale), not measurement noise.

| kernel | recorded Ir | vs committed |
|---|---|---|
| scalar_loop::scalar_loop::scalar_dispatch | 4,839,045,416 | +1.26% |
| kernel_vm::seam::seam_dispatch_tier2 | 736,665,840 | +0.02% |
| strcat_temp::strcat_temp::serving_cats | 7,566,581,044 | +2.58% |
| strcat_temp::strcat_temp::claiming_cats | 14,466,552,911 | -1.60% |
| string_temp::string_temp::borrowing_loads | 3,816,575,254 | +0.40% |
| string_temp::string_temp::claiming_loads | 17,501,576,564 | -2.02% |
| loop_claims::loop_claims::reset_held_to_overwrite | 4,156,539,971 | -0.60% |
| loop_claims::loop_claims::reset_released_at_use | 9,101,564,029 | -1.94% |
| loop_claims::loop_claims::rebuild_held_to_overwrite | 10,406,573,306 | -1.65% |
| loop_claims::loop_claims::rebuild_released_at_use | 10,406,569,094 | -1.65% |
| wallclock_kernels::wallclock_kernels::fib::fib | 16,825,948,556 | +4.17% |
| wallclock_kernels::wallclock_kernels::combinators::combinators | 6,803,640,226 | +4.59% |
| wallclock_kernels::wallclock_kernels::records::records | 5,012,779,320 | +2.69% |
| arena_bypass::arena_bypass::arena | 5,340,535,956 | new (benchpins 12-07 host: 5,212,853,761, +2.45%) |
| arena_bypass::arena_bypass::reference | 6,182,974,203 | new (benchpins 12-07 host: 6,059,391,140, +2.04%) |
| arena_bypass::arena_bypass::bypass | 11,288,251,812 | new (benchpins 12-07 host: 11,185,074,650, +0.92%) |
| ref_deref::ref_deref::deref | 1,001,035,969 | new (benchpins 12-07 host: 877,291,538, +14.1%) |
| ref_deref::ref_deref::guard | 2,033,713,253 | new (benchpins 12-07 host: 1,917,674,833, +6.05%) |
| mutation_kernel::mutation_kernel::mutation | 751,446,927 | new (benchpins 12-07 host: 620,977,027, +21.0%) |
| reentry_kernel::reentry_kernel::reentry | 559,683,775 | new (benchpins 12-07 host: 430,850,416, +29.9%) |

The four new-file kernels sit +6%..+30% over the 12-07 benchpins host numbers: their bench sources changed on main 12-13 (6f48b6b8 rewrote mutation_kernel, 2f173d5c re-routed the other three through the derive expansion) and the toolchain rolled, so the deltas are the season's drift, not a measurement disagreement. The pairing pin reds on exactly the 7 new kernels before the table lands (observed) and greens with it (observed).

## Verify 2026-12-14

The gate (`PIN_BAKE_REQUIRE=1`, no RECORD, `PIN_BAKE_JOBS=4`) answers 20/20 green twice — once on the pasted pre-fmt binary, once on the committed fmt'd form — with the gate silent (same-host rebuilds agree to single-digit Ir, so the 0.8%/1.2%/2.2% bands are never approached). `cargo fmt --check` clean, `cargo clippy -p ds-pins --all-targets -- -D warnings` clean, ds-pins nextest 13/14 green.

## Pre-existing red found (not this landing's)

`the_seam_fixture_flips_through_the_dsmod_door` reds on pristine main tip (verified on a throwaway main checkout with a private target): "main: the descriptor's flip disagrees with the writer's coverage, left Compiled right Interpreted". Today's word-1 merge (538c2cb4, the version-wide pool stamping) flips the seam fixture's main descriptor inside the fixture test's process while the baked tier-2 child stays interpreted (the row moved only +0.02%). The corpus tier-pair card already blocks on the tier-2 seam findings; until it settles, the tier-2 row rides a behavior the word-1 change made process-shape-dependent.

## Landed here

lane/r18-pins, this commit: the lane/benchpins 92628962 cherry-pick (pub(crate) drive/builders in the four bench files, the four #[path] modules, the 7 KERNELS rows), the 20-row PINS table, PIN_VALGRIND 3.27, the ci.yml toolchain pin move with the dev-host-relative statement, this card. Residual kept open: the 7 new rows' spread on the CI runner class is unmeasured — they ride the shared 0.8% band, and benchpins' two-environment deltas (bypass +1.47%, deref +1.42%, guard +1.35%, mutation +0.79% container-vs-host) predict a possible first red on ubuntu-latest; widen those rows from that measurement when it fires. The kache and CI-runner wall residuals live on their own cards and stay.

## Closed 2026-12-15 (lane r19bench)

The four files' rows are committed since the r18-pins landing above — all nine bench files' 20 kernels ride the bake gate, so the card's gap is empty on every tree containing it. This lane verified twice on lane/r19-bench (rustc nightly-2026-12-08, valgrind 3.27.1, the recording environment): `PIN_BAKE_RECORD=1` measured 20/20 with every committed row inside 0.03% of its value except arena_bypass::bypass at +0.26% (sub-0.3% flat, band unapproached), then `PIN_BAKE_REQUIRE=1` answered 20/20 green. The seam row's exact re-record (the 2061 residual) landed in the same commit: 736_686_761. The CI-runner-class spread residual above stays as written — it widens only from a fired ubuntu-latest red.
