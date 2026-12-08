---
id: rt-rc-dispose-borrow-window
description: "`Heap::payload`'s borrow can outlive the block: `rc_dispose` takes `&self`, so safe code can read a payload across the free it drives"
status: done
priority: 3
type: decision
tags: [memory, soundness]
assignee: lane-dispose-mut
created_at: 2026-12-05T15:30:00Z
updated_at: 2026-12-06T00:13:45.458665207Z
done_at: 2026-12-06T00:13:45.458665207Z
---
Facts: `Heap::payload<T>(&self, header) -> &T` (crates/ds-rt/src/heap.rs:227) borrows the heap shared, and its safety argument (heap.rs:229-231) rests on "the reference borrows from `&self`, so only the owner's exclusive window (its `&mut`) can end the block's life". The one free path does not take one: `Heap::rc_dispose<T>(&self, header)` (heap.rs:330) and `Heap::rc_dec_count(&self)` (heap.rs:312) are both `&self`, so `let r = heap.payload::<T>(h); assert!(heap.rc_dec_count(h)); heap.rc_dispose::<T>(h); use r;` is a use-after-free in code that contains no `unsafe` block. The crate states the rest of the workspace consumes it through safe APIs (lib.rs:34-36) and `payload`'s "misuse contract" is prose alone, so the compiler does not gate the one shape the store's split dec depends on ("its own death order runs between the count reaching zero and the payload dying", lib.rs:24-27). Reach today: both production free sites end their payload borrows before the dispose (`crates/ds-vm/src/object.rs:265`, `crates/ds-vm/src/object/rc.rs:662`), so this is a hole in the safe surface, not an observed UB instance.

Options: (1) `rc_dispose(&mut self)` — a live `payload` borrow and a dispose can then not coexist, which is exactly the argument the comment claims; every production caller already reaches the heap through a `&mut Objects`, so the sweep is that one signature plus the tests' `let heap` bindings (`crates/ds-rt/tests/rc.rs`, `crates/ds-rt/tests/heap_drop.rs`), and `rc_dec_count(&mut self)` is the same exclusive window but not required for soundness (it frees nothing); (2) keep the signature and rewrite the safety comment to state the caller contract, accepting that a safe consumer can trigger UB. Needs the author's call because (1) changes a hot public signature that a future JIT seam also reads. Neither option carries a unit-test pin: (1) makes the failing-before shape stop compiling (a compile-fail gate needs a new dev-dependency), and (2) is prose — the reason this is a card and not a landed fix.
