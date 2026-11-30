---
id: rev-qualified-case-ctor-e2e
description: Pin the lowering e2e for qualified linked-case construction (the resolution landed, the ds-lower e2e pin deferred)
status: done
priority: 3
type: task
tags: [M7, S, correctness]
assignee: lane-qualified-e2e
created_at: 2026-11-30T18:42:31.214172514Z
updated_at: 2026-11-30T19:02:38.417509104Z
done_at: 2026-11-30T19:02:38.417509104Z
---
Slice carved off the done rev-qualified-case-ctor landing: qualified linked-case construction now resolves at the check (lane/qualified-case-ctor aae07310) and ds-lower's 822-test suite passes over the new resolution records, but no dedicated ds-lower e2e pins the qualified spelling end-to-end (unit value, payloaded call form, is test, match arm through a linked import). Add the e2e pin mirroring the qualified_case_link checker suite's shapes in the ds-lower linked e2e family, and rerun the ambient artifact gates if any pipeline source moves.