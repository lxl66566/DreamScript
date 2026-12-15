---
id: ds-cli-gate-races
description: "Two pre-existing ds-cli gate races: the poison-drill test leaves the global CACHE_BYTES lock poisoned mid-run, and the net test rebinds a dropped free port"
status: done
priority: 2
type: task
tags: [planning, test-infra]
assignee: r19races
created_at: 2026-12-14T23:05:08.17857268Z
updated_at: 2026-12-15T03:32:03.120474058Z
done_at: 2026-12-15T03:32:03.120474058Z
---
## Facts (r19cliref gate, 2026-12-15)

Two pre-existing ds-cli test races trip every lane's `cargo test -p ds-cli` gate on this host, both reproducible at 6126cc22c and unrelated to lane work. One: `a_poisoned_tally_lock_still_accounts` (crates/ds-cli/src/run_cache.rs) plants a real poison on the global `CACHE_BYTES` mutex and clears it only at its own end, so under default parallel test threads `a_note_counts_the_sidecar_beside_its_artifact`'s `.expect("the tally locks")` can land inside the poisoned window and die with `PoisonError` — observed red in two of three parallel sweeps, always green under `-- --test-threads=1`. Fix shape: scope the poison drill to a local mutex, or have the drill clear the poison before any assert between the plant and the clear, or tolerate poison at the read the way `note_store_write` does (`unwrap_or_else(PoisonError::into_inner)`). Two: `a_scheduled_run_parks_its_connect_and_speaks_with_the_peer` (crates/ds-cli/tests/net_connect_run.rs `free_port`) binds an ephemeral port, drops it, then rebinds the same port — a free-then-race that loses to any concurrent binder on a shared host with `AddrInUse`; observed red once across three sweeps, a different net test each time. Fix shape: keep the first listener alive for the whole test (bind once, serve from it) instead of the drop-and-rebind.

## Beside these, not this card

The conformance red `the_log_analysis_program_buckets_traffic_and_services` is a tier-2 (JIT word1) trap — `callee expects 0 argument(s), 2 staged` at `m.update`, std/ambient.ds:571 — deterministic on hosts where word1 is available and pre-existing at 6126cc22c; it belongs with the word1 cards, recorded here only as a gate observation.

## Adjudications (r19races, 2026-12-15, machine-made)

Race 1: the poison drill stays -- the poison is the test's subject (a poisoned tally lock still accounts), so the fix isolates its blast radius rather than removing the drill. The tally update moves behind `note_into_tally(&Mutex<BTreeMap<PathBuf, u64>>, root, just_written, budget)`: the production `note_store_write` passes the global `CACHE_BYTES`, the drill passes its own instance and poisons only that. The process-wide lock is never poisoned by a test again. This is the one production-face touch the isolation needs (a parameterized seam, logic unchanged), written here before the edit per this card's red line.

Race 2: OS assignment wins -- a served listener binds port 0 once and holds it for the whole test, reading the real port off `local_addr`; the drop-then-rebind window disappears along with the re-pick loops (whose thief path could hang forever on an accept that never comes). The dead-port tests keep their free-then-drop -- a dead port is the subject there -- and their re-pick loops, with `a_dead_port_answers_the_refused_class`'s guard re-keyed on the source's own `failed` line instead of a diagnostic string that never reaches stdout.

Residual: pin, don't tolerate -- the README CLI table's prose stays hand-written, but the verb inventory is clap's, so one unit test beside the command definition asserts the table rows and the visible subcommands name each other exactly (help ⊆ rows, rows ⊆ help). Cheaper than the drift it catches; no generation step added to the README.

Race 3: the scratch-writing golden rides in a private dir -- the two spawn-capture golden tests (single-threaded and --multithread-executor) both run claims_spawn_capture_hooks.ds, whose handle_pass writes, reads back, and removes claims_spawn_capture_scratch.txt at the run's working directory, so two parallel test processes sharing the manifest directory race on that file and one removes it inside the other's read-back window ("file holds <unreadable>", observed red once across the full-gate rounds and reproduced 1-in-1 under a targeted -j 2 pair). Fix: run_golden_scratching sends the golden legs through run_golden_in_dir with a per-test support::guarded_dir working directory; the other goldens keep the manifest dir because the handler-inference corpus reads a fixed path relative to it. 25/25 green under the same targeted pair after, three full gates green.
