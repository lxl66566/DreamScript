---
id: reactor-fd-recycle-flake
description: The epoll fd-recycle pin chased a freed fd number across a shared test process and failed 8 of 10 plain `cargo test` runs
status: done
priority: 3
type: task
tags: [tests, reactor, race]
assignee: lane-testhygiene
created_at: 2026-12-04T22:40:00Z
updated_at: 2026-12-04T22:40:00Z
done_at: 2026-12-04T22:40:00Z
---

`a_recycled_fd_number_registers_cleanly_past_the_stale_map_row` dropped its socket and then bound listeners until the kernel reissued the freed number; in a shared `cargo test` process a sibling test claims that number first and the loop can never match it. Repro: `for i in $(seq 10); do cargo test -p ds-vm --lib; done` failed 8 of 10 at `assert!(recycled.is_some(), "the freed fd number recycles")`; the test alone with `--test-threads=1` passes, which is why nextest's one-process-per-test gate never showed it.
The recycle premise was also vacuous for the named property: a fresh fd's `epoll_ctl ADD` never fails EEXIST, so `register` never consults the token map; only a pre-ADD map check could produce a false refusal. The pin is now `a_stale_map_row_never_refuses_a_fresh_registration`: it seeds the row a deregister-less close leaves (`Epoll::seed_stale_row`, test-only), registers the fresh handle under another token, asserts the stale token is replaced, and asserts a live row under a different token still refuses. The pin reds on an injected pre-ADD map check (mutation-verified) and the ds-vm lib suite ran 12 of 12 green with default threads.
