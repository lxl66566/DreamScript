---
id: gen-dsmod-seeds-stale
description: The fuzz dsmod seed generator rests stale over the v7 tag-row re-key; the corpora rest pre-v7 bytes
status: open
priority: 2
type: task
tags: [fuzz, tooling]
created_at: 2026-12-08T14:17:35.136698Z
updated_at: 2026-12-08T14:17:35.136698Z
---
`fuzz/tools/gen_dsmod_seeds.rs` calls `Module::with_tag` with the three-argument pre-re-key signature, so `cargo run --manifest-path fuzz/Cargo.toml --bin gen_dsmod_seeds` fails to compile at the current tip (E0061/E0277 against the four-argument `with_tag`). The `fuzz/corpus/fuzz_read_dsmod` seeds were last regenerated at the blake3-digest round and carry pre-v7 blocks-payload bytes; the v7 re-key round redrew `fuzz_lower` through its generator but left this generator and corpus behind. Restore the generator over the current signature, regenerate the corpus, and pin the pair so a format bump that breaks a generator fails loudly.
