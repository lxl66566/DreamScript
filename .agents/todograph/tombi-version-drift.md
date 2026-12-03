---
id: tombi-version-drift
description: Host tombi 1.8.4 wants to reformat five tracked TOML files despite the pinned key-value alignment; confirm or pin the tombi version before reformatting
status: done
priority: 3
type: task
tags: [tooling, toml]
created_at: 2026-12-03T06:40:00.000000000Z
updated_at: 2026-12-03T09:10:00.000000000Z
done_at: 2026-12-03T09:10:00.000000000Z
---
On a clean main checkout, `tombi fmt --check` fails on `.agents/todograph/config.toml`, `crates/ds-pins/Cargo.toml`, `crates/ds-diag/Cargo.toml`, `fuzz/Cargo.toml`, and `crates/ds-lower/Cargo.toml` under host tombi 1.8.4. The diff is mechanical ordering and spacing (the formatter drops the key-value `=` alignment the committed files carry and moves `[package.metadata]` above `[workspace]` in `fuzz/Cargo.toml`), while `.tombi.toml` still pins `key-value-equals-sign-alignment = true` and `key-value-equals-sign-space-width = 1`.

So this reads as a tombi version/option drift, not a repo edit: no CI or docs gate runs tombi, and the committed files were formatted by whatever version the author used. Before a bulk reformat lands, confirm the version the author runs (or pin one in the repo) and re-check; a reformat here would churn five files, `.agents/todograph/config.toml` included, for a formatter version the project has not adopted. If the pinned version is confirmed current, do the reformat in its own commit so the version bump and the bytes move together.

## Resolution

Adopted host tombi 1.8.4 (x86_64-unknown-linux-gnu) output as canonical: no CI or docs gate runs tombi, so a formatter whose output nobody commits is friction, while five tracked files failing `tombi fmt --check` on every clean checkout is the observable cost.

The drift is the opposite of this card's guess: 1.8.4 widens the `=` alignment groups instead of dropping them (`.agents/todograph/config.toml` and `crates/ds-diag/Cargo.toml` align to the widest key in the group, `crates/ds-lower/Cargo.toml` to the dotted spelling `postcard.workspace`). The pinned `key-value-equals-sign-alignment` and `key-value-equals-sign-space-width` stay live under 1.8.4 (its default is unaligned), so `.tombi.toml` keeps them and now names the version they hold for.

Two files reorder lines rather than space them: `ds-diag` moves below the `ds-comptime` comment in `crates/ds-pins/Cargo.toml`, `ds-parse` and `ds-pkg` swap, and `fuzz/Cargo.toml`'s `[package.metadata]` moves above `[workspace]`. Every file parses to an identical structure before and after (`tomllib` dict equality), and `cargo metadata --manifest-path fuzz/Cargo.toml --no-deps` still reports `metadata: {"cargo-fuzz": true}`.

Identity: `crates/ds-diag/Cargo.toml` and `crates/ds-lower/Cargo.toml` are bytecode-crate manifests and fold into `DS_BUILD_ID` by content, so even this whitespace-only edit re-keys `ambient.dsmod` and `std.dsmod` at their headers while the payload stays identical. The round's merge reseat is mandatory. `.agents/todograph/config.toml`, `crates/ds-pins/Cargo.toml`, and `fuzz/Cargo.toml` sit outside the fold.
