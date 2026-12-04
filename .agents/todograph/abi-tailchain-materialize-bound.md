---
id: abi-tailchain-materialize-bound
description: TailChain::materialize's records-vs-counter bound is a debug_assert only; the documented renderer subtraction underflows in release
status: open
priority: 3
type: decision
tags: [abi, correctness]
created_at: 2026-12-04T08:03:05.944196395Z
updated_at: 2026-12-04T08:03:05.944196395Z
---
## Current state

`ds_abi::TailChain::materialize` documents its input as one record per elision and its consumer's arithmetic as `elided - records.len()` additional unnamed frames, but the bound `records.len() <= elided` is a `debug_assert!` only (crates/ds-abi/src/meta.rs). A release build replays every record past the counter, and the documented subtraction underflows at the renderer; a debug build panics.

## Why it is not a landable fix in the audit round

Both candidate semantics are defensible and the API has no consumer yet: the per-fiber side chain is the only natural producer, so an over-input either cannot happen (the caller bug story) or must be pinned to one end (which records belong to this frame). Choosing wrong bakes a contract into a public ABI item the debugger front-end will consume.

## Options

1. Truncate to the oldest `elided` records: matches "oldest first", but a fiber-wide side chain's surplus sits at the tail, so this replays the wrong frames.
2. Truncate to the newest `elided` records (`records[records.len() - elided..]`): the surplus is the frame's older history — the shape a fiber-wide chain has.
3. Refuse: answer an empty iterator (or `None`) when `records.len() > elided`, leaving the caller to fall back to the count alone.
4. Keep the debug assert and document the caller's obligation, with a release-mode renderer guard instead.

## Pin

Whichever lands, pin the over-input case in `crates/ds-abi/src/meta.rs` tests (today no test feeds one) and state the chosen side in `materialize`'s doc.
