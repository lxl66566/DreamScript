---
id: nursery-deadlock-misreport
description: In-nursery deadlock reports a misleading "cancelled its nursery" message; root-level deadlock is honest but renders at pc 0
status: open
priority: 2
type: task
tags: [vm, diag]
created_at: 2026-12-10T20:32:00.625633297Z
updated_at: 2026-12-10T20:32:00.625633297Z
---
Review finding #18 (lane, /tmp/dsprobe-conc/p5e*): an in-nursery deadlock answers `a fiber cancelled its nursery and never resumed`, pointing at the wrong concept, while a root-level deadlock is honest but renders `at pc 0` with no frame. audit-conc-near-misses already fixed the stall guard's interrupted-drive misclassification; the remaining face is the report wording plus the pc-0 rendering in the trap report. P2.
