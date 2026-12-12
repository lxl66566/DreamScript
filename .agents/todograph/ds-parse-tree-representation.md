---
id: ds-parse-tree-representation
description: The analyzer, lowering, and decode costs sit on the ds-parse owned tree; research the arena or Arc<str> representation and brief the ruling
status: done
priority: 2
type: decision
tags: [M1, perf, startup, decision]
assignee: lane-treerepr
created_at: 2026-12-08T22:20:41.501905837Z
updated_at: 2026-12-08T22:32:49.188193192Z
done_at: 2026-12-08T22:31:53.626978309Z
---

## Decision brief (2026-12-09, machine; lane-treerepr)

### Census

The owned tree family is one file (`crates/ds-parse/src/ast.rs`, 1322 lines, 45 node types). Exactly 11 `String` field declarations: `Ident.name` (the hot one — 4,741 instances in the ambient tree), `BindName.name`, `PlatformName.name`, `Type::Foreign.name`, `Pattern::RawStr.text`, `Expr::RawStr.text`, `StrPart::Text.text`, and `Literal::{Int,Float}.{text,suffix}` (the literal text/suffix fields dominate the 19,800-string count). All other string-bearing state downstream (ds-check def records, ds-dsi ServedTables, ds-lower plan's `functions`/`carried_defaults`, ds-vm) is its own `String` copied from the tree at conversion time, not tree fields. Holders: ds-stdlib decodes the ambient/std blobs once per process into `OnceLock<Vec<Arc<Ast>>>` (process-lifetime); ds-query memoizes `Arc<Ast>` per parse and `Analyzed.asts: Arc<[Arc<Ast>]>`; ds-lsp sessions hold `Arc<Ast>` per open file; ds-check consumes trees by borrow and copies names into its own tables; ds-lower clones plan-time bodies (the measured 1.8M) plus name strings; ds-comptime synthesizes items by cloning decls; ds-fmt borrows. Threading: `Ast: Send` is a hard requirement today — ds-parse's dedicated-stack worker hands `Result<Ast, Vec<Diagnostic>>` over an mpsc channel to the caller thread (`crates/ds-parse/src/worker.rs`); `Analyzed` is deliberately not `Send` (Rc decls/checked). Arc<str>/Box<str> keep Send+Sync; any borrowed/arena tree breaks the worker seam first. Blast radius of a field-type swap, compiler-counted at the ds-check boundary (`--keep-going` stops there): ds-parse 32 lib errors + 6 test, ds-check 188, ds-fmt 2 — 218 total, all E0308/E0658/E0277 one-liners (`as_str`→`&*`, `clone`→`to_string`, `==`→`&*==`). Downstream crates were skipped by the build; scaling by ds-check's measured ratio (421 `.name.` sites → 188 errors, 0.45) over their 476 sites estimates ds-lower ~70, ds-meta ~40, ds-lsp ~30, ds-cli/ds-dsi ~20 each, ds-comptime/ds-vm ~13 each — workspace total est. 420-470 single-line edits over ~50 files, zero schema or wire change.

### Candidates

| candidate | cold-run Ir (measured unless noted) | migration face | serde/blob impact |
|---|---|---|---|
| (a1) Box<str> fields | ~0: probe decode -0.05M/decode (-0.5%); memory -25% per field | est. 420-470 line edits | none: postcard str bytes identical, no artifact regen, drift gate green |
| (a2) Arc<str> + decode interning | probe decode -0.50M cold / -0.91M warm per decode (-5/-9% of the 9.9M decode+drop face); whole-run est. -0.7-1.2M incl. lowering clone face (lit., uncertainty: clone-face split unmeasured) | same 420-470 edits + a decode-session interner design + serde `rc` feature or manual impls | bytes identical; interning needs a hand-written field Deserialize (probe form exists in this lane's scratch) |
| (a3) Arc<str> naive (serde rc, no intern) | +0.49M/decode (+4.9%): worse — ArcInner re-allocates every occurrence | same | rc feature |
| (b) arena (session bumpalo) | est. -4 to -5.5M total (decode allocs -2.3M, body clone -1.5M, codec composition -2.0M parked, walk locality +0.5-1.0M speculative) (all lit.) | re-architecture: worker Send seam, LSP session lifetime/eviction, comptime synthesis target, lifetime/handle in every consumer signature across 15 crates | blob decode must be the parked flat codec; postcard dies; .dsi boundary stays String |
| (c) u32 string ids + table | est. -3.5 to -5M total (V3's win + remaining ~8k unique allocs -0.5M + clone ~0 + codec -2.0M) (lit.) | ~900 `.name.` read sites across 10 crates need interner-handle plumbing; cache/.dsi rebasing | blob becomes a string table (codec family); diagnostics/fmt need text resolution everywhere |

### Prototype numbers (decode-only probe, callgrind, exclusive flock, this host, baseline 9,924,728 Ir/decode incl. drop; process floor 370,491)

Variant swaps of the 11 fields, probe-local, reverted after: Box<str> 9,874,548 (-50k); Arc<str> naive 10,415,113 (+490k); Arc<str> interned 9,427,497 cold / 9,018,510 warm (-497k / -906k). Allocator attribution (callgrind annotate, per 10 decodes): _int_malloc 14.71M→9.66M, free family 16.55M→10.49M, memcpy flat, UTF-8 validation unchanged (postcard validates before the visitor sees the string — composing with the parked flat codec's one-validation-per-payload is where that 0.36M falls). Allocation traffic is ~31% of the probe's decode cost; serde machinery and the wire walk (~4.9M, of which the parked codec kills 2.03M) are the other big face. All three variants were measured identically (decode + drop, same binary shape); no whole-run measurement was taken because no variant clears a gate that would justify the full workspace fix.

### Recommended ruling (machine proposal)

Reject an immediate tree-representation change; park with explicit triggers. No cheap candidate clears the bar: Box<str> is measured ~zero on Ir; Arc<str>+interning measures -0.5M cold per decode (~1-1.7% of a cold run incl. clone-face estimate) at a 420-470-edit migration — real but 3-6x below the 3M immediate-implement bar, and it does not lift the serde/walk face. The only >=4M-class candidate is the arena, which is a cross-cutting re-architecture whose hard parts (worker-channel Send, session lifetimes, synthesis, 15-crate signatures) are semantics-bearing, not mechanical — and whose decode-side gains compose with the parked flat codec, so the two must be ruled together, not separately. Migration slices if the ruling ever reopens: (1) the parked codec lands with or before any tree change (it is the blob format every other candidate wants); (2) tree change lands crate-by-crate behind the existing `Ast` API, ds-parse first, then the four heavy consumers (ds-check, ds-lower, ds-meta, ds-lsp) in one sweep — the compiler-driven error count is the slice tracker; (3) blob artifacts do not regenerate for str-field swaps and do regenerate for arena/index forms. Triggers that reopen: the .dsi move-not-clone seam (est. 1.5-2M) getting its own format ruling (independent of the tree, already carded as the family's next real lever); an embedder/startup class where the remaining ~2.2M decode allocation floor plus 1.8M clone face justify the arena; or the codec spike landing, which changes the decode face's composition and makes the tree's allocation floor the dominant residual.

### Rejected

- Box<str> as a perf lever: measured -0.5% on the decode probe; only a memory-footprint play (-8B per string field, ~158KB per ambient tree), no gate clears.
- Naive Arc<str> (serde rc, no interning): measured +4.9% — strictly dominated.
- Interning u32 ids today: the interner plumbing across ~900 read sites in fmt/LSP/diagnostics (text resolution everywhere) exceeds every measured payoff; revisit only inside an arena ruling.
- Lazy anything at the tree level: the cold path reads the whole ambient tree (the ambient-lazy card already measured this); no laziness escapes.

### Immediate-implement subset

None. The task's flag (a single swap >=3M Ir and <500-line migration) is not met by any variant: Box<str> fails the Ir bar by ~60x; Arc<str>+interning fails both bars (~1-1.7M whole-run, 420-470 edits). No implementation lane is authorized by this brief.
Ruled (2026-12-09, the manager, machine-made): the brief's recommendation stands — no tree-representation change now. Box<str> buys footprint not Ir, naive Arc<str> regresses, Arc<str>+interning clears neither bar, the u32 interner's 900 read points buy risk over its 3.5-5M ceiling, and the arena's 4-5.5M ceiling arrives only through a cross-crate lifecycle rework that must be co-ruled with the parked flat codec (the decode face's composition changes under either). Reopen triggers as the brief records them: the .dsi move-not-clone ruling, a landed codec changing the decode face, or embedder/startup-class workloads making the allocation floor and clone face worth the arena.