---
id: review-register-intake
description: Intake the remaining uncovered findings from the 2026-12-11 review register into todograph cards and fix the stale benchmarks README tier-2 claim
status: done
priority: 2
type: task
tags: [docs, todograph, hygiene]
assignee: lane-intake
created_at: 2026-12-10T19:51:56.467752275Z
updated_at: 2026-12-10T20:32:22.250329721Z
done_at: 2026-12-10T20:32:22.250329721Z
---
## Current state
docs/reviews/2026-12-11-language-and-dx-review.md section 7. Already carded elsewhere or by the parallel lanes: copyable-claim-spend-early-deinit, http-default-port-scheme, cross-file-generic-ds4030, contained-union-question-hint, tier2-entry-osr-plan, test-main-composition-model, jit-tier2-real-body-faces, word1-calls, a2-demanded-one-body-union, box-borrowed-read-early-fire (done).

## Next slice
Create cards for the uncovered register findings that survive triage against existing cards: tuple projection (p.0/nested patterns), path helpers/cwd/rename, match near-miss binder warning, REPL container rendering, ds new skeleton, package-root support for check/fmt/info, trap backtrace cap, source-level socket deadlines, TLS server config seam, HTTP server surface, loop/spawn narrowing, tail-position borrow refusal, JSON member-path errors, cancellation starvation/fairness, nursery deadlock misreport. Skip or fold duplicates; mark parked ones as such. Also fix benchmarks/README.md's stale claim that the CLI cannot arm tier 2 (finding #25).

Triage complete (2026-12-11, lane-intake, machine-made): 18 cards created - tuple-projection (P1), net-source-socket-deadlines (P1), http-server-surface (P1), path-fs-helpers, match-nearmiss-binder-warning, trap-backtrace-cap, tls-server-config-seam, narrowing-loop-spawn-bodies, tail-borrow-refusal, cancel-fairness-starvation, nursery-deadlock-misreport, package-root-check-fmt-info (P2), scripting-stdlib-gaps, ds-new-skeleton, repl-container-render, json-parse-error-member-path, bench-readme-tier2-flag-stale, pkg-scoped-name-import (P3, parked). Evidence appended to existing cards instead of duplicating: review #27 (tier-2 closure regression, no user-facing coverage diagnostic) onto jit-tier2-real-body-faces, review #28 (multi-word union str/show over optional-bearing records and containers) onto a2-demanded-one-body-union. Skipped as covered/documented: review #23 @std breadth and publish/index (documented boundary; logging rides card 166, regex/glob deferral rides card 101), the 256-slot cap (records on corpus-real-programs and pitfalls only - note: no open card carries the raise-or-split and slot-budget-diagnostic slice), REPL heap rendering partly accepted on a7-cli-print-result-string. The description's benchmarks README fix became bench-readme-tier2-flag-stale because this lane was restricted to .agents/todograph files and could not edit the README.
