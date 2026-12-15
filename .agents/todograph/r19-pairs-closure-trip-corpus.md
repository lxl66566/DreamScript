---
id: r19-pairs-closure-trip-corpus
description: "The page-to-page closure-staging corpus the r19pairs audit distilled for the regfix ruling: the shape matrix and the both-sides-compiled discriminator"
status: done
priority: 2
type: task
tags: [audit, jit, tier2]
assignee: ""
created_at: 2026-12-14T23:13:27.96555232Z
updated_at: 2026-12-14T23:15:29.668346488Z
done_at: 2026-12-14T23:15:29.668346488Z
---
# Current state
The page-to-page closure-staging corpus the r19pairs audit distilled from the assembly gate's regression: a compiled caller page staging a capturing closure word into a Fn-kind parameter of a compiled callee page mis-stages the word, the callee's CALLS trip resolves garbage, and the run traps. The face predates the round (it traps at ea961be3f); the fail-side crossing (2661c51ed) only fired it in the corpus program by admitting by_minute/map#update's pages. This card hands the regfix ruling its acceptance corpus and the both-sides-compiled discriminator.

# Next slice
The regfix lane: fix the page-to-page staged closure word (or the trip's closure-Ref decode) — not the arity check — and drive every shape below byte-identical on both tiers before closing.

# The shape matrix (probes run 2026-12-15, machine-made, lane r19pairs)
- TRAP: pc.ds — compiled caller + compiled callee, capturing lambda, 2-word struct arg: `callee expects 1 argument(s), 2 staged`. Also traps at ea961be3f.
- TRAP: pb.ds — compiled pair, capturing lambda at param 1, int arg: the garbage resolution drives show#float#show through the hosted seam and traps `argument 0 is an i64 word, the callee's layout requires a float word`.
- TRAP: pc5.ds — the closure at param 0: same arity trap (position-independent).
- TRAP: min5/min6 — the corpus program's own shape (map member + Fn param + capturing lambda): min6's variant traps as `slot 2 holds an i64 word where a reference word is required` at show#string#show reached through the hosted seam — the symptom diversity the fix's acceptance must cover.
- PASS: pd.ds/pe.ds — non-capturing lambdas (scalar mints) through the same compiled pair, int and struct args alike: the 62499a2b pin's own path.
- PASS: pc2.ds (interpreted caller), pc3.ds (interpreted callee), pc4.ds (interpreted caller + compiled callee) — the corruption needs both sides compiled; the plain-call seam and the entry seam stage the closure word correctly.

# Probe sources
pc.ds: `struct pr { a: int, b: int }` / `fn apply3(name: string, f: fn(pr) -> int) -> int { f(pr { a: 1, b: 2 }) }` / `fn main() { var base = 10; println("${apply3("abc", (p: pr) => p.a + p.b + base)}") }` (semicolons elided in real source).
pb.ds: the same shape over `apply2(name: string, f: fn(int) -> int) { f(name.len()) }` with the lambda capturing `base`.
pd/pe: the same shapes with non-capturing lambdas.
pc2/pc3/pc4: the one-side-interpreted twins (`const gate = -(0.0)` parks a function interpreted; pc2 gate in main, pc3 gate in apply3, pc4 gate in main with the callee compiled).
min5/min6: `map[string, st]` update over a for-in loop with the lambda capturing the loop-local flag; min6 the int-value variant.

Closed 2026-12-15 (coordinator): the shape this card distilled is exactly the regfix landing's covered face — lane r19regfix (08f39ea12, merged) gates the CALLS callee and every Fn-kind staged word on a LoadFunc mint (Refused::SlotKind otherwise), its pin the_staged_closure_word_keeps_the_instance_interpreted_and_answers_identically drives the captured-lambda-into-map-update minimal program, and the conformance gate answers 72/72 green with it. AE's bisection ran on the pre-regfix tree, so its "deliver to regfix" framing resolves as already delivered; the card's shape matrix stays on the r19-pairs-round record for any future page-to-page closure face.
