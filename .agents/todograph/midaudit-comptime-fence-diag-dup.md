---
id: midaudit-comptime-fence-diag-dup
description: "The fence's refusal builders duplicate their shape verbatim: member_door repeats two identical message blocks and fence_refusal/fence_diagnostic are near-twins"
status: done
priority: 3
type: task
tags: [ds-comptime, duplication]
assignee: lane-cttail
created_at: 2026-12-04T04:39:21.292980372Z
updated_at: 2026-12-04T04:57:48.728974916Z
done_at: 2026-12-04T04:57:48.728974916Z
---
Fresh-eyes audit of the middle layer (lane/midaudit).

crates/ds-comptime/src/admission.rs:405 and 421 build the same "whose body no walked tree spells and no native seam serves" refusal verbatim in the two member-door arms (body miss vs no own-package impl row); a third near-copy sits at 480 in admit_member_body. And in crates/ds-comptime/src/lib.rs, `fence_refusal` (line 514) and `fence_diagnostic` (line 1229) share the same LoadError match shape — the UnprovidedPlatformOp arm, the dropped_clock_row arm, and the fallback — differing only in error code, owner kind text, and the site-span accessor.

Proposed slice: one shared builder parameterized by (code, owner text, primary/secondary spans) serving both const and comptime owners, and one helper for the member-door "no walked tree spells" refusal. No behavior change; every refusal message stays byte-identical.