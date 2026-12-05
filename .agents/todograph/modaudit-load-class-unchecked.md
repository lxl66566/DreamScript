---
id: modaudit-load-class-unchecked
description: The load path never checks an artifact's target class against the tier it is loaded for
status: done
priority: 3
type: task
tags: [ds-mod, format, policy]
assignee: lane-r1-modq
created_at: 2026-12-04T11:29:51.368936384Z
updated_at: 2026-12-04T22:11:58.826400678Z
done_at: 2026-12-04T22:11:58.826400678Z
---
Fresh audit of the load path (lane/mmapaudit).

The reader parses an artifact's target-class byte (`bytecode`/`wasm`/`triple`) as data and never compares it with the tier the artifact is loaded for. The script cache names its tier in the path (`$DS_CACHE/ir/bytecode/<hash>.dsmod`) and only a bytecode-class writer exists today, so no producer can put another class there; but a foreign-class artifact that lands under that segment (a hostile writer, a future tier reusing the directory, a copied cache root) parses clean and installs as if it were tier-1 bytecode. Hash validation does not help: the stored source hash pins content, not the class.

Policy question, so a card rather than an edit: should the loader take the expected `TargetClass` from its caller (a `read_mmap_expecting(path, class)` seam, the cache's tier spelling it) and refuse a mismatch, or does the class stay the writer's invariant with the segment name as its only guard? A caller-side expectation keeps `ds-mod` class-agnostic and makes the tier the one authority; a reader-side rule cannot know which class is wanted.

Ruled 2026-12-05 (machine, non-human): the open shape lands caller-side — the loader takes the tier's expected class (`read_file_expecting(path, class)`, ds-mod's file loader staying class-agnostic), and the loading tier's door refuses a foreign-class artifact at load time naming both classes; the writer-side-only reading (the segment name as the only guard) is refused.
Landed 2026-12-05 (lane r1-modq): `ReadError::TargetClassMismatch { stored, expected }` -> `ModuleTargetClassMismatch` DS4031 (diagnostic primary span over the class byte), built by `read_file_expecting`; every run-cache door (`lookup`, `lookup_dep`, `lookup_shared_dep`, `artifact_validates`, all through `run_cache.rs`'s `read_artifact`) reads expecting `TargetClass::Bytecode`, so a foreign-class artifact under `$DS_CACHE/ir/bytecode/` is a refused read — a miss like any corrupt artifact, never a serve. Pins: `a_foreign_class_artifact_refuses_naming_both_classes` and `a_triple_class_artifact_names_the_stored_triple` (the mismatch names both classes), `the_matching_class_loads_as_the_plain_door_did` (the matching class stays green), in `crates/ds-mod/tests/load.rs`.
