---
id: r19-regfix-round
description: Fix the fail-side crossing x site-span mint tier-2 regression on the merged tree
status: done
priority: 0
type: task
tags: [jit, tier2, fix]
assignee: r19regfix
created_at: 2026-12-14T22:30:53.492781444Z
updated_at: 2026-12-14T23:03:51.860210548Z
done_at: 2026-12-14T23:03:51.860210548Z
---
The merged tree's corpus tier-pair gate red (`ds-cli::conformance the_log_analysis_program_buckets_traffic_and_services`, tier 2 trapping "callee expects 0 argument(s), 2 staged" inside the compiled `map[k, v]#update` instance at `std/ambient.ds:571:31`). Diagnosis, ruling, and landing on word1-calls: the CALLS trip shim decoded the staged callee word by the static slot kind alone, and a `Fn`-kind slot's runtime word is genuinely dynamic (the callable-defaulted closure `Ref` the entry checks admit) — the decode turned the caller's closure Ref (raw bits 34) into `FuncRef { module 0, func 34 }` = `byte#default`, a zero-arity callee. The fix is the writer's `Ins::Calls` mint gate the pre-pass comment had declared since the trip landed but never implemented: a `Fn`-kind callee or argument no `LoadFunc` names keeps the function the interpreter's (`Refused::SlotKind`). The fail-side join (2661c51ed) and the site-span mint (d46034337) are exonerated as carriers — their pinned contracts hold unchanged; they only released the instance pages that carry the shape.
