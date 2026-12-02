---
id: guarded-strip-width-drift
description: "The guarded channel mint's stamp strip popped one word too few since the multi-guard generalization, delivering every guarded element one word too wide; the strip now pops the band's full count + 3"
status: done
priority: 2
type: task
tags: [M3, correctness, vm, hooks]
assignee: fix-vm
created_at: 2026-12-03T00:00:00.000000Z
updated_at: 2026-12-03T00:00:00.000000Z
done_at: 2026-12-03T00:00:00.000000Z
---
Repro on main 3bc4cca8 (re-confirmed by reverting the fixed pop on the fixed tree): a hand-staged guarded send of a two-word member value left a three-word post-strip payload, so `chan_recv` answered a `Total` one wider than the value's span — a recv into an overlay area sized exactly to the value span refused with `RetSpanTooWide { span: 3, caller_area: 2 }`, and a recv into a one-word-wider area silently wrote the leftover band member word past the answer span (the sentinel fold read 4107 against 4199). The nested two-guard shape left six staged words where five belong, the same one-word drift per element.

Diagnosis: a strip-width drift, not an encoding change. The guarded arm of `chan_hook_stamp` popped `count + 2` words while the staged stamp occupies `count + 3` (the band's `count` packed member words plus the window word, the deinit index, and the guarded tag) — the single-guard code it replaced popped 4, which is `count + 3` at `count = 1`, so the multi-guard generalization lost exactly one word. Cross-checks: the lower side's `hook_stamp_words` answers `guards.len() + 3`, the flat arm pops 2 for its 2-word stamp, and the cell-path twin `strip_hook_stamp` pops `count + 3`. The e2e never saw it because the lowered call sites stage scratch words after the answer span, and the loss doors' width gate (`fire.words.len() != fire.hook.width`) cannot catch the class — both sides read the same post-strip length, so a strip that pops too few keeps them consistent.

Fix: `crates/ds-vm/src/vm/chan.rs`, the guarded arm of `chan_hook_stamp` pops `count + 3` words.

Pins: `crates/ds-vm/tests/chan.rs` — `a_guarded_send_strips_its_stamp_to_the_value_span` (the word past the answer span keeps its own content through a recv into a wider overlay area), `a_guarded_send_receives_into_a_tight_frame` (a recv into an overlay area sized exactly to the value span delivers clean; a one-word-too-wide element refused here before the fix), `a_nested_guard_band_strips_every_members_word` (the two-member band strips whole). All three fail on the pre-fix pop. The ds-lower `chan_e2e` suite (21 tests, the guarded-send delivery and fire shapes) stays green.

Residual: the stamp encoding has three independent readers on the VM side (the channel mint's control-word read, the cell's `strip_hook_stamp`, the capture enumeration) beside the lower-side staging — a stamp-shape change audits all of them, and no width gate can replace that audit because every width the gates compare derives from the same strip.
