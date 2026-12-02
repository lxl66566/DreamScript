---
id: relaxed-slots-flip
description: release.yml builds shipped artifacts with relaxed-slots; fuzz and the differential gate keep the checked flavor; the re-measure rides the next refresh
status: open
priority: 2
type: task
deps: [relaxed-slots-release]
tags: [release, performance]
created_at: 2026-12-01T21:05:16.283359382Z
updated_at: 2026-12-01T21:05:16.283359382Z
---
Ruled 2026-12-02 (relaxed-slots-release): the shipped flavor carries the elision before the 0.2.0 tag. Steps: release.yml enables the feature for the shipped ds artifact on all eight targets; the fuzz targets and the differential profile gate (slot_check_profiles.rs contract) keep the checked build; CI keeps one checked-release leg for the differential comparison; benchmarks/README.md records the flavor change with the standing tables (they describe the checked build until the next refresh); the wall-clock re-measure rides the next scheduled bench refresh, not a dedicated run. Lands before the v0.2.0 tag so the released binary is the ruled flavor.