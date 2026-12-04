---
id: parse-worker-force-panic-race
description: Two ds-parse worker tests toggle a process-global FORCE_GRAMMAR_PANIC flag, so parallel test threads race and the panic-path pin flakes
status: done
priority: 3
type: task
tags: [parse, tests]
assignee: lane-parseworker
created_at: 2026-12-04T13:27:15.122913755Z
updated_at: 2026-12-04T13:29:40.474824Z
---

The flag is per-test now: `FORCE_GRAMMAR_PANIC` is a test-only thread-local read when `run` mints a job, and `serve` panics only for the job that carries the flag. A worker is cached per caller thread, so the caller thread's flag scope is the worker's scope; no process-wide static or serialization is needed.
The pin `a_forced_panic_stays_on_its_own_job` runs a forced job and a normal job on two caller threads across 64 barrier-synched rounds and asserts each answers its own outcome; on the old global flag it fails (one thread steals the other's panic). `cargo test -p ds-parse` runs without `--test-threads=1`, green over repeated runs.
