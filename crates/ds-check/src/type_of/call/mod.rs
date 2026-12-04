//! Call checking: the `Call` form's per-kind routing, the package-definition
//! call with its generic instantiation and named/default argument slots, the
//! generic-clause solver both call spellings share, the routed answers a lambda
//! argument settles, the hole predicates, and the argument staging into
//! signature slots.

mod case;
mod clause;
mod def;
mod fiber;
mod holes;
mod route;
mod routed;
mod select;
mod slots;
mod window;
