---
id: rev-nested-case-diag
description: A nested case pattern in an enum-payload arm misdiagnoses as pattern-not-a-member, found during rev-b4
status: done
priority: 3
type: task
tags: [review, diagnostics, correctness]
assignee: lane-nested-case-diag
created_at: 2026-11-29T21:11:29.028860114Z
updated_at: 2026-11-30T18:50:16.221177644Z
done_at: 2026-11-30T18:49:18.064252889Z
---
Found by lane-e while landing rev-b4 (pre-existing on main): a nested case pattern inside an enum-payload arm — foo(inner::duo) or bare foo(duo) — misdiagnoses as "pattern foo is not a member of bar", pointing at the wrong type and member. Diagnose the nested-case resolution path in the pattern walk (ds-check type_of/pattern.rs region), fix the diagnosis to resolve the payload's own type, and pin with negative goldens for both spellings plus the correct nested match accepted.

Landing note (2026-12-01, lane/nested-case-diag 300750e3): the payload sub-walk now covers into a scratch vec mirroring the Struct branch's field_covered discipline, and a payload sub-pattern covering its field type only partially reports a run-failing test out of the walk — such an arm closes no atom and subtracts nothing from the remainder, the same ruling a literal payload test follows; a full case-set or-pattern in the payload still closes the outer atom, foreign nested cases refuse against the payload's own type. Pinned by the nested_case_payload_arms_resolve_the_payloads_own_type golden (both spellings, or-pattern, struct payload, negative goldens, doctrine boundary). Pre-existing defects found, not fixed here: (1) case member tests inside tuple-element sub-patterns refuse with per-member noise because the Tuple branch walks element patterns against each distributed member's singleton atom types; (2) generic enum applications inside union scrutinees still refuse foo(_) membership (applied-head case atoms vs union members).