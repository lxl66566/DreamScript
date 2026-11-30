---
id: rev-main-verdict
description: "The entry answer is the program's verdict: int answers become the exit code, failure-family members report, all else is data"
status: done
priority: 2
type: task
tags: [runtime, cli]
assignee: lane-main-verdict
created_at: 2026-11-30T14:26:39.625609745Z
updated_at: 2026-11-30T19:01:19.709645062Z
done_at: 2026-11-30T19:01:19.709645062Z
---
Ruled 2026-11-30 by the author (the rev-main-fail-exit decision closes into this card): the entry function's answer is the program's verdict, the classification keyed on the entry's declared return type carried into the drive, never guessed from the raw answer words. A declared `()` answer exits 0 silent; a declared `int` answer is the exit code — a value outside 0..=255 clamps to 255 (the exit() channel's precedent), and under `--print-result` the value still prints, printing and the verdict orthogonal; a member of the standard failure family (io_err, net_err, parse_err, utf8_err, plus the open error box's box_err) landing on the boundary renders exactly like the folded script entry — the failure line the total spelling prints plus the armed error trace, exit 1 — closing the silent exit-0 leak; every other value is data (prints under `--print-result`, exits 0), so a bool-answer, record-answer, or custom-union entry never becomes an exit code or an error. The exit-1 verdict is externally indistinguishable from a trap; the process-face contract documents it.

Implementation notes from the manager's analysis (verify before trusting):
- The drive (`resolve_and_drive` in `crates/ds-cli/src/run.rs`) classifies the answer by raw words alone today: the platform failure tag tables, the inert I64(0) unit, print otherwise; the entry's declared return type does not reach the drive path — the wiring is the main new work, whatever seam is cheapest (the loaded module's function table signature, or the analysis side).
- Failure-member identification must resolve the run module's own atoms against the failure families and reuse the folded-entry boundary's renderer (the failure line plus `print_error_trace`) so both entry shapes behave identically.
- The ambient seal reseats after any run-path byte move in ds-cli or ds-stdlib (fmt included): rerun gen-ambient-dsmod before the suite.
- Fixture sweep: all 30 examples declare `-> ()` and are unaffected; audit e2e fixtures driving a written main with a non-zero int answer and re-pin to the verdict contract.
- Tests: the same failure over the script entry and a written main renders identically; int verdicts at 0, 1, and over 255; a bool-answer entry stays data; a custom-union or record answer stays data; each failure family's member reported once.

Constraints: worktree wt/main-verdict, branch lane/main-verdict off main; every cargo under `flock -s /tmp/myflock.lock`, build -j 6, nextest -j 4, no bench; no push, no merge into main; `.agents/todograph` untouchable; Conventional Commits with tests and docs riding the feature commit.
