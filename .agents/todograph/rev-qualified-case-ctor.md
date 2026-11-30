---
id: rev-qualified-case-ctor
description: Qualified case construction through imports refuses DS2004 while bare case labels work everywhere the faces need
status: done
priority: 3
type: task
tags: [correctness]
assignee: lane-qualified-case-ctor
created_at: 2026-11-29T23:12:11.757429908Z
updated_at: 2026-11-30T18:42:31.211644289Z
done_at: 2026-11-30T18:38:46.296661932Z
---
Found by rev-box-err-face as pre-existing and out of its scope: io_err::case style qualified struct-literal construction of an imported type's case refuses DS2004 through imports, while bare case labels work wherever the faces need them. Diagnose the qualified constructor resolution path through the import rows, decide whether the qualified spelling should resolve or stay refused with a truthful message naming the bare spelling, and pin accordingly.

Landing note (2026-12-01, lane/qualified-case-ctor aae07310): the qualified spelling resolves — qualified_label_use falls back to foreign_type_def for a pub Tag/Case tail (the same registered def a selection import binds, the vis gate keeping pub(pkg) labels unknown), the qualified-head lookups for the is-test/type path, the pattern head, and the brace-form head gain the same fallback the trait heads already had, and struct_expr answers a two-segment path with the truthful cross-spelling refusal naming the qualified call form. The checker's membership verdict stays the only other gate (DS2045 for a registered case of another linked enum, unknown-name for unregistered, pub(pkg) stays unknown). Pinned by the 7-test qualified_case_link suite mirroring the linked MemberSurface shape. Deferred: the lowering e2e pin rides the new card rev-qualified-case-ctor-e2e.