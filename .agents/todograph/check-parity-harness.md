---
id: check-parity-harness
description: "The check-vs-run parity differential harness: every checker-clean program must build; boundary gaps become carded findings"
status: done
priority: 2
type: task
tags: [tools, ds-check, ds-lower]
assignee: lane-paritygap
created_at: 2026-12-09T20:29:39.21177963Z
updated_at: 2026-12-09T21:08:24.639860965Z
done_at: 2026-12-09T21:08:24.639860965Z
---
Scope: a durable differential that flags programs the checker admits and the build refuses DS4xxx on; run over the repo's .ds corpora; findings carded; known gaps excluded. Shape: shared leg in fuzz/parity_leg.rs (parse_script, ds-meta analyze, linearity, effects, platform/pooled/cancel gates, comptime, lower, dsmod artifact write) driving both a cargo-fuzz target (fuzz_parity) and a CI nextest mirror sweeping conformance/, probes/, examples/, benchmarks/, fuzz seeds with the carded gap classes pinned. The harness reads the pipeline, never modifies the compiler.- 2026-12-10 lane-paritygap: the leg landed (fuzz/parity_leg.rs, shared by path): single-package pipeline in-process (script parse, ambient merged + host die provision, ds-meta analyze, affine walk, effects + platform/pooled/cancel gates, comptime, lower_with_comptime, dsmod artifact under the temp dir); DS4xxx-class build refusals on checker-clean sources answer Verdict::Gap with the CLI's own rendering rule (typed codes; spanned constructs under DS4009; codeless package-level refusals stay in parity). Fuzz target fuzz_parity (corpus/parity, 227 in-parity seeds from the repo corpora) + nextest mirror crates/ds-cli/tests/fuzz_parity.rs (7 tests: per-corpus sweeps, carded pins, raw-byte arm refusing DS4030 only) + fuzz.yml matrix entry.
- 2026-12-10 lane-paritygap: corpus enumeration — 288 .ds swept, 13 mechanical gaps: 5 conformance staged refusals (corpus-owned via the items header filter), 7 carded (a10b list-get, the r2 six), 1 new witness written for link-bareless-struct-impl-ds4009 (probes/lane-paritygap/a1_bareless_struct_impl.ds, gaps DS4009 as the card records). No new gap classes from the corpora; the brief campaign's artifacts triage next.
- 2026-12-10 lane-paritygap: the brief campaign (cargo fuzz run -j 2, 505s under the hard timeout, ~1024 execs over 227 seeds with the check.dict) answers 0 oom/timeout/crash — no new gap class from mutation; the grown corpus units are discarded (the committed corpus stays the 227 curated in-parity seeds, hash-named campaign residue swept out). Mirror suite 7/7 green in 30.3s (worst test 24.5s, inside the 120s kill); clippy -D warnings clean; fmt clean. Landings: 2d5fe082 feat(fuzz), e37aa818 test(ds-cli), 2bd46495 docs(pitfalls) on lane/paritygap. Verdict: the boundary today is exactly the carded classes plus the corpus's own staged refusals — no uncarded check-vs-build gap found in the corpora or the campaign.
