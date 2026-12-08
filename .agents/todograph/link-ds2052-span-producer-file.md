---
id: link-ds2052-span-producer-file
description: DS2052/DS2047 shadow warnings put their primary span in the producer's file; the consumer's actionable impl is only a secondary label
status: in_progress
priority: 3
type: task
tags: [link, diag]
assignee: lane-diagpair
created_at: 2026-12-07T22:02:39.697905289Z
updated_at: 2026-12-07T23:01:53.631635Z
---
Minimal repro: probes/lane-linkprobe/c2-shadow-adv (producer @gauges impls gauge.read; root app impls gauge.read shadowing it, prints g.read()).

Observed: warning[DS2052] renders with its PRIMARY arrow at @gauges/gauges.ds:14:6 (the shadowed linked member) while the consumer's own impl — the actionable site the message addresses ("drop the local impl to adopt it") — appears only as a secondary label. The user reading the warning at their own root package is first pointed into a linked dep's file they may not have open. Same pattern in warning[DS2047] (probes/lane-linkprobe/d2-layer-adv): primary arrow at @origin/origin.ds, the root's winning impl unnamed in the render.

Expected: the primary span at the consuming root's impl (the site the action names), the linked member as secondary — the pattern DS4021 already uses (primary at the consumer's import, producer secondary). Warm replay is otherwise stable (identical warning reprinted on the second run), and the -1 layering answer is correct.
