---
id: replaudit-residuals
description: "REPL audit residuals: the :drop neutered binding, the stdout/stderr transcript split, in-memory history, and the depth-only continuation contract"
status: open
priority: 2
type: task
tags: [audit, repl, cli]
created_at: 2026-12-04T09:10:00Z
updated_at: 2026-12-04T09:10:00Z
---

Lane replaudit, worktree wt/replaudit, branch lane/replaudit. Fresh audit of `ds repl` as a user-facing tool (multi-line state, EOF/Ctrl-C, piped input, history, meta-commands, error rendering and exit codes, parity with `ds run`'s reading and ambient registration).

Landed:

- The continuation scan reads every non-code region: a `/* ... */` comment spans lines and carries no bracket (a `)` inside a commented-out shape opened a submission that swallowed the lines after it), a raw string spans lines (its first line alone used to submit and report an unterminated string), and a `:`-led line stays content inside either. End of input inside an open submission drops the unfinished text instead of submitting it, which had the parse blame the session wrapper's own `fn main() {`.
- A submission carrying no code joins no submission: a comment-only line committed a statement the lowered `main` body did not hold, so every later resume read another statement's value end and a following `1 + 1` answered `0` behind a clean check, while a `// note` tail became the answer wrapper's own initializer.
- `:drop` of a declaration a surviving line references refuses and names that line, instead of removing the block and leaving every later submission's check to report the dangling name (the session was unrecoverable without `:reset`).

Residuals, each with its site:

- `:drop` neuters a binding by renaming its line, and the renamed line keeps its initializer: a session that drops `const a = twice(21)` and then tries to drop the declaration `twice` refuses forever, since the dead binding's text still spells the name. Replacing a dropped binding's initializer, or dropping its line whole, needs the layout argument the in-place rename serves — every later binder's slot placement stays stable.
- Stream split: the banner, every rendered diagnostic (`check_clean`), a lowering refusal (`Failure::lower`), the splice/install refusals, and every trap report print to stdout, while `ds check` renders its diagnostics and `ds run` its trap report on stderr. A piped `ds repl` therefore mixes chrome and diagnostics into the answer stream. Decide whether the session's transcript splits: stdout for answers, program prints, and `:`-command replies; stderr for the banner and diagnostics. The cost the split pays: the trap tests pin the report's ordering against the trapped round's own deinit prints, which two streams cannot compare.
- History is in-memory only (rustyline's store, 100 entries, consecutive duplicates dropped): every session starts empty, so up/down recall never crosses an exit. Persisting needs a directory policy — the resolvable cache root as the home, a session that resolves none keeping the in-memory store — plus `load_history` at the editor's construction and `append_history` at the session end.
- The continuation contract is a bracket/literal/block-comment depth alone: `const x =` or `1 +` submits at once and refuses DS1001 instead of continuing. Lifting it needs the parser's incomplete-input verdict in place of the depth scan.
- Ctrl-C while a submission computes kills the process: the VM holds no step budget to observe an interrupt at (the module doc's own boundary), so a runaway loop in a session is unrecoverable and the prompt's interrupt event never arrives.
- A piped session exits 0 whatever its submissions answered — a rejected line, a trap, a refused `:drop` all leave the status clean, where `ds check` exits 1 on any diagnostic. Decide whether a non-interactive session reports its rounds' failures.
