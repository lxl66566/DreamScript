---
id: toml-driver
description: "The toml driver package: a toml reader/writer in ds source implementing the codec driver face, the second driver the derive generalization served"
status: in_progress
priority: 3
type: task
tags: [M7, M, sequenced]
assignee: r1n
created_at: 2026-11-28T21:48:25.39068368Z
updated_at: 2026-11-28T22:16:04.327630536Z
---
The userland half of the serializer substrate (item 77's derivation generalization landed 2026-11-29): an ordinary ds-source package implementing the encoder/decoder driver face for toml — the reader, the writer, the document type with its default() and impls, derive users getting to_wire/from_wire-style members through the face. Scope against the json face's landed patterns (std/json.ds); the failure class rides the driver's own parse error. YAML queues behind it, sharing the round.