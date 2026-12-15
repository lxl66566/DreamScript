# Benchmarks

Cross-language kernel suite plus a ds cold-start harness: matched programs in ds, C, python, lua, and node under one POSIX-sh runner, with committed correctness goldens. Committed timing tables are dated single-sample snapshots (see Results); the raw rows live in `results/`.

## Kernels

Each kernel sits in `kernels/` as `<name>.ds`, `.py`, `.lua`, `.mjs`, `.c`, plus a `<name>.golden` holding the one expected final `result:` line, identical across every language. The `.ds` files sit at `ds fmt`'s canonical form (the CI ds-fmt job gates them), so run the formatter after editing one.

| Kernel | Measures |
|---|---|
| `fib` | naive recursive fib(34): call overhead and integer add per call |
| `loops-arith` | 10^7 hot iterations of a Lehmer generator: integer arithmetic and loop dispatch |
| `float-loop` | 10^7 f64 iterations of mul/add/compare with a conditional rescale: float slots |
| `strings` | 25k interpolated segments built, then a char_at scan, substring cuts, parse_int: string allocation and the string natives |
| `lists` | one split, 120 checked-read passes, a 32-step concat ladder (~10M word copies): the list object surface |
| `closures` | 800k iterations building and calling capturing closures: CLOSURE_NEW and Ref captures |
| `combinators` | 250 rounds of map/filter/reduce over a 10k list: CALLG hosted reentry per element |
| `containers` | a 15000-element cons ladder (~112M word copies) and a first/tail drain (~112M more): cons/first/tail/collect |
| `maps` | one 5000-entry string-keyed map: fill, 16 read rounds, 2000 missing probes, an overwrite pass |
| `records` | 20001 four-field records staged at the element stride, 45 checked-read passes with field projection: the record span channel |
| `nursery` | 200k spawn/join cycles of two children each, 1% cross-level joins: the fiber path |

Tier: the suite's ds numbers measure tier 1, the interpreted dispatch — the tier ask is `--tier2` on `ds run`/`ds test`/`ds repl`/`ds dev`, default off, so a plain `run.sh bench` ds column means tier 1 until a tier-2 column splits off; the committed Ir pins beside this suite (`crates/ds-pins`) already carry the tier-2 face.

The kernels mirror each other operation for operation. Every integer intermediate stays below 2^47 so ds i64, f64-only JS, and bignum Python agree; division and modulo see only non-negative operands (truncating equals floored there); the float kernel prints an odd fourth so every language's shortest representation renders the same digits; captures stay immutable (ds copies at CLOSURE_NEW while the peers share); the combinator lambdas stay non-capturing so closure traffic stays out of the CALLG measurement.

The C column is a hand-written C11 baseline per kernel, the ground the charter's "3-10x of C" tier-1 target is measured against: the same operation sequence in native code — heap-allocated closures where the peers build closure objects, fresh arrays per list concat, a hand-rolled open-addressing table behind the maps reads, and pthread create/join per spawn/join cycle in nursery (the closest C shape to the fiber path; the peers use coroutines or microtasks).

## Running

```sh
cargo build -p ds-cli --release          # ds timings are release timings
benchmarks/run.sh check                  # all kernels, all available interpreters, vs goldens
benchmarks/run.sh bench                  # wall-clock table, one run per kernel per interpreter
benchmarks/run.sh bench --json           # one JSON object per row, meta line first
benchmarks/startup.sh bench              # cold-start medians; --json and -n runs likewise
benchmarks/ab.sh <binA> <binB> [rounds]  # interleaved wall-clock A/B of two ds binaries
benchmarks/selftest.sh                   # the harnesses' own arguments, failure, and interrupt cases
```

A run that exits nonzero is no timing: `bench` prints its row as `FAIL(<exit>)` and the invocation exits nonzero, as `check` does; `ab.sh` keeps a failed run out of its side's median, names the count per side on stderr, and fails the same way. `ab.sh` prints one row per kernel with both medians in milliseconds and the signed delta, and refuses a round count or a kernel name no kernel matches instead of printing an empty table.

Arguments after the mode filter kernels (`run.sh bench fib strings`). The ds binary is found at `../target/release/ds` or through `DS_BIN`; a missing ds fails the run, missing peers print `SKIP`. Every interpreter invocation runs under a 600 s timeout, and the bench needs GNU `date` (`%s%N` nanoseconds). Bench numbers are meaningful only under the repo's exclusive `flock` with the machine otherwise idle; one invocation is one sample, repeat for stability. The JSON meta line carries the interpreter versions, so a saved file needs no side notes.

`ds --version` carries the build identity the binary was built with beside the crate version (`ds <version> build=<digest>`, the digest the dsmod header and the script-cache key fold), and the hidden `ds build-id <workspace root>` re-folds that same digest over the tree's current bytes. A `target/release/ds` left over from an older build, lifted from another worktree, restored from a build cache, or built from another commit answers rows for code this tree does not carry; `run.sh bench` and `startup.sh bench` therefore refuse a binary whose baked digest differs from the fold of this tree before timing anything, and name both digests. `ab.sh` cannot compare a side against this tree, since its two sides come from two builds by design: it records each side's digest, plus `foreign` for a path outside this tree, and refuses a pair whose two sides carry one identity — that pair times one build twice. The digest folds each bytecode crate's source tree and manifest, the lock, and the CLI's own run-path files, so a rebuild that only moves another crate (ds-vm among them) stays indistinguishable here. `check` reads correctness rather than timing and stays indifferent.

The C column compiles `kernels/<name>.c` once per invocation into a private temp dir outside the repo, with `cc`, `gcc`, or `clang` — whichever exists first — at `-O2 -std=c11 -Wall` (`nursery` adds `-pthread`); the exact flags ride the `--json` meta line. A machine without a C compiler prints `SKIP` for the column exactly like a missing interpreter, and a kernel that fails to compile prints `FAIL`. Compiling with `-Wall` is warning-free by contract.

## Startup

`startup.sh bench` times four stages as medians over N runs (default 30): `floor` (`ds --version`), `trivial` (arithmetic and one print), `small-real` (a list, a map, one reduce), `warm` (trivial served from the script-mode dsmod cache; the cold stages force `--no-cache`). The adjacent deltas are the diagnostic: `trivial - floor` is pipeline entry cost, `warm` vs `trivial` is what the cache deletes. On Windows git bash the floor carries msys fork/exec overhead — compare deltas, not floors.

`startup.sh load` times the cache-hit cell over one primed private cache with the artifact loader's own stage beside it: rows `floor`, `warm` (whole run), and `warm-load` (the artifact read alone, the loader's wall time printed by `DS_RUN_CACHE_DEBUG`), plus, where `perf` exists, three `perf stat` probes for the run's minor and major page faults; a host without perf answers SKIP fault rows. `DS_BENCH_CACHE` names the private cache root the stage primes (the default is a mktemp dir removed at exit, never the user's `$DS_CACHE`).

## Tier sweep

`sweep.sh` answers the tier-2 re-measure plan as one command: per kernel, N interleaved rounds (tier 1 then tier 2 per round, default 3, `--rounds` renames it) of whole-process `ds run --no-cache --print-result` walls, medians per tier, one summary row per kernel — `T1_MS`, `T2_MS`, the t1/t2 speedup, the digest verdict. The protocol is the tier2-entry-osr-plan re-measure plan (three interleaved rounds, `--no-cache`, an exclusive flock for the whole invocation, the dev-profile dev-host precedent with `--profile release` the optional flag), the same shape the first per-kernel tier-2 wallclock record rode. Run it in an idle window after a tier-2 face lands: a kernel whose pages still refuse answers an equality row (the ratio sits near 1.0) and only a face landing moves it — the sweep's job is to show that move without re-hand-rolling the probe every time.

A wall row exists only when every run of every round (both tiers) exits 0, its final `result:` line equals the committed `.golden`, and every run's stdout bytes are identical (the digest assertion: tier 1's capture is the reference, compared whole with `cmp`); any miss prints the row as `WALL-INVALID`, names the miss on stderr, and exits nonzero, so a saved table can never mix walls with diverging runs — read the digest column before the walls, and a dev-host band under concurrent load stays provisional. The binary rules are run.sh bench's: the dev profile builds `target/debug/ds`, release `target/release/ds`, `DS_BIN` overrides, and a baked digest that disagrees with the tree's fresh fold refuses before any round runs. The whole invocation holds `flock -x` on one lock file (`--lock` renames it, default `/tmp/ds-tier2-sweep.lock`; concurrent sweeps queue on it, and a host without flock warns and records `lock=none`). `--kernels "a b"` filters the kernel set (default all of `kernels/`), `--json` answers one object per row with a meta line first (profile, rounds, lock, build identity), `--out FILE` mirrors the stream, and `--dry-run` prints every command the invocation would run while executing nothing and taking no lock. Refresh a snapshot with `sweep.sh --json > results/<date>-tier2-sweep.jsonl`.

## Results

Committed tables are dated single-sample snapshots; refresh one with `bench --json > results/<date>-kernels.jsonl`, `startup.sh bench --json > results/<date>-startup.jsonl`, and rewrite the tables here from that run.

Flavor: the release workflow passes `relaxed-slots` to the shipped binaries, so a released ds runs the elided slot-check profile while this suite's `cargo build -p ds-cli --release` stays at the default checked build — the standing tables below describe the checked build until the next refresh re-measures the elided build. The same tables describe tier 1: the tier ask is `--tier2` (default off), so no column here measures the compiled dispatch; a refresh that splits a tier-2 column in adds the flag to the timing run.

2026-12-09, Linux x64 (32 cores), exclusive flock, ds 0.4.0 tier 1 (the interpreted dispatch, the default-off build), gcc (GCC) 16.2.0 (-O2 -std=c11 -Wall), Python 3.14.8, node v24.21.0, lua absent. Milliseconds, one run per cell.

| Kernel | ds | c | python | node |
|---|---:|---:|---:|---:|
| closures | 752 | 28 | 630 | 38 |
| fib | 824 | 8 | 465 | 69 |
| lists | 638 | 37 | 391 | 137 |
| loops-arith | 496 | 47 | 1725 | 450 |
| nursery | 456 | 5441 | 2005 | 82 |
| float-loop | 387 | 17 | 821 | 47 |
| combinators | 369 | 8 | 243 | 69 |
| records | 261 | 6 | 245 | 35 |
| containers | 68 | 67 | 260 | 102 |
| maps | 63 | 9 | 36 | 31 |
| strings | 41 | 4 | 28 | 30 |

The ds-to-C ratios per kernel: containers 1.0x, maps 7.0x, strings 10.2x, loops-arith 10.6x, lists 17.2x, float-loop 22.8x, closures 26.9x, records 43.5x, combinators 46.1x, fib 103.0x, and nursery 0.1x, where the C column's pthread create/join shape is itself far slower than the ds fiber path, so that ratio measures the baseline's shape rather than a ds weakness. Setting nursery aside, ds sits between 1.0x and 103x of C. Against the charter's tier-1 target of 3-10x of C, only maps falls inside the band, with containers at parity; strings, loops-arith, and lists land just outside at 10-17x; and the call-shaped kernels overshoot it by an order of magnitude — closures 27x, records 44x, combinators 46x, fib 103x. The measured answer to the 3-10x target: the allocation and object-shaped kernels are in or near the band, while call dispatch, CLOSURE_NEW captures, and CALLG hosted reentry leave the target unmet, and that is where the remaining tier-1 work lives.

Startup medians over 30 runs: floor 4.0, trivial 13.8, small-real 14.0, warm 4.9 (ms). Raw rows: `results/2026-12-09-kernels.jsonl`, `results/2026-12-09-startup.jsonl`.
