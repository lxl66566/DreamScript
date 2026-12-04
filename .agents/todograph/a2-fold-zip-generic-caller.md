---
id: a2-fold-zip-generic-caller
description: A fold or zip call over a type variable in a shared generic body refused DS4009; both spellings now lower, the demanded ONE body is the residue
status: done
priority: 1
type: task
tags: [M6, M, correctness]
created_at: 2026-12-02T21:14:32.878810014Z
updated_at: 2026-12-03T20:15:32.897122298Z
done_at: 2026-12-03T20:15:32.897122298Z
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

## Landed (2026-12-03, lane m173-migration, tip 5de4731a)

The fold half lands: the item 173 ruling (owning copy with counts only) retired the var-binding guard the repro refused at (`std/ambient.ds:659`), and the repro compiles and answers per shape — `tally([1, 2, 3])` prints `123` through the built `ds` over a private `DS_CACHE`, pinned as `the_a2_fold_repro_compiles_and_answers` in `crates/ds-lower/tests/caller_kind_ownership.rs`; a generic impl member body entered by a concrete shape lowers the same spellings (the pins drive the ONE body through the enter drive).

The zip half keeps its refusal, now honest at the tier and the blame. The extraction belt (`payload_fields`' var-atom arm, `crates/ds-lower/src/shape.rs` at this base) is a different contract than the owning copy: a union member over a type variable has no static payload span, and the union region's reservation, the tag guards, and the extraction re-span are per-instantiation facts the ONE body cannot spell — the ruling's wider-than-one-word tier, the per-shape instance answering concrete sites. It is not the box_read borrowed-answer family either: the belt fires at the union's layout, upstream of any answer's borrow classification. The pin (`the_union_extraction_belt_refuses_blaming_the_user_site`) holds the refusal's blame at the user's seeding call site — the diagnostic gap this card recorded (DS4009 primary at `std/ambient.ds`) is closed: a seeded ONE body's refusal blames the recorded seeding site (`plan.one_body_seeds`, `walk_seeded_body`, `LowerError::blamed_on`, and the lowering sweep's seed lookup).

Stays open for the zip half: the named mechanisms remain the per-instance concretization or item 183's claim-class lens.

## Landed (2026-12-03, lane zip-inst)

Both halves now lower for a generic caller. The fold half landed earlier (the item 173 owning copy); this round lands the zip half under the supervisor's 2026-12-03 ruling on the per-instance mechanism.

Mechanism. A member site inside a per-shape body resolves its receiver through the walking entry's own substitution (`enter_member_site`, `member_dispatch_target` reading the lens), so `xs.zip(ys)` inside `fn pair[t]...` or `self.items.zip(ys)` inside a generic impl member plans the concrete (head, clause) member instance instead of the ONE body; a shared ONE body carries no substitution and keeps its variable. The instance key gains the nested dispatch's precise type: `ShapeKey::DispatchAtoms` carries the substituted receiver's and solved clause types' member atoms for every body-wide trait/inherent/hole dispatch site whose written receiver or clause names a variable the substitution binds (`member_dispatch_keys`). Word-shape sharing alone was unsound there: `pair` over `int` and over `byte` share one word span but reach different union layouts, and the shared body baked the first shape's layout into the second's call. Bodies without such a site keep the word-shape key verbatim; `int` and `byte` still share one body through a dispatch-free generic fn.

Pins. `crates/ds-lower/tests/caller_kind_ownership.rs` adds `the_a2_zip_repro_compiles_and_answers` (the card's zip shape, its concrete spelling, and the same-shape `byte` shape answering its own body) and `the_a2_member_zip_repro_compiles_and_answers`; `crates/ds-lower/tests/shape_instantiation_e2e.rs` pins that a dispatch-free body still shares one `int`/`byte` instance; `crates/ds-lower/tests/generic_impl_refusals.rs` turns the map checked read into a landing test and keeps the two list checked-read refusals.

Remaining refusal class. A generic trait impl member body that the runtime-evidence chain demands still lowers as its declaration-side ONE Raw-word body (`member_one_body_named`), and a union extraction over the head variable refuses there even when every entering site plans a per-shape instance: the demanded body's word kind is the caller's runtime fact and no entering shape pins it. The refusal is an unsupported shape blamed at the declaring body's own span (the user's text for a user-declared impl, never the stdlib) — `the_union_extraction_belt_refuses_blaming_the_user_site`. Lifting it needs the demand graph to prove no runtime entry reaches the body (or a runtime dispatch representation), neither this round's seam.
