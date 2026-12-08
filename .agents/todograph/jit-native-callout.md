---
id: jit-native-callout
description: The word-1 writer lowers builtin native callees over a call-out stencil through the ctx shim calling class; unblocks 170-jit-elision
status: in_progress
priority: 2
type: task
tags: [M3, performance, JIT, word-1]
assignee: lane-jitnative
created_at: 2026-12-06T19:30:03.473304907Z
updated_at: 2026-12-06T19:32:30.631455294Z
---
## Facts

The word-1 writer refuses every body carrying a native call today: `call_sites` answers `Refused::Instruction` for `Callee::Native`/`Callee::GenericNative` (`crates/ds-jit/src/word1.rs`), and `Ref`-kind parameter slots refuse `Refused::SlotKind` — so no mutation site executes from a compiled page and 170-jit-elision's trigger cannot fire. The machinery a call-out seam reuses already landed: the per-entry `Ctx` word and its per-op shim table (`crates/ds-abi/src/word1.rs` faces, shims in `crates/ds-vm/src/vm/word1.rs`), the shim calling class, and the trap-kind mapping at the seam. The SSA half is plumbed (`Constant::NativeCall`, card ssa-native-words): the pool constant carries the row's `FuncRefKey` and index beside the solved answer span, and ds-lower emits it at the tag-less total, the borrowed total, and the keyed fallible span.

## Slices

1. The writer accepts `Callee::Native` over page-covered builtin rows: a call-out stencil riding the ctx shim calling class, answer marshaling over the `NativeShape` result widths through the overlay words, the fallible tag shapes, staged `Ref` words through the outgoing-args area with the implied relaxation of the `Ref`-parameter refusal. Generic natives and callable-word bodies stay refused (recorded, not faked).
2. Differential pins per lowered call shape beside the interpreter door pins; the trap record path for native traps (the row's failure members surface through the page's record like the checked arithmetic do).

## Unblocks

170-jit-elision's trigger ("one mutation loop compiling end to end") reads this slice; its free leg (the construction push compiling with no guard) follows.

This card carries word1-calls' chained remainder "native and generic callees from inside a page"; word1-calls' other remainders stay there.
