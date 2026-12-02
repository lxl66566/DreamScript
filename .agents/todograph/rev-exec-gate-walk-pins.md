---
id: rev-exec-gate-walk-pins
description: "Review: pin gaps around the widened gate — no walk-shape pins beyond chan/str, no bounce-marker pins beyond chan, the worker fire-drain invariant undocumented"
status: open
priority: 2
type: task
deps: [164-4]
tags: [M5, executor, review]
created_at: 2026-12-01T23:48:46.93072617Z
updated_at: 2026-12-01T23:48:46.93072617Z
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