//! The native vocabulary: the builtin core's rows, the platform world-op table, and the comptime
//! reflection module, plus the reserved discriminants and module names they share.
//!
//! A row is declarative: the name, the surface and reserved index a pool `FuncRef` addresses
//! positionally, the parameter word kinds, the staging discipline, and the result shape. The VM
//! attaches a body to each row and installs the tables; the lowering resolves source call sites
//! onto the rows and attaches the ambient failure spelling a classed span needs there. Neither
//! side keeps its own copy of a row.
//!
//! A generic row describes the one CALLG-dispatched body a call's instantiation selects: the
//! evidence-word count, the staged-span discipline, and the builtin instances the one body serves.
//!
//! # The reserved discriminants
//!
//! Tag ids are per-module, counting up from 0 over a module's own union members. The top of the
//! `u8` space is reserved instead, counting down, so a result span's discriminant is one value
//! whatever surface answers it. A module mints its own ids upward, below the countdown's floor: a
//! mint reaching the reserved run would alias a user member with a platform discriminant, and
//! dispatch compares tags by byte equality.
//!
//! # Reserved indices
//!
//! Pool `FuncRef`s address rows positionally, so an index never changes value once published. A
//! gap — a retired native's slot, or a generic row's monomorphic slot — keeps its position in the
//! installed table as an entry that traps like an uninstalled index.

use crate::{BuiltinInstance, SlotType, Staging};

mod generic;
mod ids;
mod rows;

/// The rows of one surface, in reserved-index order.
pub fn rows(module: NativeModule) -> impl Iterator<Item = &'static Native> {
    NATIVES.iter().filter(move |row| row.module == module)
}
#[cfg(test)]
mod tests;

pub use generic::GENERIC_NATIVES;
pub use ids::*;
pub use rows::NATIVES;

/// Which surface a row belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeModule {
    /// The builtin core: the pure primitives every VM carries.
    Builtin,
    /// The platform handler: the world surface the host's platform serves under the source's
    /// declaration name.
    Platform,
    /// The comptime reflection module: served only by the comptime evaluator's fenced VMs, never
    /// installed at runtime.
    Comptime,
}

/// How a row reaches its call sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeRouting {
    /// A source call the lowering resolves by name onto this row.
    Lowered,
    /// A row only the VM installs: the host splices the call site, or a declared extern binds the
    /// name at install.
    Installed,
}

/// The failure classes a fallible row's span answers on the failure side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureClasses {
    /// The io classes, `PLATFORM_IO_OTHER` the floor.
    Io,
    /// The net classes, `PLATFORM_NET_OTHER` the floor.
    Net,
    /// The parse reader's position failure alone.
    Parse,
    /// The UTF-8 decode failure alone.
    Utf8,
    /// The deadline alone: the io taxonomy's `timed_out` class, which io-handling callers absorb by
    /// set containment.
    TimedOut,
    /// The net classes beside the `utf8_err` tag: the string recv's set, an invalid-UTF-8 payload
    /// answering the taxonomy's own tag, never a net class.
    NetUtf8,
    /// The predeclared `none` miss alone: a keyed native whose drained-and-closed answer is the
    /// checked read's own `none` member (the bounded channel's widened recv), the element the
    /// union's one success member riding the boundary hand-off.
    NoneMiss,
}

/// A native's result shape on the caller's overlay words.
#[derive(Clone, Copy, Debug)]
pub enum NativeShape {
    /// One result word of this kind.
    Total(SlotType),
    /// The two-word platform span: a discriminant plus one payload word.
    Fallible {
        /// The success payload's word kind.
        payload: SlotType,
        /// The failure payload's word kind: the message `Ref` of an io or net class, or the parse
        /// reader's position `I64`.
        fail_payload: SlotType,
        /// The classes the failure side answers.
        family: FailureClasses,
    },
    /// The two-word ok/none span of a checked read: the discriminant (the success tag or the `none`
    /// tag) and the payload. Neither side is a failure.
    Checked,
    /// One result word whose kind follows the receiver's numeric builtin instance (`max`, `abs`).
    TotalByInstance,
    /// One result word whose kind follows the call's own result type (`reduce`, `chan_recv`,
    /// `arena_at`).
    TotalByResultType,
    /// The two-word platform span whose success payload's word kind follows the call's own result
    /// union's success member, over the same failure classes a `Fallible` span answers.
    FallibleByResultType {
        /// The failure payload's word kind: the inert unit word beside a bare class tag.
        fail_payload: SlotType,
        /// The classes the failure side answers.
        family: FailureClasses,
    },
    /// The tag-less multi-word total: the answer's words carry no discriminant, their kinds the
    /// call's own result type's.
    TaglessTotal,
    /// The borrowed total: like [`Self::TaglessTotal`], the answer's words carry no discriminant
    /// and their kinds follow the call's own result type, but the native moves no count — the
    /// words stand under the owner they read (the checked reference's element, held by its arena)
    /// and the call site's placement keeps them reach-scoped, never owned.
    Borrowed,
}

impl NativeShape {
    /// The overlay words the answer spans, discriminant included: the static floor a call site
    /// sizes its area to.
    #[must_use]
    pub const fn result_words(self) -> u8 {
        match self {
            Self::Total(_)
            | Self::TotalByInstance
            | Self::TotalByResultType
            // the borrowed answer carries no discriminant and spans exactly the call's own
            // result type's words, which the call site reserves in full; the floor is the one
            // word every answer spans, and a wider write bounds-checks at the overlay write
            | Self::Borrowed => 1,
            // the tag-less total's static floor is the resident body's two list refs; a wider
            // fold joining the shape widens its own floor
            Self::Fallible { .. }
            | Self::FallibleByResultType { .. }
            | Self::Checked
            | Self::TaglessTotal => 2,
        }
    }
}

/// One native row.
#[derive(Debug)]
pub struct Native {
    /// The call name: the source spelling the lowering resolves, or the extern name a host binds.
    pub name: &'static str,
    /// How the row reaches its call sites.
    pub routing: NativeRouting,
    /// The surface the row's pool `FuncRef` addresses.
    pub module: NativeModule,
    /// The row's slot in its module's table.
    pub index: u32,
    /// The parameter word kinds a call site checks its staged words against; `Raw` accepts every
    /// word kind.
    pub params: &'static [SlotType],
    /// Whether the staged span may carry more words than `params` names: the tail is one element's
    /// whole inline word span (`list_push`, `list_set`).
    pub variadic: bool,
    /// The consuming doors: the parameter positions (the receiver at 0) whose staged words spend
    /// the argument's deinit claim — the store this row's body serves, so a second store of one
    /// binding would read a claim the first store already spent. Empty names a row with no door:
    /// a probe reads its element and never stores it (`list_contains`), and a member whose own
    /// staging spends unconditionally (`chan_send`, `box_set`) marks none — the spend rides the
    /// signature's consume mode, not a door.
    pub doors: &'static [u8],
    /// The result shape.
    pub shape: NativeShape,
}

/// A generic row: the one CALLG-dispatched body a call's instantiation selects, addressed by the
/// same pool `FuncRef` shape a monomorphic row's is. The call site stages the instantiated types as
/// evidence words after the real arguments.
#[derive(Debug)]
pub struct GenericNative {
    /// The call name.
    pub name: &'static str,
    /// The surface the row's pool `FuncRef` addresses.
    pub module: NativeModule,
    /// The row's slot in its module's table; the slot stays reserved, so a plain CALL never
    /// reaches the body.
    pub index: u32,
    /// The evidence-word count: one per constraint-list entry.
    pub evidence: u8,
    /// The real arguments' expected word kinds. A `Leading` row's `params` cover the trailing
    /// named words (the staged words before them are one element's whole span); an `Interior`
    /// row's cover the leading named word and the final named word (a fold's accumulator span sits
    /// between them).
    pub params: &'static [SlotType],
    /// How the staged words map onto `params`.
    pub staging: Staging,
    /// The result shape.
    pub shape: NativeShape,
    /// The builtin instances the one body implements: a receiver whose instance sits outside the
    /// set is a lowering error, never a runtime misdispatch.
    pub instances: &'static [BuiltinInstance],
}

/// The row a call name addresses, if any.
#[must_use]
pub fn lookup(name: &str) -> Option<&'static Native> {
    NATIVES
        .iter()
        .find(|row| row.routing == NativeRouting::Lowered && row.name == name)
}

/// The row an ambient member call addresses: the member's retired free
/// spelling, the `{target}_{member}` product the member's routing spells.
/// Members whose ambient spelling parts from the product (`coll_len`,
/// `box_take`) are answered by no row here — this resolves the store
/// contract's key, it is not the ambient member router.
#[must_use]
pub fn lookup_member(target: &str, member: &str) -> Option<&'static Native> {
    let spelt = target.len() + 1 + member.len();
    NATIVES.iter().find(|row| {
        row.routing == NativeRouting::Lowered
            && row.name.len() == spelt
            && row.name.as_bytes().starts_with(target.as_bytes())
            && row.name.as_bytes()[target.len()] == b'_'
            && &row.name[target.len() + 1..] == member
    })
}

/// The generic row a call name addresses, if any.
#[must_use]
pub fn lookup_generic(name: &str) -> Option<&'static GenericNative> {
    GENERIC_NATIVES.iter().find(|row| row.name == name)
}
