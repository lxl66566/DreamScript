---
id: corpus-text-join-bytes
description: "One non-string join row in lists_surface.ds and one list[bytes] join row in bytes_surface.ds: the text-trait join and bytes_join never run under the corpus gate"
status: open
priority: 3
type: task
tags: [conformance, corpus, std]
created_at: 2026-12-13T19:55:05.647097148Z
updated_at: 2026-12-13T19:55:05.647097148Z
---
# corpus-text-join-bytes

## Current state

The generalized `join` over the text trait (97179f22) and the `bytes_join` native (89388a27) are fixture-only: fixtures/join_face.ds joins scalar lists through each element's own text impl and fixtures/bytes_join.ds + crates/ds-cli/tests/bytes_join.rs pin the multi-chunk byte join. Every corpus join is over list[string] (lists_surface.ds:72-73, real_log_analysis.ds:129, real_format_convert.ds:387 and :394, packages/real_library/app/main.ds:123 and :139); bytes_surface.ds pins list[bytes] equality and contains but no join.

## Next slice

Two run rows: one non-string join row in lists_surface.ds's join section (an int or bool list rendering through the elements' text impls, beside the existing string rows), and one list[bytes] join row in bytes_surface.ds (multi-chunk join with the empty-list and one-element answers).

## Accept

Both rows byte-pinned under the corpus gate; the fixtures keep their branch census; the matrix row re-classified CORPUS in the same landing.
