---
id: corpus-real-programs
description: A ten-program real-workload corpus (100-500 lines each) over the primary loads; every program runs with identical output on all three platforms
status: in_progress
priority: 2
type: task
tags: [M9, L, sequenced]
assignee: r2h
created_at: 2026-11-29T12:15:54.620257293Z
updated_at: 2026-11-29T16:40:00.000000000Z
---
Stage 1's ranking metric, from the 2026-11-27 review 5.3: a corpus of roughly ten real programs, 100-500 lines each, covering the primary loads — JSON/CSV cleaning and aggregation, a subcommand CLI tool, a REST fetcher with timeout and retry, directory sync/cleanup, log analysis, a small language interpreter, a file-format conversion, a build script, a tested library package, a native-library binding. Each program records five numbers: first-compile pass rate, refusal counts with their code distribution, workaround lines the gaps forced, runtime and memory, and output identity across Linux, macOS and Windows. The corpus is what reopens the parked cards (148, 170, 171, 173 reopen on its evidence) and what orders the queue after 0.2.0. Acceptance: every program runs on all three platforms with identical output, and the five-number records are checked in beside the programs.

## Slice 1 record (2026-11-29, lane r2h)

Slice 1 landed: five programs in `conformance/` — `real_json_csv_clean.ds` (JSON/CSV cleaning and aggregation), `real_cli_tool.ds` (subcommand CLI over the process face), `real_rest_fetcher.ds` (timeout and retry over a recorded-fixture transport), `real_log_analysis.ds` (log analysis), `real_expr_interpreter.ds` (a small imperative language end to end) — with run goldens in `crates/ds-cli/tests/conformance.rs`, zero-noise rows in `crates/ds-cli/tests/check.rs`, and the five-number records in `conformance/records-real-programs.md`. Slice 2 (follow-up) owns directory sync/cleanup, file-format conversion, a build script, a tested library package, and a native-library binding.

Headline numbers over the slice: 0 of 5 programs compiled clean on the first write, 19 compile rounds landed the five files (line counts 229-662, the interpreter over the 500-line target with the reason recorded); compile diagnostic distribution DS1001 x1, DS1004 x2, DS2001 x13, DS2002 x1, DS2005 x1, DS2007 x1, DS2014 x1, DS3006 x2, DS4009 x3, DS4017 x3, beside the 256-slot frame-cap lowering refusal at five distinct function shapes; cold `ds run` wall 0.34-0.49 s and peak RSS 34-39 MB per program; Linux output identity byte-pinned by the goldens, macOS and Windows pending CI.

Two compiler bugs found and routed to the coordinator (minimal repros in the records file): a Ref-typed var self-assignment (`out = out` after `var out = "seed"`) traps the VM with `reference N names no heap object`, also through one aliasing read; and a direct recursive enum payload (`enum expr { num { n: int }, bin { left: expr, right: expr } }`) passes `ds check` and stack-overflows the compile itself on `ds run` — no cyclic-field refusal fires for the enum case payload the struct spelling gets.

Workaround seams the corpus pinned (the records file carries per-program detail): the no-else arm-tail mutating call refuses DS4009 (the programs write empty `else {}` arms, the ambient's own `match cond { true => ..., _ => {} }` spelling being the same workaround), the 256-slot frame cap forces helper splits in data-heavy and control-heavy programs alike, no int-to-float bridge exists (a JSON int amount crosses through `str(v).parse_float()`), a tuple answer with a union element destructures nowhere (struct answers instead), the bare-tail-call race and the union-equality-against-a-literal are DS4009 refusals, and top-level value consts stay outside the lowering contract (all corpus data rides `main` locals or fn answers).
