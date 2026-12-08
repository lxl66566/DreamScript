---
id: derive-spans-presentation-collides
description: "derive part spans mint two same-span member calls: the resolve use-uniqueness assert fires and the json corpus run refuses DS4009 at an optional list field"
status: in_progress
priority: 2
type: task
tags: [derive, check]
assignee: lane-derive
created_at: 2026-12-06T05:44:50.404538555Z
updated_at: 2026-12-06T19:11:01.71903285Z
---
Facts: the derive part-span round (original lane cb1ed747, replayed as 0d164930, reverted as bcee9f9f) makes the json pair and default families present missing-member calls through presenting_span/member_call_at over the part's own written extent. Replayed onto a main that carried the rest of the landing round, two same-span default calls appear inside one tree: ds check conformance/derive_default_union.ds trips the resolve package.rs debug_assert (dup use span FileId(1) 652..653, Dot(Static candidates [MethodId(4)]), the enclosing item a synthesized impl whose minted 579..659 span sits in the ambient file's leading comment region — the minted-span space and the presenting claims overlap there), and ds run conformance/json_derive_roundtrip.ds refuses DS4009 (M3 single-word contract) at json_derive_roundtrip.ds:12:18 over struct soft { name: string, rows: list[int]? }. Both reproduce only with the full round's combination; the lane's own scoped verification (ds-meta tests) never ran the ds-cli corpus gates, which is how it shipped red. First bad commit by bisect: 0d164930; reverting it greens both repros.

Next slice: re-derive the presentation discipline so a byte claim is unique across the whole file (one forbidden set shared per file, or presenting spans reserved out of the minted space), then re-land cb1ed747's span goal with the ds-cli conformance and corpus gates in the lane's verification set. Probes: conformance/derive_default_union.ds and conformance/json_derive_roundtrip.ds are the minimal repro pair; the instrumented runs printed the duplicate uses pair (both Dot(Static) MethodId(4)) and identical resolve backtraces (file.rs static_use via dot_use), so two same-span call nodes exist in one expanded tree rather than one node walked twice.
