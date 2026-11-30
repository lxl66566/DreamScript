---
id: bench-c-baseline
description: Refresh the kernel/startup benchmark tables and add the C baselines the charter's 3-10x tier-1 target has never been measured against
status: open
priority: 2
type: task
tags: [M9, M, performance]
created_at: 2026-11-29T12:15:54.618246537Z
updated_at: 2026-11-30T17:33:15.767982452Z
---
Stage-0 deliverable: `benchmarks/results/` was last sampled 2026-11-20 (v0.1.0 era) and 200+ commits landed since, so every ratio quoted off the table predates the current tree. The charter's tier-1 target (3-10x C) has never been measured because the suite carries no C column. Refresh the kernel and startup tables on a quiet host and add C baselines beside the existing interpreters under the same discipline: the machine-level flock, timeouts, results written to files, no repeated measurement after an interruption. Record the tier-1-to-C ratios in the results files and state them honestly in the README's performance section. If the intervening landings moved codegen, re-baseline the PINS table with PIN_BAKE_RECORD=1 in the commit that lands this card.Queued from the 2026-11-30 table refresh: the benchmark suite has no CI gate, so two fixtures drifted onto retired free spellings (lists.ds used `split(s, sep)`, startup/small-real.ds used `reduce(xs, ...)`) and silently broke when the member-tier migration landed; both now ride the member spellings. The refresh also produced dated single-sample tables (results/2026-11-30-*.jsonl, exclusive lock, same-day A/B against the ac6a4738 tree) and found the cold-start regression (rev-cold-start-tax). Still owed here: the C baselines the charter's 3-10x target has never been measured against, and a cheap CI leg running the ds rows against their goldens so retirement drift cannot land again.

2026-12-01 measurement while the perf round landed (10 alternating A/B rounds, exclusive flock, release profile, base `2f64ef2c`): kernels base->new ms: fib 984->802, loops-arith 536->496, containers 183->73 (fault-churn lever, see testing-and-perf), lists 734->670, closures 764->716, combinators 426->420, maps 82->63, strings 60->41; startup medians: floor ~5, trivial 32.4->12.9, small-real 32.4->13.0, warm 4.64->4.36; cold trivial whole-process Ir 282.07M->60.63M. Raw rows in /tmp/ds-final of that session only, so the committed tables still need a clean re-run with the C baselines this card asks for.