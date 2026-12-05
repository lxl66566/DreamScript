---
id: r5comptimeaudit-const-reads-local-const
description: A dep const whose initializer reads another top-level const refuses at the evaluation slice, though the checker accepts the shape
status: done
priority: 3
type: decision
tags: [ds-comptime, ds-lower]
created_at: 2026-12-05T14:49:11.207016127Z
updated_at: 2026-12-05T14:57:16.011Z
done_at: 2026-12-05T14:57:16.011Z
---
Fresh-eyes audit of the comptime layer (lane/r5-comptimeaudit).

`evaluate_consts` collects every exported `pub` const whose initializer is no plain literal (`collect_const_sites`, `crates/ds-comptime/src/lib.rs:492`), so a shape like `pub const b = 1` beside `pub const a = b + 1` is squarely inside the documented const-evaluation surface. The plan then builds one zero-parameter body per site, but the slice's value walk refuses the read of `b`: `path_value` refuses any top-level value that did not plan (`crates/ds-lower/src/func/path.rs:254-260`) and refuses a planned evaluation site's body as a callable word (`crates/ds-lower/src/func/path.rs:207-214`). A probe gives:

```
pub const b = 1
pub const a = b + 1
```

```
DS2043 an exported const's initializer does not lower inside the evaluation fence: a top-level
value is outside the M3 runtime contract (only functions and unit tags are lowerable at top
level); the checker accepted it, the uop set does not cover it yet
```

Two shapes need a ruling:
- a plain-literal const reference can embed its `ConstFact` in the slice, since `ds_check::ConstFact::of_expr` already reads it and `path_value`'s foreign-const arm (`embed_const_fact`) stages exactly that literal;
- a reference to a computed const (itself a site, or a computed foreign fact) is not a literal: it is either a call to the planned zero-parameter body (the same const then evaluates once per referring site, each under the step budget) or a memoized answer the evaluator hands the slice, and the choice is the recorded contract's.

Scope guard: the runtime tier refuses local top-level value reads generally, so only the comptime slice may widen here; a change outside `ComptimeRun::Slice` is a language-surface decision, not this card's.

Ruled 2026-12-05 (machine, non-human): the const path substitutes the solved value — never a zero-parameter body call, never a runtime read. `evaluate_consts` evaluates the exported const sites in dependency order (a topological order over which sites' initializers name another site, a cycle refusing with its own typed diagnostic naming the cycle) and stages each solved literal fact where the later site's initializer reads it, so the lowering's `path_value` answers that fact.

Landed 2026-12-05 (lane r6-constorder), the order's shape: `ConstSite` carries `reads` (the local consts its initializer names, collected by `const_reads` over the same pre-order expression walk and the same single-segment path resolution the slice's value walk reads), `const_dependency_levels` groups the sites by Kahn levels, and `evaluate_consts_with_heap_cap` seeds the fact table with every local plain literal's own `ConstFact::of_expr` fact, then lowers, installs, and runs one level per pass — a level's bodies read only facts the earlier passes solved, so no body ever reads an unanswered site. A level's fact feeds the next pass's table, and the returned map is the sites' facts from that one table. A ring answers `LinkedConstCycle` DS2062 naming it (`a -> b -> a`) from `const_cycle_refusal`; a source-shaped ring never reaches it, because the checker's own value-cycle walk (`const_ty`'s `visiting` set, which types every read) refuses DS2002 first — the evaluator's refusal is the order's invariant, pinned at the ordering seam.

The kept boundary: a comptime function's or an admitted helper's body is lowered in every pass, so a read of a site a later level answers refuses at the first pass — the read substitutes only what is already in the table, and a body outside the const initializers never re-lowers per level. That is narrower than the const initializers' own reads and no wider than the shape was before (a const read inside a comptime body always refused).

The exact change at `path_value`: `ComptimeRun::Slice` now carries the evaluation's fact table, and the `Res::Def` arm's const tier consults it first — a hit embeds the fact through `embed_const_fact`, exactly the words and RC treatment the consumer's linked-const read and the user's own literal take. Both former refusals stay: a planned const body still refuses as a callable word (the `const_defs` guard, now only reachable for a site of the same level, i.e. a ring), and a top-level value with no fact still refuses "a top-level value" — which is what a private computed local const read from an exported initializer answers, and what every runtime-tier read (`ComptimeRun::Runtime`) still answers, since the fact is a compile-time substitution.

Pins: `an_exported_const_reads_a_neighbouring_const` (the card's probe, `a` answers 2), `a_three_deep_const_read_chain_answers` (`c = 2`, `b = c * 3`, `a = b + 1` answer 6 and 7), `a_const_read_ring_refuses_at_the_check` (DS2002 names the ring of a source shape), `the_const_read_order_levels_and_refuses_rings` (the unit pin of the level grouping and the DS2062 refusal), `a_const_read_of_an_unevaluated_top_level_value_refuses` (the private computed const read keeps DS2043's top-level line) in `crates/ds-comptime`; `a_slice_const_read_substitutes_the_staged_fact` (the slice lowers and its body answers the staged literal) and `the_runtime_tier_refuses_a_top_level_value_read` (the runtime position keeps DS4009's top-level refusal) in `crates/ds-lower/tests/const_reads_slice.rs`; `a_library_const_reads_its_neighbouring_const` (a path dep's probe crosses as facts and the root prints `1 2`) in `crates/ds-cli/tests/library_provision.rs`.
