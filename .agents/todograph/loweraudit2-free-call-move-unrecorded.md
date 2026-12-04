---
id: loweraudit2-free-call-move-unrecorded
description: "The free-call tier still records no move for a by-value argument over a ~Copyable parameter: the second call stages plain words and its element hook never fires"
status: open
priority: 2
type: decision
tags: [M2, checker, linearity, correctness]
created_at: 2026-12-04T09:50:45.215646831Z
updated_at: 2026-12-04T09:50:45.215646831Z
---
The consuming-door round (`de6d55b5`) landed the member tier and the element doors; the free-call tier keeps the gap the closed `linear-argument-move-unrecorded` card names in its last paragraph: a by-value argument over a `~Copyable` parameter records no move row, because the free-call leg contradicts the pinned borrow-window discipline (the `BorrowEscapes` family and the `share_handle` reuse pins) and its spent-word runtime claim did not reproduce.

The gap is a lost hook, probed through ds-lower's fixture surface over one `~Copyable` binding pushed twice through a by-value element seam (`extern fn list_push[t] (xs: mut list[t], x: t)`): both calls check clean, the affine walk reports nothing (it reports DS3001 over the ambient's own member spelling), the lowering spends the claim at the first staging, and the second element's row carries no fact — its `deinit` never runs while the heap still drains.

The opening rule is the author's: either the free-call by-value argument over a claim-carrying type consumes in the affine walk like `move` does (then the second use refuses DS3001), or the lowering refuses the second staging of a spent claim on the free tier instead of staging plain words. The member tier's `ty_claims_deinit` read is the same fact a free tier would need.

Probe shape (the removed scratch test's fixture, over ds-lower's stub preamble):

```
struct res: ~Copyable { id: int
  deinit { println("res ${self.id} gone") } }

struct list[t]
extern fn list_push[t] (xs: mut list[t], x: t) -> ()

fn main() -> int {
  var xs = list[res]()
  var ys = list[res]()
  const r = res { id: 1 }
  xs.list_push(r)
  ys.list_push(r)
  0
}
```
