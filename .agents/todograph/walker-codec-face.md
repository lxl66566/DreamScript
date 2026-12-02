---
id: walker-codec-face
description: "The codec-face round: encodes/decodes ambient traits, the derives uniform ds walker, the ds-meta encode/decode synthesis retired at the gate"
status: done
priority: 2
type: task
deps: [derived-walker-surface]
tags: [M6, derive, sequenced]
assignee: lane-codec
created_at: 2026-12-01T21:05:06.794574049Z
updated_at: 2026-12-01T22:31:57.640752615Z
done_at: 2026-12-01T22:31:57.640752615Z
---
Ruling A recorded 2026-12-02 in design-decisions.md B6 and on derived-walker-surface. Scope: the encodes[d]/decodes[d] traits over the ambient, per-shape ambient impls mirroring enc_*/dec_* one-for-one, the decode seed story (the receiver the target seed), the derive synthesizing a uniform walker body per target in ds source, ds-meta's decode.rs (1066) and encode.rs (675) synthesis deleted with no dead mint helpers. Acceptance: examples/json.ds, examples/json_width.ds, conformance/json_derive_roundtrip.ds, json_width_roundtrip.ds, derives.ds byte-identical; ds-cli from_json_derive/to_json_derive/to_json_optional_parts green; ds-stdlib::member_walker green; ds-cli json-face pin green. Reflected-type routing (Ruling B) stays rejected unless a second honest consumer of runtime type values appears.

2026-12-02, lane-codec, slice 1 landed (51f1ac98): the encodes[d]/decodes[d] traits in std/codec.ds beside the driver face, the json driver's row set one-for-one over the document carriers the rows themselves name (the eight scalars and widths both directions, list[json], map[string, json], the optional tier presence-with-value / absence-with-seed, decode ignoring the target seed). The reference table regenerates with the face.

2026-12-02, lane-codec, slice 2 landed (ad2a8610): ds-meta's decode.rs (1066) and encode.rs (675) deleted with no dead mint helpers, the pair consolidated into derive/codec.rs; every to_json/from_json call spelling and all five gate files byte-identical; ds-stdlib 36/36 (member_walker in), ds-meta 7/7, ds-lower 842/842, ds-cli 720/720 (from_json_derive, to_json_derive, to_json_optional_parts, the json-face pin, toml_driver in).

2026-12-02, lane-codec, the walker integration held, honestly: the shared-face routes were built and gated green on the json side end to end, then three seams surfaced, all one applied-trait-instance-identity round — (1) two drivers' face impls over one scalar head collide at DS2006 (the instance identity keys the trait declaration and the self head, never the trait application's arguments), (2) a parameterized t: encodes[d] bound dispatches no member (the bound trait call types ()), (3) a target-tier encode dispatch whose trait argument is a linked type types as () at the call. The walkers keep the driver face's own enc_*/dec_* spellings and the type-keyed recursion; the face's walker integration reopens when the identity round lands.