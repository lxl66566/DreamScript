---
id: replaudit-residuals
description: "REPL audit residuals landed: the transcript split, the persisted history, and the non-interactive exit status (the fn row closed by replswap-identity-rename)"
status: done
priority: 2
type: task
tags: [audit, repl, cli]
assignee: lane-r1-repl
created_at: 2026-12-04T09:10:00Z
updated_at: 2026-12-04T21:05:54.82322768Z
done_at: 2026-12-04T21:05:54.82322768Z
---
Lane replaudit, worktree wt/replaudit, branch lane/replaudit. Residuals closed by lane replresidual, worktree wt/replresidual, branch lane/replresidual.

Landed:

- The continuation scan reads every non-code region: a `/* ... */` comment spans lines and carries no bracket (a `)` inside a commented-out shape opened a submission that swallowed the lines after it), a raw string spans lines (its first line alone used to submit and report an unterminated string), and a `:`-led line stays content inside either. End of input inside an open submission drops the unfinished text instead of submitting it, which had the parse blame the session wrapper's own `fn main() {`.
- A submission carrying no code joins no submission: a comment-only line committed a statement the lowered `main` body did not hold, so every later resume read another statement's value end and a following `1 + 1` answered `0` behind a clean check, while a `// note` tail became the answer wrapper's own initializer.
- `:drop` of a declaration a surviving line references refuses and names that line, instead of removing the block and leaving every later submission's check to report the dangling name (the session was unrecoverable without `:reset`).
- The continuation contract is no longer depth alone (lane replresidual): a line a trailing operator, assignment, range, or arrow leaves open keeps reading, so `const x =` asks for its value line and `1 +` for its operand instead of refusing at once. The reader mirrors the parser's own dangling-tail rule (a trailing operator continues onto the next line) and needed no grammar verdict, so no ds-parse seam was opened for it.
- A dropped binding stops blocking the declaration its initializer named (lane replresidual): a `:drop`ped line keeps its initializer text, which used to refuse that declaration's drop forever. The `:drop` placement record now keys on (statement position, binder name) instead of spans — a drop edits the text and shifts every later span, so two drops in a row lost the second binding's frame words and its deinit fired at the session end instead of at its drop. A drop whose only blockers are dead lines re-spells the dead spelling to `__repl_dropped_decl_<n>` and renames the declaration in place; identifier-only edits move no slot, where a removal moves every later binder (pinned by the placement test). The block keeps serving the dead line through the swap's content-identity arm, so the fix is gated to `struct`/`enum`/`tag`/`type` and a `fn` drop blocked only by dead text refuses up front with that constraint in prose.

Residuals, each with its site:

- The `fn` half of the dead-text drop belongs to the module swap's identity judge, not to the REPL: carded as the decision `replswap-identity-rename`, with the live repro (a dropped `twice` row refused the next install as a would-be misroute) beside the constructor kind's passing run.
- Stream split: the banner, every rendered diagnostic (`check_clean`), a lowering refusal (`Failure::lower`), the splice/install refusals, and every trap report print to stdout, while `ds check` renders its diagnostics and `ds run` its trap report on stderr. A piped `ds repl` therefore mixes chrome and diagnostics into the answer stream. Decide whether the session's transcript splits: stdout for answers, program prints, and `:`-command replies; stderr for the banner and diagnostics. The cost the split pays: the trap tests pin the report's ordering against the trapped round's own deinit prints, which two streams cannot compare (the ordering is what proves the hook fired once at the rollback, so the split needs that assertion re-spoken as a single-stream snapshot).
- History is in-memory only (rustyline's store, 100 entries, consecutive duplicates dropped): every session starts empty, so up/down recall never crosses an exit. Persisting needs a directory policy — the resolvable cache root as the home, a session that resolves none keeping the in-memory store — plus `load_history` at the editor's construction and `append_history` at the session end.
- Ctrl-C while a submission computes kills the process: the VM holds no step budget to observe an interrupt at (the module doc's own boundary), so a runaway loop in a session is unrecoverable and the prompt's interrupt event never arrives.
- A piped session exits 0 whatever its submissions answered — a rejected line, a trap, a refused `:drop` all leave the status clean, where `ds check` exits 1 on any diagnostic. Decide whether a non-interactive session reports its rounds' failures.

Landed (lane r1-repl, 2026-12-05):

- The transcript splits: stdout carries the session's own output (the answers, the program's prints, the `:`-command replies), stderr the banner and every failure report — the rendered diagnostics (`check_clean`), a lowering refusal (`Failure::lower`), the splice/install refusals, the trap reports, and the refusal text of a drop or a command (`cannot drop`, `no binding`, `usage:`, `unknown command`) — so a piped `ds repl` reads the answer stream alone, the way `ds check` renders its diagnostics and `ds run` its trap report. The trap tests' cross-stream ordering pins (the report ahead of the trapped round's own deinit prints, the hook-fires-once-at-the-rollback proof) re-spoke as single-stream snapshots: the e2e `session` helper captures both pipes into one append-mode file, every write joining at the shared end in the child's own order, so `in_order` reads the same ordering across the split.
- History persists (machine ruling, non-human, 2026-12-05: the smallest option the body offered — the resolvable cache root as the home, `ds_pkg::store::cache_root()/repl_history`): `load_history` at the editor's construction and `append_history` at the session end (`:quit`, end of input), both best-effort — a missing or unreadable store starts the session's recall empty and never fails it, and a session whose root resolves none keeps the in-memory store. The rustyline defaults stay (100 entries, consecutive duplicates dropped).
- A piped session reports its rounds' failures in the exit status (machine ruling, non-human, 2026-12-05: yes — the `ds check` rule, the CLI-first reading; an interactive session's failures were answered in the transcript and its status stays clean): a rejected submission (diagnostics, a lowering/splice/install refusal), a trap, a refused or trapped `:drop`, a refused wait-state line, and an unknown or malformed `:` command each exit 1; end of input dropping an unfinished submission is not a round and never fails.
- The swapped-out fn row closed by the ruled decision `replswap-identity-rename` (2026-12-05, the author in person: keep the refusal, option 2, permanent) — no code here.
- The interrupt residual is larger than this slice and lives in the VM's execute loop (a step budget or interrupt flag the drive observes; the REPL side has nothing to land): split to `repl-interrupt-step-budget`.
