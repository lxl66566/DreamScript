---
id: gen-dsmod-seeds-stale
description: The fuzz dsmod seed generator rests stale over the v7 tag-row re-key; the corpora rest pre-v7 bytes
status: done
priority: 2
type: task
tags: [fuzz, tooling]
assignee: lane-seeds
created_at: 2026-12-08T14:17:35.136698Z
updated_at: 2026-12-08T20:20:42.484437822Z
done_at: 2026-12-08T20:20:42.484437822Z
---
`fuzz/tools/gen_dsmod_seeds.rs` calls `Module::with_tag` with the three-argument pre-re-key signature, so `cargo run --manifest-path fuzz/Cargo.toml --bin gen_dsmod_seeds` fails to compile at the current tip (E0061/E0277 against the four-argument `with_tag`). The `fuzz/corpus/fuzz_read_dsmod` seeds were last regenerated at the blake3-digest round and carry pre-v7 blocks-payload bytes; the v7 re-key round redrew `fuzz_lower` through its generator but left this generator and corpus behind. Restore the generator over the current signature, regenerate the corpus, and pin the pair so a format bump that breaks a generator fails loudly.
Landed 2026-12-09 on lane/fuzz-seeds (dcb86a5e, 09e1b19b), machine-made. The generator's builder moved into the shared `fuzz/dsmod_gen.rs` (`#[path]`-included by the tool and by the new nextest pin `crates/ds-mod/tests/dsmod_gen.rs`, which reads the drawn bytes back through the validating reader and asserts the corpus census reaches every variable section and all three target classes), so a format bump that breaks the builder now fails at test time; the tool itself resolves the corpus dir from the manifest dir. The corpus regenerated deterministically: 48 seeds plus the derived section-row-swap reproducer. The ds-mod corpus load test was split by role — the generator's `seed-` files must read under the current format or the corpus counts as stale (the assert went red over the pre-v8 bytes before the refresh), while hand-derived refusal-shape reproducers only owe the never-panic half — and the format-v5 regression-chain-count-reserve relic dropped (refused at the version gate; its reserve shape lives in the typed corruption fixtures). Residual: `gen_lower_seeds` still resolves its output from the working directory (runs from `fuzz/`), unlike this tool's manifest-dir resolution.
