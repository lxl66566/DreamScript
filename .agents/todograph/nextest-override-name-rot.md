---
id: nextest-override-name-rot
description: The nextest slow-bound overrides name tests by hand, so a retitled test silently loses its bound; the durable target-scoped form is unmeasured
status: open
priority: 3
type: task
tags: [M9, testing]
created_at: 2026-12-04T10:02:48.314242922Z
updated_at: 2026-12-04T10:02:48.314242922Z
---
`.config/nextest.toml` selects the slow-bound overrides by hand-typed test names. A retitled test silently drops its bound and falls back to the default 60s slow / 120s kill: the bind leg's list carried `a_moved_handle_parameter_refuses_the_run` after that test became `a_consuming_handle_parameter_hands_the_resource_over`, and the same list's `an_extern_call_into_a_bound_artifact_keeps_its_lowering_refusal` had vanished earlier. Nothing in the gates reads the two sides against each other.

The durable form is a target-scoped filter (`binary(bind) or binary(bind_linked) or binary(fixture_dylib)` — every test there shells the host rustc for its fixture cdylib), which cannot rot with a rename. It is not landed because it widens the kill bound for the whole target (~40 tests in `bind.rs`) and the current roster is unmeasured: no per-test duration table exists, so there is no evidence the named subset is the subset that needs the bound.

What the round needs: measure the debug-profile durations of the compile-bearing e2e targets (`NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 --message-format libtest-json` gives an `exec_time` per test), then either land the target-scoped filters with the measured ceiling that justifies them, or keep the roster and add a cheap gate that every `test(...)` name in the profile matches a live test.
