---
id: derived-walker-surface
description: Rule how a generic body expresses the derive pair as ds source, then retire ds-meta's per-field encode/decode synthesis
status: done
priority: 2
type: decision
tags: [M6, derive, decision]
created_at: 2026-12-01T14:09:46.82457394Z
updated_at: 2026-12-01T21:04:59.366014726Z
done_at: 2026-12-01T21:04:59.366014726Z
---
AUTHOR RULING NEEDED before code. Verified 2026-12-01 (lane T) from the merged-ambient entry session: the derive pair cannot become one uniform @std walker today because (1) `const ty = f.type` refuses DS2002 (the record's `type` member only spells a nested `fields(f.type)` loop's iterable) and `type_name(f.type)` adds DS2032, so a walker cannot call the field type's own decoder/encoder; (2) a per-copy `f.tag` branch type-checks every arm against every copy's keyed place ("assignment has type int, not contained in string" and the mirror); (3) the target is not constructible in a generic body (`t { a: 1 }` unknown struct, `var out: t` parse refusal, `out.a` on a `t` param "has no field"); only keyed writes into a caller-seeded `mut t` project per copy.

Ruling A — per-type value-tier codec face: `trait encodes[d] { fn encode(self, doc: d) -> d }` / `trait decodes[d] { fn decode(self, doc: d) -> Self | parse_err }` (decode's receiver the target seed), ambient impls for scalars/list/map/optionals mirroring today's `enc_*`/`dec_*` rows one-for-one; the derive then synthesizes a uniform walker body per target. Cost: the hand-implementer spelling changes (the `to_json`/`from_json` call spellings stay) plus a decode seed story.

Ruling B — reflected-type routing: let `field.type` stand as a generic type argument and a receiverless receiver (`field.type.from_json(v)`), plus a generic construction/seed spelling for `t`; the codec face stays document-keyed. Cost: `type` values become instantiation-capable, widening the comptime fence and the checker's reflection gating.

Acceptance gate for the migration: `examples/json.ds`, `examples/json_width.ds`, `conformance/json_derive_roundtrip.ds`, `json_width_roundtrip.ds`, `derives.ds` byte-identical; ds-cli `from_json_derive`/`to_json_derive`/`to_json_optional_parts` green; ds-meta's decode/encode families deleted with no dead mint helpers (decode.rs 1066 lines, encode.rs 675 lines); ds-stdlib::member_walker stays green as the walk shape's @std floor; ds-cli package's json-face pin green.RULED 2026-12-02 (coordinator, authorized): Ruling A, the per-type value-tier codec face (encodes[d]/decodes[d] ambient traits mirroring enc_*/dec_* one-for-one, decode's receiver the target seed, the derive synthesizing a uniform ds walker). Ruling B rejected for now: one consumer, a comptime-fence widening, a second identity vocabulary. Recorded in design-decisions.md B6. Acceptance gate unchanged; implementation card walker-codec-face carries the round.