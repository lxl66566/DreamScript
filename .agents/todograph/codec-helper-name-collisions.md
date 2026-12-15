---
id: codec-helper-name-collisions
description: the codec derive's helper member names collide with user members; the refusal labels a minted span
status: open
priority: 2
type: task
tags: [ds-meta, diagnostics]
created_at: 2026-12-12T20:32:49.127075334Z
updated_at: 2026-12-12T20:33:02.818224786Z
---
The codec derive's split helpers mint as ordinary impl members named `to_<driver>_g<n>` / `from_<driver>_g<n>` / `from_<driver>_f<i>`. A user impl member with one of those names collides: the checker answers DS2005 "method `X` is already defined" naming the USER's member as redefined and pointing "first defined here" at a minted slice inside the attributed declaration's own bytes — sound (no miscompile, the collision is refused) but the diagnostic names no derive and no reserved name, so the user cannot see what to rename.

Repro: a 15-field struct deriving from_json beside an `impl wide { fn from_json_g0(doc: json) -> wide | parse_err }` answers DS2005 whose first-definition label sits mid-struct-line at a minted span.

Directions: reserve the `to_/from_<driver>_` prefixes against user members at the derive (refusing in user terms at the attribute), or mangle the helper names past the identifier grammar (`to_<driver> g0` with a space-like separator the surface cannot spell). The derive-side refusal is the cheap half; the mangling is the honest one.


Cross-link: the r15-rev2 lane's same-day landings beside this surface — 685baaf6 (the decode split's grouped vars stage no width-atom zero) and 2e03c696 (the none-test keys off the paren-free optional) — both in crates/ds-meta/src/derive/codec.rs; this card is the remaining split-walk face.