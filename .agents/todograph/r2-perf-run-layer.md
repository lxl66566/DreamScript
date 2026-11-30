---
id: r2-perf-run-layer
description: Q1 dep bundles read twice per resolve; Q2 the root members walk twice; Q3/Q4 LSP re-expands per keystroke; Q6 nonblocking resets per attempt
status: open
priority: 2
type: task
tags: [review-2026-12-01, perf]
created_at: 2026-11-30T21:41:43.915431283Z
updated_at: 2026-11-30T21:41:43.915431283Z
---
Review 2026-12-01 items Q1-Q4/Q6 (Q5/Q7 in r3-perf-residual). Q1: package.rs:293-315 + ds-pkg/src/provider.rs:132-140 read+hash+decode each dep bundle twice per resolve. Q2: run.rs:445 + package.rs:1680 walk the root member set twice. Q3: package.rs:399-460 re-reads and re-hashes all path deps per hover. Q4: ds-query/src/value.rs:245-249 + queries.rs:139-160 rebuild the whole package per keystroke (ExpandedOutput never compares equal; BlockSource self-documents no consumer). Q6: net/conn.rs:211/239 + proc.rs:450/456 re-set nonblocking per attempt. Target warm-run latency and LSP keystroke latency; measure with the probe pattern, exclusive lock only if arbitration demands.
