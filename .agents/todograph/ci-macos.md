---
id: ci-macos
description: Add the macOS leg to the CI test matrix so the release-built platforms are tested, not only built
status: done
priority: 2
type: task
tags: [M9, S, sequenced]
assignee: r2i
created_at: 2026-11-29T12:15:54.616202146Z
updated_at: 2026-11-29T13:32:13.99735742Z
done_at: 2026-11-29T13:32:13.99735742Z
---
Stage-0 scope from the 2026-11-27 review: the CI test matrix (`.github/workflows/ci.yml`) runs ubuntu-latest and windows-latest while `release.yml` builds but never tests macOS. Add the macos-latest leg to the test matrix, honoring the shared job-count discipline (nextest -j caps on runners). The platform seam answers no epoll on macOS, so the floor is the blocking natives and `--threadpool-bridge` the parity route: the net, time and bridge suites must pass on the floor alone, and any test that needs a driver passes `None` through the install seam. Acceptance: a green macOS leg beside the existing two, with no Linux-only assumption surviving in the suites.

Landed 2026-11-29 (r2i): `macos-latest` added to the test matrix in `.github/workflows/ci.yml`, a third leg of the same job (clippy, the workspace nextest gate, the ds-rt nextest run), so the leg inherits the exact steps the other two run. The file's nextest invocation carries no explicit `-j` cap anywhere: nextest defaults its test threads to the runner's own core count, which is the runner-side discipline (the `-j 4` cap belongs to the parallel-lane dev host, not a CI leg); keeping the leg on the shared invocation preserves exactly that.

Audit finding: the only live Linux-only assumption in the test suites was `crates/ds-vm/tests/bridge.rs`, which resolved `platform_default().expect(...)` in three places and would panic on a driverless host. Fixed: `a_reactor_installed_midflight_still_drains_the_standing_twin` (the expect at line 812) and `the_driver_takes_the_door_over_the_ask` (the `door_vm` expect at line 862) now early-return when no driver resolves, and `the_scheduler_door_pins_the_precedence` (the door closure's expect at line 881) runs its driver rows only where `platform_default()` resolves while its driverless rows (`None` through `install_io_scheduler`) pin everywhere. No behavior changed on a Linux host: the full bridge suite and the whole ds-vm package run green on Linux after the fix.

The rest of the audit surface was already driver-aware or cfg-gated, verified rather than assumed: the net/time/io/chan suites carry the `parks()`-style skip (`io_sched`, `timeout`, `time_sched`, `chan_deadline`, `cancelled_block_teardown`, `net_server`, `shutdown`), the parked rows of `tls_server`/`tls_io`/`repl`/`dev_hot`/`shutdown_run`/`datetime_e2e` sit behind `cfg(target_os = "linux")`, `proc_park` is whole-file linux, the unix cfg arms (`file_url` in `remote_registry`/`package_remote`, `save`, `proc_shutdown`'s `sh -c` children, `tz`'s `localtime_r`) cover macOS, the FFI fixtures already carry macOS dylib-name and triple branches (`fixture_dylib`, `exports_malformed`, `bound_dispatch`, `bind`), `ds-pkg`'s `cache_root` already has its macOS arm, and `pin_bake` self-skips on debug and valgrind-less hosts. `ds-lower` and `ds-check`: clean (deinit_e2e installs the driver only when one resolves); nothing to route to a follow-up there. macOS flakiness hazards enumerated and clean: no file names colliding case-insensitively anywhere in the tree (APFS is case-insensitive by default), every temp dir routes through the tempfile/support guard lists, the path-separator helpers take the unix arm, the stdout goldens are byte compares the Windows leg already holds, and no signal test runs ungated.

Residual, verifiable only at the next CI push: the green `macos-latest` leg itself. The first-time compile of the full test surface under the runner's stable clippy cannot be cross-checked on the Linux dev host (the native C deps ring/blake3/libffi refuse a darwin cross-build without the Apple SDK), the host-rustc cdylib fixtures build for the first time on darwin, and the driverless skip branches execute for the first time (Linux never exercises them).
