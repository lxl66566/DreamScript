---
id: link-third-party-trait-rows-unserved
description: A mid package's trait impl for an origin head never serves a dependent (DS2013 no instance); two such rows never refuse DS2048
status: in_progress
priority: 2
type: task
tags: [link, diag]
assignee: lane-tprows
created_at: 2026-12-07T22:02:39.843357031Z
updated_at: 2026-12-07T22:37:10.287928718Z
---
Minimal repro: probes/lane-linkprobe/d2c-one-mid (origin declares trait paint + head bead with NO impl; mid1 impls paint for bead; app deps both and dispatches b.paint()) and d2b-two-linked (mid1 AND mid2 both impl paint for bead; root impls nothing).

Observed: d2c — the dependent's dispatch refuses DS2013 "no instance of `paint` for `bead`" although a third-party impl row exists in the graph. d2b — the two third-party rows coexist with NO DS2048 LinkLayerConflict and still DS2013 at the call. When the ROOT spells its own impl (d2-layer-adv) the run answers with the root's row and only the origin's row gets a DS2047 shadow warning; mid's third-party row vanishes without any diagnostic ever naming it. impl_fact.rs's own doc says "a third party's impl of another package's trait over another package's type crosses the same row, the link layering resolving it against the origin's own", and item 157/184 record the trait tier as carrying third-party rows since 2026-11-26 (184's landed DS2048 pin covers INHERENT rows only).

Expected: a single third-party row serves the dependent's dispatch (B6 package-identity order); two third-party rows refuse DS2048 naming both name@version (the contract 157(iii) spells). Today the rows neither serve nor conflict, and the DS2013 "no instance" misdescribes a graph holding two instances.
