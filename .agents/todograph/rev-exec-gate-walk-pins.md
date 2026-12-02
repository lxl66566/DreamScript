---
id: rev-exec-gate-walk-pins
description: "Review: pin gaps around the widened gate — no walk-shape pins beyond chan/str, no bounce-marker pins beyond chan, the worker fire-drain invariant undocumented"
status: done
priority: 2
type: task
deps: [164-4]
tags: [M5, executor, review]
created_at: 2026-12-01T23:48:46.93072617Z
updated_at: 2026-12-02T00:00:00.000000Z
done_at: 2026-12-02T00:00:00.000000Z
---
Static review of the merged chain (dd8fa443..d82ae364), lane rev, 2026-12-02.

Facts
- payload_ref_words (object.rs:764) is sound as written: the seen-set walk is cycle-safe, the list holds_ref fact is derived at birth and only OR'd in (list.rs), map keys+values, cell spans, chan elems, and arena slots are all walked; Str/Bytes are wordless. A parked sender's staged span is correctly excluded (counts stay the parked frame's; a chan with a queued sender always holds the sender's frame claim, so the cascade's sender drain cannot run while one queues).
- The dispatch-boundary fire drain (drain_chan_fires at CALL/HALT, execute.rs:1491/3126) runs worker-side over the cargo's own store, but is vacuously safe: every hook-minting seam (box_new/box_set cell marker, chan facts) bounces, so a never-bouncing cargo mints no hook fact, and one that bounces continues host-side (one ride per child). Inherited store fires cannot ride: the recycle door's teardown passes (teardown.rs fire_teardown_hooks_past takes take_store_fires) drain a dead occupant's leftovers host-side before the slot is reusable. Neither half of this argument is pinned or commented; payload_ref_words' sender exclusion leans on it.

Pin gaps (each a cheap recycled-slot-construction pin in multithread_executor.rs)
1. Cycle safety of the walk: a self-referential list left in the recycled store, entry word to it — the child must ride, not hang or refuse. Same for a diamond (two entry words to one object).
2. Walk kinds: closure captures, map rows, cell held spans, arena slots as the store-reachable edge — only chan elems and plain str have pins today.
3. Bounce markers beyond the channel: a box_new (cell marker) bounce and a platform/world native bounce, each re-entered host-side whole.
4. The no-hook-mint-on-worker invariant above, as a comment at the drain sites or a debug_assert-shaped note, so a future worker-runnable mint seam re-opens the fire-drain question loudly.

Next slice
- Add pins 1-3 against the existing differential harness; add the comment for 4. Default-off byte-identity holds throughout; C4 untouched.

Landed 2026-12-02, lane B (execpins), branch lane/execpins, commit 1322eb26.

- Pin (a), cycle safety: `a_cyclic_entry_graph_rides_the_batch` (a maker leaves a self-referential list in the recycled slot and a child takes its word as the entry) and `a_shared_object_reached_by_two_entry_words_rides_the_batch` (one object named by both entry words). Each rides and answers the sequential run's own word. Verified failing: dropping the walk's seen-set dedup makes both nextest-timeout at 120s, so the pins catch a hang, not only a refusal.
- Pin (b), walk kinds: `the_walk_descends_every_owned_payload_kind` and `the_walk_refuses_a_foreign_edge_inside_every_owned_payload_kind` over `closure_holder`/`map_holder`/`cell_holder`/`arena_holder`, each holding one `Ref` edge inside its own payload kind. The accepting direction rides (maker, holder, rider); the refusing direction keeps holder and rider on the host once the edge names another store. Verified failing: emptying the closure-captures arm of `payload_ref_words` reddens only the refusing pin — a missing arm is invisible to the accepting one, which is why the refusing direction carries the descent.
- A map row cannot carry the foreign edge: `Objects::set_map` refuses a foreign key word as `Trap::ForeignMapKey`, so `map_holder` stores the word as the row's value beside a local int key.
- Pin (c), bounce markers: `a_cell_construction_bounces_home_whole` (`box_new` then `box_get` answers the staged word) and `a_platform_native_bounces_home_whole` (the installed probe platform's `utc_offset` answers the sequential run's offset, asserted inside ±14h). Both ride once and answer identically to the opt-in-off run. Both bounces are answer-transparent: deleting `nf.cell` from `shadow_bounce` was probed and both cell pins stayed green, an unresolved platform callee parks through the same door, so these pins hold the ride contract (a trap or a store the worker cannot route reddens them), never an answer discriminator.
- Fire-drain invariant: both dispatch-boundary drains (OP_CALL and OP_HALT) carry the comment plus `debug_assert!(!self.shadow_dispatch)`. Every hook-minting seam (the cell construction and store, the channel facts) answers a host-shadow bounce, so a cargo that never bounces mints no fact and one that bounces continues host-side, while a recycled slot's inherited fires drain host-side at the recycle door's teardown passes. A future worker-runnable mint seam now re-opens the question loudly.
- Gates: `cargo nextest run -p ds-vm -j 4` 670 passed, 0 failed (18 in `multithread_executor`); `cargo +stable clippy -p ds-vm --all-targets -j 4 -- -D warnings` clean; both edited files pass the pinned nightly rustfmt. ds-vm stays outside the build-identity fold, so no checked-in artifact moved.
- Default-off identity: every new pin is an off/on differential asserting `worker_owned_drives() == 0` on the off run, and C4 is untouched.
- Residual: the walk's cost over a long own-store chain has no pin (a cycle is the only walk-shape cost witness), and the cell/platform bounces have no answer-visible discriminator as above.
