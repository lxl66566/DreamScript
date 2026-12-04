---
id: vm-execute-split
description: crates/ds-vm/src/vm/execute.rs is 3309 lines; a module split over the dispatch-adjacent helpers, keeping the flat execute dispatch intact
status: done
priority: 3
type: task
tags: [M3, refactor]
assignee: lane-execsplit
created_at: 2026-12-03T20:23:06.470694336Z
updated_at: 2026-12-04T00:00:00Z
done_at: 2026-12-04T00:00:00Z
---
Hygiene length scan 2026-12-04. The execute fn itself keeps its flat dispatch (an explicit in-file comment rejects extraction); the split is over the surrounding helpers (parking, quanta doors, tail transfer, staging validation) into sibling modules under vm/execute/. Pure moves; the pin table and dispatch arms must stay byte-identical. Check vm-quanta-door-macro first — land that dedup before moving code.
## Landed (2026-12-04, lane execsplit)

Three sibling modules under vm/execute/, all textually pure moves: `doors.rs` holds the quanta cadence doors' fns out of vm.rs (`cancel_requested`, `observe_shutdown_door`, `cargo_door_fired`, `poll_race_deadline`), `parking.rs` holds the dispatch's ride-end `park_preempted`, and `staging.rs` holds the call arms' staging validators out of call.rs (`generic_staged_check`, `generic_kind_check`, `check_native_overlay`, `check_native_call_site`, `check_bound_call_site`, `check_bound_overlay` plus the `bound_answer_words` helper, whose visibility widened to `pub(in crate::vm)` — the split requires it: `invoke_bound` stays in call.rs). vm.rs wires the family into the vm scope beside `use call::*` so every caller's bare-name resolution and effective visibility stand unchanged. execute.rs itself differs from the pre-split tree by exactly the 11-line module header — the pin table and every dispatch arm byte-identical, which is the split's verdict beside the gates.

## Constraint found (2026-12-04, lane execsplit)

The macro prelude (quanta_doors!, jump!, tail_transfer_observation!, stack_state!, bad_encoding!, reserved!, jump_target!, fused_jmpif_not!, fused_jmpif!) cannot join the sibling modules as a pure move: a macro_rules! body binds `self` and the frame locals (`active`, `pc`, `code`, `fd`, `boundary`) at its definition scope, so a module-level definition unbinds all of them (E0424/E0425 at every expansion). The honest fix — threading the context through invocation parameters behind in-fn forwarding shims — would keep arm text identical but rewrite every macro body, which is not a pure move; the prelude stays in execute.rs beside the flat dispatch. The card's "tail transfer" helper is exactly that macro, so it stays too. If execute.rs ever needs a further length cut, the next lever is a behavioral change to the macro plumbing, not this card's move.
