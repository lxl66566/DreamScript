---
id: midaudit-comptime-admission-dead-bool
description: Admission::states carries a bool marking finished admissions that no read ever consults
status: done
priority: 3
type: task
tags: [ds-comptime, dead-code]
assignee: lane-midfix
created_at: 2026-12-04T04:39:17.228566505Z
updated_at: 2026-12-04T04:47:08.867146259Z
done_at: 2026-12-04T04:47:08.867146259Z
---
Fresh-eyes audit of the middle layer (lane/midaudit).

crates/ds-comptime/src/admission.rs:75 declares `states: HashMap<DefId, bool>` — false while a def's walk is in progress, true once admitted (lines 524, 577). Every read is `contains_key` (line 521), so the stored value is dead: an in-progress re-entry and a finished admission answer identically, and the bool only misleads a reader into thinking the distinction is load-bearing. The same goes for the doc comment on the field.

Proposed slice: either narrow to `HashSet<DefId>` (and fix the field's comment), or, if a later seam needs the in-progress/finished split, make the read explicit then. `check()` also clones the roots vectors (admission.rs:194, 209) solely to dodge the `&mut self` borrow — a `mem::take` or drain answers the same walk without the copy. Small cleanup, no behavior change.