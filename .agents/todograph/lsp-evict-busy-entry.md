---
id: lsp-evict-busy-entry
description: A close whose eviction finds the document lock busy leaves the state entry in the table with nothing retrying the drop
status: done
priority: 3
type: task
assignee: "yes"
created_at: 2026-12-04T07:50:47.015233415Z
updated_at: 2026-12-04T08:56:31.133905848Z
done_at: 2026-12-04T08:56:31.133905848Z
---
`Backend::evict` refuses to drop a document whose change or publish lock is busy and nothing retries the drop, so a `didClose` racing a `didChange` leaves the entry in the table for the session lifetime. With the open/close republish walking that table, a closed document keeps riding every later fanout (its content is empty, so the publish is harmless) and the table stops being the open document set.

Direction: retry the eviction from a spawned task once the window passes, or track the open set beside the state table and let an evict only drop the state.

Cost: one retry task per busy eviction; the entry itself is small.

## Landed (2026-12-04, lane lspevict)

The eviction never refuses: `Backend::evict` drops the row under the table mutex alone. An in-flight change or publish section holds an `Arc` clone that outlives the map's row, and the close's own publish already bumped the gate past every scheduled timer, so nothing retried the drop and nothing needs to. `did_close` takes the document's change lock across its clear and eviction, so an in-flight edit applies before the content empties and an edit queued behind the close re-checks the table and lands nothing (`did_change` returns when the URI has no row, before and behind the lock). Open and close stamp themselves before their worker commands go out (the worker's FIFO applies them in the same order) and an eviction retires a row only while no later open claimed it, which closes both interleavings: a close stamped later evicts the open's row, a close stamped earlier cannot drop a reopen's.

Pins in `crates/ds-lsp/src/server.rs`, all deterministic: a held change section does not keep the entry (the close parks on the lock, the release drops it after one yield), an open hand-polled to its pending reply and then closed leaves no row, both `join!` orders of an open and a close end with the later notification's answer, and a change behind the close (sequential, and queued behind the held lock) leaves a later document's same name alone.

Red-checked: registering after the reply leaves the raced open's row (`left: 1`), and the former `try_lock` refusal fails both the close pin and the closed-document pin (the close itself holds the change lock at eviction time).
