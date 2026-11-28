---
id: revfix-fe
description: "Static review of the merged tip, front-end lane: the fmt above-run splice corrupts verbatim ranges, and the nested comptime copy's fact lookup misses"
status: done
priority: 2
type: task
tags: [M9, S, review, front-end]
created_at: 2026-11-29T00:00:00.000000000Z
updated_at: 2026-11-29T00:00:00.000000000Z
done_at: 2026-11-29T00:00:00.000000000Z
---
Surfaced 2026-11-29 by a static review of the merged tip, fixed in the front-end lane (ds-check, ds-fmt, ds-lsp). Two real defects: (1) `write_stmt_elem`/`render_item` splice the above-run's comment lines into the rendered output after the element already recorded its verbatim ranges, so every recorded range at or after the splice site is off by the splice length — a CRLF-dominant file's EOL fold could rewrite bytes inside a string literal; the splice now rebases the recorded ranges (the side buffer's by the splice site, the element's own by the splice length, then a sort for the output order the contract promises). (2) `binder_fact` looked the copy tables up by the full copy path only, so inside a nested `fields(f.type)` copy a binder of the enclosing copy fell through to the body-wide table and the mutable-capture kill, the spawn reference check, and the projection transfer rule never fired; the lookup now walks path prefixes longest-first, mirroring `active_loop_info`.

Beside those: the two reference walks in `copyable.rs` merged into one parameterized by the Apply question (uncarriable vs mentions), the fresh empty `FxHashMap` replaced by `no_linear_vars()`, `project_loop_atom`'s Apply arm returns `None` on an application that names no struct shape (the Struct arm and `project_nested_loop` already did), `field_expr` solves the field type once, `reference_word` renamed `is_reference_word` (it answers a question), rename's cross-package refusal reads the same cross-member import resolution hover serves (`bound_import`), and the per-instance application projection (`fields(t)` over a generic fn's own parameter, through `application_loop_fields`) plus its nested form gained linearity coverage — one copy per projected field, the second copy's consuming use refusing.

Ruled on the two QUESTION sites: the `ref[list[t]]` uncarriable refusal is safe without a negative test — the copyability walk counts a container over a linear element non-copyable, so the same probe fires for nested spellings, and the bare-variable skip is the only spelling needing it (comment at the site, pitfall not warranted). `refuse_nursery_failure_payload` keeps the name-based `cancel` convention of `spawn_cancel_refines` (the ambient's `cancel` is the only declaration honest code reaches inside a spawned body), documented at the site; a structural identity check would plumb an ambient-file comparison through the call walk for no observable gain.

Register: both defects' transferable lessons landed in `docs/en/pitfalls/front-end.md`.
