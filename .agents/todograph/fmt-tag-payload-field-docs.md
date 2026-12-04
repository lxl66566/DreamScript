---
id: fmt-tag-payload-field-docs
description: ds fmt moves a /// run above a tag struct-payload field; a doc-carrying payload and signature now open so each run stays on its own field/param
status: done
priority: 2
type: task
tags: [fmt, audit]
assignee: ""
created_at: 2026-12-03T09:48:00Z
updated_at: 2026-12-04T07:56:54.011351511Z
---
Found 2026-12-03 in the fmt audit lane. A `///` run above a tag's struct-payload field rides the tag's tail line instead of the field:

```ds
tag t {
  /// the a field
  a: int,
  b: int,
}
```

formats to `tag t { a: int, b: int } /// the a field`. Two causes meet: `ds_parse`'s `member_docs` fills struct fields, trait/impl member fns, and enum-case payload fields, but not tag payload fields, so the run stays deep trivia; and `write_tag` folds the struct payload to one line whatever the source spelled (the ruled canonical form), leaving no site a per-field doc could print at.

The placement a fix must pick is the tag's head (the folded print's only doc site), recovered by field adjacency the way `enum_case_docs` recovers case runs: pair each payload field's `span.start` with its contiguous own-line `///` run, print the runs above the tag line in field order, and let `claim_doc` print each line once. Either the parse fills the slot (`member_docs` gains a `Tag` arm) and `write_tag`'s caller prints it, or the formatter recovers the run from the deep trivia itself. Content is never dropped today — only the attachment to the field is.

Landed 2026-12-03 (lane fmt-payload-doc). Both causes confirmed: `member_docs` fills no tag payload field and `write_tag` folds the payload onto the tag line, so the run stayed deep trivia and the item tail migration printed it behind the tag (the last line comment inline, every earlier one above the declaration).

Fix is formatter-only, no parse change. `decl::tag_field_docs` walks each payload field's contiguous own-line `///` run by the parse layer's own adjacency rule (`doc_run_after`, the generic `case_doc_run` renamed), and a doc-carrying payload opens: each run prints above its own field, the shape structs print (the comma-only payload keeps commas between fields). `recovered_doc_spans` keeps those trivia out of the tail migration. The first cut hoisted the runs above the tag line; a follow-up probe showed `ds doc` then rendered them under the tag (`item.doc`), and the LSP hover reads that same slot (`ds-lsp/src/signature.rs`), so the head placement was rejected as a new misattribution.

The sibling probe found the same defect on a fn parameter: `Param` carries no doc slot and `write_params` folds the parameter list onto the declaration line, so the run rode the tail (`} /// the name`) or a stacked above-run. `decl::param_docs` recovers it and a doc-carrying parameter list opens the signature, each run above its own parameter line, for a top-level `fn`, an `extern fn`, and a trait/impl member. Both recoveries are floored below the declaration's own first line: a run on that line or above belongs to the declaration (a trait/impl member's own `f.doc` sits in the parent item's deep trivia and a one-line payload field shares the tag's line), so a declaration doc can neither open the print nor print twice. Enum case payload fields, struct fields, and impl members already printed in place; no change there.

Pins in `crates/ds-fmt/tests/trivia.rs`: `tag_payload_field_docs_open_the_payload` and `fn_parameter_docs_open_the_signature` (byte-exact opened forms, `common::check`, idempotence, loose/plain-comment migration, and the declaration-doc floor: an attributed one-line tag and a member's own doc beside a real parameter run), red on the parent commit and green after; three doc-carrying declarations joined the generated sweep. `cargo nextest -p ds-fmt` 71/71, clippy `-p ds-fmt --all-targets -D warnings` clean, `ds fmt --check` over examples/benchmarks/conformance exit 0 with all 129 checked-in sources unchanged (no golden or reference churn). `ds-fmt` is outside `BYTECODE_CRATES`, so the build identity and the ambient/std dsmod artifacts are untouched.

Residue (recorded, not fixed): a block-local `fn` statement's and a lambda's parameter doc runs still ride the statement's tail line, since they sit in a statement's deep trivia rather than a declaration body; a `///` sharing a declaration's or field's own source line keeps the shared-line migration, and a tuple tag payload carries no field slot.

Follow-up landed 2026-12-04 (lane fmtaudit2): the recorded residue is closed — a block-local `fn`'s and a lambda's parameter runs now open their own print. `write_stmt` recovers the statement's parameter docs from its deep trivia and `write_lambda` reads a per-element `Ctx` doc pool (the enclosing item's or statement's deep trivia, swapped and restored around each element), and the element tail run skips every doc line a site already claimed instead of a static recovered-span list. Pins in `crates/ds-fmt/tests/trivia.rs` (`block_local_fn_and_lambda_parameter_docs_open_the_signature`), a POSITIVE fixture and the generated sweep. Remaining residue: an opened lambda parameter list inside a struct literal indents from base 0 rather than the statement's indent (card `fmt-lambda-doc-literal-indent`).
