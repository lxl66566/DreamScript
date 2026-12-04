---
id: ast-path-delim-empty-args
description: The AST field doc calls Type::Path.delim read-only for an empty argument list, but an empty case-type reference's parens are load-bearing
status: done
priority: 3
type: task
tags: [parse, fmt, docs]
assignee: lane-astpath
created_at: 2026-12-04T07:56:59.189328114Z
updated_at: 2026-12-04T13:21:52.984616426Z
done_at: 2026-12-04T13:21:52.984616426Z
---
Found 2026-12-04 in the fmt audit lane. `Type::Path.delim`'s field doc in `crates/ds-parse/src/ast.rs` says "read only when `args` is non-empty", but an empty case-type reference (`badnumber()`) carries a load-bearing `Delim::Paren`: dropping the pair re-parses the reference as the nominal path (a different `delim` and a lost case-type application). The AST-preservation gate caught it, and `crates/ds-fmt/src/ty.rs` now emits the pair for `Delim::Paren` whatever the argument count. The remaining work is parse-side: correct the field doc, or normalize an empty case-type reference at conversion if the case-type reading is meant to be unreachable.

2026-12-04: conversion keeps `Delim::Paren` with an empty argument list (`crates/ds-parse/src/convert/type.rs`), so nothing normalizes; the field doc now states the delimiter is load-bearing with no arguments too, and the `args` doc and the `Delim` enum's synthesized-spelling sentence name the case-type payload and generic application respectively. Pinned by `zero_arg_case_type_refs_keep_the_paren_delim` in `crates/ds-parse/tests/parse_suite.rs` and the format-reparse assertions in `zero_arg_case_type_refs_keep_their_parens` in `crates/ds-fmt/tests/canonical.rs`.
