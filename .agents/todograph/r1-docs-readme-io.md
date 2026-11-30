---
id: r1-docs-readme-io
description: P0-1 the README showcase examples refuse; R6 the doc misalignments; C5 the IO faces have no example
status: in_progress
priority: 0
type: task
tags: [review-2026-12-01, docs]
assignee: lane-a
created_at: 2026-11-30T21:40:37.7879301Z
updated_at: 2026-11-30T21:41:46.232929634Z
---
Lane r1-docs (sp-a), worktree wt/r1-docs, branch lane/r1-docs.
Review source: docs/reviews/2026-12-01-full.md items P0-1, R6, C5.
- P0-1: both README showcase examples refuse at HEAD (first(rows)/len(path) are DS4017 private seam names; the concurrency example declares var sizes outside the nursery and pushes from spawn -> DS3008). Rewrite to the member forms and the collect-style nursery (examples/nursery.ds:19-38 is the model), run the fixed snippets, and rewrite the commented output to the measured output.
- R6: status.md milestone table has stray pipes (M8 row gone, M9 glued to M7); pitfalls/runtime-memory.md still shows http_get as a total-signature sample; reference.md:3 points users at `ds doc > file` (PowerShell writes UTF-16 BOM; the authoritative path is python3 tools/regen_docs.py) - fix the generator template if reference.md is generated, never hand-edit generated text; examples/README.md claims "run any of them" but pub_import.ds and the native-binding example need package mode; examples/files.ds drops ds_files_example.txt into the CWD.
- C5: the new IO faces (http_get response record, open_write/write_exact, send_bytes/recv_bytes) have zero examples; the first natural attempt (const r = http_get(url)?) hits DS2001/DS4009 - the example must show the is-narrowing spelling. Add an examples/ IO sample with verified output.
Constraints: do NOT touch docs/en/tutorial.md (lane r1-ambient owns it), do NOT regen reference.md tables (manager regens at integration), do NOT touch crates/ sources except build/run for verification.
