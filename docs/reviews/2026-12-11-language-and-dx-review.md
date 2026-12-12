# DreamScript language and developer-experience review

Review date: 2026-12-11. Tree: `f6931485`, version `0.4.0`. Binary used for hands-on probes: `target/release/ds 0.4.0 build=551780094d18c5a58d679a0fa709199309b193b59b0a15c67c5d192e1ed67bf5`, rebuilt from this tree. The committed kernel table and the startup numbers were produced from the 2026-12-09 snapshot binary (`build=0eacc2e3…`); tier-2 A/B numbers were produced from the current build. No repository source was modified for the probes; all probe trees live under `/tmp/dsprobe-*`.

This document is a snapshot review, not a specification. Where a finding contradicts an intended contract, the contract in `docs/en/design-decisions.md` wins and the finding should become a card.

## 1. Scope and method

The review covers the whole user-facing stack: language surface, checker diagnostics, tier-1 VM, tier-2 JIT surface, memory and linearity, fibers/nurseries/channels, strings/collections/JSON, file/process/net APIs, package workflow, formatter, REPL, LSP, docs, and the performance story.

Method: read `docs/en/tutorial.md`, `docs/en/reference.md`, `docs/en/status.md`, `docs/en/design-decisions.md`, `docs/en/memory-arc.md`, `docs/en/pitfalls*`, `conformance/records-real-programs.md`, and the benchmark harness; then write and run realistic programs per domain. Six parallel probe lanes covered CLI/scripting, network/services, reusable libraries, concurrency/cancellation, package/ecosystem tooling, and tier-2 measurement. Key negative results were re-verified by the reviewer on the current build.

Evidence labels used below:

- **verified**: reproduced by the reviewer on the current build.
- **lane**: observed by a probe lane, not independently re-run by the reviewer.
- **docs**: read from source/docs, not executed.

## 2. Overall verdict

DreamScript is not a toy. The language design is coherent, the engineering process is unusually mature for a pre-1.0 language, and the documentation is better than most 1.x projects. The current state is a broad, working technical preview: pleasant to prototype in, strong on diagnostics and deterministic semantics, weak on throughput, library reuse, ecosystem breadth, and a few correctness classes around ownership hand-offs.

It is not production-ready today. The three blocking reasons are:

1. Tier-1 throughput is 10x C only on straight-line scalar code; call-, closure-, record-, and combinator-shaped code sits at 20-100x C, and tier 2 currently accelerates only call entries, not `main` hot loops.
2. Reusable generic libraries hit two hard walls: trait-bounded generic bodies over multi-word types refuse at the check, and a generic free function called across files in one package answers an internal DS4030 lowering error.
3. Ownership hand-offs have observed cases where a `~Copyable` value's `deinit` fires before its later uses still accepted by the checker; a file handle captured by `spawn` is already closed inside the child.

Scores, on a 1-5 scale, for the experience of using the language today:

| Area | Score | Short reason |
|---|---:|---|
| CLI scripting | 3/5 | File/JSON/args/sort/pad work; path, rename, directory and map-increment ergonomics are missing |
| Network programming | 3/5 | Raw TCP + fibers is usable; no HTTP server surface, no source-level socket deadlines, TLS server host-only |
| Server programming | 2.5/5 | A 50-line concurrent echo/HTTP server is possible; almost all protocol work is library-less and hand-rolled |
| Reusable libraries | 2/5 | Traits/derives work; generic algorithms over structs and cross-file generic calls do not |
| Concurrency | 3/5 | Lovely surface and deterministic results; cooperative scheduling starves timers, deadlock reporting is poor |
| Memory and linearity | 3/5 | Deterministic deinit and stale-reference traps work; early-fire bugs and capture seams hurt trust |
| Diagnostics and tooling | 3.5/5 | Excellent common-case diagnostics and tooling; internal-error classes and a few silent traps remain |
| Language design | 4.5/5 | Orthogonal, well-argued, few accidental features |
| Documentation | 4.5/5 | One readable tutorial, generated reference and error table, decision record |
| Performance vs charter | 2/5 | Startup is excellent; throughput and tier-2 coverage are far from the stated targets |

## 3. Where the project stands

The milestone table in `docs/en/status.md` is accurate: M0-M7 are complete, M8 has an entry slice (tier-2 copy-and-patch over a narrow uop subset, no tier 3), M9 has not started.

What runs end to end today:

- parse, static check, Perceus dup/drop placement, lowering, and execution on the tier-1 VM;
- unboxed slots, guaranteed self/mutual tail calls, fibers, mandatory nurseries, cancellation, bounded channels with deadlines, race combinators;
- `deinit`, affine moves, opt-in `~Copyable`, `box`, `cell`, `arena`, checked `ref`;
- derives (`show`, `ord`, `hash`, `clone`, `default`, JSON pair), comptime evaluation and reflection;
- content-addressed packages, path deps, a `git`-backed registry, byte-stable `.dsmod` build/run, script-mode cache, hot reload, REPL, LSP;
- FFI through `extern` plus platform artifacts.

What does not run today: tier 3, whole-body/OSR tier-2 promotion, wide JIT uop coverage, an HTTP server surface, regex/glob, path objects, logging, a published package ecosystem.

Engineering scale at review time: about 470k lines of Rust including tests, 20 crates, 101 conformance files, 28 examples, 11 cross-language kernels, about 5k test attributes, fuzz targets, instruction-count pins, a tier differential suite, and CI across Linux, Windows, and macOS. The project started on 2026-11-09 and has 683 commits at this tree, so the pace is high; the process artifacts are correspondingly dense.

## 4. Performance

### 4.1 Tier-1 throughput

Committed snapshot, 2026-12-09, release build, one sample per cell. Ratios are `ds / C`; lower is better.

| Kernel | ds (ms) | C (ms) | Python (ms) | Node (ms) | ds/C |
|---|---:|---:|---:|---:|---:|
| containers | 68 | 67 | 260 | 102 | 1.0x |
| maps | 63 | 9 | 36 | 31 | 7.0x |
| strings | 41 | 4 | 28 | 30 | 10.2x |
| loops-arith | 496 | 47 | 1725 | 450 | 10.6x |
| lists | 638 | 37 | 391 | 137 | 17.2x |
| float-loop | 387 | 17 | 821 | 47 | 22.8x |
| closures | 752 | 28 | 630 | 38 | 26.9x |
| records | 261 | 6 | 245 | 35 | 43.5x |
| combinators | 369 | 8 | 243 | 69 | 46.1x |
| fib | 824 | 8 | 465 | 69 | 103.0x |
| nursery | 456 | 5441 | 2005 | 82 | 0.1x |

`containers` is parity only because the C baseline deliberately copies spans; `nursery`'s C baseline uses pthread create/join and is not a meaningful upper bound. The honest reading is: straight-line scalar loop dispatch is about 10x C, collections and records 17-44x, call/closure/combinator paths 27-103x. The charter's tier-1 target is 3-10x C; only `maps` sits inside it, with `strings` and `loops-arith` just outside.

A 3-sample remeasurement on this host reproduced the committed rows within noise: fib 817 ms, loops-arith 492 ms, strings 31-41 ms, outputs matching goldens. The machine is shared; the committed table remains the reference.

### 4.2 Startup

Measured with hyperfine on the 2026-12-09 binary, shell overhead included, medians:

| Stage | Time |
|---|---:|
| floor (`ds --version`) | 0.68 ms |
| trivial cold (`--no-cache`) | 10.7 ms |
| hello cold (`--no-cache`) | 10.5 ms |
| small-real cold (`--no-cache`) | 10.9 ms |
| trivial warm (primed cache) | 1.6 ms |
| small-real warm | 1.6 ms |

The cold-start target of sub-10 ms is essentially met on this host including process overhead; the warm path deletes almost the entire 10 ms pipeline entry cost. A warm package run measured about 4 ms. This is a real strength for a scripting language and is much better than the committed 13.8/14.0 ms snapshot suggests, because the newer measurement uses hyperfine rather than the harness's own loop.

### 4.3 Tier 2

`--tier2` is accepted by `ds run`, `ds test`, `ds repl`, and `ds dev`; `ds build` does not expose it. The flag defaults off and is read at module install. `benchmarks/README.md` still says the CLI cannot arm tier 2, which is stale.

A/B on the current build, 3 interleaved rounds each, `--no-cache`, exclusive machine lock:

| Kernel | tier 1 (ms) | tier 2 (ms) | Speedup |
|---|---:|---:|---:|
| fib | 809.2 | 117.3 | 6.90x |
| loops-arith | 494.8 | 491.2 | 1.01x |
| float-loop | 387.1 | 387.7 | 1.00x |
| strings | 41.7 | 43.5 | 0.96x |
| lists | 666.7 | 660.0 | 1.01x |
| closures | 685.2 | 882.7 | 0.78x |
| combinators | 383.5 | 389.0 | 0.99x |
| records | 263.8 | 260.6 | 1.01x |
| maps | 64.8 | 65.5 | 0.99x |
| nursery | 431.6 | 434.6 | 0.99x |

All 30 outputs were byte-identical between tiers and matched the goldens. Tier-2 startup adds about 1 ms on `hello.ds`.

Why only fib moves: compiled pages are entered only from the `CALL`/`CALLT`/`CALLS` arms. Entry frames built by `push_entry_frame` never consult the word-1 writer, and there is no OSR or whole-body promotion. Every kernel's hot loop is in `main`, so nine kernels execute zero compiled code. Direct probes isolate the boundary:

| Probe | tier 1 (ms) | tier 2 (ms) | Speedup |
|---|---:|---:|---:|
| pure scalar callee loop | 465.1 | 179.5 | 2.59x |
| pure float callee loop | 362.4 | 85.5 | 4.27x |
| scalar callee loop with `println` | 467.6 | 464.0 | 0.99x |
| closure factory/call loop | 169.2 | 220.2 | 0.77x |

So compiled scalar and float code is real, but the typical CLI shape (hot loop in `main`, print at the end) gets no compiled dispatch. A print or interpolation in the callee also rejects the whole body, because claiming KSTR loads are refused and coverage is all-or-nothing per function.

Against H1's target of 1.5-3x C, tier 2 is still roughly 7-49x C across the kernels: fib improved from 103x C to 14.7x C and needs another 5-10x; the other nine kernels are unchanged. Tier 3 is absent.

## 5. Hands-on experience by domain

### 5.1 CLI scripts

Runnable patterns verified: process arguments via `args()`, file read/write/list/size/exists, CSV/JSON processing, map aggregation, sorting with a comparator, `pad_right` table rendering, stderr reporting, and nonzero exits. The good parts are real:

- UFCS makes data pipelines read well: `s.trim().parse_int()`, `rows.entries().sort_by(...).take(n)`.
- Error unions and `is`/`match` make failure paths explicit without exceptions.
- `--print-result` and the entry verdict rules make exit-code behavior predictable.
- JSON derives plus `box_err` give a workable config-loader shape.

The friction is mostly missing standard-library furniture rather than language friction:

- No path abstraction: join, parent, file name, rename, is-directory, current directory. Scripts hand-build `${dir}/${name}` (not cross-platform) and probe directory-ness by attempting `fs_list`.
- No argument parser; flags are hand-written loops.
- No map entry API; increment is `m[k] = m.get(k).unwrap_or(0) + 1`.
- `join` exists only for `list[string]`; `list[int].join` is a type error, so the most common "join transformed numbers" line needs a second map to `str`.
- Tuples have no projection syntax (`p.0`, `p[0]` refuse); consuming `entries()`, `zip()` or `enumerate()` needs a block lambda with destructuring or a helper function. A nested tuple pattern in a match arm refuses at lowering with DS4009.
- Interpolating `string | none` after `substring` is a check error phrased in the compiler's keyed-chain vocabulary, not in user terms.
- The 256-slot frame cap forces helper splits in ordinary data-heavy functions; the refusal has no span.

Rating: 3/5. A competent scripter can be productive after reading the tutorial, but the standard-library gaps are felt every day.

### 5.2 Network and services

The raw shape is good: linear `net_listener`/`net_handle`, `accept`/`send`/`recv`, `deinit` closes idempotently, `nursery` + `chan[net_handle](0)` builds a concurrent accept/fan-out server in about 50 lines. Verified: a sequential echo server over three connections, a concurrent echo server with three workers, and a hand-rolled HTTP/1.1 server answering real `curl`.

Gaps, in order of impact:

1. **No HTTP server surface.** Only raw TCP and a client `http_get`. Method, headers, body upload, keep-alive, chunked responses, and server routing are all user code.
2. **`http_get("https://example.com/")` uses port 80.** The failure is `received corrupt message of type InvalidContentType`; `https://example.com:443/` works. `crates/ds-vm/src/net.rs` defaults `HTTP_PORT = 80` for every scheme (`split_target`). This is a user-visible correctness bug.
3. **TLS server is host-only.** `accept_tls` exists, but from `ds run` it answers `tls refused: the host installed no server config`; the only configuration seam is an embedder `Vm` call.
4. **No source-level socket deadlines.** `timeout(nanos, () => recv(...))` and `() => accept(...)` refuse DS4009 because a deinit-carrying value is captured from a borrow. Sockets inherit the host's fixed bound; users cannot set a per-read deadline.
5. **Narrowing does not survive into loop bodies.** After `if l is net_err { return }`, `accept(l)` inside `while` still checks against the whole union. The documented workaround is a helper function with a `match` inside.
6. **A borrowed linear handle in tail position refuses.** `serve(l, 1)` as the last expression of `main` is DS4009; the workaround is `const code = serve(l, 1)` then `code`.
7. **Silently wrong spawn capture.** `h => { spawn { handle(h) } }` type-checks; the arm's union claim closes the socket and every client gets a reset. The channel fan-out spelling is correct. This is the same ownership-hand-off class as the early-deinit finding in section 7.
8. No `recv_exact` for sockets, so framing is manual. `net_err` carries no `show`, so every error print is a five-arm match; user code repeats that match many times.
9. Missing `@std` modules mean no HTTP utility, no URL parser, no headers abstraction, no TLS configuration from source.

Performance caveats: non-Linux hosts keep blocking natives on the readiness-shaped rows unless the threadpool bridge is enabled; IOCP is not implemented, and kqueue landed only recently. This is documented, but it means a Windows/macOS server sees a different concurrency profile.

Rating: 3/5. The foundation is right-shaped and safe on the happy path; writing anything real still requires folklore and library work.

### 5.3 Reusable libraries

The trait/derive story is pleasant when it fits: a trait with concrete and generic impls, `#[derive(show, ord, hash)]`, generic identity functions, method dispatch, and `ds info` surfaces all work. UFCS makes extension-looking APIs feel natural.

Two walls dominate:

1. **A generic free function called from another file in the same package fails at lowering** with an internal error and no span:
   ```
   error[DS4030]: internal lowering error: the plan's discovery planned no body
   for this call into a free generic fn; the walk and the discovery disagree
   ```
   The same function and call in one file run. A package with `shapes.ds` and `main.ds` reproduces it. This is not a diagnostic; it is an invariant breach surfaced to the user.
2. **A trait-bounded generic body over a multi-word type refuses at the check**:
   ```
   fn render_all[t: show](xs: list[t]) -> string { ... v.show() ... }
   render_all([point { x: 1, y: 2 }])
   ```
   answers "the generic body stages the bound element as a single word; `point` spans more than one word". Basic generic identity/container functions over structs work; generic algorithms that dispatch on a bound type variable do not.

Additional library friction:

- The 256-slot frame cap is a hard wall at ordinary function sizes; a seven-field `from_json` derive reached 258 slots, with no span and no budget report.
- `ds test` cannot coexist with a package `fn main`: every test fails `DS2005: main is already defined`, because the test script's synthesized main collides with the package entry. Tested packages must be libraries.
- A package entry cannot be a script: top-level statements in a `main.ds` beside a `ds.pkg` refuse DS1014, although the tutorial says a `ds.pkg` beside the file makes the run a package run and the DS1014 hint says to run the file as the entry. The workaround is wrapping everything in `fn main`.
- Package-scoped names from `ds new @acme/util` could not be bound by an import in the probe (`@acme names no member of the linked package`); this may be a spelling misunderstanding and is recorded as low confidence.
- JSON shape errors report only `parse at 0`, not the failing member path, which makes large config debugging slow.

Rating: 2/5. The primitives are promising, but the current limits block the central reason to write a library.

### 5.4 Concurrency and cancellation

Positives verified by the lane and spot checks:

- Nursery join, spawn-order answer collection, first-failure cancellation, and union-out of errors work.
- Channels with capacity 0, 1, and N work; `send_deadline`/`recv_deadline` answer `timed_out`; a rendezvous channel is a real rendezvous.
- `timeout` cancels a sleeper and runs deinit before the answer surfaces; nested timeouts unwind.
- Tail recursion reaches 1e6 in about 42 ms; non-tail overflow is a clean trap, not a segfault.
- Deinit fires exactly once at delivered, never-delivered, cut-sender, list-element, early-return and discard doors in the probe suite.
- Results are deterministic across repeated runs and `--par` matches the sequential output byte for byte.
- Cancellation and cross-fiber restrictions produce spanned diagnostics (`DS3008`, `DS2057`, `DS3001`, `DS2036`).

Negatives:

- **No fairness.** A CPU-bound child starving the single-thread executor delayed a 1 ms cancel by 21.9 s; only a pre-entry cancel flag cut the spinner. Cancellation latency depends on spawn order and park structure, not just on the cancel call.
- **No CPU parallelism from `spawn`**; only `--par` plus world-free bodies. This is a documented boundary, but it surprises anyone expecting fibers to be parallel.
- **Nursery deadlock misreport.** An in-nursery deadlock answers "a fiber cancelled its nursery and never resumed", which points at the wrong concept; root-level deadlock is honest but renders `at pc 0`.
- **Trap backtrace is unbounded.** A depth-131072 overflow produced 131,065 backtrace lines (6.4 MB), burying the program output.
- **Capture semantics are inconsistent.** A borrowed handle capture is refused in the lowering with "the checker accepted it, the uop set does not cover it", so an affine violation is discovered in the wrong tier. An owned capture compiles and then misbehaves as described in section 7.
- `narrowing` does not survive into spawned bodies either, so the documented `is` idiom cannot actually hand an owned handle to a child in the natural spelling.

Rating: 3/5. The surface is the best part of the language; the scheduler realities and ownership seams are not yet trustworthy.

### 5.5 Memory and linearity

The intended model is sound and observable in normal work: deterministic deinit, no GC pauses, Perceus counts, arena temporaries, stale-reference traps by cause, checked `ref`, `cell` for same-fiber sharing. Stale arena handles trap with slot and generation, not with a stale read. Most ownership diagnostics are two-span and actionable.

The problems are at the edges:

- `~Copyable` values can deinit before a later use that the checker still accepts. See section 7 for the two reproductions. This is the single most serious finding in the review.
- Passing an owned linear value through a function parameter works better than keeping it as a local: the same two member calls that fire deinit early on a local work through a borrowed parameter and deinit at the function's end. That asymmetry is a useful debugging clue.
- A borrowed linear handle in tail position refuses DS4009; the workaround is a temporary binding.
- A `spawn` capture can be refused in the lowering after the checker accepted it.
- Deinit timing is at last use rather than lexical scope end, which is a valid design but makes "print in deinit" probes order-sensitive.

Rating: 3/5. Excellent design and good diagnostics undermined by a correctness class around claim spending.

### 5.6 Diagnostics and tooling

Strong:

- Two-span move errors with "moved here/used again here"; precise const-receiver errors; missing-`show` notes that name the derive; semicolon and parser budget diagnostics with replacement suggestions.
- `--error-format=json` emits one object per line with code, severity, message, spans, notes, and machine-readable suggestions.
- REPL reports each answer's type and effect row (`~ pure`, `~ trap`, `~ world`), and failed lines roll back.
- `ds fmt` is deterministic with zero options; `--check` works. `ds doc`, `ds doc --errors`, `ds info`, and the `.dsi` surface are useful. The generated reference and error table are a real asset.
- `ds build` is byte-stable; `.dsmod` corruption is rejected with stored/computed hashes; corrupt cached artifacts recompile; path-dep edits are noticed; the content-addressed store works; `ds test --list/--filter` and failure output work; hot reload notices dependency edits.
- LSP covers diagnostics, hover with type/effect row, completion, definition, references, rename, document symbols, formatting, semantic tokens, and on-type formatting.

Weak:

- Internal-error classes reach users: DS4030 for cross-file generics, spanless 256-slot refusals, and "the checker accepted it, the uop set does not cover it" for affine captures.
- `?` over a fully contained union refuses with "every member propagates" even when the user's intent is an obvious wrapper; the annotation workaround is not suggested. See section 6.2.
- Multi-word union interpolation fails with a compiler-internals sentence; the tutorial now names the boundary, but the diagnostic does not suggest the extraction workaround.
- A misspelled unit case in a match is parsed as a catch-all binder. If it is the final arm, all values silently match it; an arm after it rejects DS2045 naming `never`. There is no "this identifier is a binder, not a case" warning.
- REPL renders lists, maps, and bytes as `<object N>` and tuples as multiple lines; string answers render correctly. This is cosmetic but makes the REPL feel unfinished.
- `ds check .`, `ds run .`, and `ds fmt .` reject a package root; `ds info .` recursively unions files and can duplicate surfaces.
- `ds new` writes only `ds.pkg`; no `main.ds`, `tests/`, README, or `.gitignore` skeleton.

Rating: 3.5/5. The baseline is excellent; the remaining gaps are concentrated in edge diagnostics and mode boundaries.

### 5.7 Packages and ecosystem

Working mechanics, verified: `ds new`/`ds init`, relative-only `ds link` path deps, imports with aliases and pub re-exports, a local index root and a `file://` git registry, `ds save`, content-addressed `[deps]` pins, `[artifacts]` host-triple validation, byte-stable builds, self-contained `.dsmod` execution after moving the dep source away, `.dsmod` tamper rejection, script caching, path-dep freshness, and the test runner.

Ecosystem reality:

- Public `@std` modules are exactly `io`, `json`, `codec`, `datetime`, `error`. There is no regex/glob, CSV, TOML, YAML, logging, path, HTTP server, bigint, or date parser. A TOML driver exists as a signed test fixture, not a shipped module.
- There is no `ds publish`; `$DS_REGISTRY` is a hand-built index plus package blobs. There is no package index content and no third-party ecosystem.
- `ds save` refuses path deps; publishing a bundle whose dep is a path requires pinning a registry row first.
- The `@acme/util` package-name workflow was a dead end in the probe; low confidence, but worth a look at import grammar versus scoped names.
- The docs' `import @std/csv` teaching example is a refusal, which is honest but highlights how thin the module list is.

Rating: 3/5 for the machinery, near zero for the ecosystem. The content-addressed design is good; it has not yet met users.

## 6. API design

### 6.1 What is good

- **Universal UFCS** is the strongest user-facing decision. Free functions, trait methods, and inherent members share one call spelling; `s.trim().parse_int()`, `rows.sort_by(...)`, and `list[t]()` feel consistent.
- **Optionals and errors share one mechanism.** `T?` is exactly `T | none`; failures are union members; `is`, `match`, `.ok`, `.err`, `unwrap_or`, `ok_or`, `map_err` and `?` compose without a second error subsystem.
- **Set-theoretic exhaustiveness.** The checker names missing members and supports or-patterns, guards, and difference/intersection tests. Error handling surfaces are reviewable.
- **The failure taxonomy is branchable data**, not strings: `io_err` and `net_err` classes carry paths or messages only where useful. Libraries can export an alias as their whole error surface.
- **No async coloring.** The same function body runs at root, in a fiber, and in a child; `nursery`/`spawn`/`chan` are ordinary syntax and park points.
- **Deinit-based resource APIs.** `open_file`, `net_connect`, `net_listen`, `proc_spawn`, and user handles do not need `try/finally`; explicit close is optional and idempotent.
- **`show` vs `str` is a real distinction.** The quoted/escaped rendering reads back; the raw face stays for user output.
- **CLI verbs and diagnostics.** `run/check/fmt/build/test/save/init/new/link/info/doc/bind/dev/repl/lsp` is a coherent tool surface, with `--error-format` unified across commands.
- **Tutorial and generated reference.** The whole surface is readable in one pass, with executable fences; the reference and error table are generated from the sources.

### 6.2 Sharp edges

- **`?` is containment, not "unwrap success".** With an operand equal to the enclosing return union, the success side is empty by construction:
  ```ds
  fn wrap(p: string) -> string | io_err {
    const t = read_file(p)?   // DS2002: every member propagates
    t
  }
  ```
  `const t: string = read_file(p)?` works, and a direct tail `read_file(p)?` works, but the common wrapper spelling refuses. The error should name the annotation/add-context fix.
- **Multi-word union interpolation is not supported.** `"${maybe_string}"` where the operand is `string | none` refuses with the keyed-chain staging sentence. The tutorial now states the one-word boundary, but the check-time message should point to `unwrap_or`/`is`/`match`.
- **No tuple projection.** `pair.0` and `pair[0]` refuse; nested tuple patterns may refuse at lowering. `entries`, `zip`, and `enumerate` therefore need block lambdas or struct wrappers. This is a large ergonomic tax for a language with anonymous tuples.
- **Map iteration and literals.** No map literal; no direct `for (k, v) in m`; `entries()` allocates a list. Fine for small scripts, not for data-heavy work.
- **Sequence member asymmetry.** `join` is string-list-only; `sum` is int-list-only; `sort` is bound-routed; `sort_by` takes a comparator. These are individually reasonable but not discoverable as a family.
- **Match arm labels vs binders.** A bare identifier that is not a declared unit case becomes a binder. This is coherent with catch-all arms but turns a typo into silent behavior; a warning is warranted.
- **Path and process surface.** No cwd, no env mutation, no `path` type, no rename, no `recv_exact`. Process capture is string-only; binary output is refused as an io floor.
- **`box_err` conversion is explicit.** This is deliberate and sound, but every boundary needs `map_err((e) => box_err.of(e, "..."))`; a small helper convention in `@std` would reduce boilerplate.
- **`str`/`show` bound on unions.** The covered-union dispatch now works at the one-word tier; multi-word payload-carrying unions still refuse, which affects derived records with optional fields and containers of optionals.
- **Naming.** Lowercase types and concise tags are consistent, but `io_other { msg }`/`net_other { msg }` and qualified case spelling (`io_err::timed_out`) are verbose at call sites. This is a taste trade-off, not a defect.

## 7. Findings register

Severity: P0 must fix before any serious use; P1 blocks a major workflow; P2 polish.

| # | Sev | Finding | Evidence |
|---|---|---|---|
| 1 | P0 | An owned `~Copyable` local can fire `deinit` after an early statement while later uses are still accepted. A member call on the local spends/fires the claim; a plain field read can do the same. | verified: `/tmp/dsprobe-conc/d12.ds` prints `before`, `between 9`, `DEINIT 9`, `after 9`; `/tmp/dsprobe-conc/fr.ds` prints `id 9`, `DEINIT`, `label hello`; the same two calls through a borrowed parameter (`d14.ds`) deinit at function end |
| 2 | P0 | A `spawn` capture of an owned linear value deinits at the capture point; the child then uses a closed value. A file handle writes `io_err`; a custom resource reads fields after `DEINIT`. | verified: `/tmp/dsprobe-conc/p9_move_capture2.ds` (`child write -> io_err`, file empty), `p9_capture_str.ds`, `caporder2.ds`; likely the same claim-spending class as #1 |
| 3 | P0 | `http_get` defaults HTTPS URLs without a port to 80, producing a corrupt-TLS error. | verified: `http_get("https://example.com/")` fails; `https://example.com:443/` returns 200. `crates/ds-vm/src/net.rs` `HTTP_PORT = 80`, `split_target` fallback |
| 4 | P1 | A generic free function called from another file in one package answers DS4030 internal lowering error with no span; same-file works. | verified: package with `shapes.ds` `pub fn total[t](...)`, `main.ds` call; `error[DS4030] … report the construct as a bug` |
| 5 | P1 | Trait-bounded generic bodies over multi-word types refuse: generic algorithms cannot dispatch on a struct through a bound. | verified: `fn render_all[t: show](xs: list[t])` over `point` answers "spans more than one word"; known multi-word belt area |
| 6 | P1 | `ds test` is incompatible with a package that declares `fn main`; every test fails DS2005 on the synthesized main. | verified: `/tmp/dsprobe-me/pkg` with `main.ds` + `tests/a.ds`; also a recorded corpus finding |
| 7 | P1 | Package entry files cannot use script-mode top-level statements; the DS1014 hint tells the user to run the file as an entry, which is exactly what fails. | verified: `/tmp/dsprobe-eco/pkgscript`; docs tutorial says a manifest beside the file makes a package run |
| 8 | P1 | Source-level socket deadlines are unavailable because `timeout(nanos, () => recv(...))`/`accept(...)` captures a deinit-carrying value from a borrow and refuses. | lane: `/tmp/dsprobe-net/repro_capture.ds`; sockets inherit a fixed host bound |
| 9 | P1 | TLS server configuration is embedder-only; `accept_tls` cannot be used from `ds run`. | lane: `/tmp/dsprobe-net/tls_accept.ds` answers "the host installed no server config" |
| 10 | P1 | The 256-slot frame cap rejects ordinary functions and derives, with no span and no budget information. | verified via corpus records and a 7-field `from_json` probe at 258 slots; known boundary |
| 11 | P1 | Multi-word union interpolation refuses with compiler-internal wording; `string | none` after `substring` is the common trigger. | verified: `"${maybe_string}"`; card `check-union-interpolation-multiword` covers the boundary |
| 12 | P1 | `?` over a fully contained union reports "every member propagates" and does not suggest the annotated-binding workaround. | verified: wrapper function in section 6.2; behavior documented in `pitfalls/language-surface.md` |
| 13 | P1 | No HTTP server API, no method/header/body control for HTTP, request is HTTP/1.0 GET only. | docs + lane: 49-line hand-rolled server; reference only has `http_get` |
| 14 | P2 | Loop narrowing does not survive into `while`/spawn bodies; helpers with `match` are the workaround. | lane: `/tmp/dsprobe-net/repro_narrow.ds`; documented pitfall |
| 15 | P2 | A borrowed linear handle in tail position refuses DS4009; a temporary binding is required. | lane: `/tmp/dsprobe-net/repro_tail.ds`; same class affects server functions |
| 16 | P2 | A misspelled unit case in a match becomes a catch-all binder; as the final arm it silently swallows all values. | verified: `/tmp/dsprobe-me/typo2.ds` prints `blue` for `green`; an arm after it rejects DS2045 with `never` |
| 17 | P2 | Concurrency starvation and no fairness: a CPU-bound child delayed a 1 ms cancel by 21.9 s. | lane: `/tmp/dsprobe-conc/p7_spin*.ds`; cooperative drive documented, but latency is surprising |
| 18 | P2 | In-nursery deadlock reports a misleading "cancelled its nursery" message; root deadlock renders `at pc 0`. | lane: `/tmp/dsprobe-conc/p5e*` |
| 19 | P2 | Trap backtrace is unbounded; a deep overflow emitted 131k lines / 6.4 MB. | lane: `/tmp/dsprobe-conc` overflow probe |
| 20 | P2 | REPL renders lists/maps/bytes as `<object N>` and tuples across lines. | verified: piped REPL input |
| 21 | P2 | `ds check .`, `ds run .`, and `ds fmt .` reject package roots; `ds info .` can duplicate surfaces. | verified: `/tmp/dsprobe-me/pkg` |
| 22 | P2 | No path/rename/is-dir/cwd helpers; no arg parser; no map entry API; `join` is string-list-only. | verified by CLI probes and reference |
| 23 | P2 | No regex/glob, CSV, TOML/YAML, logging, bigint, date parse in `@std`; no publish command or public index. | docs + lane: `STD_MODULES` is five modules; TOML is a fixture |
| 24 | P2 | `ds new` only writes `ds.pkg`; no runnable skeleton or tests layout. | verified |
| 25 | P2 | `benchmarks/README.md` says the CLI cannot arm tier 2; the flag now exists. | verified; docs staleness |
| 26 | P2 | JSON shape failures report only `parse at 0`, not the member path. | lane CLI probe |
| 27 | P2 | TIER-2 closure path is slower than tier 1 (0.78x) and no coverage diagnostic exists. | measured A/B; regression risk |
| 28 | P2 | `str`/`show` and optional elements: multi-word payload-carrying unions still refuse, affecting derived records with optional parts and containers of optionals. | docs/card; lane observations |

Findings already covered by existing cards or records (do not duplicate the card, re-verify on landing): the 256-slot cap and real-program workaround seams; the multi-word generic belt; multi-word union interpolation; the box borrowed-read early fire (fixed); the known `?` pitfalls; `ds test` main collision (recorded in the corpus notes); REPL heap rendering (partly accepted); union show at the one-word tier.

## 8. Advantages and disadvantages

Advantages:

- Coherent, orthogonal language design with a real point of view: set types, affine by default, opt-in linear, errors as data, no async coloring, no macros.
- The tutorial is the explainability proof and it succeeds: one document, executable examples, clear boundaries.
- Deterministic memory story (Perceus, deinit, reuse, arena temporaries, bounded cycle collection) with observable guarantees.
- Excellent common-case diagnostics and tooling infrastructure.
- Strong engineering discipline: conformance corpus, real-program records, fuzz, differential tiers, content-addressed packages, byte-stable artifacts, generated docs, CI matrix.
- Very fast startup; great for scripts.
- Fiber/nursery/channel surface is pleasant and deterministic in normal shapes.

Disadvantages:

- Throughput far from the charter on non-scalar code; tier 2 is not a practical tier yet; tier 3 absent.
- Reusable generic libraries are blocked by multi-word bounds and cross-file DS4030.
- The 256-slot frame cap leaks into normal application code.
- Ownership hand-off correctness bugs around `~Copyable` claims and spawn captures.
- Stdlib is thin: no HTTP server, regex, path, logging, CSV/TOML/YAML, date parsing, publish/index.
- Mode boundaries between script, package, and tests are inconsistent and partly contradicted by docs.
- Diagnostics still leak internal-error classes and compiler vocabulary; a few silent traps remain.
- Windows network story is a documented fallback, not parity.

## 9. Recommended priorities

P0, correctness before surface:

1. Fix the `~Copyable` claim-spending class: member-call receiver staging, field-read hand-off, and `spawn` capture must either keep the owner alive until its true last use or refuse later uses. Add e2e pins with a file handle and a string-carrying custom resource, and assert deinit order against output markers.
2. Fix `http_get` scheme-specific default ports and add an HTTPS no-port regression test.
3. Fix cross-file generic DS4030 or make it a clean, spanned refusal with the actual boundary named.

P1, performance and library viability:

1. Entry-frame/OSR tier-2 promotion; without it, no realistic CLI program benefits. Then retire the print/interpolation body refusal (claiming KSTR) and re-measure a non-fib kernel.
2. Multi-word trait-bound generic bodies, at least the `list[struct]` + `show`/`ord` cases.
3. Raise or split the 256-slot frame ceiling; report a slot-budget diagnostic.
4. Resolve the `ds test`/`main` composition and the package-script DS1014 contradiction; pick one model and make the tutorial and hints agree.

P2, daily ergonomics:

1. `?` diagnostics: suggest the annotated binding when the operand is fully contained; make union interpolation name the extraction workaround.
2. Tuple projections, nested tuple patterns, map literals/direct iteration, string-list `join` ergonomics, map entry API.
3. Path helpers, directory walk, rename, cwd, an `args` parser convention, source-level socket deadlines, TLS server configuration from source.
4. HTTP server and HTTP client request control; logging; CSV/TOML/YAML/regex as ordinary packages.
5. Match-binder warning for a bare identifier that looks like a near-miss case label.
6. REPL container rendering, `ds new` skeleton, package-root support for check/fmt/info, spanless-refusal cleanup, backtrace cap.

## 10. Reproduction notes

The probe trees are ephemeral but the key repros are small enough to retype. Commands assume `DS_BIN=/root/programs/DreamScript/target/release/ds`.

Early deinit and spawn capture:

```sh
$DS_BIN run /tmp/dsprobe-conc/d12.ds
# before / between 9 / DEINIT 9 / after 9
$DS_BIN run /tmp/dsprobe-conc/d14.ds
# 1 5 / 2 5 / DEINIT 5 / done  (parameter path behaves differently)
$DS_BIN run /tmp/dsprobe-conc/p9_move_capture2.ds
# child write -> io_err, file holds ''
```

Cross-file generic:

```sh
# shapes.ds: pub fn total[t](xs: list[t]) -> int { xs.len() }
# main.ds:  fn main() { println("${total([1, 2, 3])}") }
$DS_BIN run main.ds
# error[DS4030] internal lowering error ...
```

HTTPS port:

```sh
printf 'fn main() { const r = http_get("https://example.com/")\n if r is http_resp { println(r.status) } else { println("failed") } }\n' > /tmp/h.ds
$DS_BIN run /tmp/h.ds
# failed (invalid content type); with :443 it prints 200
```

Package/test modes:

```sh
# package with fn main and tests/a.ds
$DS_BIN test .
# DS2005: main is already defined
# package with a top-level println in main.ds
$DS_BIN run main.ds
# DS1014 top-level statements are legal only ... and the hint points back to ds run
```

Performance: `benchmarks/run.sh bench` and `startup.sh bench` for the committed table; tier-2 A/B requires `--tier2` and an exclusive machine lock: `flock -x /tmp/myflock.lock benchmarks/ab.sh` is the harness for two binaries, while the tier A/B in this review ran each kernel with and without the flag on one binary.

## 11. Threats to validity

- The machine is shared and the interpreter binaries are from two nearby commits: the committed kernel/startup snapshot is `0eacc2e3` (2026-12-09), while tier-2 and some probes ran on the rebuilt `55178009` (2026-12-11 tree). Startup and tier-1 paths are unlikely to have moved, but the two numbers are not the same build.
- Most network, concurrency, and package findings are lane observations with saved probe scripts; the reviewer re-verified the headline bugs but not every sub-claim.
- The C baselines are hand-written and intentionally mirror each kernel's operation sequence; containers and nursery are not representative upper bounds.
- The review did not run the full nextest workspace suite, fuzz campaigns, or cross-platform binaries; package/test and cross-platform claims are based on source reading plus Linux probes.
- Labels such as "no fairness" and "early deinit" are behavioral observations on tier 1. A fix may change the exact repro while the underlying class remains; re-check against the contract in `design-decisions.md` when landing.
