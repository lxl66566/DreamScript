---
id: loweraudit2-free-call-move-unrecorded
description: "The free-call tier still records no move for a by-value argument over a ~Copyable parameter: the second call stages plain words and its element hook never fires"
status: done
priority: 2
type: decision
tags: [M2, checker, linearity, correctness]
assignee: lane-r1-lowmove
created_at: 2026-12-04T09:50:45.215646831Z
updated_at: 2026-12-04T21:43:16.35888512Z
done_at: 2026-12-04T21:43:16.35888512Z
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

## Ruled (2026-12-05, machine, coordinator)
The opening rule's first option holds: the free-call by-value argument over a claim-carrying type consumes in the affine walk exactly like the member doors do. The ambient door members' free spellings (`list_push`/`list_set`/`list_insert`/`map_set`/`arena_insert` — the extern names the lowerer's free staging routes) open the same door rows their member spellings carry, positions verbatim (the receiver feeds the first argument on both tiers), so the second use refuses DS3001 and the lowering keeps its spend-at-first-staging contract unchanged — the `hook_live`/`claim_armed` plain-word staging was only ever reached by a second staging because the walk let the second use through. Rationale: the 2026-12-04 converged-member-call landing already made the same sequence refuse on the member spelling, and the member tier's runtime (the staged claim spending into the container) is the free tier's own; the free tier's allowance was the contradiction, not a capability. Reachability note: against the installed ambient the door natives are private behind the member spellings (DS4017), so the divergent acceptance was reachable through fixture-surface preambles and embedders that declare their own.

## Landed (2026-12-05, lane/r1-lowmove)
- ds-check: `AMBIENT_CONSUMING_DOOR_FNS` + `consuming_door_fns` beside the member table (`crates/ds-check/src/linearity.rs`, the rows mirroring `AMBIENT_CONSUMING_DOORS` verbatim — the same positions, the `{target}_{member}` spelling), and the free-call legs consume at the doors on the member rule (`Borrow` mode + `arg_claims`) in `sig_call`: the plain-path free call and the dot-call reading whose free reading the walk keeps (`crates/ds-check/src/linearity/walk.rs`). A bodied fn of the same name never opens a door (its borrow parameter stores nothing); the type-keyed static member spelling keeps its own walk.
- Pins: the free-spelling DS3001 family (plain and dot spellings, the map key and value, the arena), the borrowed-window DS3005 mirror, the fresh-element accept leg, and the shared-word container staying a share in `crates/ds-check/tests/linearity.rs`'s doors section; the free rows' mirror-the-member-rows unit test beside the table; the e2e surface pins the card's probe refusing DS3001 before lowering, one free push firing the hook exactly once at the container's death through both free spellings, and the shared-word container element staying a borrowing share (`crates/ds-lower/tests/free_call_door_e2e.rs`).
- deinit_e2e's free-spelling fixtures moved to the coherent contract: the spent-store acceptances (a second store of one binding stages plain words) are unreachable now that the door consumes at the checker — the list/arena fixtures pin each re-initialized store arming its own row, the consuming parameter stores once, and the probes and the removal over live claim-carrying keys pin their lowering refusals (a borrowed window's key keeps probing; the wide-key width refusal probes with a claim-free wide struct).
- The checked-in ambient and @std bundle artifacts regenerated over the new build identity (`gen-ambient-dsmod`, `gen-std-dsmod`) — the same commit convention every compiler-touching landing follows.
- Tests: ds-check, ds-lower (deinit_e2e 173, free_call_door_e2e 4, full crate), ds-vm, ds-cli, ds-lsp, ds-query, ds-stdlib green under nextest -j 4; the only red along the way was the artifact drift the regeneration closes.
