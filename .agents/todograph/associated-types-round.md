---
id: associated-types-round
description: "Associated types stay refused: per-impl type members are machinery the fact format carries not; a full round of its own (local ruling first)"
status: open
priority: 3
type: task
tags: [M7, sequenced]
created_at: 2026-12-01T03:06:57.567348947Z
updated_at: 2026-12-02T14:01:00.000000000Z
---
Re-homed from card 58 when it closed over its landed slices (rev-slice-a through -e plus -g). Slice b (175d7c41) adjudicated the supertrait half and left associated types explicitly refused at both doors: the consumer import keeps the DS4021 selection refusal and the local trait declaration carries no per-impl type member today. The residual needs its own local ruling (what an associated type means over the instance/evidence machinery) before any crossing leg; pinned today by a_linked_traits_supertrait_and_associated_type_keep_their_selection_refusal's second leg.
verified 2026-12-02 (lane-board): premise stands — the associated-type refusal lives at crates/ds-check/src/import/type_fact.rs:456 (member machinery of its own, the doc at :106), and the selection-refusal pin is `a_linked_traits_associated_type_keeps_its_selection_refusal` at crates/ds-cli/tests/package.rs:3579 (the card's former name and location moved in the structure splits).