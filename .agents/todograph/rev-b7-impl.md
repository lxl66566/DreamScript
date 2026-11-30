---
id: rev-b7-impl
description: "B7 implementation: multi-target artifact model with legacy desugar, host-triple selection at resolve, DS_TARGET and --target override"
status: in_progress
priority: 2
type: task
tags: [review, pkg]
assignee: lane-d2
created_at: 2026-11-29T20:52:13.597435734Z
updated_at: 2026-11-29T20:58:36.603046062Z
---
Adjudicated design (lane-a report, 2026-11-30): promote the artifact row to ArtifactModel { ver, targets: BTreeMap<String, Hash128> }; parse the legacy flat spelling as a one-target table, add the [artifacts.<name>.targets] subsection with triple = "hash" lines; canonical serializer emits the flat spelling iff one target else the table, so every existing manifest reserializes byte-identically and content hashes do not move. fold_artifacts compares (ver, targets) whole-table per name, keeping the H6 one-identity rule. Resolved gains host_artifacts selected by ds_pkg::host_triple() (cfg-assembled, ABI defaulted gnu/msvc); Graph::artifacts() returns the selection so existing consumers compile unchanged, Graph::all_artifacts() backs ds bind --all. Override: DS_TARGET env plus --target on ds run/ds bind (musl-built ds must set DS_TARGET; document it). No match refuses at install before any compile, message lists the declared triples; wrong-target blobs that still reach the loader keep the bind-refusal path with the host triple added to the hint. Tests: manifest corpus desugar/round-trip/drift rows, resolve agreement and conflict across mixed spellings, ds-cli e2e with DS_TARGET serving two fake-triple blobs, CI matrix covering the no-match refusal on both platforms. Known deferred boundary: built dsmod dep rows stay host-specific (refuse at bind on a foreign host); re-selecting at consumption is pre-1.0 deferrable, keep it queued in the item history.
