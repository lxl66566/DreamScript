---
id: a3-fmt-materializes-script-main
description: "ds fmt materializes the script entry's folded main as a written fn main: script ? refuses DS2008 after fmt, DS1014 verdicts flip, halt trace lost"
status: done
priority: 1
type: task
tags: [fmt, audit-a3]
created_at: 2026-12-02T21:17:38.720662326Z
updated_at: 2026-12-02T21:50:20.615439946Z
done_at: 2026-12-02T21:50:20.615439946Z
---
Current state (main tip 1c29f61c, audit lane a3, 2026-12-03). `ds fmt` materializes the script entry's parse-folded `main` as a written `fn main() { ... }` for any unseparated script file, and the written spelling changes what `ds check` and `ds run` do: the synthesized entry carries an implicit failure-union return and the script statement rules, a written `fn main` carries neither.

Repro (all minimal, verified through the built binary):
- Script `write_file("a3probe.cfg", "k")` / `const t = read_file("a3probe.cfg")?` / `println(t)` runs clean rc 0; after fmt it is `fn main() { ... }` and `ds check` refuses DS2008 "`?` needs an enclosing return union" (3 probes).
- crates/ds-cli/tests/fixtures/negative/ds1014_top_level_statement.ds (a refused top-level-statement fixture) becomes a runnable program after fmt: `ds run` exits 42, `ds check` 1 to 0.
- file_time_face.ds and fsys_dirs_face.ds: `ds check` 1 to 0 after fmt; file_move_refusal.ds flips its refusal class DS1014 to DS3001; script_tail_io_fail.ds loses the "error trace (innermost first)" stderr line on the halt path.
- Corpus sweep (344 files, fmt then run/check): 8 files change behavior; all share this root.

The lib.rs doc presents the fold ("only an unseparated entry folds to the written `fn main`") as canonical form, but canonicalization here is not meaning-preserving. The `##`-separated script shape already renders statements at top level (lib.rs script_parts); the unseparated entry should keep that shape too. Also rides the LSP formatting paths.

Cause: crates/ds-fmt/src/decl.rs:108 `write_top_local` renders any top-level const-lambda binding as `fn name(params) -> ret { ... }`, and crates/ds-fmt/src/lib.rs routes unseparated entries through `block_parts` where the fold's synthesized `main` item (identified by `is_folded_main`, empty spans) renders through that path; only `script_parts` skips it, and its gate requires a `##` separator.

Next slice: extend the script-shape gate to every folded entry (render the folded statements at top level whenever `is_folded_main` is present, separator or not), or special-case the fold in the item renderer; pin with a `ds fmt --check`-then-`ds check` parity probe over the script fixtures.
Landed (lane/fmt-script-main, 42a103ca): fmt never folds the script entry into a written `fn main` — the fold's implicit failure-union return and script statement rules have no written carrier, so the script shape renders whenever the synthesized main exists, separator or not (the `##` gate and script_has_separator are gone; separators recover at assembly); format_item answers the fold's region verbatim (its span interleaves real declarations, so no isolated rendering is safe) and write_top_local debug-asserts the fold never reaches the fn renderer. Pins red-at-base via stash then green: tests/script_main.rs (shape over the audit's flipping spellings, no written main, statement-count survival, idempotence, on-type no-op) and corpus.rs script_entry_files_round_trip rewritten to the script shape. Corpus gate: 344 files fmt-then-check/run, 109 reformatted, zero check/run/stdout/verdict flips, the 76 stderr re-renders re-verified semantically (DS-code sequence + halt-trace marker identical). ds-fmt 66/66, ds-lsp 116/116, build_identity_watch 3/3, clippy -D warnings clean.
