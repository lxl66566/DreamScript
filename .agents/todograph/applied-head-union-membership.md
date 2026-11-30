---
id: applied-head-union-membership
description: Generic enum applications inside union scrutinees refuse foo(_) membership (applied-head case atoms vs union members)
status: open
priority: 3
type: task
tags: [M2, S, correctness, review]
created_at: 2026-11-30T18:50:16.228012354Z
updated_at: 2026-11-30T18:50:16.228012354Z
---
Found while landing rev-nested-case-diag (2026-12-01): a generic enum application inside a union scrutinee (`outer[inner] | inner` spelling) still refuses `foo(_)` membership — applied-head case atoms are not matched against union members in the pattern walk. Pre-existing, non-nested; worth its own diagnosis before touching the instance-keyed atom machinery.