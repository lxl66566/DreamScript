---
id: nextest-miri-runner-wall
description: The miri lane's per-test wall on the CI runner class is unrecorded, so ds-rt's slow period rests on the dev host measurement times the pin-bake 2.5x factor
status: open
priority: 3
type: task
tags: [tests, nextest, measurement]
assignee: lane-nextestwin
created_at: 2026-12-04T15:44:53.869549Z
updated_at: 2026-12-04T15:44:53.869549Z
---
The ds-rt slow bound derives from this host's Miri walls (122.974s, 216.607s, 286.191s under the default borrow model; 114.251s, 172.286s, 284.967s under tree borrows) scaled by the pin-bake budget's 2.5x runner-class factor: the worst pin is 715.5s, so the period is 720s with a 1440s kill. The factor is another lane's benchmark assumption; the miri lane's own per-test wall is unrecorded.

What closes it: one miri job log carrying its `PASS [ N s]` lines or the `exec_time` stream (`NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 cargo miri nextest run -p ds-rt --message-format libtest-json`, and the same for `--test arena` with `-Zmiri-tree-borrows`). The three heavy arena pins are named above, so the log's largest value is the class wall; restate the period as that wall times the margin the log supports, and check the 60-minute job budget against both invocations plus one full 1440s kill.
