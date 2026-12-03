---
id: tombi-version-drift
description: Host tombi 1.8.4 wants to reformat five tracked TOML files despite the pinned key-value alignment; confirm or pin the tombi version before reformatting
status: open
priority: 3
type: task
tags: [tooling, toml]
created_at: 2026-12-03T06:40:00.000000000Z
updated_at: 2026-12-03T06:40:00.000000000Z
---
On a clean main checkout, `tombi fmt --check` fails on `.agents/todograph/config.toml`, `crates/ds-pins/Cargo.toml`, `crates/ds-diag/Cargo.toml`, `fuzz/Cargo.toml`, and `crates/ds-lower/Cargo.toml` under host tombi 1.8.4. The diff is mechanical ordering and spacing (the formatter drops the key-value `=` alignment the committed files carry and moves `[package.metadata]` above `[workspace]` in `fuzz/Cargo.toml`), while `.tombi.toml` still pins `key-value-equals-sign-alignment = true` and `key-value-equals-sign-space-width = 1`.

So this reads as a tombi version/option drift, not a repo edit: no CI or docs gate runs tombi, and the committed files were formatted by whatever version the author used. Before a bulk reformat lands, confirm the version the author runs (or pin one in the repo) and re-check; a reformat here would churn five files, `.agents/todograph/config.toml` included, for a formatter version the project has not adopted. If the pinned version is confirmed current, do the reformat in its own commit so the version bump and the bytes move together.
