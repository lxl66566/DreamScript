---
id: 170-jit-elision
description: "The JIT half of 170: the mutation sites' door-read elision in compiled pages once the JIT lowers native calls at all"
status: open
priority: 2
type: task
deps: ["170"]
tags: [M3, performance, JIT]
created_at: 2026-12-04T21:07:23.783642625Z
updated_at: 2026-12-04T21:07:26.424472415Z
---
Split from 170 (2026-12-05, lane r1-elide). The static half landed there: the construction push's unique row (`list_push_unique`, installed-only) skips the count read in the interpreter, and the lowering drops the re-store with it. This card holds the JIT tier's half of the ruling.

## Survey (2026-12-05, lane r1-elide)

ds-jit's writer refuses any body carrying a native call today (`call_sites` answers `Refused::Instruction` for `Callee::Native`/`Callee::GenericNative`; the crate doc names native callees among the shapes that get no page), so no mutation site — member push/set, subscript store, construction push — executes from a compiled page, and there is no JIT hot path to elide the count read on yet. The prerequisite is the JIT lowering builtin native calls at all (the call-out seam, answer marshaling, and heap-word effects in pages); that slice has no card yet, so it gates this one in practice.

When that seam exists, the two halves differ:

- The construction push needs no guard and no fact: the lowered call already names the unique row, whose contract skips the count read by construction (the receiver is the frame's newborn list word). A compiled body calling `list_push_unique` inherits the elision for free; the row's no-count answer even removes the re-store from the page's effect list.
- The member push/set, subscript store, and box store keep the runtime read in the interpreter by ruling (no sound static uniqueness fact exists for arbitrary receivers — see 170's Landed section). In a page, the door's `count_is_unique` load-and-branch is already an inline-cache-shaped guard; the design question this card owes is whether the tier keeps the read as the guard or caches the count-typing prediction per site with a shared-path fallback.

## Next slice

Blocked on the JIT's native-call lowering landing; then one differential pin per compiled mutation site (shared-count copy semantics observable through the page, beside the interpreter door pins).
