---
id: link-bareless-struct-impl-ds4009
description: An impl over a brace-less bodiless struct checks clean and refuses DS4009 at lowering, the producer's own run included
status: open
priority: 2
type: task
tags: [link]
created_at: 2026-12-09T20:08:47.078828792Z
updated_at: 2026-12-09T20:08:52.356852332Z
---
Found 2026-12-10 by lane-linkprobe2 (machine-made), the r2 link probe round, adjacent to the generic-head family (probes/lane-linkprobe2/, worktree lane/linkprobe2 at 6da0e35a).

Minimal repro (one file, script or package member): `pub struct bare_tag` (brace-less, no fields) beside `pub trait marked { fn mark(self) -> string }` and `impl marked for bare_tag { fn mark(self) -> string { "bare" } }`, plus a main that constructs `bare_tag { }` and calls `t.mark()`.

Observed: `ds check` answers clean; `ds run` refuses DS4009 "an atom with no resolved shape is outside the M3 runtime contract ... this atom's own shape never resolved", primary span on the impl's head atom. The refusal fires for the producer's own run — no consumer needed — and for any whole-graph consumer run too. A brace-less struct that never enters an impl lowers fine (r1's tag-table-seed territory stays green).

Expected: either the checker refuses an impl (and a construction) over a layout-less brace-less struct at its own door with a typed diagnostic, or the brace-less struct carries a value shape the lowerer can lay out (the empty-brace form `struct bare_tag { }` already lowers and crosses green). The checker-accepts/lowerer-refuses window is the same class r1 carded as link-trait-param-dispatch-ds4009 and link-deinit-container-doors-ds4009.

Probe note: the DS4009 span lands in the producer's file correctly; when producer and consumer files share a basename the label renders as the bare name only (r1's link-ds2052-span-producer-file already covers producer-file span labeling).
