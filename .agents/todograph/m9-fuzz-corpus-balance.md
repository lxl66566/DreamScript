---
id: m9-fuzz-corpus-balance
description: "Fuzz corpus census: eight of fifteen targets carry no committed seeds; census the layer per target and land the minimums"
status: open
priority: 2
type: task
tags: [M9, fuzz, tests]
created_at: 2026-12-14T22:07:36.958935292Z
updated_at: 2026-12-14T22:07:36.958935292Z
---
The corpus layer is uneven across the fifteen targets: committed corpora exist for seven (fuzz_parse 37, fuzz_read_dsmod 49, fuzz_vm 33, fuzz_lower 8, fuzz_lsp_frame 5, fuzz_pkg 2, parity mirroring the repo's own corpora), while eight carry no committed seeds at all (fuzz_check, fuzz_check_gen, fuzz_code_words, fuzz_dsi_prefix, fuzz_fmt, fuzz_net_frame, fuzz_query_engine, fuzz_run_diff). The pitfalls board already owns the per-layer contracts: a seed per landed grammatical form rides the landing (a dict entry is a token, a seed is what the mirror pins), any accepted-bytes change re-runs the dsmod/ssa generators whose census asserts pin the committed seed set's balance, and generator-leg census fields keep weighting regressions loud. What is missing is the census itself: no single table says which target keeps a byte corpus, which is generator-as-corpus, and what minimum each layer owes.

The slice: one census pass over the fifteen targets, then land the minimums it names.

Accept:
- The census table lands in this card's body (target, committed seed count, layer ruling: byte corpus, generator-as-corpus, or mirror-of-repo-corpora) with the ruling per target justified in one clause.
- Byte-corpus minimums land for the eight bare targets where a corpus is the right layer: parse form carriers per landed keyword/operator, fmt idempotence/reparse seeds, net_frame framing headers (valid, short, oversized, garbage), code_words five-byte word frames, dsi_prefix prefix decodes, query_engine edit sequences, check/check_run seeds drawn from the generator's own surface.
- The generative targets (fuzz_check_gen, the exec_gen-driven execution leg) record why no byte corpus exists instead of a token one, so the census does not read as a gap.
- The mirrors stay the enforcement: a corpus addition rides the mirror's seed sweep, not a new gate.
