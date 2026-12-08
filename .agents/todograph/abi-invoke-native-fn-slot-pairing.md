---
id: abi-invoke-native-fn-slot-pairing
description: invoke_native's staged-word kind check lacks the callable-defaulted Ref-against-Fn exemption slide_plan and generic_kind_check implement
status: done
priority: 3
type: task
tags: [abi, vm, calls]
assignee: lane-abi
created_at: 2026-12-07T00:00:00Z
updated_at: 2026-12-06T19:26:45.16687348Z
done_at: 2026-12-06T19:26:45.16687348Z
---
## Current state

`SlotType::Fn`'s contract (`crates/ds-abi/src/layout.rs`) says a fn-typed parameter slot is callable-defaulted: the arriving word is either the scalar `FuncRef` or a capturing lambda's closure `Ref`, and the callee resolves it by runtime kind. Two of the three staged-word checks implement that pairing: `slide_plan` (`staged == Ref && expected == Fn`, `crates/ds-abi/src/tailcall.rs`) and `generic_kind_check` (`crates/ds-vm/src/vm/execute/staging.rs`). The third, `invoke_native`'s per-word loop over `nf.params` (`crates/ds-vm/src/vm/call.rs`), tests `kind != want && want != Raw` alone, so a `Ref` word staged against a `Fn` row parameter answers `Trap::CallLayout(TypeMismatch)`.

The gap is latent today: the only rows naming a `Fn` parameter are `nursery_spawn` and `timeout`, and both are dispatcher-intercepted on the CALL path (`control_switch`, `timeout_switch` — each reads the callable word and admits the closure `Ref` itself), so no reachable site passes through `invoke_native` with a `Fn` parameter. A new monomorphic row with a callable parameter (anything not intercepted) would trap on every capturing-lambda argument, and a tail position reaching one of the two intercepted rows already answers the documented `none` bounce instead of switching (`crates/ds-vm/src/native/fork.rs` `fiber_control_bounce_fn`).

## Next slice

Add the same `staged == SlotType::Ref && want == SlotType::Fn` exemption to `invoke_native`'s kind loop, so all three staged-word checks read the ABI's pairing rule alike; pin it with a call site staging a closure `Ref` against a table row declaring `[Fn]` (the check itself is the unit under test, so a synthetic `NativeFunction` table is enough — no lowering change).


## Landed 2026-12-07 (machine: lane-abi)

invoke_native's per-word kind loop now admits the same `staged == Ref && want == Fn` pairing `slide_plan` and `generic_kind_check` admit (`crates/ds-vm/src/vm/call.rs`); a non-callable word against a `Fn` row still refuses. Pinned by `a_closure_ref_stages_against_a_fn_native_row` and `a_non_callable_word_against_a_fn_native_row_traps` (`crates/ds-vm/tests/calls.rs`, synthetic `[Fn]` table row, no lowering change). The two intercepted rows (`nursery_spawn`, `timeout`) keep the tail-position `none` bounce as documented (`fiber_control_bounce_fn`) — no residual in the check itself. Green: clippy -D warnings on ds-vm, nextest over the calls/types_hybrid/slot_check_profiles/overlay_refusal/native_store_arity/generic_natives/strcat_arena suites.