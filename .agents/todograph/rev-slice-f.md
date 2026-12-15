---
id: rev-slice-f
description: "Slice F parked: generic and conditional impls plus defaulted fns crossing — re-scoped out of the 58-closure chain"
status: open
priority: 3
type: task
tags: [M7, linking, parked]
created_at: 2026-11-29T21:05:11.395554741Z
updated_at: 2026-12-13T22:28:40.944292542Z
---
Re-scoped out of the 58-closes-0.2.0 chain (lane-f report, 2026-11-30): ImplFact::member_facts refuses generic impls (crates/ds-check/src/import/impl_fact.rs:121) and conditional impls (:182); defaulted fns refuse at binding (crates/ds-check/src/resolve/package/link.rs:484). Generic impls need the H3.5 template machinery extended to impl-member bodies and interact with item 171's case-tag staging question; defaulted fns need the default to cross as a const fact or zero-arg template replay. Nothing in 172 or the release gates depends on them; the replay architecture (item 180) should settle before impl bodies ride it. Revisit after 171/173 adjudications and 180's consumer replay.

verified 2026-12-02 (lane-board): premise stands over the split tree — the refusals survive at crates/ds-check/src/import/impl_fact.rs:121 (generic) and :182 (conditional), the defaulted-parameter staging refusal at crates/ds-check/src/resolve/package/link.rs:484; import.rs is a 44-line facade now, so the card's old 799-801/846-851/848-861 citations were replaced with these.

## 2026-12-14 — machine triage (lane r18slicef, paper-only): verdict (a) — the card stays, re-scoped onto triggers

Premise re-verified at 2026-12-14 main: the generic-impl skip stands (crates/ds-check/src/import/impl_fact.rs:136), the conditional-instance drop stands in the heads walk (impl_fact.rs:194-201), the defaulted-parameter binding refusal stands (crates/ds-check/src/resolve/package/link.rs:661, the entry flag graph.rs:152), and the consumer dispatch refusal names the kept-back row (crates/ds-check/src/type_of/call/select/refusal.rs:115) — none of the three crossings lifted since the re-scope.

The card's revisit preconditions all fired: item 171 closed gate-never-fired 2026-12-03 (per-application instances stand, the case-tag interaction asks nothing), item 173 ruled and landed 2026-12-03 (the overwrite-contract family lowers in generic bodies, shrinking the unplanned-member class that kept impl members from planning), and item 180's consumer replay landed (the records bundle names an instance by trait, vocabulary name, and solved head set — exactly the vocabulary an impl-member row would ride). None carried the crossing itself, so a close-as-covered verdict is falsified.

Demand measured zero: no conformance/packages fixture (trait_dispatch, default_body, tuple_field, visibility_pair, replay_refusals, real_library) crosses a generic impl, a conditional impl, or a defaulted-parameter fn; @std ships zero generic impls and its generic fns ride template rows (171's artifact measurement). The adjacent default-body crossing (the default_body fixture's trait member bodies riding TypeFact.default_func, item 58's slice) is a different, already-landed shape — trait default bodies, not defaulted parameters. Intra-package all three shapes run (conformance/calls_surface.ds and inherent_impls.ds, conformance/transitive_dispatch.ds, ds-cli member_run_door.rs).

Pins gap recorded: the link.rs defaulted arm and the trait-impl walk's generic and conditional skips carry no test — only the inherent walk's pin (crates/ds-check/src/import/tests.rs, the_inherent_rows_key_over_the_owner_and_the_plan) holds generic and defaulted members refusing to cross; any landing here pins the three refusal texts first.

Reopens on: a corpus, package, or library program whose linked dispatch demands a generic or conditional impl row — the named mechanism is impl-member bodies riding item 180's template replay — or a defaulted-parameter fn demanded across a package boundary, the literal crossing as a const fact or a zero-arg replay row.
