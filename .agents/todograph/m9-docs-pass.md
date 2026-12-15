---
id: m9-docs-pass
description: "The M9 docs pass: tutorial read-through as the explainability-budget proof, reference coverage census, errors sanity"
status: open
priority: 2
type: task
tags: [M9, docs]
created_at: 2026-12-14T22:07:40.061826826Z
updated_at: 2026-12-14T22:07:40.061826826Z
---
M9's docs pass names the tutorial as the explainability-budget proof; the infrastructure exists (the fence gate runs the tutorial's sampled faces, reference.md and errors.md regenerate from the diagnostic registry with the review step, error entries link their tutorial sections, the conformance-coverage matrix audits corpus faces) but the pass itself has never run: no lane has read tutorial.md end to end against the current surface, and reference.md's coverage against the declared surface is asserted by generation alone.

The slice: a fresh-lane docs pass, evidence-gathering first, silent fixes none.

Accept:
- The tutorial verdict lands: tutorial.md read end to end, every sample run through the fence gate, every claimed refusal reproduced with its code, and the explainability budget judged — the tutorial still explains the whole language in its current length, or the sections that break the budget are named with the surface bloat they carry.
- The reference census lands: every declared ambient extern/member row and every CLI verb appears in reference.md (the census mechanical where possible — the generator's own row count beside the rendered table count), drift gate green.
- The errors sanity lands: each DS code renders exactly once, every tutorial link resolves.
- Each gap files its own card; the pass lane fixes typos only, never surface or semantics.
