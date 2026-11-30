---
id: r1-ambient-unify
description: C1 the ambient compositions disagree (check green, run red) - one composition everywhere; B1 the tutorial's headline fences are pinned refused
status: in_progress
priority: 0
type: task
tags: [review-2026-12-01, stdlib, tutorial]
assignee: lane-e
created_at: 2026-11-30T21:40:55.779402083Z
updated_at: 2026-11-30T21:41:46.287507164Z
---
Lane r1-ambient (sp-e), worktree wt/r1-ambient, branch lane/r1-ambient.
Review source: docs/reviews/2026-12-01-full.md items C1, B1.
- C1 RULING (manager): one composition everywhere. check/REPL/LSP compose the same ambient face ds run does - the session shape retires (or aliases the merged composition), so lookup_type("config") answers in every front end and the "check green, run red" family dies. Files: crates/ds-stdlib/src/lib.rs:279-311 and the tests at lib.rs:1398-1403 (flip to the new truth), the ds-cli session assembly, ds-query/ds-lsp smoke where the shape leaks. Keep the diff at composition level only - no caching or perf work this round.
- B1: docs/en/tutorial.md "Errors and extraction" depends on config and is golden-pinned refused; control-flow/2 uses parse_error/bad_number which do not exist in ambient. With the unified composition, fix the fences to real names and re-pin crates/ds-cli/tests/goldens/tutorial_fences.golden. The remaining deliberately-refusing pedagogy fences must be distinguishable from broken content: check the golden format and add a marker convention (a fence-header marker the test asserts) if none exists; every remaining refused fence needs the marker.
Constraints: do NOT touch docs/en/reference.md (owned elsewhere), do NOT regen ambient artifacts unless ambient.ds content changes (composition is Rust-side; it should not), do NOT touch README.md or examples/.
Verify: flock -s /tmp/myflock.lock timeout-bounded nextest -p ds-cli --test tutorial_fences, the package/session tests, and ds-stdlib; manual: the tutorial's headline snippets pass ds check and ds run from a clean file.
