//! The ds-fmt corpus gates ride the ds-cli gate, included by path so this
//! mirror and the ds-fmt suite stay the same bytes: the conformance and
//! fixture count pins, the fixed-point walker, and the round-trip gates
//! run wherever the conformance corpus is gated, so a corpus landing that
//! forgets to move a pin cannot slip past the suite that landing runs.
//! The count pins already derive the live numbers from directory walks —
//! the literals are asserted against the listings inside the included
//! file, and this target adds no second copy of them.

#[path = "../../ds-fmt/tests/corpus.rs"]
mod corpus_gates;
