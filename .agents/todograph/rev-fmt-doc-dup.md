---
id: rev-fmt-doc-dup
description: ds-fmt prints the doc lines above a single-line field list of a multi-line enum payload once per field
status: open
priority: 2
type: task
tags: [correctness, fmt]
created_at: 2026-11-30T04:28:47.702574084Z
updated_at: 2026-11-30T04:28:47.702574084Z
---
Found by the rev-fuzz-legs lane while writing the ds-fmt idempotence target, unfixed and pinned by an ignored regression test on lane/rev-fuzz (tmp commit 96892571); the minimal input is recorded in wt/rev-fuzz/HANDOFF.md under the experience data section. Fix the formatter so the doc run prints once, then un-ignore the regression test.