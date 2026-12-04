---
id: comptime-split-admission
description: crates/ds-comptime/src/lib.rs is a 2333-line single file; the ~585-line impl Admission splits to admission.rs first
status: done
priority: 3
type: task
tags: [M6, refactor]
created_at: 2026-12-03T20:22:53.730964905Z
updated_at: 2026-12-03T21:47:29.919873590Z
---
Verified 2026-12-04 (lane front-review + hygiene length scan): lib.rs names three separable boundaries itself (fence admission, argument staging/embed, reflection projection); impl Admission at :745-1330 is the natural first split per the repo rule that a file with a clear boundary splits. Mechanical move, module docs state the boundary.

## Landed (2026-12-04, lane compstruct)

The fence-admission family moved to crates/ds-comptime/src/admission.rs (775 lines): row_admits, Owner, Admission and its walk, plus the admission-only helpers (member_refusal, Target, reaches, member_callee, callee_name, is_runtime_fn). lib.rs keeps the evaluator seam at 1570 lines; Admission and the four methods lib.rs calls (new/check/admitted/slice_members) are pub(super), the rest stay private. The other two boundaries this body named (argument staging/embed, reflection projection) remain in lib.rs for a future round.
