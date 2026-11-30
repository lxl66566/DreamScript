---
id: corpus-real-programs
description: A ten-program real-workload corpus (100-500 lines each) over the primary loads; every program runs with identical output on all three platforms
status: open
priority: 2
type: task
tags: [M9, L, sequenced]
created_at: 2026-11-29T12:15:54.620257293Z
updated_at: 2026-11-29T12:15:54.620257293Z
---
Stage 1's ranking metric, from the 2026-11-27 review 5.3: a corpus of roughly ten real programs, 100-500 lines each, covering the primary loads — JSON/CSV cleaning and aggregation, a subcommand CLI tool, a REST fetcher with timeout and retry, directory sync/cleanup, log analysis, a small language interpreter, a file-format conversion, a build script, a tested library package, a native-library binding. Each program records five numbers: first-compile pass rate, refusal counts with their code distribution, workaround lines the gaps forced, runtime and memory, and output identity across Linux, macOS and Windows. The corpus is what reopens the parked cards (148, 170, 171, 173 reopen on its evidence) and what orders the queue after 0.2.0. Acceptance: every program runs on all three platforms with identical output, and the five-number records are checked in beside the programs.