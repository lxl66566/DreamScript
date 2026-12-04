---
id: stdlibaudit-residuals
description: "@std surface audit residuals: the timer race's missing world row, the duplicate file_size/fs_size spellings, the handle-key params, race_err outside any_err"
status: open
priority: 2
type: task
tags: [audit, stdlib]
assignee: lane-stdlibaudit
created_at: 2026-12-04T08:20:13.485548083Z
updated_at: 2026-12-04T11:24:31.43049095Z
---
Fresh audit of the stdlib surface as a library (lane stdlibaudit, 2026-12-04), the items this round did not land. The landed half: the clock face's missing `world` rows (`mono`, `sleep`) with the load-bearing pin, the ambient's duplicated `send_deadline` doc line, and the bodied file's prose trimmed of the members that moved to the ambient's tiers (the race pair's facts now sit on the ambient's race comment).

1. `timeout` is the same missing-row class the clock pair and `sleep` were: it carries no `world` row and no capability attribution, so a caller under `platform "std" provides <console>` passes both the effects row and the platform subset check although the race parks on the deadline wheel. Whether the timer race is a `time`-capability op (and so whether its row lands attributed) is a ruling; the landed rows cover `time`/`mono`/`sleep`/`utc_offset` alone.

2. Two public spellings answer one read: `file_size(path)` and `fs_size(path)` are the same `stat` byte count (`crates/ds-vm/src/fsys.rs`'s own doc on `fs_size_fn` says "the same read as the path face's `file_size`"), and the ambient documents both with one sentence. Retiring one is a spelling ruling (the path-round trio moved to @std as policy members, `file_size` predates it).

3. The four handle faces spell one concept — an opaque table key, never the OS identifier the ambient's comments deny — four ways: `file_handle.fd`, `proc_handle.id`, `net_handle.conn`, `net_listener.lid`, and the raw externs take `fd: int` / `pid: int` / `conn: int` / `lid: int` beside them. The words are public surface (named arguments, hover, `ds doc`), so a uniform spelling is a rename ruling rather than an edit.

4. `any_err` (the error box's payload set) omits `race_err`, so `box_err.of(e, msg)` cannot box the bounded race's failure while the box documents itself as the whole failure taxonomy's union and the open half of the set. Admitting `race_err` widens `any_err`'s union — a taxonomy ruling.

Read-only verdicts that need no card: every ambient extern resolves a callee (the `cancel`/`str`/`map_err`/`ok_or`/`unwrap_or`/`unwrap_or_else`/`panic` family are rule-routed, the rest name ds-abi rows), the documented error classes match the VM's `io_class`/net mapping on every fallible row checked (`file_exists`, `mkdir`, `remove`, `fs_size`, `open_write`'s read floor, the net argument guards' `*_other` floor), and the json/datetime/codec/error-box faces' refusals match the checker (the `json` number split, the typed readers' `parse_err`, `datetime`'s ISO weekday walk, `box_err.of`'s containment).

Display face (lane showaudit, 2026-12-04): the ambient's `extern fn str_fixed` doc still reads "0..=767 — the widest exact f64 fraction"; ds-vm's clamp now covers the real 1074-place window, so reseat both the sentence and the regenerated `reference.md` with the next ds-stdlib round. Two spellings stay open beside it: `impl show for string` is the raw text (no quotes/escapes, so a derived show's string part cannot be read back as a literal — card `showaudit-show-spelling`), and `list`/`map`/tuple/optional values have no show impl at all (card `showaudit-container-show`).
