---
id: nextest-override-name-rot
description: The nextest slow-bound overrides name tests by hand, so a retitled test silently loses its bound; the durable target-scoped form is unmeasured
status: done
priority: 3
type: task
tags: [M9, testing]
created_at: 2026-12-04T10:02:48.314242922Z
updated_at: 2026-12-04T10:31:00.808438088Z
done_at: 2026-12-04T10:31:00.808438088Z
---
`.config/nextest.toml`'s overrides select tests by hand-typed names, so a retitled test dropped its bound silently: the bind roster carried `a_moved_handle_parameter_refuses_the_run` after that test had become `a_consuming_handle_parameter_hands_the_resource_over`, and its `an_extern_call_into_a_bound_artifact_keeps_its_lowering_refusal` had vanished earlier.

## Measured (2026-12-04, lane nextestroster)

Debug profile, this host, shared lock, `NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 cargo nextest run ... --message-format libtest-json` reading each test's `exec_time`. Top offenders at `-j 4`:

| test | exec_time |
| --- | --- |
| `ds-lower::fuzz_exec_gen repeated_generated_programs_answer_their_oracle` | 29.720s |
| `ds-lower::fuzz_exec_gen generated_programs_answer_their_oracle` | 25.375s |
| `ds-cli::run a_runaway_comptime_loop_answers_the_step_budget_at_the_run` | 18.536s |
| `ds-vm::fixtures mutual_even_odd_at_ten_million_runs_at_constant_stack` | 16.806s |
| `ds-vm::fixtures mutual_even_odd_across_two_modules_at_ten_million_runs_at_constant_stack` | 16.722s |
| `ds-vm::calls dispatch_tails_slide_through_the_frame_reuse_transfer` | 14.600s |
| `ds-cli::package a_cross_module_tail_transfer_runs_a_ten_million_hop_loop_over_a_linked_package` | 9.116s |
| `ds-cli::multithread_executor_run the_flag_rides_the_batch_on_worker_threads` | 7.487s |
| `ds-cli::multithread_executor_run the_flagged_run_answers_the_plain_bytes` | 7.404s |

The compile-bearing e2e targets, whole target at `-j 1` (serial maxima): `ds-cli::bind` 31 tests, max 0.283s, sum 5.036s; `ds-cli::bind_linked` 2 tests, max 0.163s; `ds-ffi::fixture_dylib` 4 tests, max 0.099s; `ds-vm::bound_dispatch` 13 tests, max 0.083s. The roster's own entries serial: `a_bound_artifact_reports_its_exported_c_symbols` 0.143s, `the_artifact_flag_selects_one_bound_library` 0.139s, `a_missing_artifact_refuses_the_bind` 0.128s, `the_marshaled_pair_answers_copy_into_the_interpreter_heap` 0.187s, `the_deinit_carrying_handle_answers_over_the_installed_artifact` 0.184s, `a_consuming_handle_parameter_hands_the_resource_over` 0.187s, `a_cut_child_fires_its_minted_handles_deinit_on_both_drives` 0.208s.

## Landed

Every compile-bearing e2e test does shell the host rustc for its fixture cdylib, but the compile costs ~0.1-0.2s, so the four 120s overrides sat ~400x over a measured 0.283s ceiling while the profile default already allows 60s slow / 120s kill (~200x headroom over that ceiling). The bind-family roster, `binary(bound_dispatch)` and `a_cut_child_fires_its_minted_handles_deinit_on_both_drives` are therefore deleted rather than widened: a target-scoped filter would hand the wide bound to 50 sub-second tests, and an absent override cannot rot at all. The TCO roster keeps its 120s (measured 9-30s, ~4x headroom).

The surviving name-keyed predicates are gated: `crates/ds-cli/tests/nextest_profile.rs` resolves `.config/nextest.toml` at run time, extracts every `test(NAME)` / `binary(NAME)`, and reds unless the name answers a `#[test]`/`#[tokio::test]` declaration under a crate's `tests/` or a `tests/<name>.rs` target — so a rename must move its bound in the same edit, and the workspace nextest gate is the one that says so.

2026-12-04: the card's either/or carried no branch for "the named subset is not heavy at all"; the measurement is that branch, and the round took it (delete the compile-bearing overrides, gate the names that must stay keyed).

Landed in 7ab2b1e5: `.config/nextest.toml` drops the compile-bearing 120s overrides and `crates/ds-cli/tests/nextest_profile.rs` reds on a filter naming no live test.
