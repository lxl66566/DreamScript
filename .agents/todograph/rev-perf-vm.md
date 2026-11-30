---
id: rev-perf-vm
description: "P1/P3/P5 low-risk VM hot-path wins: release-profile slot-check elision, KSTR hit-line without content revalidation, stack segment flattening"
status: in_progress
priority: 2
type: task
tags: [review, performance]
assignee: lane-c3
created_at: 2026-11-29T20:35:02.014001576Z
updated_at: 2026-11-29T21:21:11.168326585Z
---
Review 2026-11-29 section 5.1 rows P1, P3, P5, order item 4. Load-time body validation already proves slot canonicity, so release builds can downgrade the per-access bounds and discriminant checks to debug_assert while host-assembled paths keep the validation switch. Pinned KSTR lines are immutable for their version lifetime, so the per-hit O(len) re-compare at vm/site.rs:715 plus object/text.rs:266 is pure waste. The 256-word segment double indirection at fiber.rs:213/292 costs every slot access; a flat Vec<Word> keeps the 1Mi word ceiling in a 16MiB block. After these, consider P4/P6. Gate any landing on the committed Ir pin tables plus a flock -x bench run only if the pins disagree.
Adjudicated consumer boundary (lane-a report, 2026-11-30): elide to debug_assert only the about 129 uses inside execute.rs dispatch arms and the fused-pair helpers value.rs:630-726 — those run exclusively on validate_body-passed installs and lowered bodies whose placement pass proves slot-operand-in-layout. Keep runtime validation at: Vm::entry_checks (host-injected args), host.rs:222/234 and fiber.rs:176 capture staging, call.rs native-result staging plus the inter-frame staged reads check_raw_staged, host.rs:196-203 / fiber.rs:152-158 capture-range checks, and ModuleVersion::new validate_body always. Mechanism: a cargo feature relaxed-slots default off in dev/CI and on in the profile the pins measure (a runtime Vm flag would re-add the branch P1 removes); residual risk in the elided build is wrong-value or RC imbalance on hand-assembled bodies, never UB (slice bounds plus tag match hold). Fuzz keeps the checked build; add one differential test asserting checked and relaxed builds execute the corpus identically. P1 overstatement correction: validate_body does not check slot operands vs layout, the redundancy argument rests on the placement proof, so this boundary is the contract.