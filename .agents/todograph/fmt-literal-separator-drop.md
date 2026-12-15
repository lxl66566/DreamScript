---
id: fmt-literal-separator-drop
description: ds fmt strips integer digit separators (1_000_000 prints 1000000) while radix prefixes and width suffixes survive; the tutorial teaches separators
status: done
priority: 3
type: task
tags: [fmt, tutorial, audit]
assignee: r19lang
created_at: 2026-12-14T21:05:03.460907384Z
updated_at: 2026-12-14T21:53:09.579661739Z
done_at: 2026-12-14T21:53:09.579661739Z
---
Found on lane r19fmt's tutorial fence audit (2026-12-15, machine-made, against 413f3b141): `ds fmt` rewrites `sleep(10_000_000)` to `sleep(1000000)` (tutorial concurrency fence) and `const a = 1_000_000` to `const a = 1000000`, while `0xff`, `0b1010`, `0o777`, `42u32`, `2.0f32` keep their spelling. The tutorial (docs/en/tutorial.md, "Values and bindings") teaches "literals take separators and radix prefixes (`1_000_000`, ...)" and the parse suite pins separator spellings as accepted positives, so the one literal face the formatter erases is the one the prose names first. Value-preserving, so a taste call rather than a bug: rustfmt keeps `1_000_000`; python's formatter drops the separator the source wrote.

Accept: decide the formatter's number-printer contract and pin it. Either the printer regroups decimal digits (3s, rustfmt-style) so the tutorial's spelling is fmt-stable, or the drop stays and the tutorial's values paragraph notes that fmt prints the bare digits. Evidence: `ds fmt` over `const a = 1_000_000\nconst b = 0xff\n...` in the audit scratch.

## Ruling (2026-12-15, machine-made, pending author review) — the drop stays

The number-printer contract: the canonical form is the AST's bare digit text; separators are accepted input sugar the printer never reproduces, radix prefixes and width suffixes keep their spellings, and the value is untouched. The bare output is a fixed point (fmt of fmt output is byte-identical).

Why not the alternatives: verbatim-preserve (rustfmt-style) would make numbers a third source-owned category beside strings/comments with no precedent in this formatter, which is canonicalizing everywhere else (angle generics already re-render as brackets), and would leave fmt output, diagnostics, and hover spelling the same value two ways; regrouping (3s) imposes threshold and per-radix rules the syntax-sugar budget does not want and rewrites users' bare digits. The AST's own canonical text is separator-free by design, so bare digits keep one spelling across every tool face.

Landed: the canonical.rs pin rewritten as the contract (decimal, binary, hex, octal, float, suffix faces plus the fixed-point face) and the tutorial's values paragraph notes `ds fmt` prints the bare digits. No src change — the behavior already matched the contract; what was missing was the decision, the pin, and the tutorial clause.
