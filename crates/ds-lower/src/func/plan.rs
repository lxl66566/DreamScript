//! The lowering plan: the planned function records, the plan's own minting
//! (free generics, impl and default bodies, lambdas, spawns, deinits), the
//! capture/cancel discovery walks, and the runtime-pair demand walk every
//! call site mints evidence through.

use super::*;

mod cancel;
mod discover;
mod pairs;
mod records;
mod site;
mod table;

pub(in crate::func) use cancel::{
    cancel_operands, collect_captures, spawned_cancel_operands, stray_exit,
};
pub(crate) use discover::{Discovery, MintScope, discover_item};
pub(in crate::func) use discover::{MintCtx, copy_record_at, discover_expr, member_routed};
pub(crate) use pairs::{DEAD_CHAIN, runtime_pairs};
pub(in crate::func) use pairs::{carries_a_var, peeled_param};
pub(crate) use records::{BodyId, BoundStub, DeclFn, Demands, EvidenceEnv, PlannedFn, RuntimePair};
pub(in crate::func) use site::EvidenceSrc;
pub(crate) use site::{MintSite, Minted, TraitDispatch};

/// The layout one keyed serving copy keys by: the covered union's span
/// words and the served member's claimed field (offset, span) pairs, in
/// claim order. Two unions agreeing on both run the same relayed code —
/// the copy reads the member's words at those offsets inside that span —
/// so they share one body; any other pair lowers its own.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct KeyedLayout {
    pub(crate) words: Vec<SlotType>,
    pub(crate) fields: Vec<(u8, Vec<SlotType>)>,
}

/// The module plan: lowered functions in function-table order.
pub(crate) struct Plan {
    pub(super) functions: Vec<PlannedFn>,
    /// Every pushed entry's table name: the taken set the instance-name
    /// mint probes for its ordinal, instead of a table scan.
    pub(super) taken_names: HashSet<String>,
    pub(super) index: HashMap<DefId, u32>,
    /// Impl-member bodies keyed by (impl item span, member name): a
    /// trait-method call site reaches its body through the solved
    /// instance's impl item, never through a package def.
    pub(super) impl_index: HashMap<(Span, String), u32>,
    /// The trait's declared default bodies keyed by (trait definition,
    /// member name): a dispatch whose solving impl spells no member
    /// reaches the trait's default body through this tie.
    pub(super) default_index: HashMap<(DefId, String), u32>,
    /// The function-table indexes of every planned trait default body.
    pub(super) default_bodies: HashSet<u32>,
    /// The per-shape instances of a trait's declared default bodies:
    /// their Self-keyed demands stage through the default chain
    /// resolution, exactly the ONE body's own path.
    pub(super) default_instances: HashSet<u32>,
    /// The trait default bodies a link surface may carry, keyed by
    /// mangled name: exactly the rows staging no runtime evidence, so
    /// a consumer enters them staging the true arguments and the
    /// solved instance word alone — the demanded bodies stay out (the
    /// evidence-chain machinery names module-local bodies). A struct's
    /// synthesized `$deinit` body rides the same table (its death-door
    /// transfer stages no evidence either).
    pub(super) carried_defaults: HashMap<String, u32>,
    /// The linked deinit hooks this compile imports: each foreign
    /// struct whose crossed fact carries its producer's `$deinit`
    /// body, keyed by the foreign def with the cross-module address.
    /// A binding death claims through this table's FuncRef (the dep
    /// position and the linked module's own table), the same transfer
    /// a linked free fn's call takes.
    pub(crate) foreign_deinits: HashMap<DefId, ds_check::ForeignLink>,
    /// The function-table index of every planned struct deinit, keyed
    /// by the struct's definition.
    pub(super) deinits: HashMap<DefId, u32>,
    /// The callable-value stub of every value-used bound extern, keyed
    /// by the extern's definition: one synthetic entry per extern, the
    /// shared record every value site's plain function word names.
    pub(crate) bound_stubs: HashMap<DefId, u32>,
    /// Every struct whose declaration carries a `deinit` member,
    /// planned or not (a generic struct's deinit declares but cannot
    /// plan — monomorphic instantiation is the CALL_GENERIC seam).
    pub(super) declared_deinits: HashSet<DefId>,
    /// Every generic body's final demand table: the planning pushes read
    /// their own body's list here, and the lambda/spawn walks at
    /// lowering time read callee bodies' lists through it.
    pub(super) demands: Demands,
    /// The module's evidence-chain objects, built during lowering
    /// as the entering sites walk their chains: entry `i` is what a
    /// staged word carrying `i` names.
    pub(super) chains: Vec<ds_mod::EvidenceChain>,
    /// The memo the chain walk keys its states by (member, instance,
    /// substitution): a repeated state shares its entry, which is also
    /// the walk's termination — a cyclic demand graph builds a cyclic
    /// table the dispatches walk lazily, one hop per call.
    pub(super) chain_memo: HashMap<(MethodId, InstanceId, Option<Vec<TypeId>>), u32>,
    /// The entering call site each ONE body's lowering blames a refusal
    /// on: the body lowers over the declaring file's own spans (a
    /// stdlib's ambient body), which names no text the user wrote, so
    /// the first site whose types stayed variable — the site the body
    /// answers to — takes the blame. A declaration-side or
    /// evidence-demand push records none and keeps the body's own span.
    pub(super) one_body_seeds: HashMap<u32, Span>,
    /// Every minted record's site answer, keyed by the lambda's or
    /// spawn's own span inside its enclosing entry and the `for
    /// comptime` copy path active at the site: the table index, the
    /// capture list, and the evidence pairs the record's body stages —
    /// the facts the minting site's walk reads instead of minting, so
    /// the walk and the plan hold one mint truth. The enclosing entry
    /// and the copy path key too: one lambda site mints one record per
    /// copy and per instantiation of the body holding it.
    pub(super) mints: HashMap<(Span, u32, Vec<u32>), Minted>,
    /// The defs whose initializers planned as the evaluation slice's
    /// zero-parameter bodies: a value use of one keeps the top-level
    /// refusal (the planned entry answers the fenced run, it is not a
    /// callable the runtime half mints a word for).
    pub(super) const_defs: HashSet<DefId>,
    /// Every declared free generic fn, keyed by its definition: a body
    /// that holds no table entry of its own and lowers once per shape
    /// its entering sites solve (the discovery plans the instances).
    pub(super) generics: HashMap<DefId, Rc<GenericFn>>,
    /// Every member body of a generic impl, keyed by the impl item's
    /// span and the member name: a body that holds no table entry of
    /// its own until a site enters it or a runtime-evidence demand
    /// names its member (the discovery plans the instances and the
    /// ONE Raw-word bodies).
    pub(super) generic_members: HashMap<(Span, String), Rc<GenericMember>>,
    /// A trait's declared default bodies, keyed by the trait's
    /// definition and member: the same per-shape instantiation story an
    /// impl's generic members run, over the trait's `Self` variable.
    pub(super) generic_defaults: HashMap<(DefId, String), Rc<GenericMember>>,
    /// The instance of each generic member at one shape key: the
    /// function table's index of the body lowered over that shape.
    pub(super) member_instances: HashMap<(Span, String, Rc<InstanceKey>), u32>,
    /// The same instances by their entering site's receiver type and
    /// solved clause segment: what a lowering site looks its target up
    /// by, the handles its lens reads.
    pub(super) member_instance_args: HashMap<MemberSiteKey, u32>,
    /// The keyed serving copies one member body plans: the relayed
    /// receiver claims the covered union's whole staged span, keyed by
    /// (serving instance, member atom, relay layout) — two unions whose
    /// span words and the member's claimed field offsets agree share one
    /// copy, every other pair lowers its own.
    pub(super) member_keyed: HashMap<(InstanceId, TypeId, Rc<KeyedLayout>), u32>,
    /// The memo the keyed serving route resolves its chain rows by
    /// (member, serving instance, member atom, relay layout): a repeated
    /// row shares its entry, and a cyclic demand graph builds a cyclic
    /// table the dispatches walk lazily. Distinct from the ONE-body
    /// route's memo, whose entries name the un-relayed bodies.
    pub(super) keyed_chain_memo: HashMap<(MethodId, InstanceId, TypeId, Rc<KeyedLayout>), u32>,
    /// Every generic member's recorded types, in a fixed order: the
    /// declared parameters, the solved return, and every type the
    /// checker recorded inside the body's block span.
    pub(super) member_types: HashMap<(Span, String), Rc<BodyTypes>>,
    /// The instance of each generic fn at one shape key: the function
    /// table's index of the body lowered over that shape.
    pub(super) instances: HashMap<(DefId, Rc<InstanceKey>), u32>,
    /// The same instances by their solved argument types: what an
    /// entering site looks its target up by.
    pub(super) instance_args: HashMap<(DefId, Vec<Ty>), u32>,
    /// Every generic fn's recorded types, in a fixed order: the signature
    /// and every type the checker recorded inside the body's span.
    pub(super) body_types: HashMap<DefId, Rc<BodyTypes>>,
    /// The instances whose evidence words this module bakes statically:
    /// a dispatch site's solved instance word or an evidence-chain route
    /// naming the impl's body. The link layering reads the set as the
    /// internal-exercise fact — an artifact carrying one cannot have the
    /// impl shadowed under a later winner.
    pub(super) exercised: HashSet<u32>,
}
