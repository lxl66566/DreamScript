---
id: startup-fixed-cost-attribution
description: "Startup fixed cost attributed: floor is a 0.9 ms link cost (75% ld.so reloc; the 4 ms harness median is wrapper), the cold front end is 67% ambient-bound Ir"
status: done
priority: 2
type: task
tags: [perf, startup]
assignee: lane-startup
created_at: 2026-12-08T21:00:18.301285715Z
updated_at: 2026-12-08T21:26:15.721826635Z
done_at: 2026-12-08T21:26:15.721826635Z
---
## Measured evidence (committed: benchmarks/results/2026-12-08-startup.jsonl, README table refreshed 2026-12-09)

Startup medians over 30 runs: floor 4.043, trivial 13.838, small-real 14.021, warm 4.874 ms. The diagnostic deltas: trivial minus floor is 9.8 ms of cold front end (parse, check, lower, entry synthesis) for a four-statement script; warm minus trivial is 9.0 ms the dsmod cache deletes; warm minus floor is 0.83 ms for cache-hit load, install, and run together (the loader's own stage measured 0.18-0.21 ms in the mmap A/B, pitfalls); small-real minus trivial is 0.2 ms, so real work is nearly free beside the fixed pipeline — the whole cold-start story is fixed cost, not program cost. Two levers, unattributed so far: the 4.0 ms floor (process start, link, and CLI init of the fat release binary) and the 9.8 ms cold pipeline (which face owns it — ambient tree decode, checker, or lowering — is unmeasured).

## Suggested slices

One profiling lane, no behavior change expected at first: `perf stat` and strace over `ds --version` (faults, relocations, syscalls) to split the floor's process cost, and a stage-timed or callgrind pass over `ds run --no-cache trivial` splitting the 9.8 ms across parse/check/lower/entry; then rank the two levers by what the attribution answers (a lighter floor helps every invocation including the warm path; a cheaper cold pipeline helps first runs and cache misses only).

## Acceptance

The attribution numbers recorded on this card; one lever landed with `startup.sh bench -n 30` medians under flock moving floor or trivial past the run spread the pitfalls require; no golden or diagnostic changes.

## Attribution 2026-12-09 (machine-made, lane-startup; release build 48709288 at 3bbbfd8e on this worktree's host, exclusive flock; callgrind single runs per face, perf stat medians of 12, hyperfine 40 runs, strace -c)

Survey correction first: the card's floor record (4.043 ms / 11.5M instr / 19 syscalls) does not describe the process. The harness's stage window wraps the child in `timeout -k` plus a capturing subshell, worth ~3.1 ms of the 4.0-4.1 ms floor median (direct-exec: 0.886 ms hyperfine mean, 0.956 ms perf stat elapsed); userspace Ir for `ds --version` is 1.50M total, not 11.5M (the 62.9M perf instruction count belongs to the trivial run, user+kernel); and 19 is `strace -c`'s total-row errors column — the real count is 88 calls with 19 errors, all ENOENT/ENOTTY probing (ld.so hwcaps dirs and the absent nix ld.so.cache). The main-repo binary profiles identically, so none of this is a build artifact; the pitfall landed at docs/en/pitfalls/testing-and-perf.md. Deltas between harness stages stay valid, and every stage's window carries the same ~3.1 ms wrapper constant.

### Floor (`ds --version`), 1,502,315 Ir total, 0.886-0.956 ms direct-exec wall, 215 minor faults

| face | wall | Ir | share | attribution |
|---|---|---|---|---|
| exec + dynamic link (dl_main relocating 14,136 RELA + 24 JUMPREL entries over the 21.4 MB binary, 3 DT_NEEDED) | ~0.6 ms | 1.12M | 74.6% | the fat binary's link cost lives in ld.so, before any ds code; this is the whole floor story |
| libc + Rust std runtime init, 64 MB body-thread spawn/join | ~0.15 ms | ~0.19M | ~13% | thread plumbing, not CLI logic |
| clap derive parse + version print | ~0.1 ms | 0.19M | 12.4% | Cli::parse builds the 16-subcommand tree per run |
| harness wrapper (timeout + subshell + capture) | +~3.1 ms | — | — | inside startup.sh's window only |

Verdict: the floor is a link-cost problem (0.9 ms, 74.6% of it relocation), not an init problem — CLI init is 0.19M Ir. A lighter floor means binary-layout work (static libc, a thin launcher, or split CLI/compiler binaries) and buys at most ~0.6 ms on Linux; per the README's own rule, compare deltas, not floors, so this lever ranks last.

### Cold front end (`ds run --no-cache trivial.ds`), 55,353,485 userspace Ir, 11.24 ms direct-exec elapsed (perf stat: 51.3M cycles, 2096 minor faults, 45% frontend-stall cycles — the Ir-to-ms column is proportional and approximate)

| face | Ir | share | ms | attribution |
|---|---|---|---|---|
| served analyzer's ambient body walk (check_bodies top_level 7.33M + impl 6.21M + serve closure 0.50M) | 14.75M | 26.6% | 3.00 | the first compile of the process re-walks every ambient body in-process; the .dsi prefix parks decls/rows but not body facts (card 49 prices this 62.8M over the 17-compile fixture, permanent by G3.5 today) |
| lowering (lower_module, plan-time Expr/BlockExpr clones ~1.8M) | 9.13M | 16.5% | 1.86 | user bodies only; ambient bodies arrive as the splice |
| ambient .dsi decode + serve materialization (postcard 4.55M + ServedTables 2.06M + consts IdTable 1.97M) | 8.76M | 15.8% | 1.78 | postcard struct-walk over 125 KB plus owned-table rebuilds |
| ambient .ast blob decode (postcard over 188 KB) | 8.20M | 14.8% | 1.67 | serde Deserialize node by node |
| residual checks and books (pooled 0.94, files+line_starts 0.90, effects 0.79, comptime 0.40, user parse 0.63, cancel 0.10, drops ~0.5) | 4.2M | 7.6% | 0.85 | the user's own parse is 0.63M of this |
| process start, dynamic link, CLI parse, body-thread plumbing | 2.73M | 4.9% | 0.55 | the floor face above |
| run-path shell (RunCache/PrefixCache discovery + ambient key folds 1.0M, install walk 0.95M, entry resolve+print ~0.05M) | 2.03M | 3.7% | 0.41 | |
| linearity walk (Lin::top_level_and_bodies) | 2.91M | 5.3% | 0.59 | |
| ambient dsmod splice serve (decode + identity + record clone) | 2.71M | 4.9% | 0.55 | |
| entry resolve + run + print | ~0.05M | 0.1% | ~0.01 | running the program is free |

Cross-cutting: blake3 folds ran the same 143 KB ambient source once per consumer — the AST blob header, the .dsi key, the dsmod source-hash check, the cache identity (2.95M Ir total before the fix). Landed in this lane (3bbbfd8e): one OnceLock-backed `ambient_source_hash()` shared by all readers; whole-run Ir 55,353,485 to 54,609,333 (-744k, -1.34%), wall medians inside the bench spread (floor 4.004, trivial 14.376, small-real 14.675, warm 5.214 after vs 4.106/14.529/14.810/5.108 before), so the acceptance lever is not this fix. Ambient-bound work — decodes 19.67M + served body walk 14.75M + splice 2.71M — is ~37.1M Ir, 67% of a cold run; the user program costs ~1M, under 2%.

### Ranked levers

1. One flat or lazy-section decode seam over the ambient artifact family (.dsi + .ast + dsmod splice): 19.67M Ir, 36% of a cold run, carded as startup-ambient-decode-lazy — the biggest seam the current rulings allow; the M7 risk table already names lazy section loading as the sub-10 ms mitigation.
2. Served-prefix extension over the analyzer's body walk: 26.6% of a cold single compile, 62.8M over the package fixture — bigger, but card 49 records it permanent by G3.5 today; it needs an author ruling on the seam before any lane opens.
3. line_starts laziness in ds-diag Files: 0.90M Ir (1.6%) — Files::add_source builds line-start tables for ambient + host + user eagerly while no diagnostic renders; contained, low-risk, uncarded.
4. The floor's link cost (74.6% of 1.5M Ir, ~0.6 ms): binary-layout work buys under a millisecond on Linux; park until a host class where it matters.

Acceptance note: the card's one-lever-past-spread bar is not met by the memo (wall inside spread, Ir-only evidence); the spread-clearing levers are items 1-2 above, both design rounds. No golden or diagnostic changed.
