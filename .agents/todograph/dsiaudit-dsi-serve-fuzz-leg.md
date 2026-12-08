---
id: dsiaudit-dsi-serve-fuzz-leg
description: "fuzz_dsi_prefix stops at decode_prefix: the table conversions (convert_tables/serve_prefix) never meet arbitrary payloads"
status: done
priority: 3
type: task
tags: [M5, dsi, fuzz]
assignee: lane-dsi-fuzz
created_at: 2026-12-05T14:41:22.019699819Z
updated_at: 2026-12-06T00:31:44.601362107Z
done_at: 2026-12-06T00:31:44.601362107Z
---
Fresh audit of the checked-prefix artifact (lane/r4-dsiaudit), filed beside two small fixes landed in the same commit.

The target's own property (`fuzz/fuzz_targets/fuzz_dsi_prefix.rs:4-8`) claims "the table conversions behind a well-framed artifact answer arbitrary payloads too", but the body calls `ds_dsi::decode_prefix` alone (`:18`, `:25`). The conversions behind it — `convert_tables` (`crates/ds-dsi/src/decode.rs:158`, the DTO-to-table half) and `serve_prefix`/`serve_prefix_tables` (`crates/ds-dsi/src/serve.rs:28`, `:46`, the name-keyed resolve step) — are reached only by `decode_dsi` (`crates/ds-dsi/src/decode.rs:82`), which no fuzz leg drives. The prior round's card (rtaudit-dsi-fuzz-gap, done) landed the target on the strength of that same claim, so the gap stayed hidden.

Evidence that the reach is real: the served `uses` table feeds `Resolutions::from_uses`, whose ordering contract is a `debug_assert` in ds-check (`crates/ds-check/src/resolve.rs:365`) — an unstamped payload with out-of-order rows panicked a debug build there and was served as a neighbouring row in release. This lane closed that one class at the format boundary (`ordered_tables`, `crates/ds-dsi/src/decode.rs:281`, refusing misordered `uses`/`docs`/`lines` by name), but the target still exercises neither `convert_tables` nor `serve_prefix`, so every later table invariant either half assumes (the def-keyed tables' id spaces, the package-base name maps, the instance/solved-record index checks) has no arbitrary-bytes leg.

Work: extend the stamped leg to call `ds_dsi::decode_dsi` with the payload's own file ids (`&prefix.package.files` ids) and `black_box` the `ServedPrefix`, so the conversion and serve halves answer arbitrary payloads that pass the header/version/digest gates. The payload-shape golden (`crates/ds-dsi/tests/payload_shape.rs`) keeps the format-drift seat; this stays the input-robustness seat, and the target's doc comment then matches its body.
