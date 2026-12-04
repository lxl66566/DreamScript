---
id: package-tests-cache-env
description: Two ds-cli package unit tests staged different process-global `$DS_CACHE` roots, so a parallel run resolved the light graph against the replay test's empty store
status: done
priority: 3
type: task
tags: [tests, cli, race]
assignee: lane-testhygiene
created_at: 2026-12-04T22:40:00Z
updated_at: 2026-12-04T22:40:00Z
done_at: 2026-12-04T22:40:00Z
---

`the_light_key_entry_answers_the_heavy_graph_folds` and `a_replayed_generic_matches_the_own_declaration_s_instance_bytes` each wrote `DS_CACHE` to its own work-dir root and restored it, while `package::open` and `resolve_identities` read the variable through `ds_pkg::store::cache_root()`. Repro: `for i in $(seq 25); do cargo test -p ds-cli --bin ds -- package::tests::; done` failed 1 of 25 with `the heavy entry resolves: `app` demands `@dep` at 1.0.0, which the provider does not serve` — the replay test's root was staged over this test's store mid-window.
Both tests now stage one process-wide private root (`staged_cache()`, a `OnceLock` that publishes the root once and never restores it) and install into that root explicitly, so a concurrent sibling shares the store instead of replacing it. 30 of 30 runs green after the fix.
