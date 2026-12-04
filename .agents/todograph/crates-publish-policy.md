---
id: crates-publish-policy
description: Every crate is publish-eligible but no publish path exists, and dev-only cycles make any crates.io order impossible today
status: open
priority: 1
type: decision
tags: [release]
created_at: 2026-12-04T11:29:39.785296572Z
updated_at: 2026-12-04T11:29:41.790305273Z
---
No crate declares `publish = false`, so all 21 workspace members are publish-eligible, while no path publishes to crates.io: a release ships archives alone. A first publish needs the dependencies-first order `python3 tools/check_release.py` prints, and it cannot exist today: the dev-only edges close a cycle (ds-check dev-depends on ds-stdlib, which reaches ds-check back through ds-lower) beside ds-stdlib's own self dev-dependency, so both manifests resolve only inside one workspace and a registry publish of either deadlocks. Decide: rule crates.io out and land `publish = false` in [workspace.package] once for every member to inherit, or keep the door open for a named subset and reshape the dev-only edges.
