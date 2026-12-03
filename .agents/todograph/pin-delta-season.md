---
id: pin-delta-season
description: "Season's pin re-bake per kernel: deltas attribute to the capture hook-fact object-model window; flat kernels prove the dispatch and RC fast paths intact"
status: done
priority: 3
type: task
tags: [M7, performance, analysis]
created_at: 2026-12-02T23:10:49.894563225Z
updated_at: 2026-12-02T23:10:49.913448946Z
done_at: 2026-12-02T23:10:49.913448946Z
---
**Verdict: no action — every movement explained.** Aggregate 82,262,003,058 → 82,327,015,570 Ir (+65,012,512, +0.079%): net +13 Ir/iteration across the moved kernels plus ~12.5k one-time setup drift. Pure analysis of the two committed tables in crates/ds-pins/tests/pin_bake.rs; the pre values were last written by 68181872, the post values recorded by the re-bake f96bb38d.

Ranked by |delta| (5M-iteration kernels; per-iter = delta / 5M):

| kernel | pre Ir | post Ir | delta | % | per-iter | verdict |
| --- | --- | --- | --- | --- | --- | --- |
| string_temp::claiming_loads | 17,416,050,597 | 17,446,051,959 | +30,001,362 | +0.172% | +6 | explained |
| strcat_temp::claiming_cats | 14,266,057,754 | 14,286,059,175 | +20,001,421 | +0.140% | +4 | explained |
| loop_claims::reset_released_at_use | 9,096,051,086 | 9,111,052,390 | +15,001,304 | +0.165% | +3 | explained |
| strcat_temp::serving_cats | 7,571,057,243 | 7,581,058,581 | +10,001,338 | +0.132% | +2 | explained |
| loop_claims::rebuild_held_to_overwrite | 10,451,058,376 | 10,446,059,644 | −4,998,732 | −0.048% | −1 | improvement |
| loop_claims::rebuild_released_at_use | 10,451,057,243 | 10,446,058,599 | −4,998,644 | −0.048% | −1 | improvement |
| scalar_loop::scalar_dispatch | 4,993,566,879 | 4,993,568,629 | +1,750 | +0.000035% | 0 | flat / neutral |
| string_temp::borrowing_loads | 3,901,052,824 | 3,901,054,187 | +1,363 | +0.000035% | 0 | flat / neutral |
| loop_claims::reset_held_to_overwrite | 4,116,051,056 | 4,116,052,406 | +1,350 | +0.000033% | 0 | flat / neutral |

Attribution: the real drift window is 68181872..8f66a135 (the ci-green lane's merge-base; the re-bake measured on the lane tip, landed on b7904e15). Its only ds-vm changes are the capture hook-fact series (f0ec1684 captured deinit rides the closure hook fact, 6a6ab3ed guarded hook stamp, 7f23b002 several claims beside sibling captures, 1a5b1c50 capture-fact closure mint parks Preempted), the nursery exit-drop drain (ebf3d103), the reactor pump wake (9aa59f0a), and the codec/generic doors (d7139ff7, 95e6858c). There the object model grew — Closure gained `hooks: Vec<ChanHook>`, the member stamp repacked to one word per member, Cell facts stage in the death cascade, the new call_hook_hosted door — re-laying-out the shared object mint/death code.

Mechanism, quantified: one interned-literal death+re-mint event costs exactly +3 Ir, consistent across three independent kernels (reset_released 1 event/iter = +3; claiming_loads 2 = +6; claiming_cats 2 = +6 of its +4, its fresh-block mint+death netting −2 from layout); serving_cats' +2/iter sits in the arena trio (ArenaMark/StrCatArena/ArenaRestore) riding the shifted object header/mint layout — the window has no arena-specific diff; rebuild's −1/iter is the heap-death/native-Call region (host.rs seam) compiling one instruction cheaper. The three flat kernels prove the untouched paths: scalar_loop (byte-table dispatch core + scalar arms), borrowing_loads (KstrBorrow intern-hit + EqStr), reset_held (non-death dec + live-count bump) — all moved only ~1.3-1.8k one-time (Vm::new/registry setup), no per-iteration change.

Scope corrections for the record: (1) the re-bake message's "scalar_loop −2.16%" describes the gungraun cargo-bench lane comparison, a different binary — in this committed table scalar_loop moved +0.000035%; (2) the season landings usually blamed for this bake are not in its window: the cross-store fire post (f077cb5c) and the capture-block binder anchors (eae8036d) landed after the lane cut and provably did not move the table (the same numbers assert green on main at b7904e15 with them in), and the owning-copy migration (cfc6ce6e) plus the capture re-store displaced hook (359f6a52) landed entirely after the re-bake commit — they price into the NEXT bake, not this one.

Next slice: no action — movements explained, data recorded. Watch the next bake for the post-re-bake landings (M173 owning copy, capture re-store): the pinned fixtures' hand-assembled uop streams exercise neither captures nor caller-kind copies, but any closure-capture kernel added to the pin set will price them.
