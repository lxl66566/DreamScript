---
id: jit-tier2-cli-exposure
description: enable_tier2 is reachable from no CLI surface; arm the switch in the run path once the granularity and entry cards land, with install cost shown
status: open
priority: 2
type: task
deps: [jit-tier2-module-granularity, jit-tier2-entry-promotion]
tags: [perf, jit, cli]
created_at: 2026-12-08T21:00:15.627044816Z
updated_at: 2026-12-08T21:00:15.627044816Z
---
## Measured evidence (lane/perf-survey, 2026-12-09)

`Vm::enable_tier2` is reachable from no CLI surface: the only callers outside tests are `crates/ds-pins/src/kernel_vm.rs` (`PIN_BAKE_TIER`) and the differential harness. `rg enable_tier2 crates/` answers tests plus that one pin seam; `crates/ds-cli` carries no tier spelling at all. Every wallclock number the repo publishes is therefore tier-1-only by construction, and the tier-2 program's realized effect on real programs is unmeasurable from the shipped binary. Install-time cost measured on small stripped modules: tier-2 install median 0.02-0.11 ms against 0.002-0.010 ms tier 1 (the lowering plus word-1 compile at install), so per-module JIT compile is sub-millisecond at kernel scale; the merged 179-function module's install cost still needs one measurement once the module-granularity card lets it lower.

## Suggested slices

A run-path flag or environment spelling that arms the switch on the CLI's VM (the embedding shape `install_io_scheduler` already establishes), gated on the module-granularity and entry-promotion cards so arming it changes results; the install cost printed under the cache-debug channel the loader already owns; degradation verified switch-off byte-identical (the existing one-way pins cover the seam).

## Acceptance

`ds run` under the flag flips covered functions in the real run path (an install-shape assertion or the cache-debug line names the flipped set); the wallclock and startup tables gain a tier column so committed numbers stop silently meaning tier 1; the stale-binary and digest gates unaffected.
