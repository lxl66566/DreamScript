---
id: link-ds2052-span-producer-file
description: DS2052/DS2047 shadow warnings put their primary span in the producer's file; the consumer's actionable impl is only a secondary label
status: done
priority: 3
type: task
tags: [link, diag]
assignee: lane2-diagpair
created_at: 2026-12-07T22:02:39.697905289Z
updated_at: 2026-12-08T03:13:49.477374176Z
done_at: 2026-12-08T03:13:49.477374176Z
---
Minimal repro: probes/lane-linkprobe/c2-shadow-adv (producer @gauges impls gauge.read; root app impls gauge.read shadowing it, prints g.read()).

Observed: warning[DS2052] renders with its PRIMARY arrow at @gauges/gauges.ds:14:6 (the shadowed linked member) while the consumer's own impl — the actionable site the message addresses ("drop the local impl to adopt it") — appears only as a secondary label. The user reading the warning at their own root package is first pointed into a linked dep's file they may not have open. Same pattern in warning[DS2047] (probes/lane-linkprobe/d2-layer-adv): primary arrow at @origin/origin.ds, the root's winning impl unnamed in the render.

Expected: the primary span at the consuming root's impl (the site the action names), the linked member as secondary — the pattern DS4021 already uses (primary at the consumer's import, producer secondary). Warm replay is otherwise stable (identical warning reprinted on the second run), and the -1 layering answer is correct.

Landed (lane/r1-diagpair, fix(ds-check): the shadowing warning's primary span names the consumer's impl, 5d8f0ad7 after rebase onto main): declare_linked_impl's Loses outcome now carries the root winner's impl item span (LinkOutcome::Loses(String, Option<Span>) in decls/foreign.rs), so the warning's primary arrow points at the consumer's own impl ("the winning local impl") and the producer row demotes to a secondary label; the DS2052 root-over-deps arm in resolve/package/link.rs swaps primary/secondary the same way. Tests: ds-cli single-path pins assert the primary lands in app.ds, plus the layered test asserting each render names its own compile's winner. Full nextest -p ds-check -p ds-cli 1652/1652 after rebase (1645/1645 before), fmt and clippy -D warnings clean. Fixture note: root files render as absolute paths while linked files render as relative names (mid.ds:), so pins must not hardcode the `--> app.ds:` spelling.