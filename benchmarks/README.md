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

`startup.sh load` A/Bs the cache-hit cell's artifact loader, interleaving the mmap read (`read_mmap`, the run path's default) with `DS_LOAD_PATH=read` (`fs::read` plus the same validating reader over the copied bytes) over one primed private cache, with the arm order alternating per round. It prints `floor`, both arms' whole-run medians, each arm's artifact-load stage (the loader's own wall time, printed by `DS_RUN_CACHE_DEBUG`), the paired per-round `mmap - read` differences for both, and, where `perf` exists, three `perf stat` probes per arm for minor and major page faults; a host without perf answers SKIP fault rows. The loader switch lives in `ds-cli`'s run cache and changes nothing outside this mode. `DS_BENCH_CACHE` names the private cache root both stages prime (the default is a mktemp dir removed at exit, never the user's `$DS_CACHE`).

## Results

Committed tables are dated single-sample snapshots; refresh one with `bench --json > results/<date>-kernels.jsonl`, `startup.sh bench --json > results/<date>-startup.jsonl`, and rewrite the tables here from that run.

Flavor: the release workflow passes `relaxed-slots` to the shipped binaries, so a released ds runs the elided slot-check profile while this suite's `cargo build -p ds-cli --release` stays at the default checked build — the standing tables below describe the checked build until the next refresh re-measures the elided build.

2026-12-01, Linux x64 (32 cores), exclusive flock, ds 0.1.0, gcc (GCC) 16.2.0 (-O2 -std=c11 -Wall), Python 3.14.8, node v24.21.0, lua absent. Milliseconds, one run per cell.

| Kernel | ds | c | python | node |
|---|---:|---:|---:|---:|
| closures | 859 | 28 | 570 | 40 |
| fib | 832 | 8 | 447 | 68 |
| lists | 675 | 44 | 400 | 139 |
| loops-arith | 514 | 46 | 1776 | 448 |
| float-loop | 413 | 16 | 819 | 42 |
| nursery | 410 | 5938 | 1997 | 86 |
| combinators | 406 | 7 | 241 | 61 |
| records | 274 | 6 | 246 | 35 |
| containers | 64 | 67 | 266 | 102 |
| maps | 62 | 8 | 36 | 33 |
| strings | 40 | 4 | 28 | 28 |

The ds-to-C ratios per kernel: containers 1.0x, maps 7.8x, strings 10.0x, loops-arith 11.2x, lists 15.3x, float-loop 25.8x, closures 30.7x, records 45.7x, combinators 58x, fib 104x, and nursery 0.07x, where the C column's pthread create/join shape is itself far slower than the ds fiber path, so that ratio measures the baseline's shape rather than a ds weakness. Setting nursery aside, ds sits between 1.0x and 104x of C. Against the charter's tier-1 target of 3-10x of C, only maps and strings fall inside the band, with containers at parity; loops-arith and lists land just outside at 11-15x; and the call-shaped kernels overshoot it by an order of magnitude — closures 31x, records 46x, combinators 58x, fib 104x. The first measured answer to the 3-10x target: the allocation and object-shaped kernels are in or near the band, while call dispatch, CLOSURE_NEW captures, and CALLG hosted reentry leave the target unmet, and that is where the remaining tier-1 work lives.

Startup medians over 30 runs: floor 4.9, trivial 11.7, small-real 11.8, warm 4.4 (ms). Raw rows: `results/2026-12-01-kernels.jsonl`, `results/2026-12-01-startup.jsonl`.
