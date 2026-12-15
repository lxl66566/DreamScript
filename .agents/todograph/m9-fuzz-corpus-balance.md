---
id: m9-fuzz-corpus-balance
description: "Fuzz corpus census: eight of fifteen targets carry no committed seeds; census the layer per target and land the minimums"
status: done
priority: 2
type: task
tags: [M9, fuzz, tests]
assignee: r19corpus
created_at: 2026-12-14T22:07:36.958935292Z
updated_at: 2026-12-14T22:23:57.884546873Z
done_at: 2026-12-14T22:23:57.884546873Z
---
The corpus layer is uneven across the fifteen targets: committed corpora exist for seven (fuzz_parse 37, fuzz_read_dsmod 49, fuzz_vm 33, fuzz_lower 8, fuzz_lsp_frame 5, fuzz_pkg 2, parity mirroring the repo's own corpora), while eight carry no committed seeds at all (fuzz_check, fuzz_check_gen, fuzz_code_words, fuzz_dsi_prefix, fuzz_fmt, fuzz_net_frame, fuzz_query_engine, fuzz_run_diff). The pitfalls board already owns the per-layer contracts: a seed per landed grammatical form rides the landing (a dict entry is a token, a seed is what the mirror pins), any accepted-bytes change re-runs the dsmod/ssa generators whose census asserts pin the committed seed set's balance, and generator-leg census fields keep weighting regressions loud. What is missing is the census itself: no single table says which target keeps a byte corpus, which is generator-as-corpus, and what minimum each layer owes.

The slice: one census pass over the fifteen targets, then land the minimums it names.

Accept:
- The census table lands in this card's body (target, committed seed count, layer ruling: byte corpus, generator-as-corpus, or mirror-of-repo-corpora) with the ruling per target justified in one clause.
- Byte-corpus minimums land for the eight bare targets where a corpus is the right layer: parse form carriers per landed keyword/operator, fmt idempotence/reparse seeds, net_frame framing headers (valid, short, oversized, garbage), code_words five-byte word frames, dsi_prefix prefix decodes, query_engine edit sequences, check/check_run seeds drawn from the generator's own surface.
- The generative targets (fuzz_check_gen, the exec_gen-driven execution leg) record why no byte corpus exists instead of a token one, so the census does not read as a gap.
- The mirrors stay the enforcement: a corpus addition rides the mirror's seed sweep, not a new gate.

## Census (2026-12-15, lane r19corpus, machine-made)

| target | committed seeds | input face | mirror (seed pin) | layer |
|---|---|---|---|---|
| fuzz_parse | 37 | .ds text, both grammars | ds-parse/tests/fuzz_parse.rs (>=16 + mutations) | byte corpus; the landed-form carrier home |
| fuzz_check | 0 own; corpus/fuzz_parse is its committed seed set | .ds text + derived ambient rows | ds-check/tests/fuzz_check.rs sweeps the same dir (>=23 + mutations, full pipeline) | mirror-of-repo-corpora |
| fuzz_check_gen | 0 | fuzz bytes drive check_gen's structural draws | ds-check/tests/fuzz_check_gen.rs (240 generated seeds + span census) | generator-as-corpus |
| fuzz_code_words | 0 | 5-byte frames (LE word + pc selector) | ds-abi/tests/fuzz_code_words.rs (census sweep) | byte corpus (landing) |
| fuzz_dsi_prefix | 0 | dsi artifact bytes / stamped body | none (payload_shape.rs is the drift gate) | byte corpus (landing, campaign-carrier only) |
| fuzz_fmt | 0 | .ds text | ds-fmt/tests/fuzz_fmt.rs (POSITIVE fixture mutations) | byte corpus (landing) |
| fuzz_lower | 8 | dsmod bytes | ds-jit/tests/fuzz_lower.rs (>=3, seed-is-a-module + lowered/refused census) | byte corpus; generated goldens |
| fuzz_lsp_frame | 5 | client frame bytes | ds-lsp/tests/fuzz_lsp_frame.rs (>=3 + fixed pins) | byte corpus |
| fuzz_net_frame | 0 | chunked body / HTTP response bytes | none (cfg(fuzzing)-only seam) | byte corpus (landing, campaign-carrier only) |
| fuzz_parity | 227 | .ds sources | ds-cli/tests/fuzz_parity.rs (repo corpora sweep + carded pins) | mirror-of-repo-corpora |
| fuzz_pkg | 2 | manifest toml / registry rows txt | ds-pkg/tests/fuzz_pkg.rs (no corpus sweep) | byte corpus; unpinned by any mirror (recorded) |
| fuzz_query_engine | 0 | edit-sequence bytes (byte%7 op, byte&1 file) | ds-query/tests/invariants.rs (seeded harness, no corpus dir) | byte corpus (landing, campaign-carrier only) |
| fuzz_read_dsmod | 49 (48 generated + row-swap reproducer) | dsmod bytes | ds-mod/tests/fuzz_read.rs (>=49, seed-is-a-module, canonical) | byte corpus; generated goldens |
| fuzz_run_diff | 0 | fuzz bytes drive exec_gen's program draws | ds-lower/tests/fuzz_run_diff.rs (generated sweep + census) | generator-as-corpus |
| fuzz_vm | 33 | fuzz bytes drive vm_gen module draws (+ fiber leg) | ds-vm/tests/fuzz_vm_fibers.rs (>=24 sweep) + fuzz_vm.rs | generator-as-corpus + campaign-found regression carriers |

## Ruling (2026-12-15, machine-made, lane r19corpus; pending author review)

Basis: a seed-is-a-module mirror must seed (both such mirrors, fuzz_read_dsmod and fuzz_lower, already do); a text-syntax surface needs a committed form carrier so a new keyword/operator reaches its campaign off more than a dict token; a hash-gated binary face needs golden carriers (mutation cannot mint a digest); a pure mutation target with no mirror may stay bare only if the census records the no-carrier risk.

- fuzz_check: no own corpus, ruling mirror-of-repo-corpora. corpus/fuzz_parse IS its committed seed set — ds-check's mirror sweeps the same 37 sources plus mutations through the full check pipeline, so a landed form's carrier reaches check in the same commit; a dedicated dir would duplicate the carrier home. Delta from the accept line's "check seeds drawn from the generator's own surface": the generator's surface is already the mirror's 240-seed draw under fuzz_check_gen; flagged for author review.
- fuzz_check_gen: no byte corpus, recorded per the accept line. Bytes are the generator's seed, not a carrier of source forms — a byte corpus here would be a token corpus for the PRNG; the 240-seed mirror and the span-surface census keep the draw honest.
- fuzz_run_diff: no byte corpus, recorded per the accept line. Same shape as fuzz_check_gen over exec_gen; the oracle-twin census keeps it honest.
- fuzz_fmt: land a byte corpus. The formatter is a text-syntax face, so a new form's carrier must ride fmt's campaign too, and the mirror's mutation bases (POSITIVE) live in ds-parse's fixtures — fmt's own campaign starts empty today. Seeds carry the formatter's budget faces (doc runs, member/case doc slots, comment placement, separator sections, layout runs) and the mirror sweeps them through hold_gates.
- fuzz_net_frame: land the card's named classes (valid, short, oversized, garbage framing + response shapes). No mirror rides this target (the seam is cfg(fuzzing)-only and the decoder's unit tests pin refusals), so the seeds are campaign-carrier only; the recorded risk is that nothing pins them — the valid-frame baseline exists so mutations stay near the decode.
- fuzz_code_words: land five-byte frames. Valid instruction words are sparse in the byte space and the accept path (decode-then-reencode bijection at the selector's three pcs, the top-of-space biased jump arithmetic included) needs the valid-word baseline as a campaign anchor. A new gen_word_seeds tool mints canonical frames; the ds-abi mirror gains the seed sweep beside its census.
- fuzz_dsi_prefix: land prefix artifacts. A valid payload is hash-gated, version-gated, and postcard-typed — unguessable by mutation like dsmod, and only valid-payload bytes reach the table conversions and the serve half. A new gen_dsi_seeds tool mints under the target's own source hash: the raw artifact (raw path), the bare body (the target's stamped path), a foreign-version body (the loud refusal), and a truncated header (the gate refusal). No mirror — payload_shape.rs stays the format's drift gate; campaign-carrier only, recorded.
- fuzz_query_engine: land edit-sequence bytes. Any byte is a valid op (byte%7 selects the op, byte&1 the file), so mutation is meaningful and seeds pin each op class plus a mixed sequence for the campaign's coverage feedback. The target carries no shared leg (invariants.rs is an independent harness), so no mirror sweep — campaign-carrier only, recorded, same standing as fuzz_pkg's two seeds.

## Landing (2026-12-15, lane r19corpus)

- fuzz/corpus/fuzz_fmt: six .ds seeds over the formatter's budget faces.
- fuzz/corpus/fuzz_net_frame: eight files, the framing and response classes.
- fuzz/corpus/fuzz_code_words: seven .frame files from the new gen_word_seeds tool (six canonical words over the leg's three-pc selector spread, the unknown-major refusal carrier riding beside them).
- fuzz/corpus/fuzz_dsi_prefix: four .dsi files from the new gen_dsi_seeds tool.
- fuzz/corpus/fuzz_query_engine: seven .seq files, one per op class plus mixed sequences.
- Mirror sweeps: ds-fmt/tests/fuzz_fmt.rs and ds-abi/tests/fuzz_code_words.rs gain the corpus sweep beside their existing gates; no new gate anywhere else.
- fuzz/tools/gen_word_seeds.rs and gen_dsi_seeds.rs: the two new minting tools, following the gen_dsmod_seeds/gen_lower_seeds precedent (output resolved from the manifest dir, census asserts over the minted set).

Gates (2026-12-15): ds-fmt's fuzz_fmt mirror and ds-abi's fuzz_code_words mirror green with the new sweeps; each touched target answers a 64-run `cargo fuzz run` pass (fuzz_fmt, fuzz_net_frame, fuzz_code_words, fuzz_dsi_prefix, fuzz_query_engine; the campaign outputs the runs wrote into the corpus dirs are cleaned, the committed minimums are what this card lists); cargo fmt and tombi fmt clean; clippy clean over the touched tests and the two new gen bins (ds-vm's pre-existing never-read-field lib warning is untouched).
