---
id: check-ambiguous-label-helper
description: The ambiguous-label diagnostic tail is duplicated at 8 sites across 4 ds-check files; one finish_ambiguous_label helper owns it
status: done
priority: 3
type: task
tags: [M2, refactor, diag]
created_at: 2026-12-03T20:22:40.047497938Z
updated_at: 2026-12-04T00:00:00.000000000Z
---
Verified 2026-12-04 (lane front-review): the identical for-atom secondary-label loop at type_of/name.rs:231,379, solve.rs:72, pattern.rs:850,952,1046, flow.rs:1407,1465. Only code/message/primary span vary. One helper on the shared checker context; the label text lives once.

## Landed (2026-12-04, lane checkdedup)
`Bodies::finish_ambiguous_label(mut diag, atoms)` in type_of/expect.rs next to `error`: the site keeps its `Diagnostic::error(AmbiguousTagMember, msg).with_primary(span, "ambiguous member")` construction, the helper owns the per-candidate secondary loop and the report. All 8 sites collapsed by byte-identical tail replacement (grep-verified: exactly 8 before, 1 after — the helper's own). The post-tail lines (`solve_reported`, `pattern_label_reported`, return values) stay at the sites. Side effect of owning the diag by value: the sites' `let mut diag` lost their `mut` (solve.rs keeps one other unrelated `mut diag` at :761). `cargo nextest run -p ds-check`: 588 passed.
