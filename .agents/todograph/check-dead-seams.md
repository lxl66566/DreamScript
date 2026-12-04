---
id: check-dead-seams
description: "Dead checker API surface: build_over's resolutions parameter is built and discarded at 5 sites; InstanceEnv::is_shadowed has zero callers"
status: done
priority: 3
type: task
tags: [M2]
created_at: 2026-12-03T20:22:40.063592915Z
updated_at: 2026-12-04T00:00:00.000000000Z
---
Verified 2026-12-04 (lane front-review): decls.rs:892 accepts &[Resolutions] and discards it (let _ = resolutions) while all 5 call sites build the tables; instance.rs:459 is_shadowed is #[must_use] pub with zero workspace callers (its setter shadow is used). Drop both; internal signatures only.

## Landed (2026-12-04, lane checkdedup)
`build_over` lost the `resolutions: &[Resolutions]` parameter and its `let _` discard; all 5 call sites updated (the fresh `build`'s body, `check_bodies`, the three ds-dsi serve tests) — `check_bodies` keeps its own `resolutions` (the positional zip still reads it). `build`'s public signature keeps the parameter as `_resolutions` with a read-none note: dropping it would ripple ~13 callers across ds-cli, ds-stdlib, ds-dsi, and ds-check's own tests, out of this card's internal-signature scope — a ready follow-up. `InstanceEnv::is_shadowed` deleted; the `shadowed` set itself stays (read by `of_trait`'s filter and the link-merge probes), `shadow` unchanged. Found on the way: whole-worktree `tombi fmt` realigns the unrelated `cargo-husky` line in ds-cli/Cargo.toml (workspace arg alignment drift); reverted here, run tombi scoped per crate to avoid touching neighbor lanes. `cargo nextest run -p ds-check`: 588 passed; `-p ds-dsi`: 20 passed; `cargo clippy -p ds-check -p ds-dsi --all-targets -- -D warnings`: clean.
