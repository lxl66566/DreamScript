---
id: link-trait-param-dispatch-ds4009
description: A fn over a trait-typed param refuses DS4009 member-keyed union dispatch at lower with 2+ instances; checker accepts; uncalled body still kills the package
status: in_progress
priority: 2
type: task
tags: [link, diag]
assignee: lane-traitparam
created_at: 2026-12-07T22:02:31.108040687Z
updated_at: 2026-12-07T22:16:02.327401021Z
---
Minimal repro: probes/lane-linkprobe/c3f-two-local (package producer @alone declaring trait shows, two impls over local heads widget+gadget, and `pub fn use_shows(s: shows) -> int { s.show() }`; app dispatching). Also solo: /tmp/two-solo.ds shape in the card body below.

Observed: the checker accepts the body; lowering refuses DS4009 "a member-keyed union dispatch is outside the M3 runtime contract (the substituted type spans more than one word ...)" at `s.show()` — whenever the trait's instance set holds TWO OR MORE heads. With exactly one impl the same body devirtualizes and runs green (probes/lane-linkprobe/c3-super-local, c3b-super-called: 11/6). The refusal fires even when the generic fn is never called (c3c/c3d: uncalled body still kills the producer compile), so any consumer linking the producer dies. Solo script mode behaves identically (two-impl script refuses too) — this is a check-vs-lower contract divergence in the trait-typed existential dispatch itself, found through the linked supkit probes (b2/b2b).

Expected: "Trait dispatch ... legal" (tutorial) — the checker accepts and the M3 seam refuses; either the one-word evidence seam covers multi-instance sets or the checker refuses at the fn declaration with a truthful code. The DS4009 text ("the substituted type spans more than one word") reads wrong for a one-word receiver dispatching one member.
