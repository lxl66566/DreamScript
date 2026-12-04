---
id: comptimeaudit2-fenced-heap-cap
description: The fence's step budget bounds CPU but not the fenced VM's object heap, so a comptime body inside its budget can OOM the compiler instead of refusing
status: open
priority: 3
type: decision
tags: [ds-comptime, ds-vm]
created_at: 2026-12-04T09:58:55.933314272Z
updated_at: 2026-12-04T09:58:55.933314272Z
---
The fenced comptime run is bounded in steps (`COMPTIME_FUEL`, `crates/ds-comptime/src/lib.rs`) and in value-stack words (`DEFAULT_STACK_LIMIT`, `crates/ds-vm/src/vm.rs`), and both refusals reach the call site as their own text. Nothing bounds the object heap of the fenced VM: `Objects` (`crates/ds-vm/src/object.rs`) grows one slot per allocation with no word cap, so a comptime body that stays inside its step budget can OOM the compiler process instead of refusing.

- The worst case is one allocated word per decoded step: 2^28 steps allows up to 2^28 words (~2 GiB) of live list/map payloads from a single site, and a string-building loop is worse still (each concat copies the grown text, so bytes grow quadratically in steps).
- A cap needs its own `Trap` variant beside `OutOfFuel` (the trap carries the class, never a message the evaluator reconstructs), the fenced dispatch charging the allocated word count where it charges fuel, and the evaluator's trap text naming it at the call site the way the step budget's arm does today.
- Ruling needed: the cap's unit and value (object-heap words vs process bytes), and whether the runtime tier's unbounded `Vm::run` shares it — a runtime program must not inherit a compile-time cap. Today the step budget is the calling host's policy, and the allocation cap should be one too.
- A pin needs the cap set low enough to refuse in a few milliseconds under a test knob, since the production value must never be reached by a test.
