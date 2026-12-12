---
id: json-walk-member-path
description: The from_json walk's shape-failure sites still answer path '' - thread the member location once the derive-split lane lands
status: done
priority: 3
type: task
deps: [json-parse-error-member-path]
tags: [std, diag]
assignee: lane-jsonwalk
created_at: 2026-12-11T03:44:27.671838197Z
updated_at: 2026-12-12T04:50:35.060098623Z
done_at: 2026-12-12T04:50:35.060098623Z
---
The from_json decode walk's shape-failure sites still answer `parse_err(pos: 0, path: "")` — no member location — because the walk is minted by ds-meta's codec derive, whose failure plumbing (`fail_local`, `none_test`, `err_test`, `field_rows`, `payload_probe`) is mid-rewrite in the in-flight derive-split lane (branch lane/r12-derive, uncommitted codec.rs rewrite covering exactly those functions). This lane (lane/r13-jsonpath) landed the representation and parser halves only: `parse_err` widened to `{ pos: int, path: string }` and json.ds's own grammar walk threading the composed member path (e.g. `a.b[2].c`), with the walk's minted failure seed (`parse_err_expr` in mint.rs) answering path `""`.

The walk half: at each minted failure site thread the member location so a nested decode failure reports the composed path. Sketch (runtime prefix composition, no per-site payload construction): the recursion's `err_test` prefixes the sub-document's own path onto the inner failure (`"b[2]." + inner.path` over the narrowed parse_err), the field `none_test`s mint the field's own key as the path (`parse_err(pos: 0, path: "b")`), the list route composes the loop index (`"[" + str(i) + "]"`), and the enum probe chain uses the case key. Budget concern: per-site fresh constructions add frame slots, and wide walks already sit against the 256-slot frame cap — the derive-split lane's walk-splitting (WALK_SPLIT_ROWS = 11) is what makes per-site constructions affordable, so this card keys on that lane landing first. Coordinate with branch lane/r12-derive before editing codec.rs.

Ruling (2026-12-12, machine-made): the decode walk's minted failure sites thread the composed member path — keyed none-tests answer the field's own key at the zero position, member-call failures carry their whole route's composed path, list reads compose the loop index over a loop-local const copy, enum probes answer the case key. The split entry's composition point is first-wins: only the first group's peel arm carries the pos/path transfer (measured, per-group transfer costs about +31..+53 slots at ten and twenty flat fields and refuses past about twenty-eight; an unguarded last-wins arm measured worse), so the wide-entry crossing moves from about thirty-eight to about thirty-one flat fields and the frame-cap pin re-seats from 32 to 30 fields. The real ambient's thirty-two-flat-field entry measures 261 slots (255 body + 6 staging).

The threading surfaced the checker's never-binder cascade (a missing member's failure cascading 'pattern is not a member of never' and 'field access needs one struct, never given'); the two bottom-type disinfections landed as their own commits so they cherry-pick independently.

Landed commits (lane/r14-jsonwalk, rebased onto main 205c38a9, all suites green post-rebase: ds-meta 26/26, ds-check 751/751, ds-lower derive_refusal+width_limits 32/32, the ds-cli codec batch 21/21): `fix(ds-check): a never scrutinee's case cover admits its arms` (a61cca4d), `fix(ds-check): a field read over a never receiver answers poisoned` (04ad1631), `feat(ds-meta): the decode walk threads the composed member path` (94b2ad4f), `test(ds-lower): the hermetic decode face spells the str extern` (151d3f2e), `test(ds-cli): pin the composed member paths of the decode walk` (e08df21f), `docs: record the decode member-path ruling` (353e321d).
