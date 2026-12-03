---
id: a3-fmt-drops-for-comptime
description: "ds fmt drops the for comptime qualifier: the loop renders bare and a clean comptime program refuses DS2032 after formatting"
status: done
priority: 1
type: task
tags: [fmt, audit-a3]
created_at: 2026-12-02T21:17:34.160781438Z
updated_at: 2026-12-02T21:26:47.113118583Z
done_at: 2026-12-02T21:26:47.113118583Z
---
Current state (main tip 1c29f61c, audit lane a3, 2026-12-03). `ds fmt` drops the `comptime` qualifier on a comptime-expansion loop: `Expr::For` carries the flag, the renderer never reads it.

Repro: `struct s { a: int }` + `fn f() -> int {` + `for comptime x in fields(s) { println(x.name) }` + `0` + `}` + `fn main() -> int { f() }` runs clean (rc 0); after `ds fmt` the loop spells `for x in fields(s)` and the same run refuses: DS2032 "`fields` answers reflection at compile time only" + DS2002 "`s` is a type, not a value". Corpus confirmation: crates/ds-cli/tests/fixtures/comptime_field_seam.ds flips rc 0 to 1 under `ds check` after fmt (49 sites). The bug also rides the LSP document-formatting and on-type-formatting paths (same crate).

Cause: crates/ds-fmt/src/expr.rs:649-673, the `Expr::For` arm of the expression renderer — both the block-body branch (`"for "` then pattern) and the parenthesized branch omit the flag; the AST field is `comptime: bool` (crates/ds-parse/src/ast.rs:1068).

Next slice: emit `"for comptime "` when the flag is set in both branches; add a fmt-round-trip pin over a comptime-for fixture (the corpus probe that caught it: fmt then `ds check` must not gain diagnostics).

Landed (lane-f1, worktree fmt-comptime, commit 9b585481, 2026-12-03). Fix: crates/ds-fmt/src/expr.rs For arm now renders `for comptime ` before the pattern in both shapes (plain block-body and parenthesized re-parse form); the grammar already admits the flag ahead of either branch, so the output re-parses with the flag set. Sweep result: Expr::For.comptime was the only AST flag the fmt arms dropped — every other source-spelled flag (ImportPath.at_sign, LocalDecl.mutable, StructDecl.has_body, Type::Ptr.mutable, Lambda.arrow, Tuple/Pattern trailing_comma, Range.inclusive, Call.selection, ParamMode) is read by the renderer. Pins: new crates/ds-fmt/tests/comptime_for.rs (qualifier presence both shapes, idempotence across the comptime spelling, parse-level flag re-read true after fmt, plain loop gains no qualifier, both spellings through the AST-shape/comment/blank gates); one POSITIVE corpus fixture in crates/ds-fmt/tests/common/mod.rs (count gate 110 to 111 in corpus.rs) so the shape dump compares the flag on every corpus run. Fixture-level: comptime_field_seam.ds through the built ds binary checks clean (rc 0) before and after ds fmt, fmt --check reports unchanged, 49 qualifiers intact; the pins were verified regression-sensitive by reverting the fix (3 of 4 tests fail). ds-cli build_identity_watch green (no identity reseat; fmt folds no identity). ds-fmt nextest 63/63, clippy -D warnings clean. LSP riders (ds-lsp document/on-type formatting at features.rs:1608/1674) share format_source and need no separate pin.