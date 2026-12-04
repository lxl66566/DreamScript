---
id: unsafe-audit-round
description: "Fresh-eyes sweep of every workspace unsafe site and unsafe contract at 8baa2c66: verdicts per site, the two fixes, and the two cards the residue owns"
status: done
priority: 3
type: task
tags: [audit, unsafe, soundness, ffi, jit]
assignee: lane-unsafeaudit
created_at: 2026-12-04T14:22:53.027137851Z
updated_at: 2026-12-04T14:22:53.027137851Z
done_at: 2026-12-04T14:22:53.027137851Z
---
Sweep of `rg -n unsafe crates/ fuzz/` at base 8baa2c66, asking of each library site whether the in-tree caller upholds the stated contract, whether the contract is stated, and whether a hostile artifact (dsmod bytes, a foreign export table, a client frame) can reach its UB surface. Verdicts, by site:

- `crates/ds-mod/src/mmap.rs` `read_mmap` (the crate's only unsafe item): contract stated and the one caller (`ds-cli/src/run_cache.rs`'s `read_artifact`, content-addressed temp-plus-rename artifacts) states it again; the reader itself is safe indexing, and `corruption.rs` + `fuzz_read.rs` + the `fuzz_read_dsmod` target cover arbitrary bytes. Upheld. Known non-soundness holes stay carded (`modaudit-mmap-loader-copies-out`, `modaudit-load-class-unchecked`).
- `crates/ds-jit/src/word1/page.rs`: fixed this round. The write bound was a debug assertion and `mprotect`'s answer was dropped, so a refused seal left the page writable while the writer still answered it as an entry; `copy` now bounds hard and refuses, and `compile_x64` answers `Refused::NoPage`. The `Send`/`Sync` impls rest on the page never being written after it publishes, which the single `copy` at compile time holds.
- `crates/ds-jit/src/word1.rs` `CompiledBody::code_ptr`: fixed this round. The method read the x86-64-Linux-only `page` field unconditionally, so the crate never compiled on macOS, Windows, or wasm; the reader now carries the field's predicate and answers `0`, which only the unreachable off-target path can read (`cargo check -p ds-jit --target wasm32-unknown-unknown` green).
- `crates/ds-vm/src/vm/word1.rs`: the transmute and call are gated by the entry descriptor, which the reader requires zero on disk, so only this build's own writer can set it; the scratch buffer width is the writer's `SCRATCH_SLOTS` gate. Upheld.
- `crates/ds-ffi/src/word.rs` `dispatch!` + `marshal.rs` `call_wide`: the ABI-declaration trust hole is reachable from a hand-built dsmod and unfixable at the seam (export tables carry no types). The contract is now stated at both sites; the decision is `ffi-bound-abi-declaration-trust`.
- `crates/ds-ffi/src/marshal.rs` `Pair::copy_out`: the callee-buffer contract is stated (post-return liveness, no trap possible) and the bounds/null/wrap checks are the face's own; the dispatch tiers cannot see the callee's storage class. Upheld, the doc seam already repaired by `a6-pair-answer-stack-pointer-doc-seam`.
- `crates/ds-ffi/src/sys.rs`, `crates/ds-vm/src/{resolver,reactor,proc,tz,net/raw}.rs`, `crates/ds-cli/src/{watch,shutdown}.rs`: OS bindings whose fds and handles are adopted exactly once by an owned type or leaked for the process's life; the `tz` rows pin the CRT's full `struct tm` (and the Windows slack past the nine standard fields), the epoll event is the packed 12-byte three-u32 spelling. Upheld.
- `crates/ds-rt/src/{heap,arena,rc}.rs`: every block carries its safety comment and every raw surface its misuse contract; miri over the crate is green (`cargo miri test -p ds-rt`, 36 tests across the four binaries; CI additionally runs the arena test under tree borrows). The arena cursor's missing lower bound is carded (`rt-arena-restore-under-frame-mark`, the ABA sibling `rt-arena-mark-aba`); no UB was found behind it because every stale handle still resolves through `bytes_at`'s live-chunk range check.
- `crates/ds-vm/src/{object,module}.rs` is unsafe for `Send` and the `&'static` row pin: the store owns the `Heap` its raw points name and moves only under the fork-join's exclusive slot hand-off, and the row pin's contract (a sweep runs inside an install, never during a dispatch) is enforced structurally because every install takes `&mut Vm` and the drive holds it. Both stated, both upheld.
- `crates/ds-vm/src/vm/{value,call}.rs` arena-handle reads: the contract is the claim ledger, every read runs inside one instruction and stays inside a live chunk; a hand-packed handle answers garbage or a trap class, never an out-of-bounds slice. Upheld.
- `crates/ds-cli/src/package.rs` `set_var`: the subcommand entry writes before any thread spawns; the test uses are per-process. Upheld.
- Tests and fixtures (`crates/*/tests`, `fuzz/`): their unsafe blocks build the foreign side they test (cdylib exports, a counting allocator, raw arena reads in pins) and own the storage. Not a library surface.

Validation: `cargo +nightly miri test -p ds-rt -j 3`; nextest `-p ds-jit` 66, `-p ds-mod` 75, `-p ds-ffi` 30, `-p ds-vm -E 'test(bound)'` 46, `-p ds-cli -E 'test(bind)'` 46, `-p ds-vm -E 'test(word1)'` 1; `cargo +stable clippy -p ds-jit -p ds-ffi --all-targets --all-features -- -D warnings`; the wasm cross-check above. Residual: `crates/ds-vm/src/vm/word1.rs` still compiles a SysV page call on targets where no page can exist (dead by the empty facts row, not refused structurally), and the `Registry::pinned` erasure is upheld by an invariant the type system cannot carry.
