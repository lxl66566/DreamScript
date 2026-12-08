---
id: ffiaudit3
description: "The ffi audit's clean sweeps and two near-misses: the arena-word Str coupling in invoke_bound, and the runtime-derived Sig face"
status: in_progress
priority: 3
type: task
tags: [ffi, audit]
assignee: lane-abi
created_at: 2026-12-06T10:20:00Z
updated_at: 2026-12-06T19:17:17.532438014Z
---
Fresh-eyes ffi audit (lane/audit-ffi, base 12191043). Verified clean against a real gcc-compiled C twin — the existing pins build Rust cdylibs, so this is the classification's first coverage by a foreign compiler: both dispatch tiers' aggregate shapes (a two-int64 struct parameter crossing in the register pair on SysV, wide returns on the enumerated and CIF tiers, pairs staged between scalar words past the envelope), the string/bytes return pairs (a callee-owned static buffer copied out after the foreign frame returned, a null-or-zero pair answering empty, a non-UTF-8 buffer answering as `bytes` with no false text refusal, a CIF-tier pair answer), and the handle claim story end to end with a C-side close log read back through the face itself: a borrowed handle fired zero closes while alive and exactly one at its binding's death, a discarded returned handle closed exactly once, a moved handle left the C side's close alone, a handle inside a wide aggregate spent at its own field word on both tiers and through the value-used stub, and repeated borrows fired nothing. A bare-handle consume and a string parameter through the callable-value stub answered exactly (the pins only lower-checked that path before).

Near-miss 1: `crates/ds-vm/src/vm/call.rs`'s `invoke_bound` marshals an arena word as `Param::Str` through a UTF-8 check, safe only while `OP_STRCAT_ARENA` (strings alone) mints arena words; a future bytes arena producer turns every valid `bytes` argument into a false "outside UTF-8 text" trap at the bound call. Gate the arm by the declared parameter's encoding when that producer lands.

Near-miss 2: the runtime `Sig` derives parameter encodings from the staged words' kinds, so the marshaled prototype can disagree with the declared one only through a hand-built dsmod flipping e.g. an int word to a string pair — the declaration-trust ruling (ffi-bound-abi-declaration-trust) already owns that face; no new gate.

Clean edges checked on read, no probe needed: `Pair::copy_out`'s null, length, wrap, and 1 MiB gates (the cap pinned at `crates/ds-ffi/tests/fixture_dylib.rs`), dlsym's address-zero protocol, the ELF/PE/Mach-O readers' bounds checks and the trie's visited set, the tail-position borrowed-handle refusal gate, and the union/generic/envelope refusal pins in `crates/ds-lower/tests/bound_extern_refusals.rs`.
