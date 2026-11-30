---
id: enum-payload-cycle
description: A direct recursive enum payload passes the check and stack-overflows the compiler at lowering; the cyclic walk misses enum case payloads
status: in_progress
priority: 1
type: task
tags: [M2, S, correctness, corpus-found]
assignee: r2o
created_at: 2026-11-29T13:39:03.709552712Z
updated_at: 2026-11-29T13:39:08.27887437Z
---
Found 2026-11-29 by the real-program corpus (lane r2h, reproducible on pristine main): a DIRECT recursive enum payload passes `ds check` and stack-overflows the compiler on `ds run` — no construction needed. Repro: `enum expr { num { v: int }, bin { left: expr, right: expr } }` plus any main that mentions the type — the check answers clean, the run's lowering walks the payload type's layout recursively and the compiler itself dies (a C4b-family value-position cycle).

The cyclic-field refusal fires for struct recursion (a `struct` spelling its own name in a field refuses at the check), and recursion through `list[t]`/`box[t]` is legal indirection; the enum case-payload walk is the gap — the checker's cycle walk misses enum payload fields, so an inductive enum value (whose case payload embeds the enum itself, not behind a container) reaches lowering where the layout walk has no base case. The interpreter program's expression tree worked around it by threading recursion through a list or an explicit box; the workaround lines are recorded in the corpus records.

Fix shape: the checker's cyclic walk covers an enum case's payload fields like a struct's (a direct self-reference refusing with the cyclic-field code at the check, recursion through list/map/box staying legal), and the lowering's layout walk keeps its own belt (a budgeted recursion refusing loudly rather than the stack overflow, in case another spelling slips the check). Pin: the direct self-reference enum refusing at the check, `list[t]`/`box[t]` indirection staying legal (the toml document enum and box-tree fixtures already pin those live), and the corpus interpreter program simplified onto the direct enum once the check refuses it loudly at authoring time... note the program itself should stay on its landed shape; the pin lives in the checker suite.