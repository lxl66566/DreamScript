---
id: rtaudit-dsi-fuzz-gap
description: Add a fuzz target (or leg) over ds-dsi's decode_prefix/decode_dsi — payload v4's decode has no arbitrary-bytes coverage
status: done
priority: 2
type: task
tags: [M5, dsi, fuzz]
assignee: lane-r1-fuzz
created_at: 2026-12-04T22:24:54.411971036Z
updated_at: 2026-12-04T22:47:13.890913732Z
done_at: 2026-12-04T22:47:13.890913732Z
---
The dsi decode surface (`crates/ds-dsi/src/decode.rs:26` `decode_prefix`, `:82` `decode_dsi`, payload version 4 at `crates/ds-dsi/src/lib.rs:77` since c495981b) answers arbitrary bytes on every module load, yet no fuzz target drives it: the fuzz crate's dependency table (`fuzz/Cargo.toml`) carries no ds-dsi member, and `fuzz_read_dsmod` covers the dsmod container alone — the wire-table row, duplicate-section, and version-gate refusals decode.rs owns are exercised only by hand-pinned goldens (`crates/ds-dsi/tests/payload_shape.rs`). The dsi payload bumped to 4 without its decode surface gaining an arbitrary-bytes reader. The extension is mechanical once landed: a `ds-dsi` dependency plus one target (or a leg beside `fuzz_read_dsmod`) asserting the decode never panics and a version-4 payload re-encodes identically — the same property `fuzz_read_dsmod` pins for the container. Human-initiated (machine audit lane w25, fresh runtime-platform round 1).

## Ruled (2026-12-05, machine, coordinator)

The fuzz crate gains the ds-dsi dev-dependency and a decode_prefix target over arbitrary bytes; the payload-shape pin stays the format's drift gate, the target is the input robustness gate.
Landed 2026-12-05 (lane-r1-fuzz): the fuzz crate gains the ds-dsi path dependency (the manifest style keeps every path dep under [dependencies]; no dev table exists) and the `fuzz_dsi_prefix` target over arbitrary bytes — the raw bytes meet the header gates and the digest, and the same bytes the target stamps with a matching source hash and payload digest (the 32-byte framing over `Hash128::compute`, a fixed registration plus the input's own digest) reach the version gate and the postcard payload decode, so the table conversions behind a well-framed artifact answer arbitrary payloads too; every input answers without panicking. The payload-shape pin (crates/ds-dsi/tests/payload_shape.rs) stays the format's drift gate per the ruling — no re-encode leg rides the target, it is the input robustness gate alone. Verified by the plain `cargo check --bin fuzz_dsi_prefix` in fuzz/ (green, no warnings from the target), the same verification the older targets use.
