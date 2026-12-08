---
id: vm-dispatch-cache-audit
description: "The tier-1 dispatch banks' key discipline is pinned: cleared, stale, and foreign entries; the hook directory, worker-VM memo, and call-cache Arc retention"
status: in_progress
priority: 3
type: task
tags: [vm, correctness]
assignee: lane-dcache
created_at: 2026-12-04T08:13:00.736848636Z
updated_at: 2026-12-06T19:47:31.64346218Z
---
Landed 2026-12-04 (lane cacheaudit): the tier-1 dispatch banks audited against "correctness never depends on cache state" and pinned by a differential seam test in `crates/ds-vm/src/vm/site.rs` — one fixture per banked seam (CALL, the cached native shape, CALLT, CALLS, the CALLG dispatch site, the hosted reentry memo) answers its cold words, then again with every bank cleared, with every filled entry stamped from a previous generation and pointed at a rival body, and with a foreign-keyed entry planted in every slot. `KstrRows::row` and `ModuleRegistry::resolve`'s entry hint carry their own wrong-key/stale-generation pins. No wrong-answer path exists: each bank's key carries the whole resolution input (the caller address plus pc, or the callable word's bits plus owner plus arity), the stamp carries the registry install generation, and the KSTR pinned-row serve is paired with `release_pins` plus a row reclaim at every door.

Landed 2026-12-04 (lane cacheresidual), the residual items:
- `hook_sites_for` derives the version's module id from the pinned row's name instead of taking it as an argument, so no caller can hand the derived directory a disagreeing id. The clear-before-read ordering is pinned: an install that moves no uop version (a native table's replacement) leaves the key's pinned address standing, so `the_hook_directory_clears_before_its_first_post_install_read` reads only after a generation move, gets the fresh derivation (not the previous generation's `Arc`), and the next read is warm again.
- The fork pool's `WORKER_VM` memo re-keys inside `worker_vm(slot, drive, build)`: `the_worker_vm_memo_rekeys_when_the_drive_moves` pins that a standing drive answers the cached context and a moved drive rebuilds it, the per-drive snapshot reaching a context through the builder alone.
- The `call_cache` `Arc` retention is pinned by `a_filled_entry_retains_a_replaced_table_but_never_serves_it`: a filled entry keeps a replaced native table alive past the registry's own handle, the stamp check refuses the retained entry and refills against the current table (retention never becomes a served target), and the next install's sweep drops what is left. The bound-module arm rides the same entry stamp.

Residual, a rule for future banks rather than lane work: a same-key entry with a wrong target stays outside any cache's reach by construction, so a future bank whose resolution reads an input its key omits needs its own audit.
