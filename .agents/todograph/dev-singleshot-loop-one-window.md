---
id: dev-singleshot-loop-one-window
description: "ds dev without --hot drives one suspension-requested window: a loop-carrying main yields at its first backward branch and never completes, silently"
status: done
priority: 2
type: task
tags: [ds-cli, dev]
assignee: lane-devloop
created_at: 2026-12-08T22:17:09.302740493Z
updated_at: 2026-12-08T22:30:45.114952623Z
done_at: 2026-12-08T22:30:45.114952623Z
---
Found by lane-clit2 (2026-12-09) writing the tier-2 flag's dev acceptance row: `DevSession::drive` (`crates/ds-cli/src/dev.rs:664`) opens every window with `vm.request_suspend(fiber)`, and the requested suspension parks the entry at its next backward branch — the hot loop's cadence door. The single-shot path (`dev()`, the `if !args.hot` return) runs exactly one `round` and exits `SUCCESS` when the window's yield was clean, so a main whose body carries a `while` (any loop) prints its pre-loop output alone and truncates: `fn main() { var i = 0; while i < 3 { i += 1 }; println("done") }` answers empty stdout, exit 0, on this branch's binary with no flag involved. `ds run` and `ds test` complete the same scripts. Fix directions: the single-shot drive skips the suspend request (drive to completion like the run path, the watch windows keeping their cadence only under `--hot`), or the single-shot tail resumes a suspended entry until it answers. Pin: the loop script's full output under `ds dev file.ds`, no `--hot`. Repro spelled in crates/ds-cli/tests/tier2_run.rs's history (the row now pins a loop-free script so the suite stays honest).

## Ruling (2026-12-09, machine-made)

Direction (a): the single-shot drive arms no suspension request and runs the entry to completion; the hot loop keeps its per-window arming. Rationale: `ds dev` without `--hot` is documented and understood as "run once and exit" (the `hot` flag's own help, the run/test precedent), so a silent truncation at the first backward branch defies the user expectation; the implementation surface is a two-site gate on the existing `request_suspend` calls keyed off a session field set from `args.hot`, while direction (b) would need a resume-until-answered tail duplicating `finish`'s report/trap/park handling outside the round (or one host round-trip per loop iteration if it re-armed per resume); the hot window assembly is untouched, so every `--hot` cadence property survives unchanged. The existing `budget` split (`args.hot.then_some(poll)`) already distinguished the faces but `poll_ms 0` would alias it, so the gate is an explicit session field.

## Landing (2026-12-09)

- `crates/ds-cli/src/dev.rs`: the `DevSession.hot` field; `drive` and `pump` arm `request_suspend` only under it (a WorldParked state is only reachable between hot windows — the single-shot blocking drive resolves its parks inline); docs updated on the module header, `round`, `drive`, `pump`, and `dev`.
- `crates/ds-cli/tests/dev_once.rs` (new): the repro pin (`ds dev loop.ds`, no flag, answers `done\n()\n` with exit 0 and a quiet stderr; `ds run` the same script answers `done\n`) and the byte-parity pin (an int-answer script: `ds run --print-result` vs `ds dev` identical stdout, stderr, and status).
- `crates/ds-cli/tests/tier2_run.rs`: the stale loop-free rationale rewritten (the one-shot drive no longer requests a suspension; the row keeps pinning the tier-2 ask).
- Verification: `cargo nextest run -p ds-cli -j 4` 961/961 (every dev_hot window pin green, the tier2 dev row green), clippy `-p ds-cli --all-targets -D warnings` green (`DevSession` carries a `struct_excessive_bools` allow beside its justification, the scheduler.rs precedent), `cargo fmt -p ds-cli` green.
