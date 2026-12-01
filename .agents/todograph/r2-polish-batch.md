---
id: r2-polish-batch
description: ds test keeps the default-value deviation from the C4 convention; conformance README claims retired ambient-owned names; tutorial map_err spelling may upgrade
status: done
priority: 1
type: task
tags: [review-2026-12-01, cli, docs]
assignee: lane-o
created_at: 2026-11-30T22:54:59.133210972Z
updated_at: 2026-11-30T23:03:33.593076283Z
done_at: 2026-11-30T23:03:33.593076283Z
---
Small residuals from the 2026-12-01 round, coherent as one polish lane: (1) `ds test` still carries `#[arg(default_value = ".")]` in crates/ds-cli/src/test.rs - the one deviation from the target-taking-verbs-require-their-target convention the C4 lane pinned (ds check / ds info now require it; unify and update the module doc + tests). (2) conformance/README.md "Ambient names" bullets for types_hybrid/syntax_ts_heart/effects_nursery, the normalization item 9, and the pattern_dispatch/extraction file-list rows still claim the files own config/row/response/urls - reword to the merged-ambient truth (the corpus-index gate must stay green). (3) optionally update the tutorial collections fence to the now-working unannotated map_err spelling over the parse_err face (the fence must stay green under the tutorial golden; keep the is-narrowing pedagogy if the fence teaches narrowing deliberately - the fence already carries the refuses/run markers, judge from the content).
Done on lane/r2-polish (cba9c386, 75658374, bc453213): ds test now requires <ROOT> (bare invocation refuses at the usage gate, pinned in test_cmd.rs; the vscode extension and tutorial/vscode docs spell '.'), the conformance README tells the merged-ambient truth (intro, item 9, four bullets, pattern_dispatch row; both gates green), and the collections fence took the map_err spelling (fence runs silent, golden byte-identical; the partition is-narrowing stays). Verified: nextest -j4 ds-cli binary(test_cmd)+binary(tutorial_fences) 11/11, binary(conformance) 34/35 with only the known stale-ambient fixture failure (manager's regen debt), ds-check every_corpus_header_aligns_with_its_items green; manual repro of the bare ds test refusal (exit 2, clap usage naming <ROOT>) and ds test . on real_library.