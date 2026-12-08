---
id: cli-print-tag-atom-index
description: "print_value renders tag answers (unit included) as raw atom indices: --print-result on a tag entry prints 36, dev's unit echo prints 0"
status: done
priority: 3
type: task
tags: [cli, diag]
assignee: lane-clifix
created_at: 2026-12-07T22:05:10.955111814Z
updated_at: 2026-12-07T22:43:10.695140769Z
done_at: 2026-12-07T22:43:10.695140769Z
---
Found by lane-cliprobe, CLI verbs probe round r1 (2026-12-08, worktree r1-probe at 17dd921b). The a7-cli-print-result-string round gave print_value's Ref arm a string render but left the Tag arm printing `{v}` — the raw atom index. Observed: `fn main() -> small | large` answering `small` prints `36` under `ds run --print-result`; `ds dev`'s deliberate answer echo prints `36` for the same script and `0` for a `fn main() -> ()` script (unit is tag atom 0). An int answer of 36 and a unit answer are therefore indistinguishable on stdout — worse than the a7 card's honest `<object N>` placeholder, because the number reads as a value. Sites: crates/ds-cli/src/run.rs print_value (Value::Tag arm) and crates/ds-cli/src/dev.rs report_answer (the `none` arm has a render; every other tag rides the raw index). Suggested slice: render the tag's label where the universe is reachable (the dev/REPL faces carry it; --print-result may need the verdict sidecar's family/atom tables or a simpler word-list), and give unit a `()` render before the per-word fallback. Probes: probes/lane-cliprobe/e-dev/devtag.ds, b-verdict/tuple.ds.