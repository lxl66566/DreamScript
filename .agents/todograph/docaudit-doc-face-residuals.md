---
id: docaudit-doc-face-residuals
description: ds doc TARGET parses a file with top-level statements in library mode
status: done
priority: 2
type: decision
tags: [M7, doc, ds-cli]
assignee: lane-r1-pkg
created_at: 2026-12-04T11:22:46.600514631Z
updated_at: 2026-12-04T21:49:47.002956102Z
done_at: 2026-12-04T21:49:47.002956102Z
---
Fresh audit of `ds doc`'s rendering (lane docaudit, 2026-12-04). Landed in the same round: a tag struct-payload field's `///` run is recovered from the item's deep trivia (the enum case recovery's own rule) and renders under the field name, the checked-in reference staying byte-identical since no @std tag payload field carries a run; both recoveries now call `ds_parse::doc::run_above`, so the dumper's third private copy of the rule is gone.

Residual 1 (landed 2026-12-04): a trait member `fn`'s and an impl member `fn`'s `///` run now render as one `- `fn`: run` bullet under the face, the struct-field and enum-case layout unchanged; a member carrying no run of its own renders nothing, so an impl never re-serves the trait's text. The runs come from the parse layer's own `FnDecl::doc` slot, never a trait lookup. The checked-in reference gains 146 runs (44 in the `@std` section: json 22, codec 21, error 1; 102 in the language section) covering 192 `///` lines. Pinned by `a_fixture_pins_the_trait_and_impl_member_doc_slots` and the existing reference byte gate in `crates/ds-cli/tests/doc.rs`.

Residual 2 (landed 2026-12-04): a package-root dump names each entry's member file by the bundle-relative `/`-separated spelling the walk records, so two same-named declarations from different files stay distinguishable and entries sharing a label and face sort by file; a single-file target carries no label and the language and @std sections render unchanged. Pinned by `a_package_root_pins_each_entries_member_file` and the unchanged reference byte gate.

Residual 3 (landed 2026-12-04): a member run splits into paragraphs on an empty `///` line, the first paragraph on the bullet line and each later one indented beneath a blank line, so a paragraph break no longer folds into a double space; lines within a paragraph still fold with single spaces. Pinned by `a_fixture_preserves_a_member_runs_paragraph_break`.

Residual 4: `ds doc TARGET` parses every target in library mode, so a file carrying top-level statements refuses DS1014 while the verb's contract names any .ds file (`ds info` shares the refusal, and there the `.dsi` gate makes it right). Dumping such a file's declarations needs a script-mode parse whose synthesized `main` stays out of the gate.

## Investigated (2026-12-05, lane-r1-sweep2)

Ground truth. `collect_source` (`crates/ds-cli/src/doc.rs:272`) parses every target member with `ds_parse::parse` — library mode (`crates/ds-parse/src/lib.rs:120`) — so a file carrying top-level statements refuses DS1014 at `script_stmt_expr` (`crates/ds-parse/src/convert/mod.rs:225`, the emit at 230) while the verb's contract names any .ds file. The script door exists: `parse_script` (lib.rs:138) folds the statements into one synthesized `main` appended as the last item (`fold_script_main`, convert/mod.rs:452), detectable by the fold's own empty-span identity (the binder pattern and lambda keep empty spans, convert/mod.rs:479), and a written `main` collision refuses inside the fold. `ds info` shares the refusal behind its `.dsi` gate, where library mode is right.

Options. (a) The file-target face parses with `parse_script` and `collect` skips the synthesized main by the fold's identity; package members stay on `parse`. (b) Keep library mode and narrow the verb's contract to declaration files. (c) A third parse-layer mode that accepts statements but never synthesizes.

Recommendation. (a) — the dump's job is surface reporting and the verb's documented contract is any .ds file, and the fold's empty-span identity is already the established detection rule, so the script shape renders its real declarations with no new parse-layer mode and no contract narrowing. Landing: `crates/ds-cli/src/doc.rs` (`collect_source` picks the mode for file targets; the skip rule in `collect` at doc.rs:283) plus a fixture pinning a statement file's dump.

## Ruled (2026-12-05, machine, coordinator)

The file-target face parses with parse_script and the collect fold skips the synthesized main by its empty-span identity; the verb contract stays any .ds file and ds info stays unchanged.
## Landed (2026-12-05, lane-r1-pkg)

Residual 4 landed on lane/r1-pkg. `collect_source` takes the mode: the file target face parses with `parse_script` (the verb's contract stays any .ds file), package members and the toolchain's own sources stay on library `parse`, and `ds info` is untouched (its `.dsi` gate keeps the library grammar and still refuses statement files with DS1014). The gate skips the synthesized `main` by the fold's empty-span identity (`is_folded_main`: a `main` binding whose binder pattern and lambda spans are both empty — a pair no written node owns). The checked-in reference byte gate stays green (the reference parses library mode). Pin: `a_statement_file_docs_without_the_synthesized_main_surfacing` (the statement file's declarations and doc run render, no `main` surfaces, and the same file still refuses DS1014 under `ds info`). Suite: ds-cli doc 11 passed.
