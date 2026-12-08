---
id: probe-dup-claim-ambient-flood
description: A user tag/struct/alias claiming an ambient declared type's name is diagnosed inside ambient.ds before the DS2005 duplicate gate fires
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-dupclaim
created_at: 2026-12-07T20:39:16.675678429Z
updated_at: 2026-12-07T21:11:21.330159085Z
done_at: 2026-12-07T21:11:21.330159085Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary). Landed by lane-dupclaim, 2026-12-08, commit 49d6e64c on lane/r1-dupclaim.

Ruling (machine-made, 2026-12-08): a user-file declaration whose name collides with an ambient-declared type refuses at the user's own span with the existing duplicate-class refusal DS2005, and the refused claim never reaches the checker's declaration passes — the reserve pass's atom/shape mints and the shape pass's supers/fields install only under the def the item itself owns (span identity, the gate the enum and trait arms already read). The str family is a cross-namespace claim (the ambient declares the conversion as a value, so no type-namespace duplicate fires): a struct, enum, alias, or trait claiming the reserved conversion's spelling (the STR_CONVERSION row) while the value namespace carries it refuses DS2005 at the head in the same collection pass, beside refuse_reserved_none; tag keeps its yield to the value; a compile registering no ambient stays silent. The link pass's @std ambient-shared record (DS4021's shared-identity exemption) is a different seam and untouched.

Root cause: collection's DS2005 kept the ambient's def in the namespace, but reserve_item's Tag/Struct/TypeAlias/Fn arms and shape_item's Struct arm resolved the refused claim to the FIRST def and overwrote its atom and shape rows with the duplicate's — every ambient site then refused against the duplicate's shape (DS2001/DS2040/DS2045/DS2014 with primary spans inside ambient.ds).

Before/after (ds check, one probe each, error count):
- tag io_err: 3 -> 1 (DS2005 at the user line)
- struct io_err: 3 -> 1
- struct list { x: int }: 130 -> 1
- struct json { x: int }: 42 -> 1
- struct str { x: int } / type str = int: 13 -> 1 each
- Sibling families the same gates fixed: struct int 130 -> 1, struct string 64 -> 1, tag json 42 -> 1, enum str 13 -> 1, trait str 13 -> 1
- Contrast faces unchanged: enum io_err 1, type int/type json 1, fn println 1, trait show 2, tag str 0, struct println 0, struct fields 0; --no-ambient faces unchanged (str gate silent without the conversion's declaration)

Tests: nextest ds-diag + ds-check + ds-cli 1645 passed; clippy -D warnings clean on ds-check/ds-cli; fmt clean. The two-file unit pin fails with the reserve/shape ownership checks reverted (verified by stash) and passes with them.