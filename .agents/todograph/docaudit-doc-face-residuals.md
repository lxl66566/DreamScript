---
id: docaudit-doc-face-residuals
description: ds doc renders no trait or impl member /// runs (29 and 140 in @std), a module dump has no member provenance, a multi-line member run folds onto one line
status: open
priority: 2
type: decision
tags: [M7, doc, ds-cli]
created_at: 2026-12-04T11:22:46.600514631Z
updated_at: 2026-12-04T11:24:58.509088558Z
---
Fresh audit of `ds doc`'s rendering (lane docaudit, 2026-12-04). Landed in the same round: a tag struct-payload field's `///` run is recovered from the item's deep trivia (the enum case recovery's own rule) and renders under the field name, the checked-in reference staying byte-identical since no @std tag payload field carries a run; both recoveries now call `ds_parse::doc::run_above`, so the dumper's third private copy of the rule is gone.

Residual 1 (the shape call): a trait member `fn`'s and an impl member `fn`'s `///` run never renders. About 175 `///` lines sit above trait and impl members across the @std sources and none of them reaches `docs/en/reference.md` — the parse model's canonical copy of those docs (the trait member's run is what the LSP hover serves at every impl member too) is invisible in the checked-in reference, and the bodiless inherent members (`impl string { fn trim(self) -> string }`, the json decoder/encoder members) read as undocumented signatures there. `member_docs` deliberately returns nothing for these arms and the impl face prints member signatures only. Rendering them the way struct fields and enum cases render (one `- `name`: run` bullet under the face) is mechanical but a product call: it adds roughly 120 bullets to the checked-in reference, and the impl faces have no `####` heading of their own to hang them under. Either render them, or record the ruling that member docs stay source-only.

Residual 2: a package-root dump merges every member's entries into one sorted list with no provenance, so two same-named declarations from different files render two byte-identical `#### `name`` headings under one family. A file label per entry (or per family) is a format change.

Residual 3: a member's multi-line run folds onto one bullet line joined with single spaces, so an interior empty `///` line (a paragraph break inside the run) reads as a double space.

Residual 4: `ds doc TARGET` parses every target in library mode, so a file carrying top-level statements refuses DS1014 while the verb's contract names any .ds file (`ds info` shares the refusal, and there the `.dsi` gate makes it right). Dumping such a file's declarations needs a script-mode parse whose synthesized `main` stays out of the gate.
