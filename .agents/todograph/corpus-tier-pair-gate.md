---
id: corpus-tier-pair-gate
description: "The corpus gate runs tier 1 only: a tier-pair leg byte-pinning each run golden under tier 2 on the stencil-gated host maps the tier-2 face set onto the corpus"
status: done
priority: 2
type: task
deps: [tier2-span-ref-claims, tier2-root-span-rerun]
tags: [conformance, corpus, jit, tier2]
assignee: r18tg2
created_at: 2026-12-13T19:55:09.01346227Z
updated_at: 2026-12-14T20:22:29.716717287Z
done_at: 2026-12-13T21:40:54.438732686Z
---
# corpus-tier-pair-gate

## Current state

BLOCKED by tier-2 correctness findings (2026-12-14, lane r18tg, against 538c2cb4): the tier-pair leg was built and its first full pass over the corpus found the compiled drive broken on real whole programs — of the 70 gate tests, 16 fail under `--tier2`. Crash class A, crates/ds-vm/src/vm/word1.rs:330 ("the facts width rides the callee's own overlay"): the crossing facts claim more span words than the callee's overlay layout carries, killing box_surface.ds, error_box_surface.ds, json_derive_roundtrip.ds, json_width_roundtrip.ds, real_rest_fetcher.ds, tutorial_surface.ds and the tuple_field package fixture. Crash class B, crates/ds-vm/src/vm/word1.rs:678 (the `value_of` unreachable "a compiled entry's answer stays a scalar kind"): the compiled entry's answer decodes with a non-scalar overlay kind, killing real_cli_tool.ds, real_dir_sync.ds, real_expr_interpreter.ds, real_format_convert.ds, real_json_csv_clean.ds, string_view_surface.ds and real_url_router.ds. Divergence class C, deinit hooks under compiled pages: the cancel-cut child's kept frame never fires at the teardown drain (teardown_deinit.ds loses "freed cut", deterministic 5/5) and closure_capture_hooks.ds's fires all defer to process exit instead of firing at each frame's own death. The other 54 gate tests pass, including the whole tier-1 golden set and 3 of the 4 golden package fixtures. Both crash classes are writer/facts contract breaks, not graceful refusals: the writer's convention says an uncovered shape keeps its interpreted dispatch, but these shapes compile and then the seam's own facts lie about the callee's overlay.

## Next slice

Fix the three classes first — A: the crossing facts' span width against the callee's overlay slots; B: the answer kind's scalar-kind invariant (the writer compiled a slot the facts decode beyond the five kinds, or the facts name the wrong overlay slot); C: the kept-frame census under compiled pages (the cut safe point inside a compiled loop body loses the frame's fire, and frame deaths stop firing hooks at the frame door) — then re-land this card's leg together with the matrix's rows 16-22 re-classified CORPUS; the wiring is settled and recorded in the 2026-12-14 entry below, nothing needs redesigning.

## Accept

The corpus goldens answer identically under both tiers on the gate host; the skip path proven on a host the stencil gate refuses; the matrix's tier-2 rows (16-22 in docs/en/conformance-coverage.md) re-classified CORPUS in the same landing.

## Entries

2026-12-14 (lane r18tg, machine, against 538c2cb4): the leg wired and blocked. The wiring: `tier_pair_ask(ds_jit::word1::available())` is the leg's one decision point — the gate true stages the loader seam's own `--tier2` flag beside the item's argv, the gate false stages nothing (skip, never failure, the differential's degradation convention), and a forced-false probe test pins both faces of the decision; the twin rides `run_golden_with` (every single-file run-item golden), the package-fixture `run.golden` leg, fresh-root twins via a `tier_pair_seeded` helper for the three seeded real programs (their roots mutate, so the twin drives a fresh guarded root and byte-pins the tier-1 drive's own bytes) and the native binding run — one extra `ds run` per run-item, same binary, same argv. Result: 54/70 green, the 16 findings above; class C minimized to

```ds
struct res: ~Copyable {
  deinit { println("freed") }
}

fn cut() -> int | net_err {
  nursery {
    spawn {
      cancel(net_err::timeout)
    }
    spawn {
      const held = res { }
      println("start")
      var i = 0
      while i < 1000000 {
        i += 1
      }
    }
  }
  1
}

fn main() -> () {
  match cut() {
    timeout => println("t")
    _ => println("other")
  }
}
```

tier 1 `start / freed / t`, tier 2 `start / t`. Control shapes: the child cancelling itself before any loop fires identically both tiers (so the drop is specific to the cut landing mid-loop through a compiled body), and a 10-iteration loop under tier 2 finishes before the sibling's cancel lands (a timing fact, distinct from the drop). The leg's diff was reverted unlanded and the golden untouched — no skip, no weakening.
the tier-pair leg is built and blocked: 16/70 gate tests fail under --tier2 (two crash classes in the word1 seam, one deinit-hook divergence class); fix the seam and the teardown drain first, then re-land from the Entries entry of 2026-12-14
Audit 2026-12-14 (lane r18audit, machine, against tip 0dac483e1): classes A and B are one face and stand discharged — both were the plain-call seam's span decode reading the callee's outgoing-argument overlay as a width/kind fact, and tier2-seam-overlay-facts ruled and landed the joined-kinds decode (the writer joins the span words' kinds per position and refuses an unspelled one, the seam reads `Facts::span_kind`), which removes the word1.rs:330 expect and the word1.rs:678 unreachable exactly as this card's findings named them. The honest-guard question resolves seam-side, not compile-side: refusing span-answering bodies at compile would over-refuse callees whose call sites ride the plain-call overlay copy, so the boundary seams keep refusing width past 1 pre-run — and the ROOT door rides `word1::call` and was the one seam that sentence missed: it answers the Span arm Interpreted after the page ran, double-executing the body (probe-verified; new card tier2-root-span-rerun, the gate's root-path blocker). No conflict with the joined-kinds contract, which governs decode at the seams that deliver spans; the boundary gates are admission control before the run. The corpus gate stays blocked on tier2-root-span-rerun plus tier2-span-ref-claims.

2026-12-14 (lane r18tg2, machine, against 46b2b6fa7): the leg re-landed and green. crates/ds-cli/tests/conformance.rs carries the recorded wiring: `tier_pair_ask(ds_jit::word1::available())` the one decision point (the gate true staging the loader seam's own `--tier2` beside the item's argv, the gate false staging nothing — skip, never failure), the twin riding `run_golden_with`'s every single-file run-item golden, the package-fixture `run.golden` leg, the `tier_pair_seeded` fresh-root twins for the three seeded real programs (each twin byte-pinning the tier-1 drive's own bytes), the native binding twin, and the forced-false probe test `the_tier_pair_decision_stages_the_ask_only_on_the_gate` pinning both faces. The full corpus gate answers 71/71 green on the gate host — every golden byte-identical on both tiers, zero divergences: the four landed fixes (tier2-seam-overlay-facts, tier2-span-ref-claims, tier2-deinit-teardown, tier2-root-span-rerun) claim every class from the findings above, nothing re-opened. docs/en/conformance-coverage.md rows 16-22 re-classified CORPUS (CORPUS 16 / FIXTURE-ONLY 3 / GAP 6). ds-cli nextest 1080/1080 green, clippy -D warnings clean, fmt clean.

Re-audit 2026-12-15 (lane r19gate, machine, against ea961be3f): the closing verification green. The full corpus gate re-run on the gate host — 71 tests run: 71 passed, 0 skipped (`cargo nextest run -j 4 -p ds-cli --test conformance`, 3.5s) — every tier twin staged, not skipped: `ds_jit::word1::available()` answers true on this x86-64 host (the verified stencil build), the forced-false probe pin answers both faces, and a manual `ds run --tier2` over string_view_surface.ds answers the golden bytes. docs/en/status.md's M8 row updated off the stale "stays blocked on the span seam findings" phrasing (now records the gate green, re-verified 2026-12-15); docs/en/conformance-coverage.md's rows 16-22 CORPUS re-classification confirmed already landed (2026-12-14, lane r18tg2), nothing to add. Nothing re-opened; no new findings.
