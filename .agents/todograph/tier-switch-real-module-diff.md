---
id: tier-switch-real-module-diff
description: the real kernel module's tier-1/tier-2 answers disagree behind the tier switch on main
status: open
priority: 1
type: task
tags: [jit, pins]
created_at: 2026-12-11T04:12:36.347758667Z
updated_at: 2026-12-11T04:12:36.347758667Z
---
Found by the 2026-12-12 lane-nursery re-verification (card nursery-deadlock-misreport): `ds-pins::real_module_diff the_real_kernel_module_answers_identically_behind_the_tier_switch` fails on the unmodified main tree. The tier-1/tier-2 answers disagree over the real kernel module; triage whether a recent landing moved one tier's semantics or the pin module drifted, and re-seat the pin. Independent of the nursery lane's changes (verified by running the pin on the pristine main tree).
