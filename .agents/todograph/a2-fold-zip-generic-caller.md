---
id: a2-fold-zip-generic-caller
description: A fold or zip call over a type variable in any shared generic body refuses DS4009 at the ONE body's lowering; the checker accepted the program
status: open
priority: 1
type: task
tags: [M6, M, correctness]
created_at: 2026-12-02T21:14:32.878810014Z
updated_at: 2026-12-02T21:14:32.878810014Z
---
Current state (audited 2026-12-03 against worktree `audit-mt2` tip `557979cc`, probed through its built `ds` over a private DS_CACHE): every concrete fold/zip call site answers per shape (main-body sites, both ambient readings, served and fresh), but a fold or zip call whose receiver names a type variable — a free generic fn's body or a generic impl member's body, the two shared-body shapes — refuses at the lowering with DS4009 and the program never compiles. The checker accepts everything; the free spellings that used to serve this shape were retired by the member move, so no alternative spelling exists.

Repro (all one file, `ds run`, exit 1 both with and without `--no-cache`):

```
fn tally[t: show](xs: list[t]) -> string {
  xs.fold("", (acc, x) => "${acc}${x.show()}")
}

fn main() -> () {
  println(tally([1, 2, 3]))
}
```

```
error[DS4009]: a var binding over a type variable is outside the M3 runtime contract ...
 --> std/ambient.ds:659:5
    |
659 |     var acc = init
```

`zip` refuses the same way with the sibling belt (`match ys.get(i)` inside a generic caller: "a union member over a type variable", `std/ambient.ds:674`), and the shape is caller-agnostic: the fold site inside a generic impl member's body (`impl[t: show] bag[t] { fn joined(self) -> string { self.items.fold(...) } }` entered by two concrete shapes) refuses identically, while the landed per-instance member machinery answers the same member from concrete sites. `take`/`drop`/`enumerate` from generic callers DO lower (their ONE bodies only stage static-span words), which pins the class: fold's ONE body reassigns `var acc` over the bare clause variable `r`, zip's ONE body extracts a union over it — exactly the two shapes the M3 uop set has no variable-kind contract for, so the ONE Raw-word body a variable-naming site enters (the item 140 slice 4 design) cannot lower for these two members, and the whole program refuses.

Cause / owning site: the ONE-body-with-evidence plan for a variable-naming member site (`crates/ds-lower/src/func/member.rs`'s generic-member entry planning) meets the lowering's var-binding belt at `crates/ds-lower/src/func/block.rs:288` and the union-extraction belt at `crates/ds-lower/src/shape.rs:1166` — no path plans per-shape fold instances for a site whose head argument is the caller's own variable (the checker's `seed_member_instance` refuses to seed a solved list naming a variable by design, and no expansion walk re-walks a plain generic fn's body per entering shape: the worklist only expands fns holding `for comptime` loops, so the fold site's seed never concretizes). Secondary diagnostic gap: both refusals primary at `std/ambient.ds:659`/`:674` — the stdlib's own bodies — naming no user site; the user's program text is legal by the checker's own reading.

Next slice: decide the contract for these two shapes — either the per-instance plan concretizes the site at each entering shape (the free-generic expansion machinery's precedent: every solved call into a generic fn enqueues the body's re-walk, and the fold site's seed then reads the instance-scope clause row and plans the concrete (head, clause) fold body), or the ONE body lowers over the variable under a runtime-kind evidence form the uop set owns. The first reuses landed machinery (145-3's re-solve diff, 157-member-clause's clause rows) and matches the free-generic DS4009 family item 140 retired; until either lands, a checker-side honest refusal at the generic call site (naming the user's fold site, not ambient.ds) would stop the stdlib-body pointing.
