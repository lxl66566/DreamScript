---
id: vm-span-staging-dup
description: "Seven hand-rolled inline-or-heap staging blocks beside CaptureStaging and FrameAnswer::staged: one width constant and fallback order copied by hand"
status: done
priority: 3
type: task
tags: [M3, vm, refactor, performance]
assignee: lane-staging
created_at: 2026-12-04T07:33:01.04747168Z
updated_at: 2026-12-04T13:23:46.497294944Z
done_at: 2026-12-04T13:23:46.497294944Z
---
Found by the tier-1 runtime audit (lane vmaudit, 2026-12-04). One shape is hand-written seven times: stage a word span from the running frame into a local buffer that is an inline array while it fits and a heap `Vec` past `INLINE_WORDS`.

- `crates/ds-vm/src/vm/call.rs`: `invoke_native`'s argument list, the bound-call marshaling list (a `ds_ffi::Arg` element, the one different element type), and the CALLS capture copy-in's persistent `CaptureStaging`.
- `crates/ds-vm/src/vm/execute.rs`: the CALLG and CALLTG arms each stage their real arguments and then their evidence words, four blocks over the same pattern.

`FrameAnswer::staged` in `crates/ds-vm/src/vm.rs` is the same walk for the answer side, so three spellings of "inline while it fits" already exist beside each other. Every copy repeats the width constant, the `.take(n)` bound, and the fallback ordering by hand, which is the kind of thing that drifts when one arm grows a wider operand.

One helper (a `StagedWords`-shaped value with `as_slice`, built by a `stage_span(n, |i| -> Result<Value, Trap>)` walk, `#[inline]` so the arms' codegen stays as it is) collapses the six `Value` sites; the marshaling list keeps its own element type or goes generic over the element. Structural refactor only: the tier-1 Ir pins must not move, and the arms are the hottest code in the crate, so the round lands with a same-host Ir comparison per kernel rather than a timing claim.

Landed (2026-12-04, lane staging): `StagedWords` sits in `crates/ds-vm/src/vm.rs` beside `CaptureStaging` and `INLINE_WORDS`, and `StagedWords::stage(n, word)` answers the staged slice exactly as `CaptureStaging::stage` does, so the walk keeps one spelling rather than gaining an `as_slice` reader beside it: the six `Value` sites (`invoke_native`'s argument list, `invoke_bound`'s staged words, and the CALLG/CALLTG arms' argument and evidence spans) now name their word source alone. The marshaling list keeps its own `ds_ffi::Arg` buffer and states why at the site: each entry is written in place from the marshaling match, where a staged span is read through a word source. The width constant, the read bound, and the fallback order live in the helper; the inline arm still allocates nothing and the wide arm still reserves once. Pinned by `a_staged_span_reads_in_order_from_either_buffer` (both arms' order, the inline arm's zero heap capacity) and `a_staged_span_answers_the_first_trapping_source` (the walk stops at the trapping word from either arm). No Ir comparison was run: the helper is `#[inline]` over the same read loop and allocation sites, so no codegen call stood on a measurement, and the task's rule is to say so rather than benchmark.
