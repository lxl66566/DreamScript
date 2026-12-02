---
id: applied-union-exhaustiveness
description: A union scrutinee holding a generic application still refuses DS2003 case-wise exhaustiveness; flow.rs reads a single-application scrutinee alone
status: done
priority: 3
type: task
tags: [M2, S, correctness, review]
assignee: coordinator
created_at: 2026-12-01T13:06:47.366261373Z
updated_at: 2026-12-01T13:12:01.878190742Z
done_at: 2026-12-01T13:12:01.878190742Z
---
Found while landing applied-head-union-membership (2026-12-01): membership now answers over every applied generic-enum head among the scrutinee's members, but the case-wise exhaustiveness closure in `crates/ds-check/src/type_of/flow.rs` still calls `applied_enum_head` against a single-application scrutinee, so `outer[inner] | inner` with every case arm covered still demands a catchall. Next slice: generalize the case-wise closure over each application member of the member set (the same derived case atoms the membership walk reads), keeping the arm-level coverage ruling (a value-tested arm closes no atom) unchanged.