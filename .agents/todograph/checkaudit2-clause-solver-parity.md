---
id: checkaudit2-clause-solver-parity
description: The generic-clause solver is two copies (free call and member call) that diverged on the argument expectation and the mut-window gate
status: done
priority: 2
type: task
tags: [audit, ds-check, design]
created_at: 2026-12-04T09:28:45.141361342Z
updated_at: 2026-12-04T10:22:01.381139847Z
done_at: 2026-12-04T10:22:01.365567315Z
---
`crates/ds-check/src/type_of/call/def.rs` (`call_def`) and `type_of/call/select/member.rs` (`member_call_generics`) hold two copies of the generic-clause solver: variable minting, pass-one structural binding, pass-two fn-typed lambda binding, the routed-return settling, the inference record, and the unbound-variable refusal. They have already diverged once: `call_def` threads the expectations the earlier arguments solved into `self.expr` (`pre_expected`, so a nested generic-enum construction reads its application) and gates `mut`-window arguments, while the member copy did neither until the checkaudit2 round mirrored both. Every later change to one copy must be mirrored by hand, and a miss is a spelling-dependent acceptance/refusal (`wrap(1, some(2))` clean against `c.wrap(1, some(2))` refused DS2002). Proposed slice: one clause solver parameterised by the receiver skip taking the staged slots, so `call_def` and `member_call_generics` differ only in how the slots are staged (the fed receiver versus the dot-call's `skip`), with the existing free/member parity pins (`enum_cases::a_nested_construction_reads_the_members_solved_clause`, `mut_window_gates::a_members_mut_argument_gates_like_a_free_calls`) as the regression gate.

Landed as `fef499e4`: `crates/ds-check/src/type_of/call/clause.rs::solve_clause` is the one clause solver, `ClauseSite` names the site's record, and `call_def`/`member_call` differ only in the staging (`fed` slot zero versus `skip`). The member clause's missing bound-evidence row and nursery payload gate are split out to `checkaudit2-member-clause-bound-evidence`.
