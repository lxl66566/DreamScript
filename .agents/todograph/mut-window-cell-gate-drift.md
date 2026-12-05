---
id: mut-window-cell-gate-drift
description: "A mut window's place-store spelling skips the shared-cell gate its member-call spelling applies: the two gate walks drifted (DS3006/3007/3008 duplicated)"
status: done
priority: 2
type: task
tags: [check, parked]
assignee: lane-r1-gatefix
created_at: 2026-12-04T22:58:33.398200034Z
updated_at: 2026-12-04T23:20:00.251855657Z
done_at: 2026-12-04T23:20:00.251855657Z
---
The checker keeps two copies of the mut-window receiver gates and they have already drifted: the member-call spelling refuses a cell-carrying receiver outright, the assignment place-store spelling never checks it.

Evidence:
- crates/ds-check/src/type_of/call/window.rs:200 `mut_window_gates` runs four gates in order: the shared-cell refusal (cell gate at :205-228, TypeMismatch "`{}` carries a shared cell; a `mut` window never hands out over the shared-handle domain"), then DS3007 ForIterMutWindow (:236), then DS3008 SpawnOutlivedMutWindow (:261), then DS3006 MutWindowConstReceiver (:285).
- crates/ds-check/src/type_of/place/gate.rs:81 `gate_mut_window_root` runs only the last three: DS3007, DS3008, DS3006 — no cell gate. Both sites carry byte-identical diagnostics text for the three shared gates.
- The parity is claimed by the docs: place/gate.rs's module doc ("a place root shares with a `mut` member call's receiver"), place/assign.rs `assign_place` ("the same gate a `mut` member call's receiver passes").

Failing-case sketch (behavior gap): `struct S { c: cell(int), f: int }` then `var s = S { c: cell(1), f: 0 }; s.f = 2`. The root is `var`, so gate_mut_window_root returns false at the mutable check and the store proceeds; the member spelling `s.mut_member()` over the same receiver refuses at the cell gate. A const+cell receiver refuses on both sides but under different codes (DS3006 on the store side, the cell TypeMismatch on the member side).

Either the store spelling should run the same four gates (one shared helper both callers read), or the store spelling is exempt by design because the synthesized store never hands the root out of the frame — then the module doc and `assign_place`'s parity sentence should say so and the member gate's doc should name the exemption. One ruling, one shared gate walk; three near-identical refusal texts currently live in two functions.

## Ruled (2026-12-05, machine, coordinator)

One shared gate walk serves both spellings: the member-call window gate and the assignment place-store gate read the same receiver analysis, so a cell-carrying receiver refuses identically at either spelling. The assignment path's missing check is the drift to close, pins cover both spellings agreeing.## Landed (2026-12-05, machine, lane-r1-gatefix)

`mut_window_gates` (crates/ds-check/src/type_of/call/window.rs) is now the one receiver-gate walk, `pub(in crate::type_of)` and bool-returning, running the shared-cell refusal first; `gate_mut_window_root` (place/gate.rs) reads it instead of its own three-gate copy, so the assignment place store refuses a cell-carrying receiver identically to the member-call spelling. The three duplicated refusal texts live in one function; each spelling keeps its own entry diagnostics (the member argument's computed-value and reference-write refusals stay in `check_mut_window_args`, the place spelling's root-shape refusals stay in `assign_place`). Pins in crates/ds-check/tests/mut_window_gates.rs: the card repro (`var p = P { c: cell(int), f: 0 }; p.f = 2`) refuses with the cell message naming the store's own root span, a receiver without a shared-object member stays green at both spellings, and the existing parity suite stays green (655/655 ds-check).
