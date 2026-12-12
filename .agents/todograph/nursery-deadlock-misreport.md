---
id: nursery-deadlock-misreport
description: In-nursery deadlock reports a misleading "cancelled its nursery" message; root-level deadlock is honest but renders at pc 0
status: done
priority: 2
type: task
tags: [vm, diag]
assignee: lane-nursery
created_at: 2026-12-10T20:32:00.625633297Z
updated_at: 2026-12-11T19:36:37.713996255Z
done_at: 2026-12-11T04:12:07.450327177Z
---
Review finding #18 (lane, /tmp/dsprobe-conc/p5e*): an in-nursery deadlock answers `a fiber cancelled its nursery and never resumed`, pointing at the wrong concept, while a root-level deadlock is honest but renders `at pc 0` with no frame. audit-conc-near-misses already fixed the stall guard's interrupted-drive misclassification; the remaining face is the report wording plus the pc-0 rendering in the trap report. P2.
Ruling (2026-12-12, MACHINE-MADE, lane-nursery over review finding #18, both shapes fixed and pinned on lane/r13-nursery):
1. Message wording — `Trap::NurseryCancelled` renders `a nursery ended by its cancel discipline instead of a clean join: the script's own `cancel` call, or a deadlock inside the nursery nothing could wake; the payload unions out at the boundary, or the trap escaped one`. The umbrella covers the honest causes of the cut sentinel (the cancel call's failure channel, the stall guard arming the block's flag on a join-time deadlock); DS2064's check message and registry doc quote the same head.
2. Span anchor — an executor-sourced trap (`Trap::SchedulerDeadlock` at the scheduler) anchors at the stranded fiber's park site: `ResumePoint` gains a `park` field (the call site that parked for a world/chan park, the pending return site for a tail park in a caller's context, the parked pc itself for preempts and suspensions), read by `Vm::executor_trap_anchor` at the three trap-recording drives (root_drive, pump_io, the REPL pump). The stale step-start pc previously rendered `at pc 0`.
3. Parking-site span availability — the entry-frame tail park (a root whose last statement tail-calls a chan op, the probe's exact shape) parked at a CALLT whose ops minted no region of their own: `tail()` called `call_impl` outside the value walk's cur_span swap, so the call site's ops carried the enclosing (fn head) span. The tail call now lowers under its own span, so the CALLT's region names the call site; the embedded ambient/std dsmod artifacts and docs/en/errors.md regenerated for the drift.
Pins: `ds-cli::chan nursery_deadlock_at_the_root_renders_the_parking_site` (root shape: `chan_main.ds:3:3`, never `at pc 0`), `ds-cli::chan nursery_deadlock_inside_the_block_reports_the_deadlock` (in-nursery shape: the corrected wording). Probes lived in /tmp/dsprobe-r13/ (root_deadlock.ds, root_plain.ds, root_send.ds, root_tail_fn.ds, nursery_deadlock.ds). Pre-existing main-tree failures observed while re-verifying, untouched by this lane: `ds-cli::build_input_face the_same_input_refuses_through_run_with_the_same_fact` (a `ds run` wording drift on a no-extension directory) and `ds-pins::real_module_diff the_real_kernel_module_answers_identically_behind_the_tier_switch`.
2026-12-12 integration: the lane's four commits landed linearly on main through the r13-http landing (rebase conflict confined to the regenerated `ambient.dsmod`/`std.dsmod` blobs; resolved by regenerating the whole chain over the merged tree, never by picking a binary side); rebased commits 5e988a54/d8900a15/68843ef1/5ac34f4d ff-merged to main at 5ac34f4d. Post-merge suites: ds-lower + ds-vm 1929 green (1 skipped), ds-stdlib 41 green, the ds-cli chan/net/json/negative_goldens/test_cmd/package/identity/drift batch 103 green. The `build_input_face` no-extension pin failure seen during the pins probe is the pre-existing wording drift (run-no-extension-wording-drift), not a merge interaction.
