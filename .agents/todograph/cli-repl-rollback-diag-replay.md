---
id: cli-repl-rollback-diag-replay
description: A rolled-back REPL round's diagnostics replay into the next failing round's report, with snippets of a line no longer in the session
status: done
priority: 3
type: task
tags: [repl, cli, diag]
assignee: lane-clifix
created_at: 2026-12-07T22:05:06.005634099Z
updated_at: 2026-12-07T22:43:17.375667138Z
done_at: 2026-12-07T22:43:17.375667138Z
---
Found by lane-cliprobe, CLI verbs probe round r1 (2026-12-08, worktree r1-probe at 17dd921b). The session model rules 'a failing or trapping line never commits', yet the NEXT failing round's check_clean re-reports the previous failed round's diagnostics. Repro (piped): `printf 'const t = (1, "x")\nt.0\nt.bad\n' | ds repl` — the t.0 round prints its DS1001 (correct), then the t.bad round prints BOTH the stale DS1001 (snippet `const __repl_ans = (t.0)`, a line the rollback removed from the session text) AND its own DS2001. Insert a committing round between (`t.0`, `7`, `t.bad`) and the replay disappears — only the intervening commit clears it. So the failure memo is not invalidated on rollback, only on the next commit. Site: repl.rs check_clean/submit+rollback (the query database's per-file content restore vs its memo sweep). Related display gap, same render path: every expression-submission failure renders the synthesized session line (`const __repl_ans = (t.bad)`, repl.ds:3:23) instead of the user's submitted text — inherent to diagnostics addressing the session file, but worth a render-side note if the replay slice touches rendering. Session semantics themselves are correct (the line is not committed, later rounds run, piped exit 1). Probes kept under probes/lane-cliprobe/r/.