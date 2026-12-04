---
id: replswap-identity-rename
description: The module swap keys a parked call site by the callee's name, so a dropped user fn row refuses the install and the session text dies with it
status: done
priority: 2
type: decision
tags: [vm, repl, decision]
created_at: 2026-12-04T10:43:30.504368252Z
updated_at: 2026-12-04T17:24:20.33235191Z
done_at: 2026-12-04T17:24:20.33235191Z
---
## Current state

The module swap's identity judge (`crates/ds-vm/src/vm/install.rs`, the `PoolRefMisroute` arm) scans every live version's `Call`/`Callt`/`Callg` sites, resolves each callee's FuncRef, and requires the incoming table to keep that function's name: at the same index, anywhere else in the table by name, or through the content-identity arm (`embeds_mint_ordinal` plus a unique content hash), which only the synthesized `{enclosing}$<ordinal>` names reach.

A name the REPL's parked frame ever called therefore never leaves the session module. Live repro (lane replresidual, `crates/ds-cli/src/repl.rs`): `fn twice(x: int) -> int { x * 2 }`, `const a = twice(21)`, `:drop a`, `:drop twice` answers `dropped twice` and the next submission's install refuses with `installing the session module failed: swapping module repl would misroute a direct call in repl keyed to its function index 172, which named twice`, after which the text names an absent declaration and every later submission fails its check until `:reset`.

Replacing the dead initializer's text does not lift it: the pinned version keeps its call site, so the incoming table has to hold the name however the new text spells it. Renaming the declaration in place meets the same missing name, and the same run shows the rescue the constructor kinds take: `struct res { id: int }`, `const r = res { id: 7 }`, `:drop r`, `:drop res` answers `dropped res`, the next install passes, and `res` is an unknown name afterwards (the renamed constructor's synthesized `$<ordinal>` name re-keys by content identity).

The session's replacement today: `crates/ds-cli/src/repl.rs` refuses a `fn` drop whose only remaining spelling is dead text, naming this constraint in prose instead of letting the next round break (`a_dropped_functions_row_keeps_the_session_answerable`). The layout half is not the blocker: slot words bump-allocate in source order, so the dead line can only be re-spelled, never removed, and that is pinned there.

## Why it is not a landable fix in the audit round

It is a swap-identity ruling, not a REPL one: the arm decides what a module swap may translate, and every wide-frame host inherits it. The REPL only makes the cost visible, because it pins one version per parked frame for a whole session.

## Options

1. Extend the content-identity arm to user-named rows: a name the incoming table no longer holds translates when exactly one incoming function hashes equal to the pinned one (zero or several matches still refuse). The REPL's dead initializer would keep dispatching into the byte-identical relocated body and `:drop <fn>` would work.
2. Keep the refusal, with the REPL's up-front prose owning it (landed this round).
3. A `:drop` that rebuilds the frame (teardown plus a fresh VM): loses every live binding, so it is not a `:drop` semantic.

## Pin

Whichever lands, pin the case in `crates/ds-vm/tests/hot_swap_recheck.rs` beside the `$`-ordinal content rescue already there: a named fn called by a live version then dropped, and a second named fn whose body hashes equal to an unrelated one (the both-match refusal).

Ruled (2026-12-05, the author in person): keep the refusal — option 2, permanent. A live frame referencing a deleted function should refuse the swap; a content-identity rescue for vanished names would dispatch into a relocated body and hide the deletion. The REPL is a second-class surface (AGENTS.md carries the standing constraint now): rulings weigh the CLI compile/interpret path first, :reset stays the answer, and the landed prose owns the constraint. Reopen only if a first-class hot-reload round (ds dev) demands name-independent identity, which the landed discipline — a dropped function refuses, only reorder-with-identical-content installs — already answers.