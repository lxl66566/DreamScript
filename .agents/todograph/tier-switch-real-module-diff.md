---
id: tier-switch-real-module-diff
description: the real kernel module's tier-1/tier-2 answers disagree behind the tier switch on main
status: done
priority: 1
type: task
tags: [jit, pins]
assignee: lane-tierdiff
created_at: 2026-12-11T04:12:36.347758667Z
updated_at: 2026-12-11T19:30:56.964150546Z
done_at: 2026-12-11T19:30:56.964150546Z
---
Found by the 2026-12-12 lane-nursery re-verification (card nursery-deadlock-misreport): `ds-pins::real_module_diff the_real_kernel_module_answers_identically_behind_the_tier_switch` fails on the unmodified main tree. The tier-1/tier-2 answers disagree over the real kernel module; triage whether a recent landing moved one tier's semantics or the pin module drifted, and re-seat the pin. Independent of the nursery lane's changes (verified by running the pin on the pristine main tree).

Ruling (machine-made, lane-tierdiff, 2026-12-12): no execution bug — the tiers never disagreed on an answer; the pin recorded a stale structural contract. Commit 2c7738f7 (2026-12-10, the depth-gated plain self cycle) deliberately admitted the len-1 plain self cycle into the writer, so the kernel's `fib` now lowers AND flips its page (the old assert `word1(fib).is_none()` failed at the pin's line 129, before any answer compare; the guarded hop rides per level and the depth gate bound 128 stays uncrossed by these drives), and `main` now lowers too (the `NoAnswerPath` refusal is gone) while its page still refuses on the println world-call face (`word1` None). Third reading: both tiers answer every pinned fib word identically and print the committed golden `result: 5702887`, in dev and release profiles (the release-only main drive included); liveness matches. Fix: the pin re-seated to the new boundary — fib's flip pinned under the stencil-target gate with its writer facts, main's interpreted face pinned, the answers/golden/liveness differential untouched. No new pin: the distilled class (a real-chain self-recursive kernel flipping behind the switch) is exactly what the re-seated leg pins, and the depth-gate trip's tier pairs are already pinned in ds-jit's differential (depths 1000 and 1e6). Suites green: ds-pins tier filter 4/4, real_module_diff release 1/1, ds-jit word1+entry_differential 35/35, ds-jit differential 107/107, ds-vm tier_switch+tier_stopdoor+entry_flip+calls 44/44.
