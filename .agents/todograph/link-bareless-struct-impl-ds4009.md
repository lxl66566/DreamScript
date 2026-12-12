---
id: link-bareless-struct-impl-ds4009
description: An impl over a brace-less bodiless struct checks clean and refuses DS4009 at lowering, the producer's own run included
status: done
priority: 2
type: task
tags: [link]
assignee: lane-chkfixb
created_at: 2026-12-09T20:08:47.078828792Z
updated_at: 2026-12-09T21:18:25.318987469Z
done_at: 2026-12-09T21:18:25.318987469Z
---
Found 2026-12-10 by lane-linkprobe2 (machine-made), the r2 link probe round, adjacent to the generic-head family (probes/lane-linkprobe2/, worktree lane/linkprobe2 at 6da0e35a).

Minimal repro (one file, script or package member): `pub struct bare_tag` (brace-less, no fields) beside `pub trait marked { fn mark(self) -> string }` and `impl marked for bare_tag { fn mark(self) -> string { "bare" } }`, plus a main that constructs `bare_tag { }` and calls `t.mark()`.

Observed: `ds check` answers clean; `ds run` refuses DS4009 "an atom with no resolved shape is outside the M3 runtime contract ... this atom's own shape never resolved", primary span on the impl's head atom. The refusal fires for the producer's own run — no consumer needed — and for any whole-graph consumer run too. A brace-less struct that never enters an impl lowers fine (r1's tag-table-seed territory stays green).

Expected: either the checker refuses an impl (and a construction) over a layout-less brace-less struct at its own door with a typed diagnostic, or the brace-less struct carries a value shape the lowerer can lay out (the empty-brace form `struct bare_tag { }` already lowers and crosses green). The checker-accepts/lowerer-refuses window is the same class r1 carded as link-trait-param-dispatch-ds4009 and link-deinit-container-doors-ds4009.

Probe note: the DS4009 span lands in the producer's file correctly; when producer and consumer files share a basename the label renders as the bare name only (r1's link-ds2052-span-producer-file already covers producer-file span labeling).
- 2026-12-10 lane-paritygap: the parity harness carries this card's one-file repro as probes/lane-paritygap/a1_bareless_struct_impl.ds (check-clean, DS4009 at the lowering door, confirmed by the harness's sweep) and pins it in the ds-cli mirror's `carded()`; a fix landing reds `carded_gaps_stay_carded` until its entry leaves in the fix's own commit.


Landed 2026-12-10 (machine-made, lane-chkfixb; fix commit 41639ef2 on lane/chkfix-b): the checker refuses an impl over, and a construction of, the brace-less bodiless struct at their own doors (DS2001 naming the layout-less form). The discriminator is the non-generic struct def whose atom stayed Reserved - the shape pass sets field signatures only for brace-ful non-generic heads, so the empty-brace form resolves its one reserved word and keeps its impl, dispatch, and construction green, while bare mentions stay the tag-table territory (r1's seeding face stays green). The producer's own run and every consumer now report the check diagnostic; the lower arm stays a backstop. The opaque value-use face (a brace-less struct through a return, package.rs) keeps its pinned lower-door refusal - not carded here, the lowerer's own territory.