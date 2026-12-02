---
id: rev-slice-f
description: "Slice F parked: generic and conditional impls plus defaulted fns crossing — re-scoped out of the 58-closure chain"
status: open
priority: 3
type: task
tags: [M7, linking, parked]
created_at: 2026-11-29T21:05:11.395554741Z
updated_at: 2026-12-02T14:01:00.000000000Z
---
Re-scoped out of the 58-closes-0.2.0 chain (lane-f report, 2026-11-30): ImplFact::member_facts refuses generic impls (crates/ds-check/src/import/impl_fact.rs:121) and conditional impls (:182); defaulted fns refuse at binding (crates/ds-check/src/resolve/package/link.rs:484). Generic impls need the H3.5 template machinery extended to impl-member bodies and interact with item 171's case-tag staging question; defaulted fns need the default to cross as a const fact or zero-arg template replay. Nothing in 172 or the release gates depends on them; the replay architecture (item 180) should settle before impl bodies ride it. Revisit after 171/173 adjudications and 180's consumer replay.

verified 2026-12-02 (lane-board): premise stands over the split tree — the refusals survive at crates/ds-check/src/import/impl_fact.rs:121 (generic) and :182 (conditional), the defaulted-parameter staging refusal at crates/ds-check/src/resolve/package/link.rs:484; import.rs is a 44-line facade now, so the card's old 799-801/846-851/848-861 citations were replaced with these.