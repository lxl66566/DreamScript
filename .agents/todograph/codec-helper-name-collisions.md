---
id: codec-helper-name-collisions
description: the codec derive's helper member names collide with user members; the refusal labels a minted span
status: done
priority: 2
type: task
tags: [ds-meta, diagnostics]
assignee: r16surf
created_at: 2026-12-12T20:32:49.127075334Z
updated_at: 2026-12-12T20:52:55.787737341Z
done_at: 2026-12-12T20:52:55.787737341Z
---
The codec derive's split helpers mint as ordinary impl members named `to_<driver>_g<n>` / `from_<driver>_g<n>` / `from_<driver>_f<i>`. A user impl member with one of those names collides: the checker answers DS2005 "method `X` is already defined" naming the USER's member as redefined and pointing "first defined here" at a minted slice inside the attributed declaration's own bytes — sound (no miscompile, the collision is refused) but the diagnostic names no derive and no reserved name, so the user cannot see what to rename.

Repro: a 15-field struct deriving from_json beside an `impl wide { fn from_json_g0(doc: json) -> wide | parse_err }` answers DS2005 whose first-definition label sits mid-struct-line at a minted span.

Directions: reserve the `to_/from_<driver>_` prefixes against user members at the derive (refusing in user terms at the attribute), or mangle the helper names past the identifier grammar (`to_<driver> g0` with a space-like separator the surface cannot spell). The derive-side refusal is the cheap half; the mangling is the honest one.


Cross-link: the r15-rev2 lane's same-day landings beside this surface — 685baaf6 (the decode split's grouped vars stage no width-atom zero) and 2e03c696 (the none-test keys off the paren-free optional) — both in crates/ds-meta/src/derive/codec.rs; this card is the remaining split-walk face.RULING (machine-made, 2026-12-13, lane r16-surf): mint the split helpers past the identifier grammar with a space separator — `to_<driver> g<n>`, `from_<driver> g<n>`, `from_<driver> f<i>`. The identifier grammar admits letters/digits/underscore alone (grammar.pest `ident_start`/`ident_cont`) and no surface token admits an interior space, so no declaration can carry a minted name and the DS2005 collision over a helper is structurally impossible; ds-check needs no edit. A sigil was surveyed first and rejected: every sigil is claimed (`#` raw strings and the lowering's `<target>#<member>` identity mangle, `$` interpolation, `@` import paths, `~` `?` `^` `!` `.` `::`), and `#` inside a member name would blur the lowering's own mangle vocabulary. The user-facing spellings `to_json_g0`/`from_json_g0`/`from_json_f0` stay free for users; the contract members `to_<driver>`/`from_<driver>`/`encode`/`decode` stay spellable and user-collidable by design (a real conflict DS2005 answers with both spans).
LANDED (lane r16-surf, 2026-12-13): commit 2763a5b7 on lane/r16-surf (base a8272bf9) — the mint routes through encode_group_name/decode_group_name/decode_field_name in codec.rs; pin test conformance_derives::the_split_helpers_mint_outside_the_identifier_grammar; ds-lower derive_refusal and ds-cli derive_split_walk name filters updated to the new spellings. Evidence: ds-meta 27/27, ds-lower+ds-cli split suites 28/28, clippy -D warnings clean on ds-meta.