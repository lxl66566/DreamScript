---
id: pin-strcat-run-jitter
description: The two strcat_temp pins swing 0.27% and 0.53% run to run on the dev host with an unchanged binary, past the 0.1% band
status: open
priority: 2
type: task
tags: [M9, performance]
assignee: lane-benchpar
created_at: 2026-12-04T14:30:00.986741462Z
updated_at: 2026-12-04T14:30:00.986741462Z
---
Found 2026-12-04 by lane benchpar while measuring the pin-bake cell. Same binary, same quiet host, `cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake`: `strcat_temp::strcat_temp::claiming_cats` measured 14,746,416,560 on one run and 14,706,423,011 on the next (-0.271%), and `serving_cats` landed at 7,571,422,636 once against 7,531,414,793 (-0.531%) — exactly +-40.0M Ir, about 8 Ir per iteration over the kernel's 5M. The other seven pins hold inside 0.001% across those runs, and the two strcat ids sometimes move in opposite directions so the pair's sum stays flat.

Not the harness's concurrency: both regimes appear in the pre-pool runs too (two children in flight 14,706,343,409, nine in flight 14,746,419,809), and repeated direct child runs (`PIN_BAKE_KERNEL=<id> valgrind --tool=callgrind ...`, outside nextest) measured stable in the low regime. The pin band is 0.1%, so a run can answer past it; the committed table is CI-runner-relative, so a local red is not a merge signal either way, but a red confined to these two ids should be re-run before attribution.

What the round needs: the mechanism. The strcat kernel acquires a fresh counted block per iteration (claiming) or bumps the arena under a mark/restore (serving), so the candidate is an allocation-regime fast/slow arm that keys on address or chunk state, the same class the `containers` bimodality card records; the check is a per-Ir attribution of the 40M between the two regimes (callgrind arcs of the two child runs) rather than a wall A/B. A gate on a band this narrow also needs the swing explained or the two ids given a wider per-kernel tolerance.
