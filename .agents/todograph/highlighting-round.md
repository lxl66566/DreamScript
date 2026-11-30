---
id: highlighting-round
description: Rewrite the fallback TM grammar (recursive interpolation, member calls) and fix the scalar-atom enumMember misclassification in the server
status: done
priority: 2
type: task
created_at: 2026-11-30T16:06:14.716823993Z
updated_at: 2026-11-30T16:06:15.790595891Z
done_at: 2026-11-30T16:06:15.790595891Z
---
# Highlighting polish for the vscode extension

The author reported the fallback tier weak: `x.push()`'s member uncolored, interpolation expressions uncolored. Investigation: the semantic tier already answered both (dumped against the live server), so the gap was the TextMate grammar — plus a real server-side misclassification: the scalar atoms (`int` etc., ambient `pub tag` rows) painted as enumMember.

## Landed 2026-11-30

- Grammar: recursive `${...}` embedding, member-call/member coloring, `$x` holes, builtin scalar coloring; pinned by an oniguruma-engine tokenize test (vscode-textmate + vscode-oniguruma devDeps).
- Server: `def_tok` answers the 8 scalar atom names as keywords.
- Tests: ds-lsp 102 green; extension 16 green.

## Known residuals

- Bare field reads `x.f` stay unclassified in both tiers (the checker records no type-directed resolution for them; the TM member color shows through).
- TM colors member calls `entity.name.function` even when the member is a fn-typed field — approximation.
