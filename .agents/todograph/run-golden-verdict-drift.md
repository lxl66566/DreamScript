---
id: run-golden-verdict-drift
description: Nine package run-goldens are red at clean HEAD - the binary prints an int answer the goldens do not expect; decide contract vs regression and go green
status: in_progress
priority: 0
type: task
tags: [review-2026-12-01, cli]
assignee: lane-ad
created_at: 2026-12-01T00:34:06.965980796Z
updated_at: 2026-12-01T00:34:07.00982406Z
---
Found by lane d5imp during integration verification: nine crates/ds-cli/tests/package.rs run-golden tests are red at clean HEAD (package.rs:334/401/587/736/799/891/1145/5780/5974) - the run goldens miss one stdout line (the binary prints hi/42/0 where the golden pins hi/42). Diagnose which side is the intended truth: the entry-verdict ruling says a unit answer exits 0 silent and --print-result is the explicit switch, so a printed 0 on a default package run is either (a) a deliberate package-run contract the goldens predate - update the goldens through the house flow and note the contract in the test module doc, or (b) a regression from a merged round - find the guilty commit (git log -S / bisect the packages) and restore the silent answer. Ruling depends on what the contract is: read status.md's verdict row and the run.rs drive code before deciding; if ambiguous, prefer (b) - silence is the ruled default. Whatever you choose, the nine tests must go green with the semantics documented.
