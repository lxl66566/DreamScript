---
id: ast-path-delim-empty-args
description: The AST field doc calls Type::Path.delim read-only for an empty argument list, but an empty case-type reference's parens are load-bearing
status: open
priority: 3
type: task
tags: [parse, fmt, docs]
created_at: 2026-12-04T07:56:59.189328114Z
updated_at: 2026-12-04T07:56:59.189328114Z
---
Found 2026-12-04 in the fmt audit lane. `Type::Path.delim`'s field doc in `crates/ds-parse/src/ast.rs` says "read only when `args` is non-empty", but an empty case-type reference (`badnumber()`) carries a load-bearing `Delim::Paren`: dropping the pair re-parses the reference as the nominal path (a different `delim` and a lost case-type application). The AST-preservation gate caught it, and `crates/ds-fmt/src/ty.rs` now emits the pair for `Delim::Paren` whatever the argument count. The remaining work is parse-side: correct the field doc, or normalize an empty case-type reference at conversion if the case-type reading is meant to be unreachable.
