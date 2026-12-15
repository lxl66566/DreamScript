# The fuzz crate

The cfg seam: cargo-fuzz passes `--cfg fuzzing` to every dependency it builds (ds-vm's framing re-exports compile only under it), so `cargo fuzz build` is the crate's verification; a plain `cargo check --all-targets` here reds `fuzz_net_frame` on the gated re-exports unless it runs under `RUSTFLAGS="--cfg fuzzing"`.

Standalone (its own `[workspace]` table, see `Cargo.toml`'s comment), cargo-fuzz targets over the library crates. Each target's property lives in its own header comment; the shared legs (`run_diff.rs`, `parity_leg.rs`, the generators) are included by path from both the target and its nextest mirror, so the two can never drift.

## The check-vs-run parity harness (`fuzz_parity`)

The charter sentence: a program the checker admits must build. One .ds source runs the CLI's single-package pipeline in-process through the library crates — script parse, the ambient registration (merged composition, the host `die` provision), the derive-expanding analyze, the affine walk, the effect rows and the platform/pooled/cancel gates, the comptime evaluator, lowering to a dsmod artifact written under the temp dir. The import graph stays declarative (the check verb's own composition; a manifest-free script's run takes the same graphless lowering).

What counts as a PARITY GAP: the check stage admits the source and a later stage refuses with a DS4xxx-class code — the CLI's own rendering rule over `LowerError` (`DS4025`-`DS4027` replay, `DS4029` linked tag row, `DS4030` internal breach, and every spanned construct refusal the CLI renders under `DS4009`). In parity: parse refusals, check refusals, the codeless package-level refusals (no lowerable main, the frame cap, the writer's rejection), and the comptime fence's non-module refusals. Termination rests on the pipeline's own budgets (the parser's caps, the comptime fence's caps); smoke the target with explicit `-timeout=` and `-rss_limit_mb=`.

How to run:

- Explore: `cd fuzz && cargo fuzz run fuzz_parity parity -j 2 -- -dict=dict/check.dict -timeout=25 -rss_limit_mb=4096` (crash artifacts under `fuzz/artifacts/fuzz_parity/` are gap witnesses: triage each into a finding card, exclude the carded classes).
- CI mirror: `cargo nextest run -p ds-cli --test fuzz_parity` — the corpus sweep (conformance, probes, examples, benchmarks, the seed corpora, package members excluded) reds on any gap outside `carded()`, the pins red when a fix lands, and the raw-byte arm panics on `DS4030`.

The corpus `corpus/parity/` seeds every in-parity .ds source in the repo's corpora, mirroring their repo-relative layout; a source the differential flags mechanically (any `Verdict::Gap`) stays out. The mirror's `carded()` pins the known gap classes by path, code, and finding card — a fix landing reds `carded_gaps_stay_carded`, and the entry leaves in the fix's own commit. A file beside its own `ds.pkg` is a package member: its reading is the package graph's, outside the single-package scope, and the sweep leaves it to the package probes.

## Campaign discipline

A campaign runs one target under a hard wall budget, never unbounded: `flock -s <lock> -c 'timeout <budget+60> cargo fuzz run <target> -j <workers> -- -dict=... -max_total_time=<budget> -timeout=... -rss_limit_mb=... -print_final_stats=1'` in the background, with `-j` sized to host RAM under a sanitizer and two campaigns at most in flight. Pass `-dict=` explicitly wherever a text grammar is under mutation (`dict/parse.dict`, `dict/check.dict`); a binary-format or generator target runs dict-less because its bytes drive framing gates or a generator's rolls, not text mutation — the campaign record names the dictionary and the corpus start either way, beside the budget and the outcome.

When a campaign finds a crash:
1. Preserve the artifact under `fuzz/artifacts/<target>/`; the finding card carries the target, the input, and the panic/assert/ASan report verbatim.
2. Reproduce deterministically against the built binary before minimizing anything.
3. Minimize with `cargo fuzz tmin <target> <artifact>`. A Rust panic aborts before libFuzzer's deadly-signal callback registers, so tmin can miss panic crashes entirely — shrink by hand from the panic message instead.
4. Classify against the mirrors' `carded()` pins and the finding cards: a carded class is excluded from the campaign (the input patched around it), not re-filed.
5. A new class lands as one commit: the fix, the minimized reproducer as a corpus seed (`git add -f`; `fuzz/corpus` is gitignored yet tracked; the dsmod seed sets regenerate through `tools/gen_dsmod_seeds.rs` / `gen_lower_seeds.rs` whenever the accepted-bytes set moves), the nextest-pinned fixture in the target's mirror (a seed-is-a-module mirror demands an accepted input, a never-panic mirror tolerates a refused one), and the `carded()` entry's removal — the pin reds the moment the fix lands, so the entry leaves in that same commit.
6. Close the round with every corpus mirror green (`cargo nextest run -j 4` over the mirror suites under the flock).
