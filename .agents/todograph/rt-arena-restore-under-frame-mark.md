---
id: rt-arena-restore-under-frame-mark
description: "ARENA_RESTORE accepts a hand cursor below the current frame's entry mark; the frame pop then asserts and panics the process instead of trapping"
status: done
priority: 3
type: task
tags: [memory, arena, unsafe, dsmod]
assignee: lane-unsafeaudit
created_at: 2026-12-04T14:22:53.027137851Z
updated_at: 2026-12-05T14:40:00Z
done_at: 2026-12-05T14:40:00Z
---
Unsafe-site audit (lane/unsafeaudit, base 8baa2c66), `crates/ds-rt/src/arena.rs` + `crates/ds-vm/src/vm/execute.rs:1565`.

`Arena::try_restore` is the checked face `OP_ARENA_RESTORE` uses for hand-assembled cursors, and it bounds a mark only against the chunk list and the current cursor (`mark.offset <= chunk.len`). The VM pushes each arena-allocating frame's entry position (`push_frame_mark` at the frame's first `STRCAT_ARENA`, `crates/ds-vm/src/vm/execute.rs:1258`) and restores it at every pop (`pop_frame_mark`, `crates/ds-vm/src/vm/value.rs:100`, `crates/ds-vm/src/vm/fiber.rs:809`). A body that stages a constant into `ARENA_RESTORE`'s source — `OP_ARENA_RESTORE` reads an ordinary frame word, so a `KIMM` word is a cursor — can rewind below its own frame's entry, killing the enclosing frames' live grants; the pop then reaches `Arena::restore`'s LIFO assertion (`mark.offset <= last.len`) and panics, which the drive does not catch, so the interpreter process dies instead of answering a trap.

Repro (ds-rt level, no VM): `let a = Arena::new(); a.alloc(1u64); a.push_frame_mark(); a.alloc(2u64); a.try_restore(Mark::at(0, 0)).expect("the checked face accepts a cursor below the frame's entry"); a.pop_frame_mark();` — the last call asserts. The same hole from the ABA side (a cursor whose chunk index the arena re-grew) is `rt-arena-mark-aba`, whose options (a per-chunk epoch, or `validate_body` pairing every `ARENA_RESTORE` with the `ARENA_MARK` that wrote its source) also close this one; the lower-bound-only variant (compare the cursor against `frame_marks.last()` in the op) closes just this panic and leaves the re-grown-chunk case open, so it is not taken here.

No UB was found behind it: a stale arena handle always resolves through `Arena::bytes_at`, whose range check keeps every `&[u8]` inside a still-allocated chunk, so the reachable damage is wrong values plus the panic above.

## Landed 2026-12-05 (machine)

The checked face answers the class instead of leaving the panic to the frame pop: `Arena::try_restore` refuses a mark below the newest frame entry (`ArenaMisuse::BelowFrame`, rendered by the CLI). The regression pin is `try_restore_refuses_a_cursor_below_the_frame_entry` (crates/ds-rt/tests/arena.rs): a cursor under a pushed frame mark is refused with the arena untouched, the frame's own entry mark still restores, and the pop then reclaims its temporaries.

The same round closed the hand-assembled reach at load: `validate_body` (crates/ds-vm/src/module.rs) tracks which frame slots hold an arena mark the body itself wrote and refuses `ARENA_RESTORE` from any other slot (`ModuleBuildError::ArenaRestoreWithoutMark`), so a `KIMM`-staged or argument-staged cursor never installs. That refusal is also the no-format-change answer to card `rt-arena-mark-aba`. The compiler's own bodies pass: its mark word is a dedicated I64 slot the lowering never reuses. Pinned by `a_restore_without_a_mark_of_its_own_refuses_at_load` (crates/ds-vm/tests/strcat_arena.rs, reseating the old hand-packed fixture) beside the whole ds-vm suite over the ambient artifact.
