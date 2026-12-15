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
