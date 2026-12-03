---
id: a3-fmt-drops-for-comptime
description: "ds fmt drops the for comptime qualifier: the loop renders bare and a clean comptime program refuses DS2032 after formatting"
status: open
priority: 1
type: task
tags: [fmt, audit-a3]
created_at: 2026-12-02T21:17:34.160781438Z
updated_at: 2026-12-02T21:17:34.160781438Z
---
Current state (main tip 1c29f61c, audit lane a3, 2026-12-03). `ds fmt` drops the `comptime` qualifier on a comptime-expansion loop: `Expr::For` carries the flag, the renderer never reads it.

Repro: `struct s { a: int }` + `fn f() -> int {` + `for comptime x in fields(s) { println(x.name) }` + `0` + `}` + `fn main() -> int { f() }` runs clean (rc 0); after `ds fmt` the loop spells `for x in fields(s)` and the same run refuses: DS2032 "`fields` answers reflection at compile time only" + DS2002 "`s` is a type, not a value". Corpus confirmation: crates/ds-cli/tests/fixtures/comptime_field_seam.ds flips rc 0 to 1 under `ds check` after fmt (49 sites). The bug also rides the LSP document-formatting and on-type-formatting paths (same crate).

Cause: crates/ds-fmt/src/expr.rs:649-673, the `Expr::For` arm of the expression renderer — both the block-body branch (`"for "` then pattern) and the parenthesized branch omit the flag; the AST field is `comptime: bool` (crates/ds-parse/src/ast.rs:1068).

Next slice: emit `"for comptime "` when the flag is set in both branches; add a fmt-round-trip pin over a comptime-for fixture (the corpus probe that caught it: fmt then `ds check` must not gain diagnostics).
