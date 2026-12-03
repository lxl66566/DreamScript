---
id: chan-handle-capture-single-use
description: chan over a ~Copyable element is single-use in one spawned child (capture moves the handle); a Copyable element round-trips - capture vs shared handle
status: done
priority: 2
type: task
tags: [M3, checker, affine]
done_at: 2026-12-03T07:53:55.719217Z
created_at: 2026-12-02T20:58:06.293547713Z
updated_at: 2026-12-03T07:53:55.719217Z
---
Surfaced by the chan-send-staging-inconsistency lane (its DS3001 finding, pins at lane/chan-send): a captured channel over a non-copyable element is single-use inside one spawned child, while a channel over a copyable element round-trips freely in the same shape.

Probe spellings (verified through `ds run` at 8e112d9a):

```
struct res: ~Copyable { id: int  deinit { println("res ${self.id} gone") } }
enum gu { picked(res), empty }

// single-use: refuses the second use at the check (DS3001, one diagnostic,
// moved-here at the send, used-again at the recv)
const ch = chan[gu](1)
const joined = nursery {
  spawn {
    ch.send(gu::picked(res { id: 9 }))
    const v = ch.recv()   // DS3001: `ch` moved by the capture
    0
  }
}

// free round-trip: chan[gu] declared INSIDE the child, or chan[int] captured
const ch2 = chan[int](2)
nursery { spawn { ch2.send(1); const v = ch2.recv(); 0 } }   // runs clean
```

Mechanism. The Apply arm of the copyability walk (`crates/ds-check/src/linearity/copyable.rs`, `atom_copyable`) classifies a generic application copyable only when the constructor and every type argument copy — a container of linear values is linear. `chan[gu]` over a `~Copyable` element is therefore a non-copyable type, and the affine capture rule (`crates/ds-check/src/linearity/walk.rs`, `read`'s `captured` plus the capture sink) moves an owned non-copyable binding at its capture by a lambda or spawn body: the first in-child use kills the binding, any second in-child use is use-after-move (DS3001). The classification is the uniform Apply rule, not a handle fact: the handle is one Ref word whose object outlives the binding, the payload lives behind the heap object (never in the handle's words), and the ambient's own contract says the word copies into a spawned child's captures exactly a list word's — yet `list[res]` is linear by the same rule, so the handle rides its element's linearity.

Why it bites. The sanctioned shared-state carrier cannot send and recv inside one child over a `~Copyable` payload class (the deinit-carrying payloads the channel's hook-fact round exists for); the spellings that dodge it (declare the channel in-child, or split sender/receiver children) restructure programs that read naturally.

Next slice: decide whether the owned non-copyable capture should move at capture (today) or borrow. Options, each honest: (a) status quo — the discipline stands, programs spell around it; (b) the checker's capture keeps the move but models in-body uses as borrows of the captured word (a precision fix: the lowerer already reads the capture slot per use, two in-body borrows are sound at runtime, no design change); (c) exempt shared-handle words from the Apply rule (a `chan[t]` handle copies whatever `t` carries) — a language-surface ruling keyed on the reserved declaration, touching the Apply arm and the capture discipline together. Related: chan-send-staging-inconsistency (done — the DS3001 finding and its pins are this card's evidence base); the Apply rule is shared with `list[res]`, `box[res]` captures, so any (c) ruling must say which applications are handles and which are value containers.

Verified 2026-12-03 (lane-vc, tip 9d034df6): the observation reproduces exactly - the captured chan[gu] send-then-recv child answers DS3001 ("value `ch` is no longer usable" ... moved at the send, used again at the recv, "`ch` is `~Copyable` and was consumed") and the captured chan[int] child round-trips clean (send, recv, print). The cited mechanism is live: the Apply arm in crates/ds-check/src/linearity/copyable.rs (`atom_copyable` over the constructor and every type argument) and the capture-move rule in crates/ds-check/src/linearity/walk.rs (`info.owned && !info.copyable && (consuming || captured)`). Premise holds; the three Next-slice options stay the open ruling.

Landed (2026-12-03, lane/chan-copy): option (c), scoped to the reserved `chan` declaration. A `chan[t]` handle is the item-170 collection ruling's shared object — one `Ref` word naming a heap object the fibers share, the payload behind that object and never in the handle's words — so the handle word copies whatever `t` carries and the copyability walk's uniform Apply rule (a container of linear values is linear) does not apply to it. The class boundary is explicit in the ruling text: `list[t]`, `map[k, v]`, `box[t]` and `arena[t]` are value containers, never handles, and stay linear over a linear element. Exemption site: `crates/ds-check/src/linearity/copyable.rs`, the `atom_copyable` Apply arm, keyed on the resolved application head against the label's ambient declaration (`ambient_handle` → `decls.universe.atom_by_name("chan")`, the first-holder rule the crate already resolves ambient containers through): an application head, never a spelling or a shape. No new trait, no new keyword, no runtime check.

Probes (`ds run`, private `DS_CACHE`, 2026-12-03):

- captured `chan[gu]` send-then-recv in one child over the deinit-carrying union (payload staged through an annotated binding): DS3001 at the check before, runs after (`got 9` / `res 9 gone` / `joined 1`). The card's literal spelling `ch.send(gu::picked(res { id: 9 }))` passes the check and the lowering since the payload-staging round: the checker types the case construction as its case atom, and the send's element slot now widens it into the channel's payload union and re-derives the claim from the widened span (the guarded member band), so the inline spelling fires its hook once exactly like the annotated binding.
- captured `chan[int]`: clean before and after.
- captured `list[res]`, `box[res]`, `arena[res]`, `map[int, res]`: DS3001 refused before and after (the value containers keep the container rule).
- `chan[gu]` declared inside the child: clean before and after.

Pins: `crates/ds-lower/tests/chan_e2e.rs`'s `a_captured_channels_second_use_refuses_at_the_check` repinned to `a_captured_channels_send_then_recv_runs_inside_one_child` (clean check, clean lower, delivered payload's hook fires once, heap drains); `crates/ds-check/tests/linearity.rs` gains `a_channel_handle_copies_whatever_payload_it_carries` (captured `chan[handle]` clean and move-free beside the captured `list[handle]` DS3001); `a_captured_channels_send_refuses_at_the_payload_seam` retired with the payload-staging round, its spelling now an acceptance (`a_captured_channel_sends_a_member_payload`), and `a_captured_channel_delivers_an_annotated_payload` stays green unchanged.

The checked-in dsmods re-key on the ds-check source fold: verified the module payload past the 16-byte identity header stays byte-identical for both `ambient.dsmod` and `std.dsmod`, header-only drift, not reseated — the merge reseats both generators.
