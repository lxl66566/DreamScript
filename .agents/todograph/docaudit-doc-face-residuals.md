---
id: docaudit-doc-face-residuals
description: ds doc TARGET parses a file with top-level statements in library mode
status: open
priority: 2
type: decision
tags: [M7, doc, ds-cli]
assignee: lane-docmember
created_at: 2026-12-04T11:22:46.600514631Z
updated_at: 2026-12-04T13:00:00.000000000Z
---
Fresh audit of `ds doc`'s rendering (lane docaudit, 2026-12-04). Landed in the same round: a tag struct-payload field's `///` run is recovered from the item's deep trivia (the enum case recovery's own rule) and renders under the field name, the checked-in reference staying byte-identical since no @std tag payload field carries a run; both recoveries now call `ds_parse::doc::run_above`, so the dumper's third private copy of the rule is gone.

Residual 1 (landed 2026-12-04): a trait member `fn`'s and an impl member `fn`'s `///` run now render as one `- `fn`: run` bullet under the face, the struct-field and enum-case layout unchanged; a member carrying no run of its own renders nothing, so an impl never re-serves the trait's text. The runs come from the parse layer's own `FnDecl::doc` slot, never a trait lookup. The checked-in reference gains 146 runs (44 in the `@std` section: json 22, codec 21, error 1; 102 in the language section) covering 192 `///` lines. Pinned by `a_fixture_pins_the_trait_and_impl_member_doc_slots` and the existing reference byte gate in `crates/ds-cli/tests/doc.rs`.

Residual 2 (landed 2026-12-04): a package-root dump names each entry's member file by the bundle-relative `/`-separated spelling the walk records, so two same-named declarations from different files stay distinguishable and entries sharing a label and face sort by file; a single-file target carries no label and the language and @std sections render unchanged. Pinned by `a_package_root_pins_each_entries_member_file` and the unchanged reference byte gate.

Residual 3 (landed 2026-12-04): a member run splits into paragraphs on an empty `///` line, the first paragraph on the bullet line and each later one indented beneath a blank line, so a paragraph break no longer folds into a double space; lines within a paragraph still fold with single spaces. Pinned by `a_fixture_preserves_a_member_runs_paragraph_break`.

Residual 4: `ds doc TARGET` parses every target in library mode, so a file carrying top-level statements refuses DS1014 while the verb's contract names any .ds file (`ds info` shares the refusal, and there the `.dsi` gate makes it right). Dumping such a file's declarations needs a script-mode parse whose synthesized `main` stays out of the gate.
