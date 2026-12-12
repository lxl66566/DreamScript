---
id: json-parse-error-member-path
description: JSON shape failures report only "parse at 0", not the failing member path, which makes large config debugging slow
status: done
priority: 3
type: task
tags: [std, diag]
assignee: lane-jsonpath
created_at: 2026-12-10T20:32:06.239800969Z
updated_at: 2026-12-11T19:36:37.752154398Z
done_at: 2026-12-11T05:25:26.801178525Z
---
Review finding #26 (lane CLI probe): JSON shape failures report only `parse at 0`, not the failing member path, which makes large config debugging slow. This card is the json module's parse and shape-error path reporting; the derive side's part-dispatch spans have their own card (derive-driver-part-spans). P3.

Ruling (2026-12-11, machine-made, supervisor-approved): `parse_err` widens to `{ pos: int, path: string }`. json.ds's own grammar walk threads the composed member path (`a.b[2].c` through object/array/value bodies); the typed readers and the derive mint construct `parse_err(pos: 0, path: "")` at the document top; the script boundary renders `parse error: at position N (path)` when the path is non-empty and keeps the top-level spelling otherwise. Natives keep their 2-word span; only the lowering re-span, the boundary render, and the derive mint changed. The user-facing half is pinned by `crates/ds-cli/tests/json_member_path.rs` (nested member failure reports `a.b[2].c` through the payload member and the boundary render; the top-level shape failure keeps the position line).

Leak finding (2026-12-11, machine): the widened Ref word exposed a pre-existing `.ok`-chain leak independent of this card — `tag myerr { msg: string }` with `.ok((n: int) => n)` leaked one interned empty string per chain on main, because the placement pass's borrow-classification sets rode the walk globally while the owned map forked per arm: an arm's counted copy on a slot another arm zero-filled as a constant lost its dec to the finalize rewrite. Ruling (machine, supervisor-approved): the classification forks with the arm state and rejoins by the arm rule (`Fork`/`keep_classification` in place/flow.rs, a slot stays classified exactly when every arm either classified it or never touched it); the fix is its own commit so it can cherry-pick, pinned by `crates/ds-lower/tests/ok_chain_classification.rs` and recorded in docs/en/pitfalls/runtime-memory.md.

Frame-budget note: the wider failure member costs +1 body slot per decode walk (the fail binder's empty-path literal), which recalibrated the derive family's frame-cap fixtures (from_json_derive's outer lost its redundant `port: int?` field; the frame probe's crossing field moved to `cols`). The derive walk's own member-path threading stays on json-walk-member-path.

Landed commits (lane/r13-jsonpath): `fix(ds-lower): the borrow classification forks with the branch arms and rejoins by the arm rule` (6ecddfe2), `feat(std): parse failures carry the member path beside the position` (dbecafa8).2026-12-12 integration: the lane's two commits landed linearly after the r13-http landing and the nursery merge; main advanced mid-rebase (1ae9f2c1, the tier-diff pin re-seat) and the branch rebased a second time with no conflicts. The `ambient.ds` conflict kept both sides — main's `net_err` show face and the widened `parse_err { pos, path }` — and `std_identity.rs` plus all six artifact blobs regenerated over the merged tree (identity d0d72d12 -> 4d55f4e0). Rebased commits 7791a223/d49ad4a8 ff-merged to main at d49ad4a8. Post-merge suites: ds-lower + ds-vm + ds-stdlib 1973 green (1 skipped), the ds-cli chan/net/json/negative_goldens/test_cmd/package/identity/drift/toml/derive/verdict/frame batch 127 green.
