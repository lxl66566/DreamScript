---
id: bound-dispatch-multiword-plan
description: A trait-bounded generic body stages the bound element as a single word, so generic algorithms cannot dispatch on a struct through a bound
status: done
priority: 1
type: task
tags: [M6, belt, generic, perf]
assignee: lane-beltimpl
created_at: 2026-12-10T20:32:37.294273457Z
updated_at: 2026-12-10T22:25:59.198250599Z
done_at: 2026-12-10T22:25:59.198250599Z
---
## Current state
Review finding #5 (docs/reviews/2026-12-11-language-and-dx-review.md section 5.3, wall 2): `fn render_all[t: show](xs: list[t]) -> string { ... v.show() ... }` over a record refuses `the generic body stages the bound element as a single word; point spans more than one word`. Basic generic identity/container fns over structs work; generic algorithms dispatching on a bound type variable do not. The single-word staging is the belt; related machinery: a2-demanded-one-body-union (demanded ONE bodies of generic impl members), 145-3/145-5 (per-instance copies and dispatch keys).

## Next slice
Investigation round first, no landing: map how a bound-typed element is staged at the dispatch site (the single-word assumption's exact seat), lay out candidate designs for multi-word bound staging (payload-pair staging, boxed element, per-bound shim rows) with their invariants (claims, deinit hooks, instance keys, dsi encoding), recommend one route and the smallest slice (list[struct] + show/ord), name the re-verify plan (render_all + sort_by over records). Record the route choice on this card as a machine-made ruling pending author review.

## Design investigation (2026-12-11, lane-belt; machine-made route choice pending author review)

### The single-word seat, end to end

The user-facing refusal is the checker's, not the lowerer's. `wide_free_call_gate` (crates/ds-check/src/type_of/call/select/dispatch.rs:199, entered from call/clause.rs:210) refuses the entering call when the body demands the bound (`expr_demands_bound` scans for a member call whose receiver's checked type is the bare variable, plus interpolation holes) and the substitution certainly spans more than one word (`spans_one_word`, select/width.rs, tier-for-tier mirror of the lowerer's shape walk). The member face seats the same gate at `wide_dispatch_gate`/`wide_demands` (dispatch.rs:22,168; entered from method.rs:307, route.rs:135, expr.rs:637). Probes confirm: `render_all[t: shows]` over a two-field record answers DS2001 with exactly the review's wording, blamed at the call site.

The lowerer twins it with `guard_one_word_instantiation` (crates/ds-lower/src/func/calls/result.rs:190), fired at every evidence staging site (evidence.rs 589/667/709/838/863/1041/1148/1302, stage.rs 1215/1653, result.rs 572) and, decisively, inside `chain_for` (evidence.rs:~553) — where the comment already names the lift: "A per-shape instance serving instead claims the answered type's whole span as its receiver ... so the wider shape rides it and only the ONE body keeps the guard."

The representation root: a type variable's value is one Raw word (`atom_field_span`, crates/ds-lower/src/shape.rs:~1560, `is_var_atom` arm returning `[SlotType::Raw]`). The ONE body's binders, stride-1 element iteration, and every nested dispatch's staging carry that one word. At runtime the bound call rides `TraitDispatch::Runtime` (evidence.rs:143-172, decided off `written_val` — the WRITTEN type, deliberately not the lens), stages `Callee::Evidence(slot)` (stage.rs:509), and the VM's `evidence_chain_dispatch` (crates/ds-vm/src/vm/value.rs:184) enters `chain.func` — the ONE body — with the receiver as the single already-staged word plus the chain's tail evidence words.

### Why identity/container fns over structs work while bound dispatch refuses

A demand gate: a bound is demanded exactly where the body dispatches over the variable. A body that never reads the variable as a dispatch receiver (identity, list_push/map_set element staging, container walks) has `demanded` empty — no gate fires, and the concrete entering site plans a per-instance copy (`enter_site`, instance.rs:~218: concrete args mint `plan.instance`, variable args the ONE body). The copy lowers under the lens with concrete types, so element spans stage at their whole width (the list_push element guard, stage.rs:~580). The per-instance machinery (145-2/3/4/5) is why the working side works.

The bound dispatch inside a copy still refuses, for two stacked reasons the probes separate:

1. Width (the DS2001 gate): demanded + certainly-wide refuses at check, before any instance machinery runs.
2. Word-kind/layout (probe p6): a single-WORD struct (one Ref field) passes the width gate and still refuses DS4009 "this value's representation" at the body's `v.show()` — `word_addrs` (place.rs:~160) has a `(Union[Tag], Word(classified))` arm but no Struct-over-Word arm, so a variable-typed binder's one-word place cannot be read at a struct's layout even when the span fits. The one-Tag-word union tier passes (probe p4: payload-free enum through the same body runs green) exactly because that arm landed. So "spans one word" is necessary but not sufficient; the belt is word-width at the checker and word-kind/layout at the lowerer.

The Runtime seat is the deeper cause: even inside a per-instance copy, the internal `v.show()` records no checker dispatch (an assumption-satisfied site records nothing — dispatch.rs:~516), so the copy dispatches through the frame's evidence slot into the ONE body of the serving show impl, whose receiver claims one Raw word. The instance-scope records the checker's expansion writes survive only under `for comptime` copy paths (`copy_record` early-outs on an empty path, facts.rs:51; `instance_fn_body` sends body-wide records to scratch, flow.rs:477), so no top-level instance fact exists for the lowerer to re-seat from.

### The landed cousins

- 145-5 member copies: `member_instance` plans per-shape bodies keyed `(impl_site, member, recv, clause)` whose receivers claim the substituted type's whole span (`decl_param_words` reads instance params' word spans, result.rs:~226); `member_dispatch_target` (member.rs:868) picks them at concrete receivers, the ONE body at variable receivers. Claims/deinit at the call ride the Static seat's discipline and are pinned e2e (member_run_door 5/5).
- Card 134's sort/max-min pair (sort.rs): the site resolves the ord instance (checker bound record; a Frame answer re-resolves through the lens via `seam_instance_or_refuse` — "the shared body bakes its own comparator"), mints the instance's monomorphic compare body as a callable Fn word (`compare_callable`), and stages the operands' WHOLE lensed spans beside it (sort stages the list Ref only; element width rides the heap stride). Probe p2 (sort over records) and p3 (max over records) both run green today. Limits: the callable must be monomorphic — a generic compare member or one carrying evidence demands refuses (sort.rs:~470). This is per-instance specialization of the bound call, charter-legal ("只特化已唯一的派发"), already the native seam's shape.

### Candidates

(a) Payload-pair/shape-descriptor staging through the bound call — widen the Runtime receiver contract to (tag word, payload span) with the ONE body reading layout through a runtime descriptor. Invariants: per-substitution payload width is per-instantiation framing, explicitly the JIT tier's and never the interpreter's (result.rs:190's own wording); claims need a runtime deinit table (the ONE body must fire hooks it cannot name statically); the descriptor table crosses the dsi bundle (format change); tier-2 inherits the indirection. Cost: every generic body pays an indirection forever. Effort: ruling-sized — this is the runtime-reflection seam shape.rs:1226 names, the a2 card's long-term union route. Rejected for this card.

(b) Boxing the element at the bound call — the entering site boxes wide elements, the ONE body unboxes per access. Rejected outright: implicit boxing violates the charter's no-hidden-boxing performance contract; reboxing is named rejected in the guard's own text; claim ownership across the box boundary duplicates the memory-arc contract for no design gain. Small effort, wrong direction.

(c) Per-instance static re-seating of the bound dispatch at concrete seats — the sort precedent generalized from native seams to member calls, and a2's designated B2 landed one tier down. At a Runtime seat (evidence.rs:143) inside a per-instance copy: lens-substitute the written receiver; if concrete, resolve the serving instance (`instance_solve::resolve` — the exact call `seam_instance_or_refuse` makes), pick the serving body via `member_dispatch_target` under the lensed recv, and lower a direct Static call staging the receiver at its whole lensed span with the serving body's own evidence pairs staged through the existing `member_evidence_words`/`EvidenceSite` path. Invariants: claims ride the Static seat wholesale (move spends, borrows mark, hooks fire at the callee's exit — the landed per-shape-instance discipline); instance keys unchanged (member_target's existing key, 145-3's transitive ride applies); no dsi change (linked generic free fns replay with the consumer's own instance tables answering the resolve, the same seam sort rides under Frame answers); no new uop, plain CALL/CALLG, tier-2 CALLG arms already covered (word1-calls); ONE bodies lower with an empty lens so the re-seat arm cannot fire there — the belt narrows to genuinely variable seats and keeps today's wording. Known costs: the uniform-evidence-word principle breaks per-site (a2 names this for B2) — entering sites' staged chain words for pairs every concrete seat re-seats become dead (sound, wasteful; a later per-instance pair-computation refinement can drop them); staged-count bounds keep the ONE body's widest-pair reservation (runtime_riders) unchanged. Also required: the checker gate stands down where the substitution is concrete (defer to the lowerer's voice — the gate's stated philosophy for undecided tiers), and the place seam gains the Struct-over-Word read for re-seated receivers (or the re-seat stages from a span-classified place). Effort: medium, one slice each in ds-check (gate stand-down) and ds-lower (re-seat arm + place arm), no format work.

### Route + smallest slice (machine-made, pending author review)

Route (c). Slice 1: `list[struct]` + `show` — gate stand-down for concrete substitutions; re-seat arm at the Runtime seat; place arm for the struct-layout read. Green gate: render_all over two-field records e2e (probe p1 flips), p4 (one-word union) and p6 (one-word struct) green, and every ONE-body seat pin (a variable-naming entering site) refusing with today's wording. Slice 2: the `ord` face — pin sort/sort_by/max/min over records (p2/p3) as regression guards so the gate stand-down does not disturb the native seam; a user generic calling `compare` over records joins slice 1's arm for free. Slice 3 (record-only): fold/zip shape — probe p5 shows the same gate; after the lift the residual is the `t | none` union extraction inside the copy, which is exactly a2-demanded-one-body-union's B2 shape over a free body; whatever answers lands as a2's evidence, not here.

### Re-verify plan

render_all over records (p1, /tmp/belt-lane/); sort_by over records (p2, must stay green); fold/zip case (p5, expected a2 residue); one-word struct control (p6, the place pin); one-word union (p4, stays green); render_all entered from inside another generic over a bare variable (new pin, the ONE-body belt keeps its wording and its DS4009 twin at chain_for).

### Interaction with a2-demanded-one-body-union

This card's route is a2's designated B2 applied to free generic bodies; landing slice 1 gives the re-seating template (gate stand-down + lens resolve + whole-span staging) a2's own lift reuses. The ordering note there (the multi-word member-keyed tier after the lift) picks this up as its precedent. a2's demanded-ONE residue itself stays parked: its refusal seats are generic impl member bodies entered by runtime evidence from variable-naming sites, which this card's arm deliberately cannot serve (empty lens). The cards stay separate; the fold/zip re-verify is the shared boundary and reports to a2.

## Ruling adoption (2026-12-11, machine-made by the manager lane)
Route (c) per-instance static re-seating is adopted for implementation; slice 1 (list[struct] + show, ord pins, fold/zip recorded-only) starts on lane r12-beltimpl. The variable-naming entering-site refusal pin is required. The fold/zip residual reports to a2-demanded-one-body-union, out of this slice.

## Slice 1 landing (2026-12-11, machine-made by lane-beltimpl; branch lane/r12-beltimpl, commits cf7a57c5 / 542fe150 / b7f2f3ce)

The full slice landed: gate stand-down (wide_free_call_gate, wide_demands; the keyed-union member gate keeps its seat), the re-seat arm at the Runtime seat (lens resolve through instance_solve, member_dispatch_target serving, member evidence words staged at the site, Frame-answer refusal), the Struct-over-Word place arm, and the pins. Green: ds-check+ds-lower 1813/1813; beltimpl_reseat_e2e 4/4 (render_all+sort+max over records, one-word struct place, one-word union route, keyed-union floor); the entering-site refusal pins hold at the lowerer's voice. ds-cli+ds-vm 1802/1822: all 20 failures pre-existing at base dd416072 — 17 doc_body char-boundary panics proven at base, and the 3 serve-equivalence unit tests proven at base by stash (they fail even earlier there: serve() refuses SourceDrift; this slice's regenerated artifacts fix the serve tier, the byte-equality tier stays broken above it).

Deviations from the card's slice-1 wording, all machine-made:
- The checker's CoveredMembers arm keeps its refusal: standing it down moved cover_wide's refusal to a wrong-seam runtime DS4009. The keyed chain stages the receiver as its one word — the member-keyed tier's own floor, no per-instance re-seat serves it.
- The dead staged chain words are EvidenceSrc::Dead sentinels at entering sites of instance targets, extended to the Static/Inherent dispatch arms so member faces (derived container show, tell over records) re-seat too.
- Soundness fix the investigation missed: a re-seated dispatch bakes type-directed decisions, so instance bodies carrying demand pairs key by substitution atoms (reseat_key, ShapeKey::DispatchAtoms) in both plan.instance and member_instance. The shape key alone shared one body across distinct same-shaped substitutions (box2[ca].show() answered box[ia]'s body).
- A re-seated seat into a generic serving body whose Frame bound no instance serves refuses at the lowerer: the copy's pair words staged dead, so the runtime slot would read the sentinel.
- p5 (fold/zip over records) went green instead of residual: the `t | none` extraction re-seats through the same arm. a2's residue is narrower than predicted — the ambient container face over generic-serving members (list[(int,string)] refuses DS4009 at the re-seat; discovery never anticipates assumption seats), still a2 slice-2 territory.