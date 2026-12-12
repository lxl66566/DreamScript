---
id: check-fnbound-super-member-ds2013
description: A generic fn's bound calling a supertrait's member refuses DS2013 at the fn declaration; wants the bound activation push and the evidence-bounds seam
status: done
priority: 2
type: task
tags: [audit, ds-check]
assignee: lane-fnbound
created_at: 2026-12-09T21:48:28.534278227Z
updated_at: 2026-12-09T22:21:32.370082928Z
done_at: 2026-12-09T22:21:32.370082928Z
---
The generic-fn-bound face of the supertrait composition: `fn f[T: rich](x: T) -> string { x.sh() }` refuses DS2013 at the fn declaration even when `T: rich` and `rich: show2` transitively license `show2` over `T`. Probe `probes/lane-superfix/p1_fnbound_super_refuses.ds` records the refusal (machine-made, 2026-12-10).

The supertrait default-body round (check-supertrait-default-body-ds2013, design B, landed 2026-12-10) deliberately left this face out: its check-side site is the fn bound activation (`push_bound_evidence`), not the trait walk the round widened, and its run half needs the evidence seam at the entering site — a supers-aware `evidence_bounds` deriving the super rows from the declared conditions plus the bound's own assumptions, then reusing the landed `default_pair_chain` super route (`super_evidence_step`) for the hop.

Scope IN: transitive supers through fn bounds, the entering site's staged words, parity with the checker's bound activation proof. Scope OUT: no solver change (`trait_holds`/`covering_assumption` stay verbatim per the 2026-11-30 ruling), no DS2044 widening.
Landed (lane-fnbound, 2026-12-10, commit b56f90db in lane/fnbound, not yet on main):
- 2026-12-10 — the check half: the fn bound activation (push_bound_evidence) assumes each transitive supertrait beside the written one (decls::super_ids_of, the trait walk's own push), so the declaration solves and no `$T#…` spelling renders; the per-instance expansion walk's own-trait push (flow.rs instance_member_body) carries the same set so its re-check proves what the declaration walk proved. The run half: a clause site's GenericCallBounds rows gain the super rows beside each written arm (non-diagnosing derivation — the arm's gate spoke for the set), the trait-dispatch record's evidence_bounds derives the super rows over the entering instance's substitution with the kept conditions carried as assumptions (super_evidence_step's settle-shaped query), inherent_evidence mirrors it over its substituted conditions, the one-word demand gate scans arms+supers keeping parity with the demand walk, and the lowerer's bounds mirrors (fn_bounds, clause_bounds, collect_bounds over impl/inherent head conditions) carry the supers so the demand walk collects the (variable, super-member) pairs and the frames stage what the VM's dispatch reads. Solver untouched (trait_holds/covering_assumption verbatim), no fact-row/record-shape/ABI change, ds-vm untouched, DS2044 gate verbatim.
- Acceptance (linux x86_64, worktree): p1_fnbound_super_refuses.ds check-clean and runs six legs — `bound is 3`/`direct is 3` (answer-identical to the concrete counterpart), `voiced is 4`/`richly is 4` (the default-body hop through the bound over the landed super route), `chain is 9` (transitive two-hop through the bound), `wrap is 5` (generic frame propagating the demand through Frame rows/slots); the wide-bound entry through a super demand still refuses at the call span (DS2001, the widened gate) while a non-demanding body accepts the wide type. Design-B legs green: c4bb `5 richly is 5`, p2 `top is 7`, p3 `mixed is 5/own`, c3b `5 yes`, link-super-hop `rich:5` cold+warm over a private DS_CACHE. Full nextest ds-check/ds-lower/ds-vm/ds-cli: 3628/3628 pass incl. the parity mirror (carded_gaps_stay_carded green), clippy -D warnings clean on the four packages, cargo fmt clean.
