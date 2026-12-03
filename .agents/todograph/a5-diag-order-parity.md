---
id: a5-diag-order-parity
description: "Same broken file, different diagnostic order per verb: ds check sorts by position, ds run/ds fmt emit raw parse order with EOF-recovery unclosed last"
status: done
priority: 3
type: task
tags: [audit, cli, diagnostics]
created_at: 2026-12-02T22:37:33.336137337Z
updated_at: 2026-12-03T04:14:48Z
---
## Current state (tip e08fe19b)

The same broken file renders its syntax diagnostics in different orders per verb. For a file with four independent lexical errors (stray `)` line 2, unclosed `(` line 3, unterminated string line 6, stray `;` line 7): `ds check` prints them in source order (2, 3, 6, 7) while `ds run` and `ds fmt` print (2, 6, 7, 3) — the EOF-recovery `unclosed '('` diagnostic travels last, below later-position errors. First diagnostic and spans agree; only ordering diverges, which edits/LSP-adjacent tooling comparing verb outputs (and goldens pinned per verb) will trip over.

## Repro

```
printf 'const a = 1\nconst b = )\nfn f(x: int {\n  x + 1\n}\nconst c = "unterminated\nconst d = 2;\n' > m.ds
ds check m.ds   # order: 2:11, 3:5, 6:24, 7:12
ds run m.ds     # order: 2:11, 6:24, 7:12, 3:5
ds fmt m.ds     # same order as run, then "4 syntax diagnostic(s); left unformatted"
```

## Cause / owning site

crates/ds-cli/src/check.rs:202 sorts reports by `focus(&report.diag)`; the run and fmt paths print the parser's returned Vec raw — crates/ds-cli/src/source.rs:792/797 (`reject`) and crates/ds-cli/src/fmt.rs:181-190. The parser's own order is scan order with the EOF-recovery unclosed delimiters appended last (crates/ds-parse/src/lexscan.rs `report_unclosed`).

## Next slice

Pick one ordering (source position, `(file, start)` — check's current key) and apply it at a single site every verb shares: either sort inside ds-parse before returning the Vec, or in the shared reject/render helper the run and fmt paths call. Pin a multi-error golden asserting the identical sequence through check, run, and fmt.


## Landed (commit 8ab5c0dc)

Fix site: crates/ds-parse/src/lib.rs `position_ordered` (lib.rs:158), applied at the one collection boundary `parse_mode` (lib.rs:148) returns through, so `ds check`, `ds run`, and `ds fmt` all see the same focus-span (start,end) order; check's own `focus()` sort stays (same key, idempotent) and the card's source.rs/fmt.rs seams went unused. Pin: crates/ds-cli/tests/diag_order_parity.rs one_broken_file_renders_one_order_through_every_verb — the card's four-error file renders 2:11, 3:5, 6:24, 7:12 through all three verbs, the `-->` sequences byte-identical. ds-cli test count at the lane tip: 1073 run, 1069 green, 4 dsi_surface LSP timeouts pre-existing on the base (verified by a base-compare experiment before the split).
