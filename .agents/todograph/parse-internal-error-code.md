---
id: parse-internal-error-code
description: Internal parser failures ride the user-facing UnexpectedToken code with no span; one internal_error constructor plus a dedicated internal code
status: done
priority: 2
type: task
tags: [M1, diag]
created_at: 2026-12-03T20:22:40.080527144Z
updated_at: 2026-12-03T21:57:11Z
---
Verified 2026-12-04 (lane front-review): crates/ds-parse/src/worker.rs:88,96,133 emit 'internal parser error: ...' as stable DS1xxx syntax errors with no --> location, misclassifying a tooling failure, and the three message strings are hand-duplicated. One constructor, one internal code; keeps the user-facing code table honest.

## Landed (2026-12-04, lane smallfix)
DS1021 InternalParserError minted in the Parse class: main's table topped at DS4028, the Parse class at DS1020, and no open board card claimed the number (the minted-once check). One internal_error(detail) constructor in worker.rs serves the three sites (worker could not start, worker stopped, grammar panicked), keeping the internal parser error message prefix under the dedicated code, so the user-facing DS1001 table stays syntax-only; the refused-spawn test now pins the code beside the message. docs/en/errors.md regenerated through tools/regen_docs.py, reference.md byte-unchanged.
