---
id: errors-table-drift-ambiguous-tag-member
description: docs/en/errors.md's DS2046 row carries a sentence the registry's own doc comment does not, so the error-table drift test is red on main
status: done
priority: 3
type: task
tags: [ds-diag, docs]
assignee: lane-drift-hygiene
created_at: 2026-12-05T14:57:16.011Z
updated_at: 2026-12-05T21:41:12.161641604Z
done_at: 2026-12-05T21:41:12.161641604Z
---
`the_error_table_is_the_registrys_own_bytes` (`crates/ds-cli/tests/doc.rs`) compares `docs/en/errors.md` against `ds doc --errors`. On branch lane/r6-constorder's base, `git show 9dae9441 -- docs/en/errors.md` edits the DS2046 row by hand ("A generic enum head with several applications in one position refuses here too: ...") without touching `ErrorCode::AmbiguousTagMember`'s doc comment in `crates/ds-diag/src/code.rs`, so the dumper's row is the shorter text and the drift test fails.

The repair is to move that sentence into the registry variant's doc comment and regenerate the table with `ds doc --errors`; regenerating alone would drop the sentence from the docs. Neither belongs to the const-read lane, which inserted its own DS2062 row in place and left the DS2046 row as it stands.

2026-12-06 (machine, lane drift-hygiene): already repaired upstream — bc90afb6 moved the sentence into `AmbiguousTagMember`'s doc comment and the DS2046 row matches; `the_error_table_is_the_registrys_own_bytes` passes and `ds doc --errors` is byte-identical to docs/en/errors.md at 12191043. Closed as no-op.
