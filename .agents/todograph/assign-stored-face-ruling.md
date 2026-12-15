---
id: assign-stored-face-ruling
description: Whether a store keeps the stored value's narrower face or widens to the annotation; the join machinery can carry either reading; flipping re-authors item G
status: done
priority: 2
type: decision
tags: [check, refinement, language]
created_at: 2026-12-13T03:55:00Z
updated_at: 2026-12-13T21:42:25.717265264Z
done_at: 2026-12-13T21:42:25.717265264Z
---
Forked from narrow-join-per-path (done, cf729457, 2026-12-13): the branch join landed with stores ruled as removals (declared face) because the precision reading — a store carries the stored value's own narrower face — collides with the pinned language contract in conformance/pattern_dispatch.ds item G ("the assignment widens over the old value" to the annotation), whose match probes the annotation face, plus its fuzz-corpus parity mirror. The join machinery (place/join.rs, the sticky face map) can carry either reading; the narrow reading is sound after the P0 reset fix (the value's runtime face is exactly what the store put there). Settling it flips item G and the mirror; it is a language-semantics ruling reserved for the author.

## Ruling (machine-made, 2026-12-14, lane r18storeface, pending author review)

A whole-binding store leaves the binding at the stored value's own face, folded to the annotation when that face equals it; the initializer contract stands unchanged (a strict-sub-union initializer widens into the annotated binding — the annotation is the binding's birth contract). Recorded on the card before any landing; the author may overturn.

Decisive reasons, long-term benefit only:

1. Information keeping. The stored value's type is checked contained in the annotation at the store; the declared-face reading discards that fact and forces re-tests of members the stored value provably cannot hold — item G's own shape (`kept = parse_config(text)` storing `config | parse_error`, then io_err arms probing the annotation) pins six provably-dead arms as live. The narrow reading keeps the set-theoretic fact and turns the dead tests into compile-time refusals, the stated preference over runtime answers.
2. The join machinery was built for the narrow face. narrow-join-per-path's honest per-path answer for a branch containing a store is "the stored face ∪ the untouched paths' entry narrows"; the declared-face reading collapses every such join to the annotation and leaves the join's store half dead weight. The narrow reading is that card's completion, not a new mechanism — `fold_face` already carries the fold-to-absence shape.
3. Composition with `?` and the extraction family. `x = parse_config(text)?` stores the success union minus the propagated members — the exact runtime fact. The declared-face reading would force the tutorial's own extraction shapes into re-tests that can never fire.
4. Soundness is settled. The value's runtime face is exactly what the store put there (the P0 reset fix's sticky map and restore re-drop carry it past every enclosing bracket); the loop head keeps multi-iteration reads honest by demoting the sticky entries of the binders its cond+body subtree assigns or re-derives — the body walk reads them at the declared face, as the overlay rewiden already does.
5. Explainability budget. One sentence: a store leaves the binding at the stored value's own face, and a store of the full annotation reads back as the annotation. The declared-face reading's single virtue — the annotation as an unconditional store contract — is a lattice jump the refinement system otherwise eliminated when branch joins went per-path; keeping it only for stores leaves two store stories to explain and the system half-precise.
6. The collision cost is migration pain, not a design argument: item G's probe text and expected answer re-author (below), the fuzz parity seed mirror re-syncs byte-identically, a handful of pins move. Architecture rulings weigh long-term impact alone.

Behavior deltas, concrete programs (baselines measured on the declared-face build):

- Item G's shape: `kept = parse_config(text)` then a match — the bare `not_found` arm refuses as unknown member of the stored `config | parse_error` face (today: a live member test); a store of the annotation (`load_config`) keeps every annotation arm live (unchanged).
- The if-store of a narrower value: `if go != 0 { x = ok() }` after `x is io_err` — the member read passes (stored `config` ∪ untouched entry narrow `config`), today DS2001.
- The jump-free loop store: the exit join unions the body's stored face with the zero-iteration entry narrow — the member read passes, today DS2001.
- The mixed reassignment: `if m is none { m = 1 } else { m = 2 }` — both arms store `int`, the join reads `int`, `m + 1` passes, today DS2001 `none | int`.
- The dead test: `const b = x is io_err` after a narrower store refuses "always false" in value position (today silent); in condition position it stays the sound empty-arm refinement.
- The union-wide store keeps the annotation reading: `x = make()` stores the declared union, the member read still refuses (unchanged).
- The loop back edge stays sound: a pre-loop narrow store does not leak into the body past a bracket when the body re-stores the binder (today sound by the None reset, under the flip by the head demotion).

Migration spelled: `store_face` takes the stored value's face (poisoned, diverging, and non-contained answers keep the declared reset); `rewiden_loop_head` demotes the sticky entries alongside the overlay removals (the comptime copies' per-copy removals demote too); item G re-authors — a store of the annotation (`load_config`) keeps the original annotation-probe match, then a store of `parse_config` re-probes with `parse_error` plus the catchall over the stored face — and the fuzz parity seed mirror re-syncs byte-identically; the pins that asserted the declared-face reset on narrower stores move to positive narrow-face pins, the union-wide and back-edge soundness pins stay; the tutorial's refinement line and design-decisions B2 gain the ruling sentence. Suites: ds-check tests, the conformance gate, ds-cli's check corpus and parity mirrors.

## Landed face (machine-made, 2026-12-14, lane r18storeface, pending author review)

The narrow reading landed on lane/r18-storeface: `store_face` takes the stored value's face through `fold_face` (poisoned, diverging, and non-contained answers keep the declared reset), the loop-head rewiden demotes the whole-binding store roots' sticky faces for the body walk (the comptime copies' per-copy removals demote alongside, so iteration k never claims iteration k-1's store), item G re-authored (a store of the annotation via `load_config` keeps the annotation-probe match; a store of `parse_config` re-probes with `parse_error` plus the catchall over the stored face), the parity seed mirror re-synced byte-identically, the pins re-seated (`refinement_stores_keep_the_stored_face` replaces the reset pin; the mixed-shapes pin keeps the P0, disjoint-arms, and break faces; the new `store_keeps_the_stored_value_face` pins the if-store union, the second guard, the jump-free loop exit, the foreign-arm match refusal, the dead-test refusal in value position, and the back-edge demotion), and the tutorial's refinement line with design-decisions B2 gained the ruling sentence. Suites: ds-check 769/769, ds-cli 1076/1078 (the two repl SIGINT tests fail on the pristine base too — this host's signal environment), the fuzz parity mirrors green (the standalone cargo-fuzz workspace check needs the crates.io index and stays to CI), clippy -D warnings and fmt clean. Settled by the machine ruling above; awaits author review — an overturn re-lands the declared-face reading by reverting the landing commit and re-seating item G's original text.