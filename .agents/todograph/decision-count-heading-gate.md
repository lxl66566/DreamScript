---
id: decision-count-heading-gate
description: "No gate derives the decision-point total: the record's headings, its header ranges, and three reader-facing prose sites can drift apart again"
status: open
priority: 3
type: task
tags: [docs, gated]
created_at: 2026-12-04T08:27:12.486458943Z
updated_at: 2026-12-04T08:27:12.486458943Z
---
`docs/en/design-decisions.md` opens with the decision total and its per-letter ranges, and three reader-facing docs repeat the number as prose: `README.md` ("all 45 language decisions"), `docs/README.md` ("45 points, A1-H7"), and `AGENTS.md` ("全部 45 个决策点"). Nothing derives that number from the record, so the prose drifted to 44 once already (the H7 heading landed while the prose did not, fixed in 7656b094).

Fix: a `tools/` self-test beside `tools/check_comment_refs.py` and its `tools/test_check_comment_refs.py` sibling counts the `^### [A-H][0-9]` headings, adds the three A1-A3 supplement bullets, compares the sum against the header's stated total and per-letter ranges, and asserts all three prose sites carry that same number. The record's headings sit out of order (B5 after D3, B6 after F9, H3 before G1), so the gate counts and sums ranges; it never asserts sequence.
