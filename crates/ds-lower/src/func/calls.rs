//! The call-staging vocabulary: the argument-staging guards, list/map
//! construction, embedded comptime answers, the one staging walk over every
//! callee class (`call_impl`), the trait-dispatch evidence chains, the
//! fallible native results, and the `ok`/`err` result arms.

use super::*;

mod ctor;
mod evidence;
mod indirect;
mod marshal;
mod result;
mod stage;

/// A bodiless ambient collection member's native routing: the extern
/// def the call lowers through, and whether the member re-answers the
/// receiver after the native's in-place mutation (`push`/`set`).
/// One call site's evidence-staging descriptors: the entered
/// instance, the inherent impl's site, the lensed receiver the chain
/// start substitutes, and the written receiver the slot path keys by.
#[derive(Clone, Copy)]
pub(in crate::func) struct EvidenceSite {
    entered: Option<InstanceId>,
    inherent_site: Option<Span>,
    recv: Option<Ty>,
    written_recv: Option<Ty>,
}

#[derive(Clone, Copy)]
pub(in crate::func) struct NativeMember {
    def: DefId,
    window: bool,
    /// The native takes the receiver at its second parameter: the
    /// member route stages the first written argument ahead of the
    /// receiver (cons — the element stages first, the list `Ref`
    /// trailing it).
    element_first: bool,
}

/// How a classed fallible call constructs its success value at the ok
/// arm: the shape the union's own success member(s) dictate.
pub(in crate::func) enum SuccessShape {
    /// One member carrying its payload fields: TagNew the member and
    /// copy each payload word off the span's flat payload words (one
    /// field's single word for the statically-payloaded natives, the
    /// member's whole span for the result-type-keyed ones).
    Payload {
        /// The success member's atom.
        atom: TypeId,
        /// The member's payload fields, in declaration order.
        fields: Vec<MemberField>,
    },
    /// One bare member (a unit value over the native's inert unit word,
    /// or a bare tag): TagNew it, the span's word 1 inert.
    Bare {
        /// The success member's atom.
        atom: TypeId,
    },
    /// A tag-only union answer: the native's answer word is already the
    /// union's own value (its tag names the member), adopted whole off
    /// the span's word 1 with no re-span.
    Adopt,
}
