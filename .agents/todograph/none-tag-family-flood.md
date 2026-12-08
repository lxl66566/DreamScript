---
id: none-tag-family-flood
description: "LANDED e4086443: the tag faces refuse at declaration (DS2022, all three faces); sibling faces carded as none-head-family-flood and none-bare-case-crossfile-flip"
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-none-tag
created_at: 2026-12-07T03:24:01.673511243Z
updated_at: 2026-12-07T20:37:20.28673825Z
done_at: 2026-12-07T20:37:20.28673825Z
---
Found 2026-12-07 by lane/nonecase's CLI probes, measured with the declaration-time gate landed.

The same namespace poisoning the none enum case had is reachable through tag declarations: `tag none` floods the ambient check with 59 diagnostics, `tag none { x: int }` with 176, and `tag none(int)` with 177, all pointing into the ambient's own files, none at the user's line. The tags claim the predeclared `none` atom's name, flipping every `none` sentinel and stopping the ambient's `t | none` unions from solving.

The landed DS2022 gate covers only enum cases (the case loop in ds-check's resolve/package.rs). The tag declaration path needs the same reserved-label reading: a tag spelling `none` refuses at its own span. The bare `tag none` face needs a separate ruling on whether restating the unit atom as a tag stays transparent the way a bare case does.
Landed 2026-12-08, e4086443, machine ruling by lane-none-tag.

Ruling (machine): a tag mints a fresh nominal atom and claims its label in the type namespace whatever its payload — unlike a bare enum case, which restates an existing unit atom of its own enum — so the bare tag face gets no transparency exception and ALL three faces (bare, brace, tuple) refuse at the tag's own span with DS2022, at collection, ahead of the namespace claim. The bare-face question the card raised resolves as refuse.

Implementation: the reserved-name gate extends to the `ItemKind::Tag` arm of ds-check's resolve/package.rs; DS2022's variant renames `NonePayloadCase` to `ReservedNoneName` as the code now covers both declaration families. Message: "`none` is the predeclared unit atom; a tag cannot claim the name".

Counts before/after (ds check under the std ambient): bare 59 -> 1, brace 176 -> 1, tuple 177 -> 1; the one remaining diagnostic sits at the user's own span, zero diagnostics point into ambient files.

Evidence: nextest ds-diag + ds-check + ds-cli, 1640 passed / 0 failed. Pins: ds-check `a_tag_named_none_refuses_at_its_declaration` (three faces, one diagnostic each, plus a namespace-claim absence pin), ds-cli `a_none_tag_refuses_at_the_user_line_only` (all three faces under the ambient, user-line-only), the import-fact pins updated to the no-namespace-claim semantics, the predeclared-atom restatement pin narrowed to the bare enum case, and the nursery fixture's tag-based ambient stand-in dropped.

Sibling faces found while probing, NOT fixed here, carded: none-head-family-flood (struct/enum/alias/fn/trait heads spelling none flood 105/105/107/124/182) and none-bare-case-crossfile-flip (a bare none case, transparent per-file, flips the ambient's sentinel uses cross-file, 9 DS4017).
