---
id: solver-argbound-generic-silent-unit
description: A member call binds trait-application generics from its arguments only on the Ambiguous path; elsewhere params check untyped and the result silently types unit
status: in_progress
priority: 2
type: task
tags: [solver, audit]
assignee: lane-solver
created_at: 2026-12-06T05:23:05.506569134Z
updated_at: 2026-12-06T19:11:00.711117568Z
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


Audit residuals for the fix round (from the lane summary, 2026-12-06): after the member.rs fix lands, retest the free-generic fn instance key `(def, solved_args)` (plan/table.rs instance_target) for per-site evidence words — the member side keys with the clause segment and the two must stay distinguishable; the unread pin faces (ds-check solve_refusals.rs, method_selections.rs, linearity.rs, trait_calls.rs past line 1400, ds-lower dispatch_e2e.rs, derive_show_cover_e2e.rs) get their pass in the fix round; the structural exclusion of the default-slot/evidence-row divergence (b) needs one explicit fixture if it is to be sealed empirically. Probe lessons: exclusive probe names (a std-clashing name floods the ambient with DS2001), `while true {}` no longer diverges by itself (write `fn spin() -> never { spin() }`), param-carrying probes beat divergence helpers, `list[t]()` constructs while `list[int].of` does not exist.