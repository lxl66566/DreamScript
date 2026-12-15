---
id: corpus-text-join-bytes
description: "One non-string join row in lists_surface.ds and one list[bytes] join row in bytes_surface.ds: the text-trait join and bytes_join never run under the corpus gate"
status: done
priority: 3
type: task
tags: [conformance, corpus, std]
assignee: r18corpus2
created_at: 2026-12-13T19:55:05.647097148Z
updated_at: 2026-12-13T21:03:55.891590333Z
done_at: 2026-12-13T21:03:55.891590333Z
---
# corpus-text-join-bytes

## Current state

The generalized `join` over the text trait (97179f22) and the `bytes_join` native (89388a27) are fixture-only: fixtures/join_face.ds joins scalar lists through each element's own text impl and fixtures/bytes_join.ds + crates/ds-cli/tests/bytes_join.rs pin the multi-chunk byte join. Every corpus join is over list[string] (lists_surface.ds:72-73, real_log_analysis.ds:129, real_format_convert.ds:387 and :394, packages/real_library/app/main.ds:123 and :139); bytes_surface.ds pins list[bytes] equality and contains but no join.

## Next slice

Two run rows: one non-string join row in lists_surface.ds's join section (an int or bool list rendering through the elements' text impls, beside the existing string rows), and one list[bytes] join row in bytes_surface.ds (multi-chunk join with the empty-list and one-element answers).

## Accept

Both rows byte-pinned under the corpus gate; the fixtures keep their branch census; the matrix row re-classified CORPUS in the same landing.

## Landed (2026-12-14, lane r18corpus2, 50525f5a, base b8806264)

The lists join row: tally_line beside csv_line in lists_surface.ds's join section — `[3, 1, 4].join(", ")` and `[true, false].join("/")` through one answer, the golden row `3, 1, 4|true/false` beside the string rows' `alpha,beta,gamma|`. The bytes join row: assembled in bytes_surface.ds, the multi-chunk answer's show (`bytes[97, 98, 99, 100, 101, 102]`) beside the empty-list and one-element answers (`0 true`). Both byte-pinned in conformance.rs, the lists golden the file's first run leg. Fixtures untouched (join_face.ds and bytes_join.ds keep their branch census); the coverage matrix row 3 re-classified CORPUS in the same landing; the parity seeds for the three edited files re-synced.

Getting lists_surface.ds runnable was the slice's real work: the file could never execute under the gate — its two reject items and record_iteration's for-in record-member read (which refuses at lowering, DS4009) sat in one file, and the run verb lowers every item regardless of the header stages. The rejects and the boundary shape moved to the new lists_refusal.ds on the check leg (the toplevel_consumption.ds convention; record_iteration re-staged typecheck with the boundary named — the run shape stays pinned by records_lists.ds's indexed walk), lists_surface.ds rides the run golden all-run-stage, and the ds-check gate test split with the files (the affirmative file's items check clean, the refusal file keeps the two reject pins). Gates: clippy -p ds-cli -D warnings clean, nextest -p ds-cli -j 4 1072/1072 green (the pre-existing main doc-drift pin the_reference_is_the_dumpers_own_bytes excluded: ambient.ds 89388a27 landed after the reference's e1fd4b9a regen — the regen belongs to a std lane, reported).
