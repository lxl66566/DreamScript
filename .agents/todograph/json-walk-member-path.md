---
id: json-walk-member-path
description: The from_json walk's shape-failure sites still answer path '' - thread the member location once the derive-split lane lands
status: open
priority: 3
type: task
deps: [json-parse-error-member-path]
tags: [std, diag]
assignee: lane-jsonpath
created_at: 2026-12-11T03:44:27.671838197Z
updated_at: 2026-12-11T03:44:27.671838197Z
---
The from_json decode walk's shape-failure sites still answer `parse_err(pos: 0, path: "")` — no member location — because the walk is minted by ds-meta's codec derive, whose failure plumbing (`fail_local`, `none_test`, `err_test`, `field_rows`, `payload_probe`) is mid-rewrite in the in-flight derive-split lane (branch lane/r12-derive, uncommitted codec.rs rewrite covering exactly those functions). This lane (lane/r13-jsonpath) landed the representation and parser halves only: `parse_err` widened to `{ pos: int, path: string }` and json.ds's own grammar walk threading the composed member path (e.g. `a.b[2].c`), with the walk's minted failure seed (`parse_err_expr` in mint.rs) answering path `""`.

The walk half: at each minted failure site thread the member location so a nested decode failure reports the composed path. Sketch (runtime prefix composition, no per-site payload construction): the recursion's `err_test` prefixes the sub-document's own path onto the inner failure (`"b[2]." + inner.path` over the narrowed parse_err), the field `none_test`s mint the field's own key as the path (`parse_err(pos: 0, path: "b")`), the list route composes the loop index (`"[" + str(i) + "]"`), and the enum probe chain uses the case key. Budget concern: per-site fresh constructions add frame slots, and wide walks already sit against the 256-slot frame cap — the derive-split lane's walk-splitting (WALK_SPLIT_ROWS = 11) is what makes per-site constructions affordable, so this card keys on that lane landing first. Coordinate with branch lane/r12-derive before editing codec.rs.
