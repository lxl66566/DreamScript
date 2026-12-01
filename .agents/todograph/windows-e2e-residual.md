---
id: windows-e2e-residual
description: "Windows e2e residual: 24 failures left after the 2026-12-01 repair round; driverless-floor race semantics and platform shapes the CI matrix never saw green"
status: open
priority: 2
type: task
tags: [M5, windows, e2e]
created_at: 2026-12-01T10:02:05.7202453Z
updated_at: 2026-12-01T10:02:05.7202453Z
---
The 2026-12-01 local Windows run (after the Windows clippy/link/tz repairs) of `cargo nextest run --workspace --all-features --no-fail-fast`: 3512/3602 passed, 24 failures remain after regenerating the ambient dsmod artifact (which fixed 66 artifact-identity failures caused by comment edits folding into BUILD_ID). Note: `timeout_surface` and `tutorial_fences` also fail on ubuntu CI, so they are platform-independent regressions on main, not Windows-specific.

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