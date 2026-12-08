---
id: docsaud-join-receiver-owner
description: The checker accepts a non-string list receiver for list[string]'s join member; the run traps on the word-class mismatch instead of refusing
status: in_progress
priority: 1
type: task
tags: [M3, checker, lowering, vm]
assignee: lane-join
created_at: 2026-12-06T20:12:02.486575006Z
updated_at: 2026-12-06T20:13:22.560389853Z
---
## Symptom

A checker-accepted program traps at the VM with an internal word-class message: the inherent member `join` is declared over `list[string]` (`impl list[string] { fn join(self, sep: char | string) -> string }`, docs/en/reference.md line 1510), but a call whose receiver is `list[int]` passes `ds check` clean and traps at run.

## Probe evidence (debug ds at lane/docsaud tip 7de02b45)

Probe `/tmp/lane-docs-probes/p49_joinint.ds`:

```
println("${[1, 2, 3].join(",")}")
```

- `ds check p49_joinint.ds` exits 0 with no diagnostics.
- `ds run p49_joinint.ds` traps: `slot 0 holds an i64 word where a reference word is required`, exit 1.

Same trap through `par_map`'s answer (`[1, 2, 3].par_map(...).join(",")`, probe p46) and through `[1, 2, 3].map(...).join(",")` (probe p50), so it is not pool-specific. `["a", "b"].join(",")` answers `a,b` as declared, and `par_map` itself is healthy (`.len()`, for-in, and `--par` all answer; probes p47/p47b).

## Reading

The inherent-member dispatch accepted a receiver whose element type disagrees with the impl head's (`list[int]` against `impl list[string]`), so no owner-type containment check fired at the call. Either the checker's inherent-member receiver acceptance should refuse DS2001 at the site, or the lowering should refuse DS4009 ahead of execution; today neither door fires and the VM slide's word check is the only guard. The likely seam is the inherent-member receiver acceptance in ds-check's member selection (crates/ds-check/src/type_of/call/select/) beside the lowerer's dispatch record consultation (crates/ds-lower), the same owner-keyed row path the linked-inherent round touched.

Repro probes kept under /tmp/lane-docs-probes/ (p46, p49, p50; p47/p47b pin par_map's healthy faces). Found by the docs audit lane while probing the tutorial's join claim.
