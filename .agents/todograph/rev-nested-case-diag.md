---
id: rev-nested-case-diag
description: A nested case pattern in an enum-payload arm misdiagnoses as pattern-not-a-member, found during rev-b4
status: open
priority: 3
type: task
tags: [review, diagnostics, correctness]
created_at: 2026-11-29T21:11:29.028860114Z
updated_at: 2026-11-29T21:11:29.028860114Z
---
Found by lane-e while landing rev-b4 (pre-existing on main): a nested case pattern inside an enum-payload arm — foo(inner::duo) or bare foo(duo) — misdiagnoses as "pattern foo is not a member of bar", pointing at the wrong type and member. Diagnose the nested-case resolution path in the pattern walk (ds-check type_of/pattern.rs region), fix the diagnosis to resolve the payload's own type, and pin with negative goldens for both spellings plus the correct nested match accepted.
