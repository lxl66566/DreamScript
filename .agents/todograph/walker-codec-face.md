---
id: walker-codec-face
description: "The codec-face round: encodes/decodes ambient traits, the derives uniform ds walker, the ds-meta encode/decode synthesis retired at the gate"
status: in_progress
priority: 2
type: task
deps: [derived-walker-surface]
tags: [M6, derive, sequenced]
assignee: lane-codec
created_at: 2026-12-01T21:05:06.794574049Z
updated_at: 2026-12-01T21:31:14.734740273Z
---
Ruling A recorded 2026-12-02 in design-decisions.md B6 and on derived-walker-surface. Scope: the encodes[d]/decodes[d] traits over the ambient, per-shape ambient impls mirroring enc_*/dec_* one-for-one, the decode seed story (the receiver the target seed), the derive synthesizing a uniform walker body per target in ds source, ds-meta's decode.rs (1066) and encode.rs (675) synthesis deleted with no dead mint helpers. Acceptance: examples/json.ds, examples/json_width.ds, conformance/json_derive_roundtrip.ds, json_width_roundtrip.ds, derives.ds byte-identical; ds-cli from_json_derive/to_json_derive/to_json_optional_parts green; ds-stdlib::member_walker green; ds-cli json-face pin green. Reflected-type routing (Ruling B) stays rejected unless a second honest consumer of runtime type values appears.