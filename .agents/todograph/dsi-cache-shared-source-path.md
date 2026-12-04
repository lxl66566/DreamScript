---
id: dsi-cache-shared-source-path
description: The ds-cli dsi_cache tests staged every fixture source at one pid-keyed path, so parallel compiles read a sibling's truncated write and answered "no lowerable `main` entry"
status: done
priority: 3
type: task
tags: [tests, cache, race]
assignee: lane-testhygiene
created_at: 2026-12-04T22:40:00Z
updated_at: 2026-12-04T22:40:00Z
done_at: 2026-12-04T22:40:00Z
---

`write_source` staged `<tag>.ds` under one `ds-cli-dsi-src-<pid>` directory for every test in `crates/ds-cli/src/dsi_cache.rs`, so the round-trip, equivalence, determinism, and drift tests truncated and rewrote one file while a sibling compiled it. Repro on the old helper: `for i in $(seq 20); do cargo test -p ds-cli --bin ds -- dsi_cache::tests::; done` failed 2 of 20 runs with `compiles: no lowerable `main` entry in the package` — the compile read the prefix between a sibling's truncate and write.
The helper now mints a per-call directory (`ds-cli-dsi-src-<pid>-<counter>`) and keeps `<tag>` as the file stem the cache key folds, so no two calls share a path. The pin `every_staged_source_owns_its_path` fails deterministically on the old shared path (`assert_ne!` on the two returns) and the module ran 20 of 20 green after the fix.
