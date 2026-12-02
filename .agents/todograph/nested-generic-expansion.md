---
id: nested-generic-expansion
description: A generic callee entered from inside a walked generic body never re-queues for expansion, so it checks clean and refuses at lowering
status: done
priority: 2
type: task
tags: [M6, correctness, review]
assignee: lane-nested
created_at: 2026-12-01T14:30:10.933266314Z
updated_at: 2026-12-01T21:16:16.859601389Z
done_at: 2026-12-01T21:16:16.859601389Z
---
Finding 2 of the 2026-12-01 round review (lane X), medium, pre-existing (inherited by the member pass, not introduced by it). Invariant (`crates/ds-check/src/type_of/mod.rs`): the expansion worklist takes the nested sites each walk re-records, so instances compose. Contradiction: a generic body calling another generic fn whose own body holds a `for comptime f in fields(u)` loop checks clean and refuses at lowering (`the checker expanded no per-instance fields for this instance` at the nested loop).

Probes: two free fns (`fn wrap[u](...)` called twice from `fn outer[v](...)`) and the member spelling (`member_nested.ds`: a generic impl member calling `wrap(self.item)`) fail identically, while `member_walk.ds`/`member_shapes.ds`/`member_two_generics.ds`/`inherent_clause.ds`/`nested_mono.ds` are correct, so the member seeding and producer-consumer key parity hold. `nested_probe2.ds` isolates the checker cause: `wrap` entered only inside `outer`'s body reports no expansion refusal while the same `wrap` called from `main` reports it once — the nested site's substituted arguments never re-queue.

Next slice: `crates/ds-check/src/type_of/record.rs record_generic_call` plus `expand_comptime_instances`' fresh-site diff — read the instance-scope rows the walk writes rather than the once-check's variable row; pinned by the two-fn fixture above lowering after the fix.
Landed 2026-12-02 (lane-nested): the worklist now also walks transit bodies — a loop-free generic caller reaching a per-instance loop through a recorded site (reverse reachability over the site table, `transit_walk_bodies` in type_of/mod.rs) — so its walk under the entering shape re-records the nested site with the substituted arguments and the fresh-site diff queues the real expansion. The two-fn fixture (wrap[u] twice from outer[v], two shapes) lowers and runs 4/6, the member spelling (member_nested.ds) answers 202/303, and wrap entered from main still reports its nested-loop error once. Ambient dsmod reseated for the identity rekey (payload unchanged); pins in comptime_field_seam.rs and member_run_door.rs. Residual: a chain whose only link is a member dispatch inside a not-yet-walked body stays outside the transit set until that body walks (member sites seed only concrete shapes), so member-to-member nesting through a loop-free member still refuses.