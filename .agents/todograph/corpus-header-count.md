---
id: corpus-header-count
description: "Pre-existing red: real_cli_tool.ds parses 15 items but its // items: header lists 14 (corpus_text missing), failing the conformance gate"
status: done
priority: 2
type: task
tags: [corpus, M, bug]
created_at: 2026-11-29T15:01:43.124326502Z
updated_at: 2026-11-29T15:06:56.026690845Z
done_at: 2026-11-29T15:06:56.026690845Z
---
Found 2026-11-29 by lane r2x at its branch base (pre-existing, untouched by the match round): the ds-check conformance gate test `every_corpus_header_aligns_with_its_items` fails on real_cli_tool.ds — the file parses 15 top-level items but its `// items:` header lists 14 stage rows, `corpus_text` (the embedded corpus the purpose line names) missing from the header. The gate fails on a clean checkout of main, so CI is red or the gate is newly reachable. The fix is a one-line header row (`// corpus_text: stage: run`) plus whatever the records table needs; whoever owns the corpus files lands it.
