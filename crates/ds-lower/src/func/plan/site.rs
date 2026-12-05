//! The site facts: the staged evidence word source, a solved dispatch answer, and the mint records
//! and plan answers a lowering site reads.

use super::*;

/// One staged evidence word's source: an evidence-chain object's
/// table index (the entering site's substitution is concrete), or a
/// frame slot read (a nested site inside a generic body whose
/// substitution is that frame's own — the word rides the frame's
/// evidence area).
#[derive(Clone, Copy)]
pub(in crate::func) enum EvidenceSrc {
    /// The evidence-chain object's index in the module's chain table.
    Const(u32),
    /// This frame's evidence-area word (a `Mov` into the overlay).
    Slot(u8),
    /// The dead sentinel: a demand the entering branch's head never
    /// mentions, staged as a word naming no chain object (the nested
    /// dispatch that reads it can only run under a narrowing that branch
    /// cannot satisfy).
    Dead,
}

/// A solved trait-method call site's dispatch.
pub(crate) enum TraitDispatch {
    /// The impl body the checker's solved instance names: the body's
    /// function-table index plus the checker-recorded call (the declared
    /// instance id rides as the final staged word, the per-bound evidence
    /// words the body's runtime pairs demand stage ahead of it).
    Static { index: u32, call: TraitCall },
    /// The linked body the checker's solved instance names: the
    /// body lives in a linked package's module, so the FuncRef
    /// addresses the dep position and the linked module's own table —
    /// the same transfer a linked free fn's call takes, with the solved
    /// instance id riding as the final staged word exactly like the
    /// local body's (a linked body rides no evidence pairs: the walk
    /// refuses the generic and conditional impls, and the trait's
    /// default bodies cross only when they stage none). The body is
    /// the trait's declared default when the solving impl spells no
    /// member — the receiver then claims the `Self` variable's single
    /// Raw word, so the staging records it.
    Foreign {
        position: u32,
        func: u32,
        call: TraitCall,
        default_body: bool,
    },
    /// A bound-variable receiver inside a generic impl body: dispatch
    /// resolves at runtime from the frame's evidence slot the call site
    /// entering the body staged. The trait member the evidence pair
    /// names rides along so omitted defaulted parameters stage the
    /// trait's declared defaults (the call-site contract).
    Runtime { slot: u8, method: MethodId },
    /// A member-keyed covered-union dispatch at a static site: no one
    /// impl item serves the receiver, so the site bakes the per-member
    /// chain table and the VM picks the serving body by the value's live
    /// tag word. The call stages like the runtime seat's sentinel
    /// dispatch — the chain object's riders reserved past the real
    /// arguments — but reads the chain index from a caller word the site
    /// stores rather than from the frame's evidence area.
    Covered { call: TraitCall },
    /// A solved inherent-method call site: the impl body's
    /// function-table index plus the checker-recorded bounds when the
    /// body is a generic impl's (empty for a monomorphic impl's), the
    /// method id naming the impl item the transitive chain starts from.
    /// The receiver's own type picked the body at check time, so the call
    /// dispatches like a plain local callee — no instance word and no
    /// dispatch uop; a generic body's evidence words stage trailing the
    /// arguments and the body claims them as its trailing parameters.
    Inherent {
        index: u32,
        bounds: InherentCallBounds,
        method: MethodId,
    },
    /// A solved inherent-method call site whose body lives in a linked
    /// package's module (the type-keyed receiver seam): the FuncRef
    /// addresses the dep position and the linked module's own table,
    /// the same transfer a linked free fn's call takes — no instance
    /// word exists for an inherent impl, so the call stages exactly
    /// the written arguments and dispatches through a plain CALL. A
    /// linked member body is monomorphic by the producer's walk (the
    /// generic and conditional shapes refuse the crossing), so no
    /// evidence words stage either.
    InherentForeign {
        position: u32,
        func: u32,
        method: MethodId,
    },
}

/// One minted record's plan row: the facts keyed by the site's span.
pub(crate) struct Minted {
    /// The record's function-table index.
    pub(super) index: u32,
    /// The record's capture list, in first-use order.
    pub(super) captures: Rc<Vec<(Span, Ty)>>,
    /// The record's runtime-evidence demands.
    pub(super) evidence: Rc<Vec<RuntimePair>>,
}

/// One mint site's plan answer: what the lowering site reads where it
/// once minted mid-walk.
pub(crate) struct MintSite {
    /// The record's function-table index.
    pub(crate) index: u32,
    /// The record's capture list, in first-use order.
    pub(crate) captures: Rc<Vec<(Span, Ty)>>,
    /// The record's runtime-evidence demands.
    pub(crate) evidence: Rc<Vec<RuntimePair>>,
}
