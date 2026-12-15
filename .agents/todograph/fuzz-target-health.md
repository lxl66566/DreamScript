---
id: fuzz-target-health
description: "Round r16 health sweep: all 15 fuzz targets build, per-target 120s classes, the ds-parse char-boundary double crash and the derive str drift fixed"
status: done
priority: 2
type: task
tags: [fuzz, health]
created_at: 2026-12-12T22:04:45.385464555Z
updated_at: 2026-12-13T21:59:54.747137856Z
done_at: 2026-12-13T21:59:54.747137856Z
---
## Current state

Health sweep 2026-12-13 (lane r16-fuzz), base a8a29caf, worktree lane/r16-fuzz: all 15 cargo-fuzz targets build clean (asan release, nightly, offline resolve against the copied fuzz/Cargo.lock), each run 120s of `-max_total_time` under `flock -s /tmp/myflock.lock`, artifacts under /tmp/r16fuzz/. Per-target class:

| target | class | note |
|---|---|---|
| fuzz_parse | green | corpus 34 seeds all load, cov 16820 |
| fuzz_fmt | red-with-crash | same ds-parse panic as fuzz_check, second witness, see findings |
| fuzz_run_diff | green after lane fix | drift: see findings; re-run green, mirror 4/4 |
| fuzz_pkg | green | corpus 2 seeds, cov 1762 |
| fuzz_check | red-with-crash | ds-parse char-boundary panic, needs ds-parse fix, see findings |
| fuzz_read_dsmod | green | corpus 49 seeds |
| fuzz_query_engine | green | 120s clean |
| fuzz_vm | green | corpus 33 seeds, cov 58863 |
| fuzz_check_gen | green | generator exercises the checked surface, cov 22744 |
| fuzz_code_words | green | 160k exec/s over the word decoder |
| fuzz_lower | green | corpus 8 seeds all load |
| fuzz_lsp_frame | green | corpus 5 seeds, sessions fold at EOF |
| fuzz_net_frame | green | red on the 2026-12-10 word1 note (net-API drift), healed at this tip; 42k exec/s clean |
| fuzz_dsi_prefix | green | header gates and stamped-payload decode clean |
| fuzz_parity | green | corpus 227/227 seeds through the whole pipeline (INITED cov 72600, no gap panic); the 120s mutation budget was consumed by the corpus load at this host's asan pace (~1 input/s), so the run stopped clean right after INITED |

## Findings

- fuzz_check and fuzz_fmt crash on the same ds-parse bug (not this lane's fix): fuzz_check input `23 23 ad 0a ad 0a`, fuzz_fmt input base64 `ciMiI9si3SIj2w==` (artifact paths below); `from_utf8_lossy` turns stray continuation bytes into 3-byte U+FFFDs and ds-parse's keyword scanner slices `line[i..]` at a byte-stepped `i`, panicking "start byte index N is not a char boundary" at crates/ds-parse/src/lib.rs:907 inside `match_without_arms`, reached from the checker pipeline through `pest_error` -> `head_without_body` (lib.rs:1065 -> 730) and from the fmt face identically. Artifacts /tmp/r16fuzz/artifacts/fuzz_check_crash-f4d658fa3a911e6d4ca373bdec93b8e908489047 and /tmp/r16fuzz/artifacts/fuzz_fmt_crash-ffdbf6ed8bf8319e36d0bfee5fb32806ef0a2d86, both reproduced deterministically with the standalone binaries. The fix is ds-parse's: walk char boundaries (or guard `is_char_boundary`) in the scanner.
- fuzz_run_diff red-with-drift, fixed in this lane's commit 5b72c676: the codec derive synthesis renders list-route element paths through the ambient's generic cast (`path_call(mint, "str", ...)` in ds-meta's derive/mint.rs `index_path`), and the generator's hermetic `ep_json_derive` episode declared every ambient name the synthesis uses except `str`, so the generated program refused with DS2004 `unknown name str` at the derive attribute and the "checks clean" assert fired. Fix: the episode declares `extern fn str[t] (v: t) -> string` beside its other externs; the old crash artifact replays clean, the 120s re-run is green, and the leg's nextest mirror (`cargo nextest run -p ds-lower --test fuzz_exec_gen`) passes 4/4.
- fuzz_net_frame and fuzz_parity, red at the 2026-12-10 word1 tip (net-API drift), are both green at a8a29caf — the drift healed on main without a fuzz-side change; no fuzz target carries a stale net API.
- Build warnings at this tip are pre-existing and benign: the ds-jit generated stencils' global-register notes and `Outcome::drawn` dead_code in the fuzz_check_gen bin (the field exists for the mirror's coverage assertions).

## Operational notes for the next sweep

- The first `cargo fuzz build` against the shared CARGO_HOME wedged holding cargo's global package-cache lock while other lanes' cargo queued behind it; a private CARGO_HOME (hardlink-copied registry) plus `CARGO_NET_OFFLINE=true` with the copied fuzz/Cargo.lock sidesteps both the lock and this host's stalls on bulk crates.io transfers.
- Corpus copies live under /tmp/r16fuzz/corpus/<target> so libfuzzer's new units never touch the repo's seeded corpora; the per-run logs under /tmp/r16fuzz/<target>.log keep each target's INITED coverage line as the seeds-still-exercise-the-face witness.
- fuzz_parity's 227-seed corpus load alone costs ~200s wall on the asan build at ~1 input/s; a sweep that wants mutation time past INITED needs `-max_total_time` to exceed the load phase or a release-tier smoke instead.

Machine-made (lane r16-fuzz agent sweep).

## 2026-12-13 — lane r16-parse: the char-boundary double crash fixed; fuzz_check green; a distinct fmt-idempotency drift surfaced

Fixed at base e75a164b, branch lane/r16-parse, commit 67f12e8c: both byte-walk refusal scanners compare bytes instead of slicing str — `last_keyword_outside_literals`'s keyword check and `fn_slot_head`'s head check (the lib.rs:907 and lib.rs:943 crash sites) — because the scans step bytes over lossy text whose stray continuation bytes had become 3-byte U+FFFDs. Both sweep artifacts replay clean (rc=0) against the fixed standalone asan binaries, and the fuzz_check 120s re-run is green (rc=0, cov 17512 / corp 2919 at the cap). Pinned three ways: in-crate scanner tests (`scanner_lossy_tests`), a parse-suite test (`lossy_bytes_refuse_without_internal_error` — the witnesses must never answer the DS1021 panic detail), and three seeds beside the parse corpus (fuzz/corpus/fuzz_parse/lossy_match_head.ds, lossy_raw_string.ds, lossy_fn_slot_head.ds); the ds-parse suite is 338/338 green with fmt and clippy -D warnings clean.

The fuzz_fmt 120s re-run is red on a NEW pre-existing crash, not the char-boundary class — the sweep never reached it because the old crash killed the target before mutation got there. Input `2f 2f 75 6f 6f 6f 6f 6e 8f 0d 0d` = `//uoooon<U+FFFD>\r\r` parses clean (a pure line comment; pest_error never runs) and trips the target's idempotency assert: the comment text emits verbatim through `ctx.push_verbatim` with its trailing `\r`s before the formatter's own `\n` (once: `//uoooon<U+FFFD>\r\r\n`), the re-parse's `nl` rule eats one `\r` as a CRLF pair, and every round strips one more `\r` (twice: `//uoooon<U+FFFD>\r\n`) — never a fixed point. Artifact moved to /tmp/r16fuzz/artifacts/fuzz_fmt_crash-c24368a979191deb425d8ae32f4b4f92744d715c. The fix belongs to ds-fmt and is not a two-liner: trim trailing `\r`s at line-comment emission AND untrack the verbatim range for the trimmed bytes (its own invariant says a tracked range must name source text present in the output — the demoted-doc path in push_tail_comment is the precedent). Lane r16-parse stopped at its scope boundary (crates/ds-parse + fuzz seeds + the parse suite) and hands this to the ds-fmt-owning round.

Machine-made (lane r16-parse).

## 2026-12-13 — lane r17-fmt: the line-comment carriage-return trim lands; fuzz_fmt green

Landed on branch lane/r17-fmt as `fix(ds-fmt): line comments trim their trailing carriage returns before verbatim tracking`: the three line-comment emission sites (`push_comment`, the plain path of `push_tail_comment`, `push_doc`) converge on `Ctx::push_comment_text`, which trims trailing `\r`s before writing and records no verbatim range for the trimmed bytes (a tracked range must name source text present in the output — the demoted-doc path is the precedent), and the demoted-doc path trims before its `[..2]`/`[3..]` slice so no `\r` stays in the output. The witness input `//uoooon<U+FFFD>\r\r` (the c24368a9 crash artifact) pins in the ds-fmt suite: the first format prints the trimmed shape `//uoooon<U+FFFD>\n` and the second is byte-equal. A corpus fixed-point test walks the whole conformance tree (111 .ds files, package members included) plus the ds-cli test fixtures (140 .ds files) at `ds fmt`'s own reading (a `ds.pkg` beside the file the library grammar, a bare file the script entry; the fixtures' parse-refusal `negative/` suite skips), every parseable file reaching the fixed point. The comment-budget probe normalizes a trailing `\r` run in `budget_text` beside the doc-demotion respelling, so a `\r`-carrying source comment no longer false-fires the budget gate. The 120s fuzz_fmt rerun (asan release, private CARGO_HOME with a hardlink-copied registry, offline, under flock -s) is green: 401963 runs at ~3320 exec/s, the witness replayed clean as the first corpus seed, no crash artifacts. The ds-fmt suite is 84/84, ds-cli's fmt target 9/9, clippy `-D warnings` clean over ds-fmt. Left for a later round: a pin that the trivia reaching `write_block_inline`/`write_inline_stmt` is block-comment-only (a line comment would swallow the closing brace, so one-line blocks carry no trimmable spans).

Machine-made (lane r17-fmt).
## 2026-12-14 — lane r18-smallpins: the one-line-block trivia pin landed; the card closes

The r17-fmt leftover closed on branch lane/r18-smallpins: `write_block_inline` and `write_inline_stmt` debug_assert the block-comment-only class (a line comment would swallow the closing brace, so one-line blocks carry no trimmable spans), the ds-fmt suite is green with no fixture firing the asserts and clippy -D warnings clean over ds-fmt; the same landing moves the ds-fmt corpus count pin 111 to 112, the move lane r18corpus2 missed when lists_refusal.ds landed. Nothing else remains on the card.

Machine-made (lane r18-smallpins).
