---
id: vm-dispatch-cache-audit
description: The tier-1 dispatch banks are pinned against cleared, stale, and foreign-keyed entries; the hook directory and worker-VM memo keep unpinned key discipline
status: open
priority: 3
type: task
tags: [vm, correctness]
created_at: 2026-12-04T08:13:00.736848636Z
updated_at: 2026-12-04T08:13:00.736848636Z
---
Landed 2026-12-04 (lane cacheaudit): the tier-1 dispatch banks audited against "correctness never depends on cache state" and pinned by a differential seam test in `crates/ds-vm/src/vm/site.rs` — one fixture per banked seam (CALL, the cached native shape, CALLT, CALLS, the CALLG dispatch site, the hosted reentry memo) answers its cold words, then again with every bank cleared, with every filled entry stamped from a previous generation and pointed at a rival body, and with a foreign-keyed entry planted in every slot. `KstrRows::row` and `ModuleRegistry::resolve`'s entry hint carry their own wrong-key/stale-generation pins. No wrong-answer path exists: each bank's key carries the whole resolution input (the caller address plus pc, or the callable word's bits plus owner plus arity), the stamp carries the registry install generation, and the KSTR pinned-row serve is paired with `release_pins` plus a row reclaim at every door.

Residuals:
- `hook_dirs` (the derived deinit directory, `Vm::hook_sites_for`) is cleared wholesale when the generation moves, and its key omits the `own_id` argument (derivable from the version name) — nothing pins that the clear precedes the first post-install read, so a future edit that reads the directory across an install leans on that ordering alone.
- The fork pool's `WORKER_VM` memo keys on the monotonic drive id, so a wrong key rebuilds the context rather than misrouting; no pin states that.
- A `call_cache` slot pins an `Arc` of a replaced native table or bound module until the next install's sweep: retention, never a wrong target.
- A same-key entry with a wrong target is outside any cache's reach by construction (the key is the resolution's whole input), so every future bank whose resolution reads an input its key omits needs its own audit.
