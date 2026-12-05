---
id: a2-demanded-one-body-union
description: A demanded ONE body of a generic impl member refuses union extraction over its head variable; lift needs a no-runtime-entry proof or runtime dispatch
status: open
priority: 3
type: task
deps: [a2-fold-zip-generic-caller]
tags: [M6, M, correctness, parked]
created_at: 2026-12-03T20:15:32.897122298Z
updated_at: 2026-12-05T06:27:02.085174247Z
---
Residue split from a2-fold-zip-generic-caller (2026-12-04). A generic trait impl member body that the runtime-evidence chain demands still lowers as its declaration-side ONE Raw-word body (member_one_body_named), and a union extraction over the head variable refuses there even when every entering site plans a per-shape instance: the demanded body's word kind is the caller's runtime fact and no entering shape pins it. The refusal is honest, blamed at the declaring body's own span (the user's text for a user-declared impl, never the stdlib); the pin is the_union_extraction_belt_refuses_blaming_the_user_site in crates/ds-lower/tests/generic_impl_refusals.rs. Lifting needs the demand graph to prove no runtime entry reaches the body, or a runtime dispatch representation; either is a ruling-sized design step, parked until a measured corpus program demands it.

Measured demand (2026-12-05, lane-r1-contshow): the container show face (card showaudit-container-show) is the first measured caller — a derived record's list/map part or a direct `.show()` over `map[string, (int, int)]` refuses DS4009 exactly here, the substituted tuple/record element spanning two words inside the evidence-dispatched ONE body; the face lands over the single-word envelope and this card records the belt as its envelope boundary (card union-show-covered-dispatch carries the optional tier one level under it).

Measured demand (2026-12-05, lane-r1-ushow): the recursive-enum derived show joins the belt's measured callers — a derived `show` over `list[shape]` (the head's set a union of case atoms) checks clean through the covered bound proof (card union-show-covered-dispatch's landed slice) and refuses DS4009 exactly here at the substituted union element; even a payload-free enum's one-word union (`list[flag]`, tag word only) refuses at the value-representation seam (`this value's representation`, the checked type and runtime representation disagree), so the belt is every union element through a generic container body, one-word tags included. Pinned in crates/ds-lower/tests/derive_show_cover_e2e.rs (recursive_derive_checks_clean_and_refuses_at_the_element_belt).

Ordering note (2026-12-05, machine, lane-r1-mkdispatch): the belt lift precedes the multi-word union member-keyed tier — the runtime member-keyed dispatch landed at the one-Tag-word tier only (union span one Tag word, every covered member payload-free), because `guard_one_word_instantiation` is the exact soundness floor there; a multi-word union element (`list[int | none]` spans [Tag, I64]) keeps refusing at this card's belt until the one-body union lift gives the demanded body a representation that dispatch can ride.