---
id: decision-count-heading-gate
description: "No gate derives the decision-point total: the record's headings, its header ranges, and three reader-facing prose sites can drift apart again"
status: done
priority: 3
type: task
tags: [docs, gated]
created_at: 2026-12-04T08:27:12.486458943Z
updated_at: 2026-12-04T10:17:53.161987018Z
done_at: 2026-12-04T10:17:52.068958142Z
---
`docs/en/design-decisions.md` opens with the decision total and its per-letter ranges, and three reader-facing docs repeat the number as prose: `README.md` ("all 45 language decisions"), `docs/README.md` ("45 points, A1-H7"), and `AGENTS.md` ("全部 45 个决策点"). Nothing derives that number from the record, so the prose drifted to 44 once already (the H7 heading landed while the prose did not, fixed in 7656b094).

Fix: a `tools/` self-test beside `tools/check_comment_refs.py` and its `tools/test_check_comment_refs.py` sibling counts the `^### [A-H][0-9]` headings, adds the three A1-A3 supplement bullets, compares the sum against the header's stated total and per-letter ranges, and asserts all three prose sites carry that same number. The record's headings sit out of order (B5 after D3, B6 after F9, H3 before G1), so the gate counts and sums ranges; it never asserts sequence.

## Closed 2026-12-04 (lane docsresidual)

`tools/check_decision_count.py` derives the ids from the record itself: 42 `### <letter><n>` headings plus the three `- **A<n>` supplement bullets, against the status line's `(45 points: A1-A3, B1-B9, ...)`. It fails on an id outside its letter's stated range, a range width that differs from the ids that letter carries, a range sum other than the stated total, a repeated id, and any of the three prose sites carrying another total; heading order is never asserted, since the record groups decisions by topic. `tools/test_check_decision_count.py` feeds a fabricated record per drift class, walks a fabricated tree for the two verdicts, and runs the gate over the repository's own record and prose. Wired into the CI tools job (`--self-test` plus the plain scan) and green on this tip: 45 points, A 3 / B 9 / C 5 / D 3 / E 5 / F 9 / G 4 / H 7, README.md `all 45 language decisions`, docs/README.md `45 points, A1-H7`, AGENTS.md `全部 45 个决策点`.

Landed at f73d621c (the tool and its self-test) and 66a73c2d (the CI wiring).
