---
id: chan-handle-capture-single-use
description: chan over a ~Copyable element is single-use in one spawned child (capture moves the handle); a Copyable element round-trips - capture vs shared handle
status: open
priority: 2
type: task
tags: [M3, checker, affine]
created_at: 2026-12-02T20:58:06.293547713Z
updated_at: 2026-12-02T21:15:07.750676021Z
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
