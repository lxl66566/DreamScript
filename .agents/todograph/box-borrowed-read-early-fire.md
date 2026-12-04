---
id: box-borrowed-read-early-fire
description: A claimed box's borrowed get() fires the held deinit at the first read while the container survives; the staging spends the claim
status: done
priority: 1
type: task
tags: [M4, correctness, deinit, box]
created_at: 2026-12-04T11:24:27.867451064Z
updated_at: 2026-12-04T21:55:00Z
done_at: 2026-12-04T21:55:00Z
assignee: lane-boxread
---
A claimed `box`'s borrowed read fires the held value's deinit at the first read even while the container survives (measured on the lane's base, 2026-12-04).

Repro:

```ds
struct lone: ~Copyable {
  id: int
  deinit { println("gone ${self.id}") }
}

fn main() -> () {
  const b = box[lone](lone { id: 7 })
  println(str(b.get().id))
  println(str(b.get().id))
  println("end")
}
```

`ds run` prints `7`, `gone 7`, `7`, `end`; expected one fire at `b`'s death, because the design decision (item 156) says the member read moves no count and registers no claim, the container's hook fact owning the value's death. The same early fire rides `b.show()` (derived and hand-written) and a derived `holder { h: box[lone] }` show, so the show face's "renders without firing" sentence is contradicted by `crates/ds-cli/tests/fixtures/box_linear.ds`'s golden, which pins `shown box(owned { n: 6 })` then `owned 6 dies` before `post 6`.

Cause (traced at the lane's base): the staging loop in `crates/ds-lower/src/func/calls/stage.rs` computes `hook_claim` from the receiver's deinit claims and spends it at the overlay word (`staged_claim_spend`) before the `claimed_box` reroute to `box_read` runs, so the borrowed read's argument staging already fired the claim; `box_read` itself is clean (`Heaps::cell_read` moves no count). Next slice: stage the claim-carrying receiver of a `NativeShape::Borrowed` callee (`box_read`, `ref_deref`) as a borrow, never a spend, and re-pin the golden to one fire at the container's last use.

Landed (lane boxread, base 43a55e46). The borrowed read now leaves the container owned: `NativeShape::Borrowed`'s bound receiver stages through `Placement::bound_word` as a keep, so no count moves at the call and the held hook fact stays with the container's own death (the scope end of a bound receiver, the frame exit for a tail statement) instead of firing at the read while the borrowing answer still stood. Every claim anchor of the borrowed answer marks borrowed, not only its base — a guarded union claims at its member payload word, so `const k = b.get()` over `outcome` armed a second claim that fired beside the container's (the const-over-validation read). Pins: `a_claimed_held_value_read_twice_fires_once_at_the_containers_death`, `a_const_over_a_claimed_read_validates_before_the_fire`, `the_store_and_death_doors_fire_once_beside_a_borrowed_read`; the existing const, match, and helper-frame pins re-pinned to the fire at the container's scope end, and the `box_linear` / `box_guard_union` / `box_borrowed_reads` goldens re-pinned with them. The `ClaimCopy` refusals and the store and take doors stay unchanged.
