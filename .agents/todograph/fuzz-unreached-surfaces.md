---
id: fuzz-unreached-surfaces
description: The ds-jit lowering and the ds-lsp frame guard carry no fuzz leg; each needs a fuzz-crate dependency ruling
status: open
priority: 3
type: task
tags: [fuzz, audit]
created_at: 2026-12-04T08:03:33.967841743Z
updated_at: 2026-12-04T08:03:39.491696521Z
---
The 2026-12-04 fuzz audit found two un-fuzzed surfaces and rated both cost-gated: their legs need a dependency `fuzz/Cargo.toml` does not carry, which is a scope ruling rather than a lane edit.

- `ds_jit::lower` (the typed-SSA/word-1 lowering over a module body, `crates/ds-jit/src/lower.rs`) decodes every body word and is the last stage before native code, with no fuzz target. Adding it pulls `ds-jit` into the fuzz crate, whose build compiles the copy-and-patch stencil C sources.
- The `ds-lsp` frame guard (`crates/ds-lsp/src/frame.rs`) is the one reader that takes bytes from an outside process, and a `Content-Length` overflow there already ended a session; it has unit and e2e pins but no fuzz target. Adding it pulls `ds-lsp`, and with it tower-lsp, serde_json, and tokio, into the fuzz crate.

Both wait on the same ruling: whether the fuzz crate may depend on crates beyond its current set. Until then the lowest grain available is the ds-abi body-word decoder (`fuzz_code_words`), which is where the ds-mod reader's own word validation enters.
