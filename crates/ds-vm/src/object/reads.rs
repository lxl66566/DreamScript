//! The store's read answers: the one-word-or-span enums the checked reads return.

use super::*;

/// One parked sender: the fiber and its staged payload span.
#[derive(Debug)]
pub(crate) struct ChanSender {
    /// The parked sending fiber.
    pub(crate) fiber: FiberId,
    /// The payload's whole word span staged at park time (each word's
    /// count stays the parked frame's).
    pub(crate) payload: Vec<Value>,
    /// The payload's hook fact when its type carries a deinit: minted at
    /// the send's staging, fired by the entry's loss doors (the cut
    /// sweep, the deadline wake, the channel's death).
    pub(crate) hook: Option<ChanHook>,
}

/// One popped channel element: the one-word element answers without
/// allocation, a wider element as its owned span.
#[derive(Debug, PartialEq)]
pub enum ChanPop {
    /// A one-word element.
    One(Value),
    /// A wider element's whole word span.
    Span(Vec<Value>),
}

/// One map read's answer: the one-word value answers as a plain word, a
/// wider value as its owned word span, so neither arm copies a span the
/// store never needed. The read moves no count (the map keeps every count
/// it owns); the checked-read native acquires the reader's one per `Ref`
/// word.
#[derive(Debug, PartialEq)]
pub enum MapHit {
    /// A one-word value.
    One(Value),
    /// A wider value's whole word span.
    Span(Vec<Value>),
}

/// One element read's answer: the one-word element answers as a plain
/// word, a wider element as its owned word span, so neither arm copies a
/// span the reader never needed. The arena and owning-container reads
/// share it: the answer outlives the store borrow, so a wider span is the
/// copy that lets the caller move its counts once the read is done.
#[derive(Debug, PartialEq)]
pub enum ElementSpan {
    /// A one-word element.
    One(Value),
    /// A wider element's whole word span.
    Span(Vec<Value>),
}

impl ElementSpan {
    /// The answer over a span still in its payload: the one-word case
    /// copies its word and allocates nothing.
    #[must_use]
    pub fn copied(words: &[Value]) -> Self {
        match words {
            [only] => Self::One(*only),
            wider => Self::Span(wider.to_vec()),
        }
    }

    /// The answer over a span already moved out of a payload: a one-word
    /// span folds into [`ElementSpan::One`], so every reader matches one
    /// shape.
    #[must_use]
    pub fn adopted(mut words: Vec<Value>) -> Self {
        if words.len() == 1 {
            Self::One(words.pop().expect("the one-word span holds its word"))
        } else {
            Self::Span(words)
        }
    }

    /// The answer's words: the one-word arm as a one-word slice.
    #[must_use]
    pub fn as_slice(&self) -> &[Value] {
        match self {
            Self::One(word) => std::slice::from_ref(word),
            Self::Span(words) => words,
        }
    }
}
