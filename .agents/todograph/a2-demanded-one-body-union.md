---
id: a2-demanded-one-body-union
description: A demanded ONE body of a generic impl member refuses union extraction over its head variable; lift needs a no-runtime-entry proof or runtime dispatch
status: open
priority: 3
type: task
deps: [a2-fold-zip-generic-caller]
tags: [M6, M, correctness, parked]
created_at: 2026-12-03T20:15:32.897122298Z
updated_at: 2026-12-03T20:15:41.231526001Z
---
Residue split from a2-fold-zip-generic-caller (2026-12-04). A generic trait impl member body that the runtime-evidence chain demands still lowers as its declaration-side ONE Raw-word body (member_one_body_named), and a union extraction over the head variable refuses there even when every entering site plans a per-shape instance: the demanded body's word kind is the caller's runtime fact and no entering shape pins it. The refusal is honest, blamed at the declaring body's own span (the user's text for a user-declared impl, never the stdlib); the pin is the_union_extraction_belt_refuses_blaming_the_user_site in crates/ds-lower/tests/generic_impl_refusals.rs. Lifting needs the demand graph to prove no runtime entry reaches the body, or a runtime dispatch representation; either is a ruling-sized design step, parked until a measured corpus program demands it.