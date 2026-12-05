---
id: rt-arena-mark-aba
description: "Arena marks carry no epoch: a hand-packed cursor whose chunk index re-grew after a restore passes the checked face and rewinds live temporaries"
status: done
priority: 3
type: decision
tags: [memory, correctness]
assignee: lane-rcaudit
created_at: 2026-12-04T09:21:02.47206399Z
updated_at: 2026-12-05T14:40:00Z
done_at: 2026-12-05T14:40:00Z
---
Facts: a `Mark` is `(chunk: usize, offset: usize)` and the packed handle a lowered `ARENA_MARK` writes is `chunk:16 | offset:24 | len:24` (author-ruled, frozen), so neither form carries a generation. `Arena::try_restore` is the checked face for hand-assembled bodies and answers two classes only: `Chunk` (the index is past the chunk list) and `Range` (the offset is past that chunk's cursor). A body that hands `ARENA_RESTORE` a stale cursor whose chunk index the arena re-grew after the cursor was taken passes both tests and silently rewinds live temporaries — the arena twin of the id-table ABA the store answers with its `Slot::Free` tombstone. The interpreter's own lowering cannot mint such a cursor (it reads `ARENA_MARK`'s word from the same frame), so the reach is hand-assembled bodies, host fixtures, and a `Const::I64` staged into an `ARENA_RESTORE` source. Options: (1) a per-chunk epoch in `Chunk` plus a `Mark` field the packed handle cannot carry, so the checked face answers a third class while the format stays frozen — cheap on the mark path, but the handle loses its one-word shape; (2) refuse at load time: `validate_body` pairs every `ARENA_RESTORE` with an `ARENA_MARK` write into its own source slot in the same body, the compile-time form the charter prefers; (3) keep the LIFO contract as documented and leave a stale cursor caller misuse. Lands in ds-rt (1) or ds-vm (2).

## Landed 2026-12-05 (machine)

Option 2, the load-time shape, landed instead of an epoch: `validate_body` (crates/ds-vm/src/module.rs) refuses an `ARENA_RESTORE` whose source slot does not hold a mark this body wrote (`ModuleBuildError::ArenaRestoreWithoutMark`), so a stale or fabricated cursor never reaches the arena — the re-grown-chunk case is unreachable because no cursor can enter from outside the body. Mark's `(chunk, offset)` shape and the packed handle's one word stay frozen. Pin: `a_restore_without_a_mark_of_its_own_refuses_at_load` (crates/ds-vm/tests/strcat_arena.rs). The runtime side of the sibling card also refuses a below-frame cursor at the checked face (`ArenaMisuse::BelowFrame`).
