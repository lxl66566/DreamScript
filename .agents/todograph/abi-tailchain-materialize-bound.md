---
id: abi-tailchain-materialize-bound
description: TailChain::materialize's records-vs-counter bound is a debug_assert only; the documented renderer subtraction underflows in release
status: done
priority: 3
type: decision
tags: [abi, correctness]
created_at: 2026-12-04T08:03:05.944196395Z
updated_at: 2026-12-05T14:20:00.000000000Z
done_at: 2026-12-05T14:20:00.000000000Z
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

## Landed (2026-12-05, lane r2-tailchain)

Option 3, refuse the whole input: `TailChain::materialize` answers no frames when `records.len() > elided`, so the caller's remainder (`elided` minus the frames materialize answered) never goes negative and the count alone stays usable. The counter is the only sound fact an over-input leaves: truncating to either end would pick which elided frames a surplus belongs to, and no producer pins that shape yet (the per-fiber side chain the crate doc names is the only natural one and it does not exist).

The refusal is the release contract; the `debug_assert!` stays as the caller-contract tripwire and now carries a message, so a debug build panics on over-input before answering anything. Caller survey: `materialize` has no caller outside `meta.rs`'s tests, and no renderer performs the subtraction today (ds-cli's backtrace prints `frame.elided` directly, ds-vm only moves the counter), so nothing rode beside the change.

Pins in `crates/ds-abi/src/meta.rs` tests: `materialize_refuses_more_records_than_the_counter_names` (release profile only: over-input answers zero frames and `elided.checked_sub(named)` answers the counter), `materialize_traps_on_more_records_than_the_counter_names` (debug profile only: the same input trips the assert), `materialize_names_every_record_at_the_exact_boundary` (`records.len() == elided`, every record named, no remainder), and the existing replay pin now spells the under-input remainder as a plain `elided - named` subtraction.
