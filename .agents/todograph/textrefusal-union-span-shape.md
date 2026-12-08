---
id: textrefusal-union-span-shape
description: The split/join separator span's shape refusal answers SlotTypeMismatch with Raw as the expected kind
status: done
priority: 2
type: task
tags: [vm, natives, traps]
assignee: lane-span-shape
created_at: 2026-12-05T14:29:06.923439231Z
updated_at: 2026-12-05T21:57:16.025339462Z
done_at: 2026-12-05T21:57:16.025339462Z
---
`separator` (`crates/ds-vm/src/native/text.rs`) reads the `char | string` union's staged span and refuses a frame staging neither member's word shape with `Trap::SlotTypeMismatch { slot: 2, expected: SlotType::Raw, actual: <the other word's kind> }`. `Raw` is the wildcard slot kind, so the report claims a required kind that admits every word: the cause is the span's shape, not a type any one slot requires. A hand-assembled frame is the only reach (the lowering stages one Ref beside one I64 and the char member's tag id), so the fix waits on a trap class naming a staged span's admitted members, or on the out-of-range class widening if the two read as one family.
Landed (lane/span-shape, 2026-12-06, machine): the read answers `Trap::UnionSpanShape { slot, union: StagedUnion, staged: [SlotType; 2] }` (`crates/ds-vm/src/vm/trap.rs`) instead of the wildcard `SlotTypeMismatch` — the variant carries the span's first slot, the union (`StagedUnion::CharString`, the `char | string` separator), and the staged word pair, and the `ds-cli` renderer names the members' layouts (a reference word beside an i64 word). Surveyed every `SlotTypeMismatch` site first: the separator span was the only union-span read answering with the wildcard kind, the rest are single-slot contracts and stay. Pin test `a_span_staging_neither_member_refuses_naming_the_union` (`crates/ds-vm/tests/strings.rs`) drives a hand-assembled frame staging two integer words through `split`. No generated-doc drift: trap kinds are not part of the `ds doc` surface, both regen targets stay byte-identical.
