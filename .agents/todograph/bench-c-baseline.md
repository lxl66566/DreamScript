---
id: bench-c-baseline
description: Refresh the kernel/startup benchmark tables and add the C baselines the charter's 3-10x tier-1 target has never been measured against
status: open
priority: 2
type: task
tags: [M9, M, performance]
created_at: 2026-11-29T12:15:54.618246537Z
updated_at: 2026-11-29T12:15:54.618246537Z
---
Stage-0 deliverable: `benchmarks/results/` was last sampled 2026-11-20 (v0.1.0 era) and 200+ commits landed since, so every ratio quoted off the table predates the current tree. The charter's tier-1 target (3-10x C) has never been measured because the suite carries no C column. Refresh the kernel and startup tables on a quiet host and add C baselines beside the existing interpreters under the same discipline: the machine-level flock, timeouts, results written to files, no repeated measurement after an interruption. Record the tier-1-to-C ratios in the results files and state them honestly in the README's performance section. If the intervening landings moved codegen, re-baseline the PINS table with PIN_BAKE_RECORD=1 in the commit that lands this card.