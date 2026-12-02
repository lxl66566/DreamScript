---
id: tuple-elem-case-noise
description: Tuple-element sub-patterns walk against distributed singleton atoms, so case member tests there refuse with per-member noise
status: done
priority: 3
type: task
tags: [M2, M, correctness, review]
assignee: coordinator
created_at: 2026-11-30T18:50:16.22476604Z
updated_at: 2026-12-01T13:06:44.420562447Z
done_at: 2026-12-01T13:06:44.420562447Z
---
Found while landing rev-nested-case-diag (2026-12-01): the Tuple branch of the pattern walk walks element patterns against each distributed member's singleton atom types, so a case member test inside a tuple-element sub-pattern refuses with per-member noise (a bare `duo` reported as naming no member of `mono`, iterated per member). The proper fix is a distributed-member-matching redesign of that Tuple branch walk; the noisy refusal is at least pre-existing and pinned by the finding. Out of the nested-case lane's scope.