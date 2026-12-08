---
id: docsaud-join-receiver-owner
description: The checker accepts a non-string list receiver for list[string]'s join member; the run traps on the word-class mismatch instead of refusing
status: done
priority: 1
type: task
tags: [M3, checker, lowering, vm]
assignee: lane-join
created_at: 2026-12-06T20:12:02.486575006Z
updated_at: 2026-12-06T20:27:13.648091677Z
done_at: 2026-12-06T20:27:13.648091677Z
---
```yaml
id: docsaud-join-receiver-owner
description: The checker accepts a non-string list receiver for list[string]'s join member; the run traps on the word-class mismatch instead of refusing
status: in_progress
priority: 1
type: task
tags: [M3, checker, lowering, vm]
assignee: lane-join
created_at: 2026-12-06T20:12:02.486575006Z
updated_at: 2026-12-06T20:13:22.560389853Z
```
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

## Landed 2026-12-07 (lane-join, machine)

Root cause: the inherent-member acceptance (`inherent_accepts`, ds-check's select/method.rs) checked only the owner constructor, so every application of `list` selected any impl headed `list[...]` — `list[int]` picked `list[string]`'s `join`, the site recorded, and the VM's word check stayed the only guard.

Fix seam: checker only, no lowering or vm change. The new `inherent_impl_head` reads the declaring impl item through the member tree walk, and a monomorphic impl whose written head spells an application now also requires containment against that solved head; a generic impl's variable head, a bare head, and an unsolvable head keep the constructor rule, so the generic and ord-routed routes are untouched. The `${}` show dispatch keeps the same acceptance. The refusal is DS2001 at the dot ("member `join` takes a `list[string]` receiver, `list[int]` given"), fires before the field tier, and nothing records for the lowering.

Sibling probes: the hole was not join-specific — `["a", "b"].sum()` trapped inside `sum` with the flipped word-class message, covered by the same fix; the map family's members live in the generic head `impl[k, v] map[k, v]` where the constructor rule is already correct and wrong arguments refuse through containment (DS2001), so the `map[int, string]` receiver face needed no change; p46/p50 (int-list answers joined) now refuse at check, which is this fix's intended face.

Pins: ds-check tests/inherent_calls.rs — the applied-head refusal naming both types, the mirrored `sum` refusal, and the well-typed join/sum faces still recording their dispatch. Behavior verified through the CLI: `["a", "b"].join(",")` answers, `[1, 2, 3].sum()` answers, a local generic-head member answers both applications, and the ambient string/bytes member tier checks clean and runs.

Verification: clippy -D warnings on ds-check; nextest ds-check 680/680, ds-cli targeted gates (tutorial fences, conformance, member/collections/par faces) 162/162, ds-stdlib and ds-dsi served-record gates 71/71.
