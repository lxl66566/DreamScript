---
id: checkaudit2-member-clause-bound-evidence
description: A member clause records no bound evidence, so a bounded member call the lowering's evidence staging reads refuses there
status: open
priority: 2
type: task
tags: [audit, ds-check]
created_at: 2026-12-04T10:21:59.976595677Z
updated_at: 2026-12-04T10:21:59.976595677Z
---
`crates/ds-check/src/type_of/call/clause.rs` solves both spellings' clauses, but the site tail stays spelling-specific: a free call records `generic_call_bounds` (each declared bound's serving instance, failed bounds included with `None`) and gates the nursery failure payload on its callee name, while a member clause only asks `trait_satisfied`. The lowering's evidence staging reads `written_generic_call_bounds` at every call site, so a member fn declaring a bound would check clean and refuse there as "the checker recorded no bound answer at this site; report the construct"; the corpus declares clause bounds on free fns alone (`derives::render`), so nothing pins the member case. Ruling needed: the member site records the same bound answers (and a member named `cancel` gates the nursery payload) or the asymmetry is the contract; either way pin a call through a member clause carrying a bound.
