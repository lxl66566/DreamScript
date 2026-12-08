---
id: jit-native-callout
description: The word-1 writer lowers builtin native callees over a call-out stencil through the ctx shim calling class; unblocks 170-jit-elision
status: in_progress
priority: 2
type: task
tags: [M3, performance, JIT, word-1]
assignee: lane-mutrow
created_at: 2026-12-06T19:30:03.473304907Z
updated_at: 2026-12-06T20:18:46.090139092Z
---
## Facts

The word-1 writer refuses every body carrying a native call today: `call_sites` answers `Refused::Instruction` for `Callee::Native`/`Callee::GenericNative` (`crates/ds-jit/src/word1.rs`), and `Ref`-kind parameter slots refuse `Refused::SlotKind` — so no mutation site executes from a compiled page and 170-jit-elision's trigger cannot fire. The machinery a call-out seam reuses already landed: the per-entry `Ctx` word and its per-op shim table (`crates/ds-abi/src/word1.rs` faces, shims in `crates/ds-vm/src/vm/word1.rs`), the shim calling class, and the trap-kind mapping at the seam. The SSA half is plumbed (`Constant::NativeCall`, card ssa-native-words): the pool constant carries the row's `FuncRefKey` and index beside the solved answer span, and ds-lower emits it at the tag-less total, the borrowed total, and the keyed fallible span.

## Slices

1. The writer accepts `Callee::Native` over page-covered builtin rows: a call-out stencil riding the ctx shim calling class, answer marshaling over the `NativeShape` result widths through the overlay words, the fallible tag shapes, staged `Ref` words through the outgoing-args area with the implied relaxation of the `Ref`-parameter refusal. Generic natives and callable-word bodies stay refused (recorded, not faked).
2. Differential pins per lowered call shape beside the interpreter door pins; the trap record path for native traps (the row's failure members surface through the page's record like the checked arithmetic do).

## Unblocks

170-jit-elision's trigger ("one mutation loop compiling end to end") reads this slice; its free leg (the construction push compiling with no guard) follows.

This card carries word1-calls' chained remainder "native and generic callees from inside a page"; word1-calls' other remainders stay there.
## Landed 2026-12-07 (slice 1's honest prefix: the call-out seam over the covered builtin rows, lane jit-native-callout)

- The writer accepts `Callee::Native` over the abi covered list (`ds_abi::word1::native_call::ROWS`, 13 builtin rows: str_concat, list_new, list_eq, float_sqrt, float_atan2, float_floor, box_eq, box_read, int_to_float, cell_eq, str_starts_with, str_ends_with, str_byte_len) through one new checked calling stencil `s_native_call` riding the ctx shim calling class; the row's shim pointer rides a per-row context slot past the faces (OUT 16, SCRATCH_END 17, NATIVE_BASE 18), one const-generic wrapper instantiation per row (`shim_native_call::<ROW>`), the operand words in the class's two registers.
- Answer marshaling: one-word totals and the borrowed span (box_read over the solved `Constant::NativeCall` span) write straight into the overlay words; every answer write bounds-checks against the seam buffer's end stamped on the SCRATCH_END face, the leaf-local analogue of the overlay write's bounds check. `Ins::CallSpan` grew a pc (the trap report's position).
- The `Ref`-parameter refusal relaxed: the seam stages the owner-stamped raw word (`raw_of`'s Ref arm), and the frame gate admits the outgoing-args area's `Raw` slots (the call ABI's own staging — a native site stages a Ref word and answers other kinds over the same overlay word — never a slot-anchored read); the body span's gate unchanged. The carve-out newly compiles the f2i and call-chain drive fixtures; their flip pins updated with the compiled drives.
- The trap record path: a covered row's `UnknownObject` (payload obj id) rides the record like the checked arithmetic, pinned by a tier-pair trap leg; the stencil's trap arm forwards the payload through its own PAYLOAD hole so no address constant lives across the call — a constant live across it sat in a callee-saved register whose save the terminal computed gotos drop, which the gcc extraction refused. The shim's tripwire class (an answer shape or trap variant the covered audit excludes) names the same kind with a zero payload, never silent.
- Pins: the ds-vm audit pin (`the_page_covered_rows_are_servable`: served body, no dispatch marker, fixed kinds, at most two parameters, Total or Borrowed shape), the ctx-stamp unit pin (every covered slot nonzero, its slot its list position), the writer pins (a covered call compiles, an uncovered row refuses, a Ref parameter compiles, a Raw body slot refuses), and the differential tier-pair legs (scalar totals, a Ref parameter through a page hop, owned Ref answers, the borrowed span, the native trap). ds-jit + ds-vm suites green (939 legs), clippy `-D warnings` clean, fmt clean.
- Still refused, recorded not faked: native tail transfers; `GenericNative` and callable-word bodies; every intercepted row (the control/channel/timer/cell/list/map/arena markers — the mutation rows list_push, list_set, map_set, box_set among them, whose hook fact mint needs the interpreted frame context); the TaglessTotal rows (str_char_step, arena_ref — their OutOfRange and stale-reference trap arms carry structured payloads wider than the record's one payload word); the span shapes with discriminants (Fallible, Checked, FallibleByResultType) and the Raw-kind TotalBy answers.
- Next slice: the mutation-row call-out (the hook mint routed through the ctx's VM face, the last piece 170-jit-elision's trigger needs), then the structured-trap payload spelling and the fallible tag shapes.
