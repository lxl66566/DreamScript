---
id: applied-union-read-lowering
description: A union scrutinee narrowed to a generic application member checks clean but the arm's read refuses DS4009 at lowering
status: done
priority: 2
type: task
tags: [M3, M, lowering, review]
assignee: coordinator
created_at: 2026-12-01T13:12:01.883289311Z
updated_at: 2026-12-01T13:31:27.772349235Z
done_at: 2026-12-01T13:31:27.772349235Z
---
Found while landing applied-union-exhaustiveness (2026-12-01): an exhaustive match over `outer[inner] | inner` now checks clean, but a case arm reading the narrowed application member still refuses at lowering (DS4009 `a union member read`), so the source-level shape the checker accepts has no run path. Next slice: teach the lowering's union member read the applied-head case atoms the checker derives (the same derived case sets the membership and exhaustiveness walks read), with an e2e that narrows to the application member in an arm, constructs or reads its payload, and runs on tier 1; this is a lowering contract extension, not a checker change.