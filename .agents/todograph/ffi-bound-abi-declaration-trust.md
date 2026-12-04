---
id: ffi-bound-abi-declaration-trust
description: A hand-built dsmod picks any export index, return byte, and staged word classes; a prototype the callee lacks is UB and export tables carry no types
status: done
priority: 2
type: decision
tags: [ffi, unsafe, soundness, dsmod]
assignee: lane-unsafeaudit
created_at: 2026-12-04T14:22:53.027137851Z
updated_at: 2026-12-04T17:43:20.868591837Z
done_at: 2026-12-04T17:43:20.868591837Z
---
Unsafe-site audit (lane/unsafeaudit, base 8baa2c66), the bound-extern path.

## The sites

`crates/ds-ffi/src/word.rs`'s `dispatch!` macro transmutes the symbol's address into the prototype the `Sig` spells and calls it through it (every `(words, mask)` arm); `crates/ds-ffi/src/marshal.rs`'s `call_wide` does the same through a libffi CIF (`crates/ds-ffi/src/marshal.rs:456`). The return side then reads the callee's answer as `Pair { ptr, len }` at `Pair::copy_out` and forms a slice over it. A `Sig` is built per call from two independent inputs: `crates/ds-vm/src/vm/call.rs`'s `invoke_bound` derives the parameter encodings from the staged words' runtime `Value` kinds and passes the pool `Constant::Bound`'s `BoundRet` byte as the return, after `crates/ds-vm/src/bound.rs`'s `marshal_ret` maps it. The symbol is addressed by its index in `ds_ffi::enumerate`'s export list (`BoundModule::bind`), which is checked.

## The gap

The export table carries names only (`crates/ds-ffi/src/exports.rs`), so nothing can check that the `BoundRet` byte, the parameter count, or the register classes are the callee's real prototype: a dsmod that names index `i` with `ret: Str` while export `i` returns `i64` calls it through `extern "C" fn(..) -> Pair`, and `copy_out` reads the undefined second return register as a length and the answer as a pointer. A parameter-class lie (`f64` staged into a symbol that takes `char *`) is the same class. Reach: a hand-built dsmod (the format is public and its reader admits any structurally valid body), not an in-tree caller — the compiler's own path checks the written `extern` declaration against the lowering's staged words. The contract is now stated at `Symbol::call` ("The ABI contract") and at the `dispatch!` macro; before this round the declarations were unstated at both unsafe sites.

## Repro sketch

Build a module whose pool carries `Constant::Bound { module, index, ret: BoundRet::Str }` naming an export with an `i64` return, and a body that `CALL`s it with no arguments; the seam stages no parameters, `dispatch!` casts the address to `unsafe extern "C" fn() -> Pair` and `Pair::text` forms a slice from the two returned GP words. Under Miri the slice construction reports the invalid provenance; a native run reads whatever the stale `rdx` names, and `MAX_ANSWER_BYTES`/null/wrap checks (`copy_out`) only narrow the range, they do not make it valid.

## Options

(1) Declare artifact bytes trusted input at this seam (the current in-tree stance: the content-addressed cache is writable by the same user who could load the library directly), and keep the contract paragraph as the record. (2) Verify each bound symbol's prototype against checked-in C headers or a manifest the artifact store resolves — a new binding-metadata surface, not a small edit. (3) Refuse `Constant::Bound` on a module whose `source_hash` is absent from the store's installed producer set. The decision belongs to the artifact-trust round; the contract text landed with this audit regardless.

Ruled (2026-12-05, the author in person): option 1 — artifact bytes are trusted input at this seam, the declaration-is-contract stance (Rust extern-block parity: the person who can feed a hand-built dsmod can dlopen the library directly, so dsmod is a local cache, never a trust boundary). The landed contract text stands as the record. Reopen trigger, recorded: when dsmod/artifacts cross a trust boundary (registry distribution of prebuilt bytecode), the manifest-carried prototypes round — [artifacts] gaining a prototype field — is the natural answer. Option 3 rejected (a soft gate: a lying dsmod copies a valid source hash, and it taxes honest embedders); option 2 deferred to the trigger.
