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

## Landed (2026-12-06, machine, lane/dsi-fuzz)

The stamped leg now drives the serve half: over the decoded `PrefixDsi` the target collects the payload's own file ids, calls `ds_dsi::serve_prefix` (the `convert_tables` + `serve_prefix_tables` pair), and `black_box`es the served prefix, so the conversions answer payloads that pass the header/version/digest gates; the target's doc comment matches its body. First instrumented run found the class the card predicted: eleven OOM artifacts from ~60-byte payloads — `IdTable::insert` grows its dense row vec to the row's raw id (`Vec<Option<(DefId, V)>>::resize_with`), so a decl row keyed past the artifact's def/method/instance spaces turned 57 bytes into an 8 GiB allocation. Fixed at the format boundary: `checked_tables` refuses any row keyed outside the package records' own id spaces (`keyed_in_space`, a decode refusal — a cache miss, never a cost), with a regression pin (`a_row_keyed_past_the_id_space_refuses`) in `crates/ds-dsi/tests/payload_shape.rs`. Verified: the 11 artifacts replay clean, ds-dsi's and ds-stdlib's suites stay green (71 tests — the checked-in ambient/std artifacts still serve), clippy `-D warnings` green over ds-dsi, and a post-fix instrumented run (sancov, debug assertions on) answered 345k iterations with oom/timeout/crash 0/0/0. Residuals: the target has no FUZZ_RUNS nextest mirror (every other fuzz target has one; this card did not ask for the mirror), and `cargo fuzz --sanitizer address` cannot build this fuzz crate on the dev host — ds-jit's stencil build script refuses relocation-bearing stencil bytes, so the runs used `--sanitizer none` (coverage plus debug assertions, no heap-use-after-free detection).
