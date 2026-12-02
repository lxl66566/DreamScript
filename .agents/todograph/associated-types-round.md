---
id: associated-types-round
description: "Associated types stay refused: per-impl type members are machinery the fact format carries not; a full round of its own (local ruling first)"
status: open
priority: 3
type: task
tags: [M7, sequenced]
created_at: 2026-12-01T03:06:57.567348947Z
updated_at: 2026-12-01T22:56:05.600296154Z
---
Re-homed from card 58 when it closed over its landed slices (rev-slice-a through -e plus -g). Slice b (175d7c41) adjudicated the supertrait half and left associated types explicitly refused at both doors: the consumer import keeps the DS4021 selection refusal and the local trait declaration carries no per-impl type member today. The residual needs its own local ruling (what an associated type means over the instance/evidence machinery) before any crossing leg; pinned today by a_linked_traits_supertrait_and_associated_type_keep_their_selection_refusal's second leg.
verified 2026-12-02 (lane-audit): premise stands, pin drifted — the associated-type refusal lives at crates/ds-check/src/import/type_fact.rs:456 (member machinery of its own) with the selection-refusal pin's doc at :106; the card's named test moved there in the structure splits.