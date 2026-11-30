---
id: rev-p2-fusion
description: "P2 stage 1: lower literal-lambda map/filter at the member-call site into a frozen-count uop loop with a static CALL per element"
status: in_progress
priority: 2
type: task
tags: [review, performance, lowering]
assignee: lane-d3
created_at: 2026-11-29T20:52:13.604278742Z
updated_at: 2026-11-29T21:20:21.931080442Z
---
Adjudicated design (lane-a report, 2026-11-30): hook the member-call arm of call_impl (crates/ds-lower/src/func/calls.rs:83) where the NativeMember route resolves. For ("list","map") and ("list","filter") with a shape-qualifying callable argument (syntactic Expr::Lambda, capturing or not non-generic, or a named fn value with a planned body): lower the receiver as today, mint the result list, freeze the count once via the len route (the D3 iteration-count ruling, identical to for), run the counted loop with element fetch at the list stride exactly as func/loop.rs for_value does, and per element issue one static CALL (non-capturing: direct FuncRef; capturing: stage the closure word once before the loop, CALLS copy-in inside). map pushes the answer span, filter tests the bool and pushes the element span; the result Ref is a loop-carried word under the existing loop-carry placement. No IC or CALLT changes; the fused call is not in tail position. partition and reduce fuse in a second slice on the same skeleton. Everything else keeps the generic native route. Stage 2 (true body inlining under the per-shape machinery) stays separate and census-gated; not needed for the review's 3-5x. Pins: give the fused route a real bake gate in pin_bake.rs (budget around 300 Ir/element), switch reentry_kernel's source to a non-literal callable so the hosted route stays measured; if P1 slot elision lands in the same window share one PINS run. Differential corpus: literal lambda vs same body pre-bound to a named fn value must match outputs and deinit-fire sequences; edge cases empty list, multi-word stride, moved-var capture, trap propagation, frozen count under body appends, DS3007 refusal unchanged.
