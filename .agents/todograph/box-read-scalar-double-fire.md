---
id: box-read-scalar-double-fire
description: A claimed box's borrowed get() bound to a const fires its hook twice when the held span is pure I64 words (the borrowed marker keys on Ref/Raw)
status: done
priority: 1
type: task
tags: [M7, lowering, correctness, deinit]
assignee: lane-v
created_at: 2026-12-03T00:00:00Z
updated_at: 2026-12-02T20:38:21.339960048Z
done_at: 2026-12-02T20:38:21.339960048Z
---
Current state (audited 2026-12-03, lane audit3, tip be217fa0): a claimed `box`'s member read (`b.get()` rerouted to `box_read`, a borrowed answer that registers no claim and whose reach ends at the enclosing statement) duplicates the hook when its answer is bound to a name. For a held value whose whole span is I64 words the answer is not marked borrowed, so the binding arms a second claim at the answer's word while the container's own fact still fires at its last use (the read's statement). A held value carrying a `Ref` word fires once (the answer is marked borrowed), and the pinned `match b.get()` shape fires once, so only the pure-I64 payload and a naming binding are exposed.

Repro (ambient):

```
struct lone: ~Copyable {
  id: int
  deinit { println("lone ${self.id} gone") }
}

fn main() -> int {
  const b = box[lone](lone { id: 7 })
  const k = b.get()
  println("got ${k.id}")
  0
}
```

`ds run x.ds` prints `lone 7 gone`, `got 7`, `lone 7 gone` (two fires, the heap still drains) where the same value read through `match b.get() { lone { id } => id }` prints one. Swapping `lone` for a `Ref`-carrying struct (`label: string`) prints one fire, so the divergence is the slot-kind scan.

Cause and owning site: `FnLower::borrowed_native_result` marks the answer borrowed only when its word slots contain `Ref` or `Raw` (`crates/ds-lower/src/func/calls/result.rs:126-129`), so a claim-carrying answer over pure `I64` words never reaches `Placement::borrowed_answer` (`crates/ds-lower/src/place/resolve.rs:145`) and the const binding registers an `Owned` claim beside the container's. This is the same counted-slot gate class as the channel send's claim spend keyed on `claim_base_at` (pitfalls lowering).

Next slice: key the borrowed-answer marker on the answer type carrying a claim (`deinit_claims`) beside the word scan, so every claimed borrowed answer refuses a claim registration; pin a scalar-word and a `Ref`-word held value bound through `const`/`var` (one fire each, heap draining) and keep the `match` pins.
Landed (2026-12-03, lane-v, tip 75383376). Diagnosis: the borrowed-answer marker keyed on the word scan alone (Ref/Raw) in borrowed_native_result (crates/ds-lower/src/func/calls/result.rs), so box_read's claimed answer over pure I64 words reached the const binding unmarked and the binder armed a second claim beside the container's — two fires. Reproduced at bea40b5b. Fix: the marker keys on the answer type carrying deinit_claims beside the word scan, reusing the claims the box_read exception already computed, so every claimed borrowed answer marks borrowed and no binder registers over it; the container's own fact stays the only fire. Side effect: a var binding over a claimed read now refuses DS4009 (a copy out of a borrow) for scalar-word held values exactly as the Ref-word spelling already refused — compile-time over the runtime double fire. Pins (box_e2e): a_scalar_word_held_value_read_into_a_const_fires_once (red at base: the double fire), a_ref_word_held_value_read_into_a_const_fires_once (green before and after — the Ref-word path keeps its marker through the word scan), a_var_binding_over_a_claimed_read_refuses (red at base: no refusal); the match pins and the existing guarded-read pin stay green. Residuals: none.