---
id: fmt-tag-payload-field-docs
description: ds fmt moves a /// run above a tag's struct-payload field to the tag's tail line; the parse gives tag payload fields no doc slot and the folded payload has no site
status: open
priority: 2
type: task
tags: [fmt, audit]
assignee: ""
created_at: 2026-12-03T09:48:00Z
updated_at: 2026-12-03T09:48:00Z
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
