---
id: generic-application-union-spellings
description: A union of two applications of one generic enum head has no constructor/arm spelling, and an applied struct-shaped case payload accepts no struct pattern
status: open
priority: 3
type: task
tags: [checker, lowering]
created_at: 2026-12-04T09:47:43.774935666Z
updated_at: 2026-12-04T09:47:43.774935666Z
---
Two probes from the examples round find no spelling at this tip:

- `const u: slot[int] | slot[string] = slot::filled("hi")` refuses DS2046, and the head-qualified spelling is still ambiguous: a union holding two applications of one generic enum head cannot construct or match a case.
- `enum marked[t] { value { at: t, label: string } idle }` with `match m { value { at, label } => ... }` refuses DS2001 (the arm does not destructure a struct), while a nominal enum of the same case shape accepts the struct pattern; the applied case binds positionally (`value(at, label)`) only.

Probes: probe/a.ds (union of applications) and probe/a2.ds (struct-shaped payload arm) under the examples round's private temp dir.
