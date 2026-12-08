---
id: fmt-tail-doc-promoted
description: A /// line the tail run migrates above a declaration re-parses as its doc run, so ds doc and the LSP render a doc the source never attached
status: done
priority: 2
type: decision
tags: [fmt, docs]
assignee: lane-fmt-doc
created_at: 2026-12-05T14:28:14Z
updated_at: 2026-12-05T22:09:37.285130306Z
done_at: 2026-12-05T22:09:37.285130306Z
---
Found 2026-12-05 in the r2 fmt audit lane. An interior line comment that cannot ride its element's tail line (a second line comment; the first prints directly above the element) is migrated above the top-level item, at the item's start: `const x = g(1, /// one\n  /// two\n  2)` formats to `/// one\nconst x = g(1, 2) /// two`, and re-parsing that output sets the item's doc slot to `/// one` — the formatter's own splice turned deep trivia into a declaration doc. `ds doc` and the LSP hover read the nearest run, so they now render a doc the author attached to an argument; `ds fmt` is the only step that made it a doc (verified by formatting and reading the re-parsed `Item::doc`). The same splice on a block statement moves the run into the statement's leading trivia, where no doc slot reads it, so the item grain is the affected face.

The migration is documented for plain comments (`crates/ds-fmt/src/lib.rs`, Trivia placement: the line comments that cannot share the tail print directly above the declaration), and the flattening that elides the interior line leaves no interior site to print at — so the fix shape is a ruling: accept the doc promotion and state it, demote a migrated `///` line to a plain `//` spelling, or keep it as an own-line comment below the item where the next declaration's leading run must not claim it. Evidence: `crates/ds-fmt/src/expr.rs:110` (`tail_run` splits the line comments) and `crates/ds-fmt/src/lib.rs:468` (`render_item`'s `splice_above` at the item start); the parse-side attachment is `crates/ds-parse/src/convert/mod.rs:86`.

Machine ruling (2026-12-06): the formatter never promotes a migrated `///` line into an item doc. An interior line comment that cannot share its element's tail prints directly above the declaration as a plain comment, and a `///` demotes to `//` there: no doc slot exists at that grain, and promotion fabricates one that ds doc and the LSP render. Rationale: the formatter must not change which node a comment attaches to at the item grain. Update the placement code (expr.rs tail_run / lib.rs splice_above path) so the migrated `///` prints demoted, and state the rule in the placement comment. Plain interior `//` lines keep today's placement (already documented).

Landed (2026-12-06, lane/fmt-doc): the tail-run placement prints a relocated `///` line demoted at every face — the above-element splice and the tail-line ride, item and statement grain alike — since no doc slot exists at that grain and a printed `///` would re-parse into one; a comment that already shared the element's last source line keeps its spelling, and a demoted line records no verbatim range (its bytes are formatter-authored). The comment-budget gate normalizes exactly that one spelling delta and pins the no-promotion direction (`budget_text`, `Probe::doc_lines`). Pinned by `a_migrated_doc_line_demotes_to_a_plain_comment` (demoted probe output, empty re-parsed `Item::doc`, statement leading trivia stays plain, idempotence); the six loose-run goldens now expect the demoted spelling.
