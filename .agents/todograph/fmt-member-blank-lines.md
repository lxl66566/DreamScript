---
id: fmt-member-blank-lines
description: "ds fmt drops blank lines between member-list elements while statement runs keep one; the canonical rule for member lists needs a ruling"
status: open
priority: 3
type: decision
tags: [fmt, canonical-form]
created_at: 2026-12-05T14:28:14Z
updated_at: 2026-12-05T14:28:14Z
---
Found 2026-12-05 in the r2 fmt audit lane. Every member-list render joins its elements with a bare `'\n'` (`write_struct`, `write_enum`, `write_trait`, `write_impl`, and `write_match`'s multiline arms), so a blank line the author put between two members is dropped: `struct s {\n  x: int\n\n  y: int\n}` formats to the tight two-line body, and a trait's `fn` members, an impl's members, an enum's cases, and a match's arms behave the same. The statement runs in the same file preserve one blank line through `ElemStream::begin`, and the crate docs state "Blank-line runs between elements collapse to at most one blank line" without scoping that to statements (`crates/ds-fmt/src/lib.rs`, Trivia placement), so the two element families answer opposite rules.

The blank-line budget cannot see it: `common::norm_block` records gaps between consecutive statements alone, so no gate compares a member list's gaps at all. Fixing it one way (preserve one blank, matching statements) or the other (tight by rule, and scope the doc sentence to statement runs) is a zero-option canonical-form ruling; the preserve path routes the member loops through `ElemStream` and moves every checked-in member list that carries a blank line, the tight path is a doc edit plus a byte-exact fixture pinning the tight spelling. Evidence: `crates/ds-fmt/src/decl.rs:320,503,647,697` (member loops) and `crates/ds-fmt/src/expr.rs:236,846` (`write_block_elems` preserves via `ElemStream`, `write_match` arms do not), the budget walk at `crates/ds-fmt/tests/common/mod.rs:233,598`.
