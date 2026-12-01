---
id: windows-e2e-residual
description: "Windows e2e residual: 24 failures left after the 2026-12-01 repair round; driverless-floor race semantics and platform shapes the CI matrix never saw green"
status: done
priority: 2
type: task
tags: [M5, windows, e2e]
assignee: main
created_at: 2026-12-01T10:02:05.7202453Z
updated_at: 2026-12-01T10:22:33Z
done_at: 2026-12-01T10:22:33Z
---
The 2026-12-01 local Windows run (after the Windows clippy/link/tz repairs) of `cargo nextest run --workspace --all-features --no-fail-fast`: 3512/3602 passed, 24 failures remain after regenerating the ambient dsmod artifact (which fixed 66 artifact-identity failures caused by comment edits folding into BUILD_ID). Note: `timeout_surface` and `tutorial_fences` also fail on ubuntu CI, so they are platform-independent regressions on main, not Windows-specific.

## Fixed (2026-12-01, this round, verified locally on Windows)

- A+B (16): `sleep_fn` unconditionally parks on the deadline wheel (`ds-vm/src/native/io.rs`): the timer-only wait needs no reactor, and the old blocking twin on the driverless floor pinned the single-thread executor, so timer races never cut their racers (fallback 11, late ran on, arrival order inverted, the timed-out recv cut tripping value.rs's placed-write assert). ds-vm 616/616 green, ds-cli conformance/tutorial_fences/examples/select/chan/reentry_bound/net_server_run 105/105 green.
- C1: `canonicalize_bare` (ds-pkg dir.rs) strips Windows' `\\?\\` verbatim prefix; path-dep store keys and `path_dirs()` compare in the caller's bare spelling.
- C2: dsi_surface rename test echoed its own didOpen URI spelling for the reply's document edits (the Linux-only doubled-slash assumption); now the same construction names them on every platform.
- D1: the CLI body runs on a 64 MiB-stack thread: 40-level nested container drives must answer the structured `ReentryOverflow` trap before Windows' stack probing aborts (0xC00000FD) the small default reserve.
- D2: the expired-accept-bound test spawns `ds run --threadpool-bridge` (inert beside a driver) so the parked accept can be cut on the driverless floor.
- D3: Windows hands an accepted socket the listener's non-blocking mode (Unix does not), so the blocking accept-tls handshake read WouldBlock'd instantly and reported the 30s expiry at once; `Listeners::accept` and the bridge's `accept_twin` restore the accepted stream to blocking form. tls_server/net_server/net_io suites green.
- E: the three io_sched tests (pump-drains-scheduler, cancelled-nursery cut, eager-child wake) now keep the file's own `parks()` skip discipline; the wheel-driven pump test also passes driverless thanks to the sleep fix.
- Regenerated the ambient dsmod artifact (BUILD_ID folds the source trees, so every ds-vm/ds-cli source edit requires `cargo run -p ds-cli --example gen-ambient-dsmod` before the conformance suites run).

## A. Platform-independent golden drift (2, fails on Linux CI too)
- `ds-cli::conformance the_timeout_surface_races_answers_and_handles_the_deadline`: golden expects `fallback 12`, run answers `fallback 11`.
- `ds-cli::tutorial_fences every_tutorial_fence_answers_its_pinned_outcome`: the Concurrency fence (docs/en/tutorial.md:602) pinned outcome drifted.

## B. Driverless-floor race semantics (13: chan x2, select x2, timeout x6, examples x1, deinit_e2e x2)
Windows installs no readiness driver (`platform_default()` is Linux epoll alone), so these run the blocking-natives floor. Failures: arrival order inverted (`race_combinators` answers `first 2` for `first 1`), cut continuations run (`the_deadline_wins`: "late ran on"), and worst: the timed-out recv cut path hits the VM debug assert `value.rs:661` "a placed write matches its slot's static type" inside the ds child — a real invariant violation on the driverless cut path, not assertion sensitivity. The macOS CI leg is meant to pin this floor but main's CI has been red too long to see it.

## C. Windows path shapes (2)
- `ds-pkg::resolve a_path_dep_resolves_from_source_through_the_store_keys`: `canonicalize()` answers the `\\?\\` verbatim prefix (`\\?\\Z:\\Temp\\...`), the test expects the bare form.
- `ds-cli::dsi_surface ds_lsp_serves_the_cross_package_rename_from_a_path_deps_cached_dsi`: LSP rename edits keyed by `file://Z:/...` drive-letter URIs do not match the expectations.

## D. Windows process semantics (3)
- `ds-cli::reentry_bound` (x2): expects the trap to answer exit 1, the process dies 0xC00000FD (stack overflow) instead — deep-nest reentry trips Windows stack probing before the trap.
- `ds-cli::net_server_run an_expired_accept_bound_answers_the_timed_out_class`: the expired accept answers stdout `timeout` but the test expects a different bound/class mapping on the driverless floor.
- `ds-vm::tls_server a_blocking_tls_server_serves_a_rustls_client`: the blocking accept-tls twin times out after 30s on Windows.

## E. Mock-reactor pump semantics (3 io_sched)
- `a_pump_that_drains_the_scheduler_answers_spent`, `a_cancelled_nursery_cuts_its_world_parked_child`, `an_eagerly_started_child_feeds_the_parked_joiners_wake`: the child resume call answers `I64(0)` instead of `Tag(251)`; scheduler pump behavior differs off-Linux.

Related: 79 (the threadpool bridge for macOS/Windows parity), 164 (the macOS CI leg).