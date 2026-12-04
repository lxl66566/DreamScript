---
id: fuzz-unreached-surfaces
description: The ds-lsp frame guard carries no fuzz leg; the ds-jit lowering half landed
status: open
priority: 3
type: task
tags: [fuzz, audit]
created_at: 2026-12-04T08:03:33.967841743Z
updated_at: 2026-12-04T11:02:44.827441844Z
---
The 2026-12-04 fuzz audit found two un-fuzzed surfaces and rated both cost-gated: their legs need a dependency `fuzz/Cargo.toml` does not carry, which is a scope ruling rather than a lane edit.

- `ds_jit::lower` (the typed-SSA/word-1 lowering over a module body, `crates/ds-jit/src/lower.rs`) decodes every body word and is the last stage before native code, with no fuzz target. Adding it pulls `ds-jit` into the fuzz crate, whose build compiles the copy-and-patch stencil C sources.
- The `ds-lsp` frame guard (`crates/ds-lsp/src/frame.rs`) is the one reader that takes bytes from an outside process, and a `Content-Length` overflow there already ended a session; it has unit and e2e pins but no fuzz target. Adding it pulls `ds-lsp`, and with it tower-lsp, serde_json, and tokio, into the fuzz crate.

Both wait on the same ruling: whether the fuzz crate may depend on crates beyond its current set. Until then the lowest grain available is the ds-abi body-word decoder (`fuzz_code_words`), which is where the ds-mod reader's own word validation enters.
## ds-jit half landed (2026-12-04)

The dependency ruling for `ds-jit` is yes: the fuzz crate now carries it, the stencil build compiles on the Linux dev host, and the target is `fuzz_lower` (`fuzz/fuzz_targets/fuzz_lower.rs`, shared leg `fuzz/ssa_leg.rs`, seeded corpus `fuzz/corpus/fuzz_lower`, nextest mirror `crates/ds-jit/tests/fuzz_lower.rs`, `fuzz.yml` matrix leg). The property: the lowering is total over arbitrary module bytes, an accepted module's SSA re-reads consistently and re-lowers to the identical IR, and every refusal is a typed `LowerError`.

The ds-lsp half stays open: no ruling yet on pulling `ds-lsp` (with tower-lsp, serde_json, tokio) into the fuzz crate.
