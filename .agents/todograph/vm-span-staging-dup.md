---
id: vm-span-staging-dup
description: "Seven hand-rolled inline-or-heap staging blocks beside CaptureStaging and FrameAnswer::staged: one width constant and fallback order copied by hand"
status: open
priority: 3
type: task
tags: [M3, vm, refactor, performance]
assignee: lane-vmaudit
created_at: 2026-12-04T07:33:01.04747168Z
updated_at: 2026-12-04T07:33:01.04747168Z
---
Found by the tier-1 runtime audit (lane vmaudit, 2026-12-04). One shape is hand-written seven times: stage a word span from the running frame into a local buffer that is an inline array while it fits and a heap `Vec` past `INLINE_WORDS`.

- `crates/ds-vm/src/vm/call.rs`: `invoke_native`'s argument list, the bound-call marshaling list (a `ds_ffi::Arg` element, the one different element type), and the CALLS capture copy-in's persistent `CaptureStaging`.
- `crates/ds-vm/src/vm/execute.rs`: the CALLG and CALLTG arms each stage their real arguments and then their evidence words, four blocks over the same pattern.

`FrameAnswer::staged` in `crates/ds-vm/src/vm.rs` is the same walk for the answer side, so three spellings of "inline while it fits" already exist beside each other. Every copy repeats the width constant, the `.take(n)` bound, and the fallback ordering by hand, which is the kind of thing that drifts when one arm grows a wider operand.

One helper (a `StagedWords`-shaped value with `as_slice`, built by a `stage_span(n, |i| -> Result<Value, Trap>)` walk, `#[inline]` so the arms' codegen stays as it is) collapses the six `Value` sites; the marshaling list keeps its own element type or goes generic over the element. Structural refactor only: the tier-1 Ir pins must not move, and the arms are the hottest code in the crate, so the round lands with a same-host Ir comparison per kernel rather than a timing claim.
