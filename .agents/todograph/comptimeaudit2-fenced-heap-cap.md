---
id: comptimeaudit2-fenced-heap-cap
description: The fence's step budget bounds CPU but not the fenced VM's object heap, so a comptime body inside its budget can OOM the compiler instead of refusing
status: done
priority: 3
type: decision
tags: [ds-comptime, ds-vm]
assignee: lane-fencecap
created_at: 2026-12-04T09:58:55.933314272Z
updated_at: 2026-12-04T15:05:56Z
done_at: 2026-12-04T15:05:56Z
---
The fenced comptime run is bounded in steps (`COMPTIME_FUEL`, `crates/ds-comptime/src/lib.rs`) and in value-stack words (`DEFAULT_STACK_LIMIT`, `crates/ds-vm/src/vm.rs`), and both refusals reach the call site as their own text. Nothing bounded the object heap of the fenced VM: `Objects` (`crates/ds-vm/src/object.rs`) grows one slot per allocation with no word cap, so a comptime body that stays inside its step budget can OOM the compiler process instead of refusing.

- The worst case is one allocated word per decoded step: 2^28 steps allows up to 2^28 words of payload from a single site, and a string-building loop is worse still (each concat copies the grown text, so bytes grow quadratically in steps).
- A cap needs its own `Trap` variant beside `OutOfFuel`, the fenced dispatch charging the allocated word count where it charges fuel, and the evaluator's trap text naming it at the call site the way the step budget's arm does today.
- Ruling needed: the cap's unit and value (object-heap words vs process bytes), and whether the runtime tier's unbounded `Vm::run` shares it — a runtime program must not inherit a compile-time cap. Today the step budget is the calling host's policy, and the allocation cap should be one too.
- A pin needs the cap set low enough to refuse in a few milliseconds under a test knob, since the production value must never be reached by a test.

Landed 2026-12-04. Ruled: the unit is payload words — one per `Value` a payload holds, a string's or a bytes payload's bytes at one word per `Value` rounded up — and the cap is the calling host's policy like the step budget, so the unfenced `Vm::run` stays uncapped.

- The value derives from the step budget's worst case: one allocated word per decoded step, so `COMPTIME_FUEL` (2^28 steps) admits 2^28 words from one site (4 GiB at the 16-byte `Value` word) — the compiler's own OOM. The fence charges a 64th, `COMPTIME_HEAP_WORDS = COMPTIME_FUEL / 64` = 2^22 words = 64 MiB.
- `Objects` counts materialized payload words: `Object::counted_words` charges every allocation at the one `Objects::alloc` door (list, map, string, bytes, box, chan, closure), and the payload-growing mutations charge their own span (list append and insert, a map's fresh row, a channel deposit, a container's wider store, an arena insert). A free credits nothing back, so the count bounds the live payload from above; it over-counts churn, never under-counts it.
- `Trap::OutOfHeap { words, cap }` is the class beside `OutOfFuel`; `Vm::run_with_budget` takes the cap beside the fuel and the fueled instantiation reads the store's count past the drive's entry baseline each step, so the cap bounds one drive's allocations. Both comptime entries pass the fence's cap (the const half too), and each prints its own refusal text at the call site.
- Cost to a legitimate large comptime body: allocations are charged gross, never net of a free, so a body that allocates and drops in a loop refills the budget it would reset under live accounting — an ~8,000-iteration loop over a 64 MiB working set refuses before a loop over the same live set that reuses it. The production 64 MiB bound stays far above a real body (a million-element list is 8 MiB; the measured 2×10^6-step sum loop allocates nothing).
- Residual: the count is per drive and reads the root store, so a drive that switches fibers would keep charging the current store's own count; the fenced VM refuses every spawn/nursery row, so no comptime body reaches the multi-store case.
- Pins: `every_allocation_path_charges_its_payload_words` (`crates/ds-vm/src/object/tests.rs`), `a_growing_drive_answers_the_heap_trap` (`crates/ds-vm/tests/step_budget.rs`), `a_growing_comptime_body_refuses_at_the_heap_cap` and `a_modest_comptime_allocation_passes_the_heap_cap` (`crates/ds-comptime/tests/comptime_e2e.rs`).
