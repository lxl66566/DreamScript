---
id: rev-fmt-doc-dup
description: ds-fmt prints the doc lines above a single-line field list of a multi-line enum payload once per field
status: done
priority: 2
type: task
tags: [correctness, fmt]
assignee: lane-fmt-doc-dup
created_at: 2026-11-30T04:28:47.702574084Z
updated_at: 2026-11-30T18:16:19.102243612Z
done_at: 2026-11-30T18:16:19.102243612Z
---
Found by the rev-fuzz-legs lane while writing the ds-fmt idempotence target, unfixed and pinned by the ignored regression test `doc_run_over_hybrid_payload_duplicated` in `crates/ds-fmt/tests/fuzz_fmt.rs` (landed on main in 7d22abcd, the test itself carries the minimal input). The comment-budget gate in the same file skips `///`-carrying sources until the fix lands. Fix the formatter so the doc run above a single-line field list of a multi-line enum payload prints once, then un-ignore the test and restore the budget assertion over `///`-carrying sources.
