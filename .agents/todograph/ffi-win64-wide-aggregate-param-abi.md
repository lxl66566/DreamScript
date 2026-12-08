---
id: ffi-win64-wide-aggregate-param-abi
description: "Win64 x64: a bound extern's two-GP-word aggregate parameter stages two register words where the ABI passes a 16-byte aggregate by reference"
status: done
priority: 2
type: task
tags: [ffi, abi, windows]
assignee: lane-win64-abi
created_at: 2026-12-06T10:20:00Z
updated_at: 2026-12-06T00:06:19.945081695Z
done_at: 2026-12-06T00:06:19.945081695Z
---
Landed on `lane/win64-abi` (machine ruling, manager, 2026-12-06): the classification carries the platform rule, the wide aggregate crosses by reference on x86_64 Windows. `ds_abi::wide_aggregate_by_ref()` is the one compile-time gate (`cfg!(all(target_os = "windows", target_arch = "x86_64"))`, gate-pinned beside its own spelling); `ds-lower`'s marshal slice classifies the structural GP word count (`gp_aggregate_words`, unchanged) and spells the crossing pure over a synthetic platform input (`aggregate_crossing`: one word the register on every platform, two words the SysV register pair, the x86_64 Windows one its by-reference pointer word; unit-pinned both platforms, Linux split unchanged). `marshal_word` answers the crossing's C words, so the wide aggregate's parameter marshals one pointer word there and stays the register pair on Linux/macOS; the returns keep the register pair on both sides (hidden-pointer consistent, size-eight in one register), untouched.
The pool `Constant::Bound` now carries each parameter's crossing (`ds_abi::BoundParam`, spelled only when a wide aggregate lives in the signature, so every non-aggregate constant keeps the empty payload and Linux staging bytes stay identical), flowing loader → site cache → `invoke_bound`, which walks the staged words against the crossings: a `Words` parameter marshals per its own kinds (today's walk), a `WideAggregate` on the gate's platform coalesces its two field words into the caller-side copy the ABI requires (a call-scoped `[i64; 2]` whose reserved span outlives the foreign frame) and stages the one pointer word — the by-reference spelling both dispatch tiers already serve as a plain GP word (`Param::Int`/`Type::i64()`; no struct description needed at the CIF, the pointer word is the by-ref spelling). A wrong or mismatched crossing refuses at the call naming the disagreement. Linux behavior is byte-identical: every existing FFI pin green (ds-lower 1064, ds-abi/ds-mod/ds-ffi/ds-vm/ds-jit 1062, ds-cli bind e2e 33), the three wide-aggregate lowering pins now pin their crossings.
Residual: the Win64 e2e proof (the bind.rs wide pins on a Windows host) arrives with the next Windows CI leg — the fix rests on the ABI rule the audit recorded; no Windows host ran here.
