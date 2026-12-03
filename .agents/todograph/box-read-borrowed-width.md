---
id: box-read-borrowed-width
description: box_read over a one-word claimed payload traps RetSpanTooWide (row floor 2 words vs the site's 1-slot area) unless a wider sibling call masks it
status: in_progress
priority: 1
type: task
tags: [M7, lowering, VM, correctness, deinit]
assignee: lane-v
created_at: 2026-12-03T00:00:00Z
updated_at: 2026-12-02T20:17:01.39147615Z
---
Current state (audited 2026-12-03, lane audit3, tip be217fa0): reading a claimed `box` whose held span is a single word traps before the read can answer unless the same frame happens to stage a wider call site. The borrowed native's static result floor is two words (tag plus one payload), while `borrowed_native_result` sizes the call's overlay area to the real answer words (one); the VM's pre-invocation width check reads the row floor, so any one-word borrowed answer in a frame whose widest site is that call fails.

Repro (ambient):

```
struct lone: ~Copyable {
  id: int
  deinit { println("lone ${self.id} gone") }
}

fn read_id(b: box[lone]) -> int {
  const k = b.get()
  k.id
}

fn main() -> int {
  const b = box[lone](lone { id: 1 })
  println("read ${read_id(b)}")
  0
}
```

`ds run x.ds` prints `lone 1 gone` then traps `span return of 2 words exceeds the caller's 1-slot argument area` (backtrace at `read_id`'s `b.get()`); expected `read 1`. The same read at a `main` site that stages another 2-word or wider call (for example a `box[lone]` construction in the same frame, as in the direct-constructor probe) passes, so the bug is latent on the frame's widest-site area. A two-word non-claimed payload (`box[pair]` through `box_get`) is unaffected.

Cause and owning site: `NativeShape::Borrowed::result_words` returns 2 (`crates/ds-abi/src/native.rs:126-136`), `FnLower::borrowed_native_result` sizes the overlay by `shapes.words(ty)` alone (`crates/ds-lower/src/func/calls/result.rs:110-112`, `overlay_site`), and the VM pre-check compares `nf.result_words` against that area (`check_native_overlay`, `crates/ds-vm/src/vm/call.rs:412`). `ref_deref` shares the row shape, so the mismatch is the row's floor, not the box's.

Next slice: reserve at least the row's static `result_words` at a borrowed call site (the lowerer's overlay sizing) or narrow the row's floor to the payload width, then pin a one-word claimed read in a helper frame (one fire, the id, heap draining) beside the existing multi-word pins.
