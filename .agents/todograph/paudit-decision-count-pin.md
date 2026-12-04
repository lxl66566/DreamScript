---
id: paudit-decision-count-pin
description: The decision-point total is prose in three docs and drifted by one; no gate counts the headings
status: open
priority: 3
type: task
tags: [M9, S, docs, gated]
created_at: 2026-12-04T07:43:25.194856388Z
updated_at: 2026-12-04T07:43:25.194856388Z
---
`docs/en/design-decisions.md` opens with the decision-point total ("45 points: A1-A3, B1-B9, C1-C5, D1-D3, E1-E5, F1-F9, G1-G4, H1-H7"), and three reader-facing docs repeat it as prose: `README.md` ("all 44 language decisions"), `docs/README.md` ("44 points, A1-H6"), `AGENTS.md` ("全部 44 个决策点"). The total and the last range drifted by one decision (H7 exists as its own heading, and the A1-A3 bullets plus 42 sections sum to 45), and no gate counts the headings, so the next decision repeats it.

A gate that derives the count from the doc alone: count `^### [A-H]\d` headings plus the A1-A3 bullets, compare against the header's stated total and its ranges, and assert the three prose sites carry the same number. A `tools/` self-test fits the existing python guards; a ds-cli test can only read the docs and carries the same teeth.
