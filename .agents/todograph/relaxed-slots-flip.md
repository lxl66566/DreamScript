---
id: relaxed-slots-flip
description: release.yml builds shipped artifacts with relaxed-slots; fuzz and the differential gate keep the checked flavor; the re-measure rides the next refresh
status: done
priority: 2
type: task
deps: [relaxed-slots-release]
tags: [release, performance]
assignee: lane-flip
created_at: 2026-12-01T21:05:16.283359382Z
updated_at: 2026-12-01T21:32:30.523296307Z
done_at: 2026-12-01T21:32:30.523296307Z
---
Ruled 2026-12-02 (relaxed-slots-release): the shipped flavor carries the elision before the 0.2.0 tag. Steps: release.yml enables the feature for the shipped ds artifact on all eight targets; the fuzz targets and the differential profile gate (slot_check_profiles.rs contract) keep the checked build; CI keeps one checked-release leg for the differential comparison; benchmarks/README.md records the flavor change with the standing tables (they describe the checked build until the next refresh); the wall-clock re-measure rides the next scheduled bench refresh, not a dedicated run. Lands before the v0.2.0 tag so the released binary is the ruled flavor.
Landed 2026-12-02 (lane-flip): release.yml passes `features: relaxed-slots` to lxl66566/rust-simple-release, which lands as `cargo build --release --target <t> --features relaxed-slots --package ds-cli` on all eight targets; ds-cli grew the passthrough feature (`relaxed-slots = ["ds-vm/relaxed-slots"]` — cargo's CLI `--features` can only name the built package's own features, so ds-vm's flag was unreachable from the action without it), and ds-vm's feature comment names the shipped build beside the pin host. The checked flavor stands: the fuzz crate's dep on ds-vm stays featureless, fuzz.yml's six mirrors run default-features only, ds-vm's fuzz_vm/fuzz_vm_fibers are `#![cfg(not(feature = "relaxed-slots"))]` so they compile out of any all-features run and stay on every default-features run, slot_check_profiles' hand-assembled abuse fixture is checked-only, and ci.yml's bench-goldens leg (`cargo build --release -p ds-cli`, no features) remains the checked-release differential comparison. benchmarks/README.md records the flavor with the standing tables (checked build until the next refresh). Gates: `cargo check -p ds-vm --features relaxed-slots` and `cargo check -p ds-cli --features relaxed-slots` green; nextest over calls + slot_check_profiles + both fuzz mirrors green in both flavors — 24 tests relaxed (the profile corpus answering its goldens through the elided arms, mirrors and abuse fixture compiled out) and 31 checked (the same corpus plus the abuse trap and 7 fuzz-mirror tests); comment refs tier 1 zero, tier 2 budgets unmoved; tombi clean.
