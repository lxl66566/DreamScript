---
id: pin-strcat-run-jitter
description: The two strcat_temp pins swing 0.27% and 0.53% run to run on the dev host with an unchanged binary, past the 0.1% band
status: done
priority: 2
type: task
tags: [M9, performance]
assignee: lane-strcat-jitter
created_at: 2026-12-04T14:30:00.986741462Z
updated_at: 2026-12-05T22:24:04.819151959Z
done_at: 2026-12-05T22:24:04.819151959Z
---
Found 2026-12-04 by lane benchpar while measuring the pin-bake cell. Same binary, same quiet host, `cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake`: `strcat_temp::strcat_temp::claiming_cats` measured 14,746,416,560 on one run and 14,706,423,011 on the next (-0.271%), and `serving_cats` landed at 7,571,422,636 once against 7,531,414,793 (-0.531%) — exactly +-40.0M Ir, about 8 Ir per iteration over the kernel's 5M. The other seven pins hold inside 0.001% across those runs, and the two strcat ids sometimes move in opposite directions so the pair's sum stays flat.

Not the harness's concurrency: both regimes appear in the pre-pool runs too (two children in flight 14,706,343,409, nine in flight 14,746,419,809), and repeated direct child runs (`PIN_BAKE_KERNEL=<id> valgrind --tool=callgrind ...`, outside nextest) measured stable in the low regime. The pin band is 0.1%, so a run can answer past it; the committed table is CI-runner-relative, so a local red is not a merge signal either way, but a red confined to these two ids should be re-run before attribution.

What the round needs: the mechanism. The strcat kernel acquires a fresh counted block per iteration (claiming) or bumps the arena under a mark/restore (serving), so the candidate is an allocation-regime fast/slow arm that keys on address or chunk state, the same class the `containers` bimodality card records; the check is a per-Ir attribution of the 40M between the two regimes (callgrind arcs of the two child runs) rather than a wall A/B. A gate on a band this narrow also needs the swing explained or the two ids given a wider per-kernel tolerance.

## 2026-12-06, lane strcat-jitter — mechanism found, band widened

The whole swing is one glibc memcmp arm; the VM is bit-identical between regimes. Two direct child runs of one binary captured both claiming_cats regimes — 14,756,129,848 and 14,756,127,978 (low) against 14,796,130,820 and 14,796,131,052 (high), the pairs 40,000,972 and 40,003,074 apart — and the function-level diff of their callgrind profiles moves exactly one of 116 functions: `__memcmp_avx2_movbe` +40,000,008 Ir (190,002,014 to 230,002,022, the loop's 5M calls at +8.000 Ir/call); execute, concat, dec, claims, and the arena all carry identical Ir in both regimes. The card's candidate was right about the class, wrong about the tenant: the fast/slow arm sits in glibc, not in the VM or its allocator. Disassembling the host's `__memcmp_avx2_movbe` (glibc 2.44): the n<32 entry reads `(a | b) & 0xfff`, and `> 0xfe0` sends the 4-byte compare down the near-page-end scalar arm (26 Ir: the $0x10/$0x8/$0x4 size ladder plus four `movbe` loads, shifts, ors) instead of the single-vector arm (18 Ir: one `vmovdqu`/`vpcmpeqb`/`vpmovmskb`/`bzhi`) — 8 Ir per call, 40.0M over the 5M-iteration loop, exactly the observed step. Which arm serves is decided by where the fresh temp block and the "abcd" constant land in the heap, set by the child's startup allocation sequence under process entropy; nothing in the harness resets or seeds it.

serving_cats occupies the fast arm stably on this tree: 17 child samples (16 direct plus one gate child) all measure 95.0M memcmp Ir (19 Ir/call, spread 0.0002%), so its slow-arm profile was never captured here; the +40.0M step is attributed by the arm arithmetic (19 to 27 Ir/call over 5M) and the card's own gate observations (7,531,414,793 against 7,571,422,636, 40,007,843 apart). One EqStr memcmp per iteration is the only libc string call in the loop, so there is no other mover of that size.

Ruling (machine-made, 2026-12-06): outcome (b) — the swing is libc-internal nondeterminism keyed on operand page offsets the harness cannot control, so the two ids carry wider per-kernel bands: claiming_cats 0.4% (measured swing 0.271%), serving_cats 0.8% (0.534%), mechanism named in `WIDE_BANDS`' comment; the other seven ids keep the 0.1% band. Rejected (a): no determinism fix exists at the harness level — the arm keys on allocation addresses decided before the kernel runs; forcing glibc's hwcaps tunables would change the measured program for all nine pins and stop measuring the real dispatch. Rejected (c): direct child runs outside nextest reproduce both regimes, so it is not a measurement-setup artifact. Landed: `WIDE_BANDS`/`band_of` in pin_bake.rs, unit-tested by `the_wide_band_covers_only_its_listed_rows` (4/4 unit subset green); the full bake gate ran end to end — its red on this tree is the pre-existing tree-wide codegen drift (all nine ids, -2.65% to +3.29% vs the recorded table, present on the base commit per the pin-tier lane's run) and is unchanged by this card.

Residuals: the exact entropy channel perturbing the startup allocation sequence is unidentified (std's RandomState seeds and heap-base jitter are the candidates); serving_cats' slow-arm regime is unsampled on this tree — a future gate red on serving alone in the 0.3-0.6% range is this arm and needs no re-attribution.
