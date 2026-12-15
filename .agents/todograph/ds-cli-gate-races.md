---
id: ds-cli-gate-races
description: "Two pre-existing ds-cli gate races: the poison-drill test leaves the global CACHE_BYTES lock poisoned mid-run, and the net test rebinds a dropped free port"
status: open
priority: 2
type: task
tags: [planning, test-infra]
created_at: 2026-12-14T23:05:08.17857268Z
updated_at: 2026-12-14T23:05:08.17857268Z
---
## Facts (r19cliref gate, 2026-12-15)

Two pre-existing ds-cli test races trip every lane's `cargo test -p ds-cli` gate on this host, both reproducible at 6126cc22c and unrelated to lane work. One: `a_poisoned_tally_lock_still_accounts` (crates/ds-cli/src/run_cache.rs) plants a real poison on the global `CACHE_BYTES` mutex and clears it only at its own end, so under default parallel test threads `a_note_counts_the_sidecar_beside_its_artifact`'s `.expect("the tally locks")` can land inside the poisoned window and die with `PoisonError` — observed red in two of three parallel sweeps, always green under `-- --test-threads=1`. Fix shape: scope the poison drill to a local mutex, or have the drill clear the poison before any assert between the plant and the clear, or tolerate poison at the read the way `note_store_write` does (`unwrap_or_else(PoisonError::into_inner)`). Two: `a_scheduled_run_parks_its_connect_and_speaks_with_the_peer` (crates/ds-cli/tests/net_connect_run.rs `free_port`) binds an ephemeral port, drops it, then rebinds the same port — a free-then-race that loses to any concurrent binder on a shared host with `AddrInUse`; observed red once across three sweeps, a different net test each time. Fix shape: keep the first listener alive for the whole test (bind once, serve from it) instead of the drop-and-rebind.

## Beside these, not this card

The conformance red `the_log_analysis_program_buckets_traffic_and_services` is a tier-2 (JIT word1) trap — `callee expects 0 argument(s), 2 staged` at `m.update`, std/ambient.ds:571 — deterministic on hosts where word1 is available and pre-existing at 6126cc22c; it belongs with the word1 cards, recorded here only as a gate observation.
