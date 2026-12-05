---
id: dsi-payload-version-owed
description: "The payload version byte is the only reshape gate and nothing enforces the bump: bump to 3 with the regenerated artifacts"
status: done
priority: 2
type: decision
tags: [ds-dsi, format]
assignee: lane-r1-dsi
created_at: 2026-12-04T10:56:53.577491475Z
updated_at: 2026-12-04T20:40:01.680451891Z
done_at: 2026-12-04T20:40:01.680451891Z
---
Fresh audit of the checked-prefix artifact's writer (lane/dsiencode).

`PAYLOAD_VERSION` is the only gate a payload reshape has: `decode_prefix` refuses a mismatched version byte by name, and postcard reads any other shape positionally into wrong facts. Nothing makes a reshape bump it, and two already landed at version 2: `MethodDeclData.linked` (723a4080) and `InstanceRowData.trait_args` (10cd068e), so every `.dsi` those builds wrote claims version 2 over the pre-reshape layout.

Why a live key can still meet a stale artifact: ds-dsi sits outside the `DS_BUILD_ID` fold, so a build whose only movement is ds-dsi (a reshape commit is exactly that) keys the same `$DS_CACHE` and dep `.dsi` entries, and the checked-in `ambient.dsi`/`std.dsi` is a file any tree can be read with a differently shaped reader. The failure is silent at every gate: `decode_prefix` answers `Ok`, `serve_prefix`'s validating read drifts on the shifted rows, and the declaration build falls back to the fresh compute — the serve is lost and no gate reports it.

The wire-shape pin at `crates/ds-dsi/tests/payload_shape.rs` now fails on any reshape of the DTOs or their field order, so the next reshape cannot skip the bump.

Decision wanted: bump `PAYLOAD_VERSION` to 3 and regenerate `crates/ds-stdlib/src/ambient.dsi` and `std.dsi` in the same commit (`gen-ambient-dsi`/`gen-std-dsi`, the artifacts ahead of the dsmod and bundle chain), and decide the retire question below in that reshape.

Retire candidate: `DeclsData.traits` (the def-to-trait rows) is written by `extract` and installed by no decoder — the declaration build's reserve pass re-derives every def-to-trait row from the declaring trees of both served and fresh files, so the payload's copy is dead bytes in every artifact.

Landed (2026-12-04, lane-dsidoc): the bump rode the surface reshape — `PAYLOAD_VERSION` is 3, with `crates/ds-stdlib/src/ambient.dsi` and `std.dsi` regenerated in the row order and the build-id-folding `ambient.dsmod`/`std.dsmod` last, in the same commit. The retire question below (`DeclsData.traits` riding every artifact as dead bytes) stays open for this card's owner.
Ruling (machine decision, 2026-12-05, coordinator on behalf of the author per standing policy): retire the dead bytes; long-term payload minimality beats keeping an unused row in the format.

Landed (2026-12-05, lane-r1-dsi): `DeclsData.traits` retired — the DTO field, the `extract` writer, and the fixture rows are gone, `PAYLOAD_VERSION` is 4, and the wire-shape golden re-pinned (the fixture shrank by exactly the retired row's 4 bytes, 427 -> 423). `ambient.dsi`/`std.dsi` regenerated (32 bytes smaller each, version byte 4) with the build-id-folding `ambient.dsmod`/`std.dsmod` reseated last (header re-key, payload byte-identical); the `.ast` blobs untouched, no std source moved under this lane. ds-dsi (25), ds-stdlib (38), and the ds-cli serve gates (26) green.
