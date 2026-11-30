---
id: r3-perf-residual
description: S1-S5 std face inefficiencies; Q5/Q7 LSP completion and wait-wheel costs; P8-P10 lower clones and double scans
status: open
priority: 3
type: task
tags: [review-2026-12-01, perf]
created_at: 2026-11-30T21:41:46.209199519Z
updated_at: 2026-11-30T21:41:46.209199519Z
---
Review 2026-12-01 items S1-S5, Q5, Q7, P8-P10. S1 show-for-bytes pushes twice per byte (ambient.ds:113-118); S2 no count member while the corpus filters four times for len (conformance/real_cli_tool.ds:198-201); S3 cons/tail are whole-list copies and nothing documents the quadratic (benchmarks/kernels/containers.ds); S4 the Core ambient shape has no precompiled blob (ds-stdlib/src/ambient_blob.rs:38-44); S5 json parses char_at per character. Q5: completion scans expr_types wholesale, a Files per ranged change, unbounded linear docs cache (ds-lsp/src/completion.rs:80-95, convert.rs:67-78, session.rs:115-131). Q7: the deadline wheel pushes per step with lazy pops, the poll Vec reallocates per round, handle tables scan linearly (vm/wait.rs:463/942). P8: assign_value recomputes deinit_claims twice and match arms clone the placement map (func/loop.rs:139/190, place.rs:1392/1454/1493). P9/P10: tag_id double scans; front-end String duplication without interning, doc_printed O(n^2), the 64x reparse.
