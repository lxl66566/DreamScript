---
id: copyable-claim-spend-early-deinit
description: "An owned ~Copyable local deinits before later uses the checker still accepts: member-call staging, field reads and spawn captures spend the claim early"
status: done
priority: 0
type: task
tags: [M6, correctness, lowering]
assignee: lane-claim
created_at: 2026-12-10T19:51:37.384703364Z
updated_at: 2026-12-10T20:49:34.161080035Z
done_at: 2026-12-10T20:49:17.897978879Z
---
## Current state
Verified P0 findings #1/#2 in docs/reviews/2026-12-11-language-and-dx-review.md.

Repros (probe trees still on disk):
- /tmp/dsprobe-conc/d12.ds: member-call receiver staging spends the claim; output `before / between 9 / DEINIT 9 / after 9`. fr.ds: plain field read variant. d14.ds: same calls through a borrowed parameter deinit at function end (asymmetry clue).
- /tmp/dsprobe-conc/p9_move_capture2.ds, p9_capture_str.ds, caporder2.ds: spawn capture of an owned linear value deinits at the capture point; the child sees a closed handle (io_err on write).

Contract: deinit fires at the value's true last use; any later use must either keep the owner alive or refuse with a spanned check error.

Fix surface: ds-check claim walking, ds-lower staging (incl. CaptureStore), ds-vm fire order. Same class as the fixed box-borrowed-read-early-fire and capture-store-displaced-hook cards.

## Next slice
Landing needs e2e pins (file handle + string-carrying custom resource) asserting deinit order against output markers.
**Landed (2026-12-11, lane-claim, 0f6cbb40 over d7c953e1, branch lane/r12-claims):** the spawn-capture half. The capture site minted the captured value's hook fact onto the spawned child's closure object (`child_callable`), a transient the parent's staging flushes right after the `nursery_spawn` seam call — the object's death cascade fired the hook at the hand-off, before the child ever ran (the captured file handle closed first, the child's write answered io_err). Two seams moved: `child_callable` mints no fact for a `spawn_child` plan entry (the spend and the source-count decs stay — the claim dies in the parent and the counts migrate through the copy-in acquires), and the child's `bind_captures` registers the owning claim deferred beside the parameters' binds (the establishment band allocating past the whole entry area), so the hook fires at the child's own death paths — the frame exit, a cut's teardown doors, a consuming use's spend. The lambda path keeps the object's fact: its callable lives as long as the value does there.

Finding #1's member-call and field-read shapes trace contract-correct on the landing base: every claimed-local borrow use (member call receiver, field projection) keeps the claim armed and the fire lands at the frame exit — the review's mid-function output order comes from the exit drops running before the final statement's tail CALLT, with the value live at its last use (traced through `drop_word`/`emit_drop` backtraces on d12/fr/d14). No fix landed; no dead use exists. A latent seam recorded, unproven here: a `Callee::Bound`/`Foreign` borrow parameter's staged folded claim word gets no inc (`staged_native` early-returns on folded words) while the linked callee's frame still owns its produced count — a member call over a linked `~Copyable` receiver is the shape to probe if a count imbalance ever surfaces.

Pins: `conformance/claims_spawn_capture_hooks.ds` (the captured file handle writes through the child and the file holds the child's bytes; the string-carrying resource reads whole, the hook firing at the child's death before the join reports — both legs pinned in `crates/ds-cli/tests/conformance.rs`, single-thread and `--multithread-executor`, red at base) with the README row; `crates/ds-lower/tests/deinit_e2e.rs` gains the frame-end fire, the string-label fire, and the second-use-of-capture lowering refusal (`NotLinear`); `the_container_doors_fire_a_linked_deinit_once`'s two goldens re-baselined to the frame-end order the test's own comment already named. Suites: ds-lower 1075 green, ds-cli 973 green, ds-vm 846 green (pre-pins sweep), fmt and clippy (`-p ds-lower -p ds-cli --all-targets -D warnings`) clean.

Residual: a spawned child cancelled before its first dispatch never runs its entry ops, so the moved claim's band never sets and the hook never fires for it — the value's counts release at the child's drain while the close-style hook is skipped. The same band-discipline corner every fiber frame claim lives with (SET at registration); reopening only if a measured program demands a pre-dispatch fire.
