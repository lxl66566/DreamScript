---
id: textrefusal-union-span-shape
description: The split/join separator span's shape refusal answers SlotTypeMismatch with Raw as the expected kind
status: open
priority: 2
type: task
tags: [vm, natives, traps]
created_at: 2026-12-05T14:29:06.923439231Z
updated_at: 2026-12-05T14:29:06.923439231Z
---
`separator` (`crates/ds-vm/src/native/text.rs`) reads the `char | string` union's staged span and refuses a frame staging neither member's word shape with `Trap::SlotTypeMismatch { slot: 2, expected: SlotType::Raw, actual: <the other word's kind> }`. `Raw` is the wildcard slot kind, so the report claims a required kind that admits every word: the cause is the span's shape, not a type any one slot requires. A hand-assembled frame is the only reach (the lowering stages one Ref beside one I64 and the char member's tag id), so the fix waits on a trap class naming a staged span's admitted members, or on the out-of-range class widening if the two read as one family.