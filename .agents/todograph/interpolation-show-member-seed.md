---
id: interpolation-show-member-seed
description: Interpolation-hole (`show`) member dispatch sites do not seed the per-instance expansion, so a per-instance loop in a generic show body skips expansion
status: done
priority: 3
type: task
tags: [M6, correctness, review]
created_at: 2026-12-01T13:43:08.916690001Z
updated_at: 2026-12-01T14:29:59.913101165Z
done_at: 2026-12-01T14:29:59.913101165Z
---
Found while landing 145-5 slice 2 (lane M, 2026-12-01): the member-dispatch seeding sits beside `method_select_typed` and `qualified_call`, but an interpolation hole's `show` dispatch is its own member site and does not seed, so a generic `show` body holding a per-instance loop entered only through `${x}` skips its expansion (the RUN_PINS door would then be reached with no seeded copy). Next slice: seed the show-dispatch sites the same way (the site the interpolation lowering routes), with a pin that a per-instance loop inside a generic `show` body entered through interpolation reports once at the check and lowers under its shape; verify against merged main first — the checker may have routed show through one of the landed doors since.