---
id: checkaudit2-member-clause-bound-evidence
description: A member clause records no bound evidence, so a bounded member call the lowering's evidence staging reads refuses there
status: done
priority: 2
type: task
tags: [audit, ds-check]
created_at: 2026-12-04T10:21:59.976595677Z
updated_at: 2026-12-04T13:33:43.637740Z
done_at: 2026-12-04T13:33:43.637740Z
assignee: lane-checkbound
---
`crates/ds-check/src/type_of/call/clause.rs` solves both spellings' clauses, but the site tail stays spelling-specific: a free call records `generic_call_bounds` (each declared bound's serving instance, failed bounds included with `None`) and gates the nursery failure payload on its callee name, while a member clause only asks `trait_satisfied`. The lowering's evidence staging reads `written_generic_call_bounds` at every call site, so a member fn declaring a bound would check clean and refuse there as "the checker recorded no bound answer at this site; report the construct"; the corpus declares clause bounds on free fns alone (`derives::render`), so nothing pins the member case. Ruling needed: the member site records the same bound answers (and a member named `cancel` gates the nursery payload) or the asymmetry is the contract; either way pin a call through a member clause carrying a bound.

Landed the member site records the free call's bound row: `ClauseSite::Member` writes one `generic_call_bounds` entry per solved clause parameter (variable atom, trait, served instance or `None`, solved type), and the lowering's member evidence staging reads it through `member_evidence_words` — a clause parameter stages the free body's `free_evidence_words`, the impl head's or a trait reference's demand the dispatch record's `evidence_words`. The plan half landed beside it: `collect_demands` and `GenericMember.bounds` merge the member fn's own clause bounds with the impl head's, so the per-shape body demands the pair at all. Pins: `member_clause_e2e::a_member_clause_bound_stages_its_serving_instance` (two clause shapes, equal shapes shared, each site answering its own serving instance) and `a_trait_member_clause_bound_stages_its_serving_instance` (the static dispatch branch), `fn_return_inference::a_member_clause_records_its_bound_answers` (the checker row). Residual: a monomorphic impl's member with its own clause still refuses at the parameter word (only generic impls register per-shape member bodies; `generic_impl_refusals::a_monomorphic_impls_generic_member_refuses_at_the_parameter_word` pins it), and the member-named-`cancel` nursery payload gate remains the free call's alone.
