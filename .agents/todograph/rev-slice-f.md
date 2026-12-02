---
id: rev-slice-f
description: "Slice F parked: generic and conditional impls plus defaulted fns crossing — re-scoped out of the 58-closure chain"
status: open
priority: 3
type: task
tags: [M7, linking, parked]
created_at: 2026-11-29T21:05:11.395554741Z
updated_at: 2026-12-01T22:56:14.525560706Z
---
Re-scoped out of the 58-closes-0.2.0 chain (lane-f report, 2026-11-30): ImplFact::member_facts refuses generic impls (import.rs:799-801) and conditional impls (846-851); defaulted fns refuse at binding (resolve/package.rs:848-861). Generic impls need the H3.5 template machinery extended to impl-member bodies and interact with item 171's case-tag staging question; defaulted fns need the default to cross as a const fact or zero-arg template replay. Nothing in 172 or the release gates depends on them; the replay architecture (item 180) should settle before impl bodies ride it. Revisit after 171/173 adjudications and 180's consumer replay.

verified 2026-12-02 (lane-audit): premise stands, pins drifted — the refusals survive the structure splits (ImplFact member facts at crates/ds-check/src/import/impl_fact.rs, the defaulted-parameter staging refusal at crates/ds-check/src/resolve/package/link.rs:485); import.rs is a 44-line facade now, so the card's 799-801/846-851/848-861 line pins are gone.