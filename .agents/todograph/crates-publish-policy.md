---
id: crates-publish-policy
description: Every crate is publish-eligible but no publish path exists, and dev-only cycles make any crates.io order impossible today
status: done
priority: 1
type: decision
tags: [release]
created_at: 2026-12-04T11:29:39.785296572Z
updated_at: 2026-12-04T21:02:45.721017445Z
done_at: 2026-12-04T21:02:45.721017445Z
---
No crate declares `publish = false`, so all 21 workspace members are publish-eligible, while no path publishes to crates.io: a release ships archives alone. A first publish needs the dependencies-first order `python3 tools/check_release.py` prints, and it cannot exist today: the dev-only edges close a cycle (ds-check dev-depends on ds-stdlib, which reaches ds-check back through ds-lower) beside ds-stdlib's own self dev-dependency, so both manifests resolve only inside one workspace and a registry publish of either deadlocks. Decide: rule crates.io out and land `publish = false` in [workspace.package] once for every member to inherit, or keep the door open for a named subset and reshape the dev-only edges.
## Investigated (2026-12-05, lane-r1-sweep)

**Ground truth.** 21 workspace members (`crates/*`, fuzz excluded) and no Cargo.toml in the repo declares `publish` in any form. `tools/check_release.py` at HEAD prints: `dev-only cycle among ds-check, ds-cli, ds-comptime, ds-dsi, ds-fmt, ds-jit, ds-lower, ds-lsp, ds-meta, ds-mod, ds-parse, ds-pins, ds-pkg, ds-query, ds-stdlib, ds-vm: no crates.io publish order resolves it` — sixteen members, wider than the card's three-crate sketch, and one hard edge is not dev-only at all: ds-stdlib normal-depends on ds-check (crates/ds-stdlib/Cargo.toml:14) while ds-check dev-depends on ds-stdlib (crates/ds-check/Cargo.toml:28); ds-stdlib additionally dev-depends on itself (the feature-union self row at :34) and on ds-lower (:33). The dev cycles are deliberate — the manifest comments name the test pins "beside the members it pins". One cost correction to the card: cargo has no auto-inheritance, so `[workspace.package] publish = false` needs a `publish.workspace = true` line per member (rust-version 1.95 clears the 1.64 inheritance gate) — 22 lines, not one.

**Options.**
1. Rule crates.io out: `publish = false` in `[workspace.package]`, inherited by every member; `check_release.py` stays as the release-path witness with zero publishable members as the expected answer. Reversible by deleting lines.
2. Keep a named subset publishable: requires severing every cycle-closing edge across the whole sixteen-member set (ds-cli's dependency closure is everything), so cross-member test pins move to a `tests/` workspace member or behind feature-gated optional deps, and the reshaping tax recurs on every future cross-member test.
3. Thin installer crate for a `cargo install` channel, internals stay unpublished: no work now; the standing seam if distribution demand ever measures as real.

**Recommendation.** Option 1, with option 3 recorded as the trigger-conditioned escape hatch (no code now): the workspace is single-versioned with deliberate dev-test cycles and the language's distribution contract is its own blake3-pinned bundle store, so reshaping sixteen crates' tests to satisfy a registry order serves no consumer of the language. Cost to land: one line in `[workspace.package]` plus `publish.workspace = true` in the 21 member Cargo.tomls, and optionally a simplification of check_release.py's order printer; no src changes.

## Ruled (2026-12-05, machine, coordinator)

crates.io publishing is out. Every member sets publish = false through workspace inheritance; the escape hatch for a future distribution demand is a thin installer crate, never a publishing order. The dev-only cycles are deliberate test pins and stay.