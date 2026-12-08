---
id: abi-invoke-native-fn-slot-pairing
description: invoke_native's staged-word kind check lacks the callable-defaulted Ref-against-Fn exemption slide_plan and generic_kind_check implement
status: in_progress
priority: 3
type: task
tags: [abi, vm, calls]
assignee: lane-abi
created_at: 2026-12-07T00:00:00Z
updated_at: 2026-12-06T19:17:17.532166275Z
---
## Current state

`SlotType::Fn`'s contract (`crates/ds-abi/src/layout.rs`) says a fn-typed parameter slot is callable-defaulted: the arriving word is either the scalar `FuncRef` or a capturing lambda's closure `Ref`, and the callee resolves it by runtime kind. Two of the three staged-word checks implement that pairing: `slide_plan` (`staged == Ref && expected == Fn`, `crates/ds-abi/src/tailcall.rs`) and `generic_kind_check` (`crates/ds-vm/src/vm/execute/staging.rs`). The third, `invoke_native`'s per-word loop over `nf.params` (`crates/ds-vm/src/vm/call.rs`), tests `kind != want && want != Raw` alone, so a `Ref` word staged against a `Fn` row parameter answers `Trap::CallLayout(TypeMismatch)`.

The gap is latent today: the only rows naming a `Fn` parameter are `nursery_spawn` and `timeout`, and both are dispatcher-intercepted on the CALL path (`control_switch`, `timeout_switch` — each reads the callable word and admits the closure `Ref` itself), so no reachable site passes through `invoke_native` with a `Fn` parameter. A new monomorphic row with a callable parameter (anything not intercepted) would trap on every capturing-lambda argument, and a tail position reaching one of the two intercepted rows already answers the documented `none` bounce instead of switching (`crates/ds-vm/src/native/fork.rs` `fiber_control_bounce_fn`).

## Next slice

Add the same `staged == SlotType::Ref && want == SlotType::Fn` exemption to `invoke_native`'s kind loop, so all three staged-word checks read the ABI's pairing rule alike; pin it with a call site staging a closure `Ref` against a table row declaring `[Fn]` (the check itself is the unit under test, so a synthetic `NativeFunction` table is enough — no lowering change).
