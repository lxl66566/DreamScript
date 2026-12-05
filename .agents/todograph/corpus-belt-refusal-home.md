---
id: corpus-belt-refusal-home
description: "The one-word union element belt's refusal has no conformance home: a reject item would foreclose the round's run-golden report file"
status: done
priority: 3
type: task
tags: [M3, conformance, lowering]
created_at: 2026-12-05T00:00:00.000000000Z
updated_at: 2026-12-05T14:35:23.133045445Z
done_at: 2026-12-05T14:35:23.133045445Z
---
The string walk and covered-union corpus round landed `conformance/string_walk_report.ds` all run-stage: it covers `for c in s` over multi-byte text, `s.byte_len()`/`c.utf8_len()`, `starts_with`/`ends_with`, and a covered union rendered per live member at a direct binding and through a one-Tag-word list element. The belt refusal a wider union receiver hits has no item there because a `reject` item makes `ds run` fatal, and the file's gate is a run golden (`the_string_walk_report_renders_each_union_member`).

That refusal currently lives only in crate pins: `list[int | none]` shown through the ambient container face checks clean and refuses at the lowering door ("spans more than one word", `crates/ds-lower/tests/derive_show_cover_e2e.rs:389-402`), and the direct-seat optional receiver refuses with the same belt wording (`optional_part_of_distinct_heads_keeps_the_belt_floor`, same file). The corpus rule is that a regression lives in `conformance/`, so this needs the `box_borrowed_reads_refusal.ds` shape: a sibling file staging the belt item as `reject` with no run golden and one dedicated `ds run` test asserting exit 1 and the belt line. The affirmative side stays in `string_walk_report.ds`.

## Landed (2026-12-05, lane/r4-beltreject)

`conformance/union_belt_refusal.ds` stages both seats of the belt: `review` (a `show` derived over the `int | none` field) and `main` (the ambient container face over `list[int | none]`) are `reject` items, `rate` typechecks. The checker accepts the file and `ds run` exits 1 on `error[DS4009]` naming "the substituted type spans more than one word, while the one generic body lowers the variable's value to a single Raw word"; the seat reporting first is the source-order one, both sharing the sentence. `the_multi_word_union_receivers_refuse_at_the_belt` in `crates/ds-cli/tests/conformance.rs` pins exit 1, empty stdout, and the belt sentence; no run golden. The file-list row and the ambient-names bullet landed in `conformance/README.md`. `crates/ds-cli/tests/check.rs` stays untouched: its `assert_corpus_clean` list is explicit and stages reject counts per file, and the lowering-refusal siblings (`box_borrowed_reads_refusal.ds`, `closure_capture_refusal.ds`, `collection_equality_refusal.ds`) are absent from it too.
