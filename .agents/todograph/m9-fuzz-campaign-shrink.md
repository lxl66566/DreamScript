---
id: m9-fuzz-campaign-shrink
description: "Fuzz campaigns with shrinking regression seeds: budgeted per-class campaigns and the artifact-to-seed discipline"
status: done
priority: 1
type: task
deps: [stencil-extract-assert-polarity]
tags: [M9, fuzz]
created_at: 2026-12-14T22:07:34.434403601Z
updated_at: 2026-12-15T03:07:08.001650585Z
done_at: 2026-12-15T03:07:08.001650585Z
---
M9's fuzz sentence is "fuzz campaigns with shrinking regression seeds"; what exists today is the standing net, not the campaigns. Fifteen targets build (fuzz-target-health), the nextest mirrors run capped counts in CI (`fuzz.yml`'s FUZZ_RUNS matrix, workflow_dispatch only), and the parity target documents the artifact-to-triage path — but no long-form campaign has a record, and no card governs the shrink-and-land discipline (a crash artifact minimized with `-minimize_crash`/`-tmin`, the reproducer landing as a corpus seed plus a pinned nextest fixture, the finding card leaving `carded()` with its fix per the fuzz README's own contract). Two standing facts shape the slice: the pitfalls board mandates explicit `-dict=` per campaign and `-runs=` on Windows; and every cargo-fuzz build currently carries the empty stencil table (the ASan-instrumented stencil C breaks the relocation-free paste contract until `stencil-extract-assert-polarity` lands), so today's campaigns silently exercise tier 1 only.

The slice: run budgeted campaigns per target class on the quiet dev host (flock-exclusive wall-clock budget per class, mirrors left to CI), and stand up the shrinking discipline.

Accept:
- A campaign record per target class (the byte-noise pair, the generator pair, the framing trio, the reader pair, the parity differential) naming its wall budget, dictionary, corpus start, and outcome: zero crashes, or every crash triaged into a finding card with its minimized reproducer landed as a corpus seed and a nextest-pinned fixture in the same commit as the fix.
- The artifact-to-seed path (minimize, seed, pin, uncard) written into `fuzz/README.md` so the discipline survives the round.
- Campaign flags follow the polarity card's ruling (`--sanitizer none` or the degrade marker), recorded in the campaign body; a campaign run before that ruling is void for tier-2 reach.

Trigger: this card waits on `stencil-extract-assert-polarity` only for its build flags and tier-2 reach; the tier-1 byte-noise campaigns may run whenever a quiet window exists.

## Machine ruling (2026-12-15, machine-made, lane r19fuzz2)

**Build/flags**: default ASan (`cargo fuzz build`/`run` with no `--sanitizer` override). The polarity fix (e64ab0df6) made the stencil quarry hermetic to sanitizer CFLAGS, so ASan builds now extract the real 67-row stencil table instead of the empty degradation — the tier-2 faces (`fuzz_vm`, `fuzz_run_diff`, `fuzz_lower`, `fuzz_check_gen`, `fuzz_parity`) are live for the first time under a campaign. No degrade marker needed on this host.

**Budgets** (per-target wall, shared `flock -s /tmp/myflock.lock -c 'timeout <budget+60>'` under nohup; never unbounded; two campaigns concurrent, `-j 2` workers each — 13 GB host RAM with sanitizer multiplier and concurrent lanes):

| Class | Targets | Budget | Dict | Corpus start |
|---|---|---|---|---|
| A: source-text byte noise | fuzz_parse, fuzz_check, fuzz_fmt | 3 x 20 min | parse.dict (parse, fmt), check.dict (check) | fuzz/corpus/<t>: 37 / 0 / 6 seeds |
| B: dsmod binary face | fuzz_read_dsmod, fuzz_code_words, fuzz_lower, fuzz_dsi_prefix | 4 x 10 min | none (binary framing; seeds carry it) | 49 / 7 / 8 / 4 seeds |
| B: generator/exec face | fuzz_vm, fuzz_run_diff, fuzz_check_gen | 3 x 10 min | none (bytes drive the generator, not text mutation) | 33 / 0 / 0 seeds |
| C: frame face | fuzz_lsp_frame, fuzz_net_frame | 2 x 10 min | none (framing bytes) | 5 / 8 seeds |
| C: pkg/query | fuzz_pkg, fuzz_query_engine | 2 x 10 min | none | 2 / 7 seeds |
| parity differential | fuzz_parity | 20 min | none (corpus is 227 real sources) | 227 seeds |

Total 190 min target-time, ~110 min wall on two lanes plus the ASan build — inside the 2-4 h envelope. Per-exec caps on the pipeline-heavy legs (`fuzz_parity`, `fuzz_run_diff`, `fuzz_check_gen`, `fuzz_vm`): `-timeout=25 -rss_limit_mb=2048` (`-rss_limit_mb=3072` on parity), everything else rides libFuzzer defaults beside `-max_total_time`.

**Shrink-to-seed discipline** (checklist, also landed in `fuzz/README.md`):
1. Artifact lands in `fuzz/artifacts/<target>/` — preserve it; note the target, the input, and the panic/assert/ASan verbatim.
2. Reproduce deterministically against the built binary before touching anything (`cargo fuzz run <t> <artifact>`).
3. Minimize with `cargo fuzz tmin <t> <artifact>`; a Rust panic aborts before libFuzzer's deadly-signal callback, so when tmin cannot see the crash, shrink by hand from the panic message (pitfalls board).
4. Classify: never-panic violation vs parity gap vs hang vs ASan memory-safety; check the mirror's `carded()` pin and the finding cards — a carded class is excluded, not a finding.
5. New class: finding card carries the minimized reproducer; the fix lands in one commit with the reproducer as a corpus seed (`git add -f`; `fuzz/corpus` is gitignored yet tracked; dsmod additions regenerate through `fuzz/tools/gen_*.rs`) and the nextest-pinned fixture in its mirror (a seed-is-a-module mirror demands an accepted input; a never-panic mirror tolerates a refused one); the `carded()` entry leaves in that same commit.
6. Gate after the campaign: all corpus mirrors green at `-j 4` under the flock.

Prior evidence: the J lane's `-runs=128` mirror sweep was all green; this round's new reach is longer budgets plus the stencil table live under ASan.
