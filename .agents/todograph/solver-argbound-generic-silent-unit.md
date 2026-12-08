---
id: solver-argbound-generic-silent-unit
description: A member call binds trait-application generics from its arguments only on the Ambiguous path; elsewhere params check untyped and the result silently types unit
status: done
priority: 2
type: task
tags: [solver, audit]
assignee: lane-solver
created_at: 2026-12-06T05:23:05.506569134Z
updated_at: 2026-12-06T19:40:20.658129382Z
done_at: 2026-12-06T19:40:20.658129382Z
---
## Facts

- `refine_ambiguous` binds a trait's declared generics from the call's written parameter types, but `member_call` runs it only on the Ambiguous path (the `open` candidate rows). A Unique resolution — or an in-scope bound assumption — never binds the trait application's generics from the call's arguments: `trait_generic_bindings` answers nothing for a generic the receiver head does not mention, so every written parameter of the member solves to nothing (its argument types with no expectation) and the call's result falls back to `unit` (the `ret` `unwrap_or_else(self.unit)` in member.rs).

- Instance path, probe `probes/audit-solve/p1_item_overlap.ds`: `trait item[e] { fn head(self, w: e) -> e }`, `impl[e] item[e] for list[int]`. Both `xs.head(5)` and `xs.head("text")` check clean inside a `-> ()` fn — no argument containment at all — and both results silently carry type unit. `ds check` exits 0.

- Assumption path, probe `probes/audit-solve/p4_generic_body_trap.ds`: `trait enc[d] { fn val(self, w: d) -> d }`, `impl enc[string] for string`, `fn use[t: enc](x: t, w: t) -> t { x.val(w) }`, called `use("x", "y")`. The body's call types the same unit, the written return `t` binds to it, while the call site still solves `t := string` from its own arguments — the whole file checks clean (`ds check` exit 0) but `ds run` traps: `slot 2 holds a reference word where an i64 word is required`, backtrace at the `use` call. An int-only variant of the same shape runs by accidental layout agreement (int is an i64 word too), so only reference-word shapes expose the mis-plan.

- Exclusions this round: two generic heads both eating one receiver refuse honestly (DS2010 naming both instance heads, probe p2); the same-head different-face pair (`impl[e] enc[e] for int` beside `impl enc[jdoc] for int`) also refuses honestly at the call (probe p3) — coherence's face-split lexicon defers, never silently picks; the head-bound generic path resolves correctly (`impl[e] item[e] for list[e]` + `xs.head(0)` clean).

## Probes

- probes/audit-solve/p1_item_overlap.ds (instance path: unchecked args, silent unit)
- probes/audit-solve/p4_generic_body_trap.ds (assumption path: clean check, runtime word trap)

## Evidence

- Branch lane/audit-solve (worktree audit-solve), main tip c0a2fb28, binary built `cargo build -p ds-cli`; `ds check` / `ds run` transcripts as above.
- Root seam: crates/ds-check/src/type_of/call/select/member.rs — `refine_ambiguous` only under `open`; the ret unit fallback; `trait_generic_bindings` / `substituted_trait_args` dropping receiver-unbound generics.


- Probe lessons: exclusive probe names (a std-clashing name floods the ambient with DS2001), `while true {}` no longer diverges by itself (write `fn spin() -> never { spin() }`), param-carrying probes beat divergence helpers, `list[t]()` constructs while `list[int].of` does not exist.

## Landed (2026-12-07, lane-solver, machine)

- Fix shape: `member_call` (crates/ds-check/src/type_of/call/select/member.rs) marks the Unique/Covered and bound-assumption dispatch paths `arg_open`, and after the argument walk `bind_free_generics_from_arguments` matches the member's written parameter types against the walked argument types structurally (the `refine_ambiguous` binding), each name the receiver's substitution left free extending the active scope: the substitution's parameter types re-solve and re-record, the containment checks the walk could not run fire after (the `solved_then` pattern), and the result solves under the extended scope instead of the `unit` fallback. A name the receiver already bound never rebinds (the walk checked against it); the member-keyed cover rows keep their own substitutions; the Ambiguous/`open` path and its refusals are untouched.
- Pins (crates/ds-check/tests/trait_calls.rs): instance-path argument binding (`an_argument_bound_trait_generic_types_every_written_parameter`, params `cell[int], int` then `cell[int], word`, results int then word); receiver-bound containment refusal stays (`a_receiver_bound_generic_keeps_its_containment_refusal`, DS2001 naming both types); assumption-path body typing (`an_assumption_satisfied_body_binds_from_its_arguments`, the body call types `$t`, records its params, the caller solves `word`); head-bound substitution stays (`a_head_bound_generic_keeps_its_substitution`); two generic heads over one receiver keep DS2010 naming both heads (`two_generic_heads_over_one_receiver_refuse_at_the_call`); the face-split pair keeps DS2010 at the call (`a_face_split_pair_still_refuses_at_the_call`). The two fix pins fail on the stashed fix; the four exclusion pins hold in both states.
- Probes: `p1_item_overlap.ds` checks clean with both calls correctly typed (int / string, was silent unit); `p4_generic_body_trap.ds` runs clean printing `y!` (was the slot-2 reference-word/i64 trap); p2 and p3 keep their DS2010 refusals, exit 1.
- Lowering pins (crates/ds-lower/tests/free_generic_e2e.rs): `a_reference_word_through_an_argument_bound_body_answers` — the p4 shape end to end, fails pre-fix with the same face (`SlotTypeMismatch { slot: 2, expected: I64, actual: Ref }`), runs and drains post-fix. `an_argument_bound_body_dispatch_stages_its_evidence_per_site` seals the `(def, solved_args)` key residual: one planned body over the shapes' shared layout, both serving members planned under the member side's clause-segment key, each entering site's evidence word dispatching its own member.
- Residual kept open: the default-slot/evidence-row divergence (b) does not seal as a clean-run fixture — a trait with only a declared default body serves the body's dispatch but creates no instance row, so the call-site bound proof refuses honestly (DS2013 naming the site). Sealing it green would widen bound satisfaction to default bodies, a design change beyond this card.
- Verification: `cargo fmt --check` clean; `cargo clippy -p ds-check -p ds-lower --all-targets -- -D warnings` clean; `cargo nextest run -p ds-check -p ds-lower -j 4` 1744 passed (1 pre-existing skip); branch lane/solverarg.