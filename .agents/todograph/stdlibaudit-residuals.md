---
id: stdlibaudit-residuals
description: "@std surface audit residuals: the duplicate file_size/fs_size spellings and the handle-key params"
status: open
priority: 2
type: task
tags: [audit, stdlib]
assignee: lane-stdlibaudit
created_at: 2026-12-04T08:20:13.485548083Z
updated_at: 2026-12-04T16:29:10Z
---
Fresh audit of the stdlib surface as a library (lane stdlibaudit, 2026-12-04), the items this round did not land. The landed half: the clock face's missing `world` rows (`mono`, `sleep`) with the load-bearing pin, the ambient's duplicated `send_deadline` doc line, and the bodied file's prose trimmed of the members that moved to the ambient's tiers (the race pair's facts now sit on the ambient's race comment).

1. Landed 2026-12-04 (lane stdtimeout): `timeout` carries the `world` row and the `time` attribution its clock siblings carry, so a `platform "std" provides <console>` caller refuses at the subset check instead of licensing a race that parks on the deadline wheel. Pinned in `crates/ds-stdlib/src/lib.rs`: the row/attribution loop over the `time` face includes the race, the caller's computed row and capability bit are asserted beside the clock pair's, and `the_timer_race_needs_the_time_capability` runs the platform subset check over the ambient's own tables — the fixture spells the signature by hand (a platform declaration beside the ambient's is the duplicate refusal) and refuses under `<console>` naming `time` while `<time>` licenses. The ambient's race comment names the capability, the rows' and attribution's doc runs list the race, and the ambient blob, both `.dsi` tables, the bundle identity, the bundle blob, and both dsmods are regenerated (`ds doc` re-dumped with `reference.md` unchanged: the race's public doc text stands).

2. Two public spellings answer one read: `file_size(path)` and `fs_size(path)` are the same `stat` byte count (`crates/ds-vm/src/fsys.rs`'s own doc on `fs_size_fn` says "the same read as the path face's `file_size`"), and the ambient documents both with one sentence. Retiring one is a spelling ruling (the path-round trio moved to @std as policy members, `file_size` predates it).

3. The four handle faces spell one concept — an opaque table key, never the OS identifier the ambient's comments deny — four ways: `file_handle.fd`, `proc_handle.id`, `net_handle.conn`, `net_listener.lid`, and the raw externs take `fd: int` / `pid: int` / `conn: int` / `lid: int` beside them. The words are public surface (named arguments, hover, `ds doc`), so a uniform spelling is a rename ruling rather than an edit.

4. Landed 2026-12-04 (lane anyerr): `any_err` admits `race_err` — the payload set is `io_err | net_err | parse_err | utf8_err | race_err`, so `box_err.of(e, msg)` boxes the bounded race's failure while the box stays the whole failure taxonomy's union. The union-widening ruling stands: the set is the taxonomy's membership, and the race's expiry is an application failure like the classed members. Pinned end to end in `crates/ds-cli/tests/error_box_e2e.rs` (`the_box_takes_the_bounded_races_failure`): a past deadline's `race_err` enters through `map_err`, `?` routes the box out to the boundary's return union, the payload extracts through the field read and the member arms, and an `any_err` annotation admits the member. The box's own comment, the tutorial's exact enumeration, the status row's containment note, and the design record's payload-set run follow; the ambient, bundle, and dsmod artifacts plus `reference.md` are regenerated.

Read-only verdicts that need no card: every ambient extern resolves a callee (the `cancel`/`str`/`map_err`/`ok_or`/`unwrap_or`/`unwrap_or_else`/`panic` family are rule-routed, the rest name ds-abi rows), the documented error classes match the VM's `io_class`/net mapping on every fallible row checked (`file_exists`, `mkdir`, `remove`, `fs_size`, `open_write`'s read floor, the net argument guards' `*_other` floor), and the json/datetime/codec/error-box faces' refusals match the checker (the `json` number split, the typed readers' `parse_err`, `datetime`'s ISO weekday walk, `box_err.of`'s containment).

Display face (lane showaudit, 2026-12-04): the ambient's `extern fn str_fixed` doc still reads "0..=767 — the widest exact f64 fraction"; ds-vm's clamp now covers the real 1074-place window, so reseat both the sentence and the regenerated `reference.md` with the next ds-stdlib round. Two spellings stay open beside it: `impl show for string` is the raw text (no quotes/escapes, so a derived show's string part cannot be read back as a literal — card `showaudit-show-spelling`), and `list`/`map`/tuple/optional values have no show impl at all (card `showaudit-container-show`).
