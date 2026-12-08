---
id: probe-q-on-plain-noop
description: The ? spelling over a plain non-union value checks clean and runs as a silent identity no-op instead of refusing
status: done
priority: 3
type: task
tags: [check, diag]
assignee: lane-cancelpay
created_at: 2026-12-07T20:39:34.048856397Z
updated_at: 2026-12-07T21:39:39.765900275Z
done_at: 2026-12-07T21:39:28.21425933Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

`?` over a plain non-union value checks clean and runs as a silent identity no-op.

Repro (ds check and ds run): `const y = 5?` followed by `println("${y}")` — rc=0 both verbs, prints 5. `?`'s contract is propagation of union members outside the ok-type; on a non-union receiver there is nothing to propagate and the spelling is meaningless, while the extraction family's other members refuse the same receiver shape at check (unwrap_or/ok_or: "carries no `none` member") and a `?` with no enclosing return union refuses DS2008.

Expected: a receiver gate at check refusing `?` over a non-union type, symmetric with the extraction family's refusals.

Machine ruling (machine-made, lane-cancelpay, 2026-12-08): the split gate refuses in the declared-return arm only — an operand whose member set shares nothing with the enclosing return union rides nothing, so the `?` would run as a silent identity; the refusal (DS2008 PropagationNotContained) reports at the `?`'s own span, symmetric with the extraction family's receiver refusals. The expectation arm keeps its containment-filter reading (a pinned-legal `x.ok_or(missing)?` with the operand already inside the expectation propagates nothing by design), the unit-return nowhere arm keeps its own earlier refusal, and a poisoned operand's own report stands alone. Language split direction note: members IN the return union propagate, members outside stay in the value — so a legal `?` needs the operand to carry failure members inside ret and success members outside it, and an operand wholly inside ret already refused (leaves nothing, DS2002). Landed 5e111436: the gate (place/propagate.rs), a type_of pin (scalar operand, disjoint union operand, the legal split face), and a conformance parity pin (both verbs DS2008 at the `?` span; the legal script-boundary read/parse split keeps running). The rc corpus's read_exact stub now returns bytes | io_error over the corpus's now-pub io_error — the fixture's `?` was riding the silent identity (its stub never failed) and propagates honestly now; the corpus's recorded effect facts are unchanged. ds-check + ds-cli nextest 1618/1618 green.
