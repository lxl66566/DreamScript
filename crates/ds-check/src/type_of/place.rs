//! Places: field access, index reads, the assignment sugar's place chains
//! and their projection steps, and the `mut` window gates a place root shares
//! with a `mut` member call's receiver.

mod assign;
mod field;
mod gate;
mod index;
mod join;
mod propagate;

pub(super) use field::FieldLookup;
