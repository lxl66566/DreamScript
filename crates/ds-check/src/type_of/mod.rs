//! The `type_of` pass: bidirectional checking with monotone flow refinement.
//!
//! # Engine shape
//!
//! Boundary anchoring: top-level signatures are REQUIRED and the
//! set algebra checks against them by containment; locals, lambdas, and
//! match arms infer. Inference failure is a compile error — there is no
//! `any` fallback anywhere. Every type is a solved [`Ty`] from the
//! package universe; nothing unsolved ever enters an environment.
//!
//! The engine is one expression walk `expr(e, expected) -> Val`. The
//! `expected` hint is consumed exactly where inference cannot proceed
//! without it (lambda parameters, `?` splits, generic construction) and
//! ignored everywhere else; containment is checked explicitly at anchors
//! (call arguments, field values, returns, annotated bindings). `Val`
//! carries a `diverges` flag (early exits) so `if`/`match` unify over the
//! arms that actually produce a value.
//!
//! # Flow refinement
//!
//! Refinement is a per-binder overlay `refined: binder span -> Ty` over
//! declared types, narrowed monotonically by intersection: `is` tests,
//! none-comparisons, and match-arm patterns (through the scrutinee binder
//! and the arm's pattern coverage). The overlay resets at assignment and
//! at loop entry re-widens only the binders the loop's cond+body subtree
//! assigns or a nested loop, nursery, spawn, lambda, or block-local `fn`
//! subtree references (sound: refined is always contained in declared,
//! so the declared type is a legal widening); a nursery body keeps the
//! entry overlay, and a spawned body carries it for the owned
//! non-copyable binders a child can capture by move. Known limit: no
//! narrowing through mutable fields of union-typed values.
//!
//! # Union errors
//!
//! `?` splits its operand against the success context: at an expected type
//! the members outside it propagate, elsewhere the members INSIDE the
//! enclosing return union propagate — either way every propagated member
//! must be contained in the written return union (DS2008). `or` extracts
//! the wanted members (the right operand's type for a plain tail, the
//! return union for `or return`); `.err(h)`/`.ok(h)` are difference-typed:
//! the handled set is the handler parameter when annotated, otherwise
//! everything but what the handler's own result keeps — and that set is
//! the handler parameter's expected type.
//!
//! # Out of scope here
//!
//! Effect rows; the affine/move pass (assumption bounds like `[t: json]`
//! feed method selection, `~Copyable` belongs to it); ranges, indexing, and
//! `in`-containment (they need the ambient stdlib's type vocabulary).

use std::{collections::HashSet, rc::Rc, sync::Arc};

use ds_diag::{Diagnostic, ErrorClass, ErrorCode, FileId, Files, LabelStyle, Severity, Span};
use ds_parse::{
    Ast, BinaryOp, BlockExpr, Delim, EnumPayload, Expr, FnDecl, Ident, ImplDecl, Item, ItemKind,
    Literal, LocalDecl, MatchArm, Param, Path, Pattern, Stmt, StrPart, TraitDecl, TraitMember,
    Type, TypeParam, UnaryOp,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{
    TypeExpr,
    atom::{AtomKind, TraitId, TypeId},
    decls::{self, Decls, FnSig, GenericParam, ParamSig},
    error::Error,
    extraction::Extraction,
    instance::{Condition, InstanceId},
    instance_solve::{Assumption, BoundAnswer, Resolution},
    resolve::{
        DefId, DefKind, DotRes, MethodId, MethodOwner, Package, Res, Resolutions, nearest, span_key,
    },
    universe::Ty,
};

/// A typed expression: its solved type, whether evaluation always exits
/// early (return/break/continue), so arm unification can skip it, and
/// whether its own subtree already reported a diagnostic.
#[derive(Clone, Copy, Debug)]
pub struct Val {
    /// The solved type of the expression.
    pub ty: Ty,
    /// Whether every path through the expression exits early.
    pub diverges: bool,
    /// Whether any diagnostic was reported inside this expression: the
    /// expression-error epoch. Enclosing positions consume a poisoned
    /// value without re-reporting, so the root cause stands alone;
    /// sibling positions check their own subtree and stay honest.
    pub poisoned: bool,
}

/// One local binding: declared type plus assignability.
#[derive(Clone, Copy, Debug)]
struct Binding {
    ty: Ty,
    mutable: bool,
}

/// One enclosing for-in's iterated binding: its resolved identity plus
/// the iterable's own use in the loop head. The loop froze its element
/// count at entry, so a body `mut` window over the same binding refuses.
#[derive(Clone, Copy)]
struct IterWindow {
    bind: IterBind,
    iter_at: Span,
}

/// A binding's resolved identity, shared by the loop head and the body's
/// `mut` window site.
#[derive(Clone, Copy, PartialEq, Eq)]
enum IterBind {
    /// A local binder by its introducing span.
    Local(Span),
    /// A top-level binding by its definition.
    Def(DefId),
}

/// One enclosing nursery block's scope entry: the local binder spans
/// live when the block opened — exactly the bindings whose lifetime
/// outlives the block, since every binder the block itself introduces
/// dies with it after the join.
#[derive(Clone)]
struct NurseryScope {
    outlived: Vec<Span>,
    at: Span,
}

/// One scope boundary's rollback point: both binder tables' undo-log
/// marks, the assumption stack's length, and the enclosing return union.
/// Cheap by construction — restoring replays only what the scope changed.
#[derive(Clone, Copy)]
struct ScopeMark {
    locals: usize,
    refined: usize,
    assumptions: usize,
    ret: Option<Ty>,
    ret_unresolved: bool,
}

/// One narrowing fact harvested from a condition.
struct Narrow {
    /// The narrowed binder.
    bind: Span,
    /// Narrow into `ty` (true) or away from it (false).
    keep: bool,
    /// The narrowing type.
    ty: Ty,
}

/// The directed label's answer over a set-bearing operand: once a
/// member carries the label the position's direction stands either way,
/// so the refusal and the hit both hold, and a label no member carries
/// leaves the position to the undirected solve.
enum DirectedAnswer<T> {
    /// No member carries the label: the undirected solve takes the
    /// position.
    Undirected,
    /// Several members carry it: the position refuses, the ambiguity
    /// already reported.
    Refused,
    /// The one member carrying the label.
    Member(T),
}

/// The outcome of one implicit `show` dispatch (an interpolation hole or
/// an explicit `str` conversion): dispatched (the solved instance records
/// at the site's own span), refused (no candidate serves, the diagnostic
/// answers), or reported (an ambiguity or bound seam already answered in
/// its own words).
enum HoleShow {
    Dispatched,
    Refused,
    Reported,
}

/// The per-call-site runtime-evidence record of an inherent call
/// entering a generic impl's body: one entry per declared bound — the
/// bound's variable atom, its trait, and the instance answer serving the
/// substituted type at the site.
pub type InherentCallBounds = Vec<(TypeId, TraitId, BoundAnswer)>;

/// Every interpolation hole that staged an implicit `show` dispatch,
/// keyed by the hole's own span: the dispatched member (the solved trait
/// member, the inherent method, or the trait member an in-scope
/// assumption answers — the runtime-evidence form). The effects pass and
/// the lowering's demand walk take the table by this name.
pub type HoleShowDispatches = FxHashMap<Span, MethodId>;

/// The ambient `str` conversion's recognition shape: the ambient name,
/// the generic count, and the parameter count the explicit-`str(v)`
/// recognition keys on. The lowerer's ambient-`str` routing reads the
/// same row, so the two passes cannot disagree on the shape.
pub const STR_CONVERSION: (&str, usize, usize) = ("str", 1, 1);

/// The per-call-site runtime-evidence record of a call into a free
/// generic fn's body: one entry per trait-bound generic parameter whose
/// substitution solved — the parameter's minted variable atom, its
/// trait, the instance answer serving the solved type at the site, and
/// the solved type itself (the follow chain's substitution start and the
/// runtime form's receiver fact).
pub type GenericCallBounds = Vec<(TypeId, TraitId, BoundAnswer, Ty)>;

/// One step of a place-store chain (the assignment sugar): a field
/// projection or an index over the ambient
/// collections. The step carries its solved type so the lowering walks
/// the chain without re-deriving sub-place types no span records.
#[derive(Clone, Debug)]
pub enum PlaceStep {
    /// A field of the receiver struct, by its declared name; `ty` the
    /// field's solved type at this position of the chain.
    Field {
        /// The field's declared name.
        name: String,
        /// The field's solved type.
        ty: Ty,
    },
    /// An index over a list or map: the subscript assignment lowers to
    /// the collection's `set` member, and a nested chain reads the
    /// element back through the checked read first. `elem` is the
    /// element (a list's) or value (a map's) type.
    Index {
        /// The collection the receiver names.
        native: StoreIndex,
        /// The element (a list's) or value (a map's) type.
        elem: Ty,
    },
}

/// The collection a subscript store addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreIndex {
    /// A list receiver: `list_set`, the probe an int index.
    List,
    /// A map receiver: `map_set`, the probe a key word.
    Map,
}

/// One projected struct's field facts, in declaration order: the field
/// names, each field's nominal tag string, and each field's solved
/// type.
#[derive(Clone, Debug, Default)]
struct LoopFields {
    /// The field names, in declaration order.
    names: Vec<String>,
    /// Each field's nominal tag string: the type's own name when one
    /// bare atom, empty when composite.
    tags: Vec<String>,
    /// Each field's solved type: the nested `fields(f.type)` loop
    /// projects it.
    tys: Vec<Ty>,
}

/// The `for comptime` loop's projected iterable: a struct type's fields,
/// or the fn's own type variable the iterable names — the per-instance
/// marker.
enum Projection {
    /// A concrete struct's fields. `nested` marks the iterable
    /// `fields(<record>.type)`, whose projection is the enclosing copy's
    /// own field type and so lands per enclosing copy.
    Written {
        /// The struct's field facts.
        fields: LoopFields,
        /// Whether the iterable names the enclosing record's `type`.
        nested: bool,
    },
    /// The fn's own type variable the iterable names.
    PerInstance(Ty),
}

/// One copy's checked records of a `for comptime` body (the comptime
/// field seam): the checker unrolls the loop over its projected fields,
/// and the copies share their source spans, so every fact a copy's walk
/// records lands keyed by the copy's path and the span. A body-wide
/// table cannot hold them; the lowering reads a span through the active
/// copy's record first, the body-wide table second. A field stays
/// `None` when the walk recorded none there.
#[derive(Clone, Debug, Default)]
pub struct CopyRecords {
    /// The expression's checked value.
    pub val: Option<Val>,
    /// The binder fact a pattern inside the copy recorded.
    pub binder: Option<crate::linearity::BinderFact>,
    /// The solved generic-argument types a call inside the copy carries.
    pub generic_call: Option<Vec<Ty>>,
    /// The trait-method dispatch a call inside the copy solved.
    pub trait_call: Option<TraitCall>,
    /// The solved tested type of an `is` inside the copy.
    pub is_test: Option<Ty>,
    /// The place chain an assignment inside the copy recorded.
    pub place_store: Option<PlaceStore>,
    /// The solved parameter types of a member call inside the copy.
    pub member_params: Option<Vec<Ty>>,
    /// The covering rows' solved parameter types of a member-keyed
    /// cover inside the copy, the representative row first.
    pub member_param_rows: Option<Vec<Vec<Ty>>>,
    /// The solved clause types of a clause-carrying member call inside
    /// the copy.
    pub member_clause: Option<Vec<Ty>>,
    /// The handled member set of a handler site inside the copy.
    pub handler_handled: Option<Ty>,
    /// The inherent method a dot-call inside the copy selected.
    pub inherent_call: Option<MethodId>,
    /// The interpolation hole's implicit show dispatch inside the copy.
    pub hole_show: Option<MethodId>,
    /// The atom a directed label use inside the copy resolved to.
    pub directed_tag: Option<TypeId>,
    /// The bound answers a generic-body call inside the copy carries.
    pub generic_bounds: Option<GenericCallBounds>,
    /// The bound answers an inherent generic-impl call inside the copy.
    pub inherent_bounds: Option<InherentCallBounds>,
}

/// The projected fields of one `for comptime` loop: the declaring
/// struct's field names in declaration order, and the pattern binder's
/// span. The lowering and the affine walk read the count and the
/// per-copy field names from it. A loop over the fn's own type variable
/// carries no fields of its own — the expansion is a per-instance fact
/// the entering sites' walks project, keyed by the walked fn's
/// definition and solved arguments in the instance tables.
#[derive(Clone, Debug)]
pub struct ComptimeLoop {
    /// The declaring struct's field names, in declaration order: one
    /// copy per name, the copy's own constants derived from it. Empty
    /// exactly on a per-instance loop.
    pub fields: Vec<String>,
    /// Each field's nominal tag name (the type's own name when the
    /// field type is one bare atom, empty when composite), aligned with
    /// `fields`.
    pub tags: Vec<String>,
    /// Each field's solved type, aligned with `fields`: the nested
    /// `fields(f.type)` loop projects the copy's own entry.
    pub tys: Vec<Ty>,
    /// The fn's own type variable the iterable names, on a per-instance
    /// loop; `None` on a written one.
    pub per_instance: Option<Ty>,
    /// The pattern binder's span the record projects through.
    pub binder: Span,
}

/// The solved generic arguments one per-instance expansion walks under:
/// the walked body's identity plus the entering site's solved argument
/// types, in declaration order. Two sites solving the same arguments
/// share one expansion, exactly as they share one instance body.
pub type InstanceScope = (InstanceBody, Rc<Vec<Ty>>);

/// The walked body one per-instance expansion keys by: a free generic
/// fn by its definition, a member fn by the impl item's span plus the
/// member name — the identity the member tables already key, since a
/// member's bare name is not unique across owners and no member
/// definition crosses to a consumer.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum InstanceBody {
    /// A declared free generic fn's body.
    Fn(DefId),
    /// A generic impl member, or a trait's declared default body, keyed
    /// by the impl item's own span and the member name.
    Member {
        /// The declaring impl item's span (the trait's own name span for
        /// a declared default body).
        impl_site: Span,
        /// The member's name.
        member: String,
    },
}

/// Where one record write lands.
enum RecordScope {
    /// The body-wide table.
    Body,
    /// A written `for comptime` loop's copy, by copy path.
    Written(Vec<u32>),
    /// A per-instance expansion's copy, by the walked body's identity,
    /// the solved arguments, and the copy path.
    Instance(InstanceBody, Rc<Vec<Ty>>, Vec<u32>),
}

/// The per-instance expansion one body walk runs under: the walked
/// body's identity and the entering site's solved argument types. The
/// walk pushes these as the fn's generic scope instead of minting fresh
/// variables, so a loop over the fn's own type variable projects the
/// instance's fields, and every record write routes to the instance
/// tables.
#[derive(Clone)]
struct InstanceRun {
    body: InstanceBody,
    args: Rc<Vec<Ty>>,
}

/// One checked assignment place chain (the assignment sugar): the root
/// binder plus its projection steps, recorded at the assignment's own
/// span for the lowering to synthesize the store.
#[derive(Clone, Debug)]
pub struct PlaceStore {
    /// The root's introducing binder span.
    pub binder: Span,
    /// The root's solved type at the assignment (the flow-refined type,
    /// a narrowing's narrowed member included).
    pub root_ty: Ty,
    /// The projection steps, outermost first.
    pub steps: Vec<PlaceStep>,
}

/// The per-instance `for comptime` expansions' per-copy records, keyed
/// by the walked body's identity, the solved arguments, the copy path,
/// and the entering site's span.
pub type ComptimeInstanceRecords =
    FxHashMap<(InstanceBody, Rc<Vec<Ty>>, Vec<u32>, Span), CopyRecords>;

/// The result of one package check: diagnostics in walk order plus the
/// memoized type of every top-level binding.
#[derive(Clone, Default)]
pub struct Checked {
    /// All diagnostics of collection, resolution, declaration, and bodies.
    pub diags: Vec<Diagnostic>,
    /// The solved type of every top-level const/var binding.
    pub def_types: FxHashMap<DefId, Ty>,
    /// Affine facts of every local binder, keyed by binder span: the
    /// copyability its type had at the binding site. The linearity
    /// pass consumes this; top-level bindings derive theirs from
    /// `def_types` directly.
    pub binders: FxHashMap<Span, crate::linearity::BinderFact>,
    /// The binder spans of every block-local `fn` declaration's own
    /// name: the name is in scope inside the declaration's body alone,
    /// so the lowering answers a use of one with the fn's own callable
    /// word and never collects it as a capture of the fn's own frame.
    pub self_fns: FxHashSet<Span>,
    /// The checked `Val` of every expression, keyed by its span: the solved
    /// type AT THAT USE SITE (flow-refined inside `is` tests and match arms)
    /// plus the early-exit flag. The lowering pass consumes this
    /// side table instead of re-deriving types; entries are recorded in
    /// walk order and a re-walk overwrites them.
    pub expr_types: FxHashMap<Span, Val>,
    /// The instantiation of every generic call, keyed by the call's span:
    /// the solved type of each generic parameter, in declaration order.
    /// Recorded only when every parameter solves (no `any` fallback); the
    /// lowering pass mints the CALLG evidence words from
    /// it.
    pub generic_calls: FxHashMap<Span, Vec<Ty>>,
    /// The solved dispatch of every trait-method call whose instance the
    /// environment statically resolved, keyed by the call's span.
    /// The lowering pass mints the CALLG evidence word from it.
    pub trait_calls: FxHashMap<Span, TraitCall>,
    /// Every interpolation hole that staged an implicit `show` dispatch,
    /// keyed by the hole's own span: the dispatched member (the
    /// solved trait member, the inherent method, or the trait member an
    /// in-scope assumption answers — the runtime-evidence form). The
    /// affine pass reads the receiver mode here and the effects pass
    /// unions the dispatched member's row; the lowering's synthetic call
    /// resolves through this record when no solved instance sits beside
    /// it.
    pub hole_show_dispatches: HoleShowDispatches,
    /// The selected inherent method of every inherent-impl dot-call whose
    /// owner covers the receiver, keyed by the call's own span. The
    /// lowering pass resolves the impl item through the declaration
    /// tables' method-to-impl-item map; no instance exists for an
    /// inherent impl, so nothing else records at the site.
    pub inherent_calls: FxHashMap<Span, MethodId>,
    /// Every dot-call the field tier answered, keyed by the call's own
    /// span: the spelling lowered as the indirect call of the receiver's
    /// fn-typed field word, the written arguments alone (the receiver no
    /// argument). The lowering routes on this record before any
    /// resolution tier.
    pub field_calls: FxHashSet<Span>,
    /// The runtime evidence a call into a generic inherent impl's body
    /// needs: one entry per declared bound — the bound's variable
    /// atom, its trait, and the unique instance serving the substituted
    /// type at this call site (`None` when none serves it uniquely, the
    /// shape the lowerer's staging refusal owns). Keyed by the call's own
    /// span, mirroring [`TraitCall::bounds`] minus the instance word an
    /// inherent impl never has. Recorded only at sites entering a generic
    /// body; monomorphic inherent calls need no evidence.
    pub inherent_call_bounds: FxHashMap<Span, InherentCallBounds>,
    /// The runtime evidence a call into a free generic fn's body needs:
    /// one entry per trait-bound generic parameter whose
    /// substitution solved, mirroring [`InherentCallBounds`] plus the
    /// solved type the substitution names. Keyed by the call's own span;
    /// recorded only when the fn declares trait bounds, and read by the
    /// lowering pass to stage the body's evidence demands.
    pub generic_call_bounds: FxHashMap<Span, GenericCallBounds>,
    /// The solved tested type of every `is` expression that type-solves,
    /// keyed by the expression's span. The lowering pass reads the tested
    /// atom from it when the written type is not a nominal single-segment
    /// path (a written fn type is the read-back call-through spelling).
    pub is_tests: FxHashMap<Span, Ty>,
    /// Every label use the directed probe resolved to an expected
    /// member's atom, keyed by the label's own span: a bare label in a
    /// directed position names the member of the expected union, which
    /// may be another declaration's atom than the one name resolution
    /// bound. The lowering pass reads the atom to emit here and never
    /// re-derives the redirection.
    pub directed_tags: FxHashMap<Span, TypeId>,
    /// The handled member set of every `.err`/`.ok` handler site, keyed
    /// by the call's own span: the checker's difference-rule record —
    /// the result type alone cannot re-derive it once the handler's
    /// answer re-adds a handled member, so the lowering pass dispatches
    /// the tag tests from this record and never re-derives.
    pub handler_handled: FxHashMap<Span, Ty>,
    /// The member one dot-call's type-directed selection settled on,
    /// keyed by the callee name's own span: the single survivor of
    /// the value-receiver tier — a trait member a solved instance or an
    /// in-scope assumption answers, or an inherent fn whose owner covers
    /// the receiver — or the member the type-keyed tier claimed. The
    /// dispatch records live at the call's span; this one names the
    /// member behind the name occurrence itself, so a name-position
    /// consumer reads the selection without re-deriving it.
    pub method_selections: FxHashMap<Span, MethodId>,
    /// The solved parameter types of every member call site, keyed by
    /// the call's own span: the site's `Self` and trait-generic
    /// substitution already applied, the receiver slot typed by the
    /// call's own receiver binding. A member owns no package def, so
    /// no `def_types` row serves its signature the way an import-bound
    /// free fn's does; the lowerer's call-site staging (the widening
    /// re-span, the width guard) reads this record where a dispatch
    /// reaches a body no planned def names.
    pub member_call_params: FxHashMap<Span, Vec<Ty>>,
    /// The covering rows' solved parameter types of every member-keyed
    /// cover site, keyed by the call's own span, the representative row
    /// first: one static argument feeds whichever member the value
    /// carries at runtime, so the lowerer's staging reads every row and
    /// refuses a staged-layout disagreement.
    pub member_call_param_rows: FxHashMap<Span, Vec<Vec<Ty>>>,
    /// The solved clause types of every member call whose callee
    /// declares its own generic clause, keyed by the call's own span in
    /// the clause's declaration order: the site's instantiation the
    /// plan-side discovery keys the callee's per-shape body by, the
    /// same lens the free-fn `generic_calls` rows serve. Recorded only
    /// when every clause parameter solved (a missing one clears, a
    /// routed lambda that fixed nothing clears), so an unsolved site
    /// keeps the callee's ONE body; the types may name the enclosing
    /// body's own variables, which the entering walk's substitution
    /// resolves.
    pub member_call_clauses: FxHashMap<Span, Vec<Ty>>,
    /// The solved parameter types of every non-generic free fn call,
    /// keyed by the call's own span: recorded only when every parameter
    /// solves, so the call-site staging (the native widening family's
    /// union re-span) reads the site's own types instead of a
    /// `def_types` row no free fn declaration carries.
    pub call_params: FxHashMap<Span, Vec<Ty>>,
    /// Every checked assignment place chain (the assignment sugar),
    /// keyed by the assignment's own span: the root binder plus its
    /// field/index steps, the lowering synthesizing the mut-window
    /// field store or the `set` member call from it.
    pub place_stores: FxHashMap<Span, PlaceStore>,
    /// The per-copy records of every `for comptime` body, keyed by the
    /// copy's path (outer-to-inner copy indices) and the span.
    pub comptime_records: FxHashMap<(Vec<u32>, Span), CopyRecords>,
    /// The projected fields of every `for comptime` loop, keyed by the
    /// loop's own span. A per-instance loop carries no fields here —
    /// its expansions live in `comptime_instance_loops`.
    pub comptime_loops: FxHashMap<Span, ComptimeLoop>,
    /// The per-copy records of every per-instance `for comptime`
    /// expansion, keyed by the walked body's identity and solved
    /// arguments, the copy path, and the span. The once-check cannot
    /// walk a loop over the fn's own type variable; each entering
    /// site's re-walk of the fn body under its own substitution lands
    /// its copies' facts here.
    pub comptime_instance_records: ComptimeInstanceRecords,
    /// The projected fields of every per-instance expansion, keyed by
    /// the walked body's identity, the solved arguments, and the
    /// loop's own span.
    pub comptime_instance_loops: FxHashMap<(InstanceBody, Rc<Vec<Ty>>, Span), ComptimeLoop>,
    /// The projected fields of every nested `fields(<record>.type)`
    /// loop, keyed by the walked body's identity and solved arguments
    /// (both absent in the once-check), the enclosing copy path, and
    /// the nested loop's own span. The projected struct is the
    /// enclosing copy's own field type, so the span-keyed tables cannot
    /// hold it: every enclosing copy projects its own field set.
    pub comptime_nested_loops: FxHashMap<(Option<InstanceScope>, Vec<u32>, Span), ComptimeLoop>,
}

impl Checked {
    /// Appends the body walk's own diagnostics to the caller's list and
    /// re-seats it on the checked body facts: the analyze entries
    /// collect the earlier classes (collection, link, resolution) into
    /// their own list, the walk's diagnostics ride last, and the merged
    /// list lands on the tables the walk filled.
    fn with_diags(mut self, mut diags: Vec<Diagnostic>) -> Checked {
        diags.extend(self.diags);
        self.diags = diags;
        self
    }
}

/// One trait-method call's solved dispatch: the selected trait member
/// plus the unique instance whose head contains the receiver's type,
/// recorded at the call's own span. A site satisfied only through an
/// in-scope assumption (the receiver's type is a bound type variable)
/// records nothing — that site is the runtime-resolved evidence form, and
/// its dispatch waits for the runtime-tag shape.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TraitCall {
    /// The selected trait member.
    pub method: MethodId,
    /// The trait the member belongs to.
    pub trait_id: TraitId,
    /// The unique containing instance for the receiver's type; the
    /// member-keyed cover's first table row, which names no one body.
    pub instance: InstanceId,
    /// The declaring impl item's span, when the package recorded one; the
    /// impl's bodies live in that item. Empty for a member-keyed cover,
    /// whose members dispatch through their own impl items.
    pub impl_site: Option<Span>,
    /// The receiver's solved type at the call site.
    pub recv: Ty,
    /// The runtime evidence a call into a generic impl's body needs:
    /// one entry per declared bound of the solved instance — the bound's
    /// trait, the type variable it constrains, and the instance answer
    /// serving the substituted type at this call site. Empty for
    /// monomorphic instances, whose bodies need no evidence.
    pub bounds: Vec<(TypeId, TraitId, BoundAnswer)>,
    /// The member-keyed cover of a union receiver: one serving instance
    /// per receiver member, in the receiver's member order. No one impl
    /// item serves the union, so the call dispatches on the value's live
    /// tag at runtime. `None` for every one-instance form. Only the
    /// checking compile's own walk answers it: a decoded bundle carries
    /// no table, so a linked body's cover keeps the lowering refusal.
    pub member_table: Option<Vec<InstanceId>>,
}

mod impl_sig;
mod ops;
use ops::compound_op;
mod pattern;
mod scope;
use scope::ScopedMap;

mod ctor;
mod expr;
mod item;
mod lambda;
mod name;
mod place;
mod record;

mod call;
mod expect;
mod flow;
mod query;
mod rewiden;
mod solve;

/// Checks one package: collects and resolves every file, builds the
/// declaration tables, then body-checks every item. The files registry
/// supplies source text for machine-readable suggestions.
#[must_use]
pub fn type_check(files: &Files, asts: &[Ast]) -> Checked {
    // The bundle built above is the rc's only holder, so this moves the
    // tables out instead of cloning them.
    Rc::unwrap_or_clone(analyze(files, asts).checked)
}

/// The full bidirectional check bundled with the tables later passes read:
/// the package namespace, per-file resolutions, declaration tables, and
/// the typed result. Every `Ty` inside `Checked` was minted by
/// `decls.universe`, so consumers must pass the bundle along unchanged —
/// a second pass over the same sources mints an unrelated universe. The
/// affine pass and the lowering pass consume exactly these.
///
/// Every field of the bundle is a shared handle, so cloning it clones
/// pointers — the query layer hands the bundle out of a memo without
/// copying the namespace — and a consumer holding the bundle keeps the
/// universe its `Ty`s were minted by alive. The trees are shared handles
/// too (`Arc<Ast>` per tree): a process that compiles many members over
/// one ambient (a package graph's member compiles, a query session)
/// serves the ambient's resident tree to every compile without cloning
/// it, and a compile's teardown drops a refcount, never the tree itself.
///
/// The check runs over the derive-expanded trees: the trees the
/// caller hands in are the ones every table is built over, and
/// [`Analyzed::asts`] carries them back, so the lowering pass consumes
/// those, never the caller's originals. Expansion precedes resolution
/// and belongs to the meta layer: a caller with
/// raw trees expands through the derive engine's analyze entries
/// (`ds_meta::analyze`, over shared trees) and hands the expanded trees
/// in. A caller that already resolved through a memo hands that memo's
/// own expanded trees and resolution in through [`analyze_resolved`]
/// instead of resolving again.
pub fn analyze<T>(files: &Files, asts: &[T]) -> Analyzed
where
    T: std::borrow::Borrow<Ast>,
{
    // The trees arrive borrowed, so they copy once into the shared
    // shape; a caller holding the trees by value takes `analyze_owned`
    // and skips this copy.
    let owned: Vec<Arc<Ast>> = asts
        .iter()
        .map(|ast| Arc::new(std::borrow::Borrow::borrow(ast).clone()))
        .collect();
    analyze_owned(files, owned)
}

/// The ownership variant of [`analyze`] for the cold run path: the
/// caller hands the package's derive-expanded trees as shared handles
/// (`Arc::new` moves an owned tree in without copying it), so the
/// bundle adopts them. The expansion itself belongs to the meta layer:
/// a caller with raw trees expands through `ds_meta::analyze_owned` (the
/// derive engine and the expanding analyze entries live there) and
/// hands the result here unchanged.
pub fn analyze_owned(files: &Files, asts: Vec<Arc<Ast>>) -> Analyzed {
    let (package, resolutions, resolve_diags) = crate::resolve_package(&asts);
    analyze_resolved(
        files,
        asts.into(),
        package.into(),
        resolutions.into(),
        resolve_diags,
        Arc::default(),
    )
}

/// The check half of [`analyze`] over pre-resolved trees: builds the
/// declaration tables and body-checks every item, then bundles the
/// caller's own trees, namespace, and resolutions (the shared handles,
/// adopted as-is) with `resolve_diags` merged ahead of the declaration
/// and body classes (the expansion's refusal classes ride with them).
/// The trees must be the ones `package` and `resolutions` were built
/// over — the derive-expanded ones — so a caller holding a resolve
/// memo's value passes its parts here unchanged.
pub fn analyze_resolved(
    files: &Files,
    asts: Arc<[Arc<Ast>]>,
    package: Arc<Package>,
    resolutions: Arc<[Resolutions]>,
    resolve_diags: Vec<Diagnostic>,
    artifacts: Arc<ArtifactSymbols>,
) -> Analyzed {
    let (decls, checked) = check_bodies(
        files,
        &asts[..],
        &package,
        &resolutions[..],
        &resolve_diags,
        None,
    )
    .expect("a fresh build carries no serve to drift");
    let diags = resolve_diags;
    let resolve_diag_count = u32::try_from(diags.len()).expect("diagnostic count fits u32");
    let checked = checked.with_diags(diags);
    Analyzed {
        asts,
        package,
        resolutions,
        decls: Rc::new(decls),
        artifacts,
        checked: Rc::new(checked),
        resolve_diag_count,
        span_files: span_files_of(files),
    }
}

/// [`analyze_owned`] behind a checked-ambient artifact: the ambient
/// member's tree arrives first (already derive-expanded, the blob
/// discipline), its namespace, per-file resolutions, and declaration-side
/// prefix pre-served from the artifact, and the user trees after it,
/// every tree pre-expanded by the caller. `diags` seeds the
/// diagnostics collected ahead of this analyze — the derive
/// expansion's over the trees, when the caller expanded through the
/// meta layer — ahead of the same walk order [`analyze_owned`]
/// produces. The user trees collect and resolve against the served
/// namespace exactly as [`analyze_owned`] would, and every check pass
/// then runs fresh over the full tree list: this artifact slice serves
/// none of the hard tables or body facts, so the ambient's signatures,
/// instances, and bodies check against the blob-served trees as always,
/// only against the served universe and namespace. The served prefix's
/// ids hold by the mint-determinism pin, so user ids continue after it
/// exactly as in a fresh analyze.
pub fn analyze_served(
    files: &Files,
    asts: Vec<Arc<Ast>>,
    package: Package,
    resolutions: Vec<Resolutions>,
    served: decls::ServedDecls,
    diags: Vec<Diagnostic>,
) -> Analyzed {
    analyze_served_over(
        files,
        asts,
        package,
        resolutions,
        served,
        diags,
        None,
        Arc::default(),
    )
}

/// [`analyze_served`] with import surfaces linked: the link pass
/// runs over every tree of the unit between collection and resolution,
/// so an import the graph serves validates and binds exactly as the
/// fresh path's does.
pub fn analyze_served_linked(
    files: &Files,
    asts: Vec<Arc<Ast>>,
    package: Package,
    resolutions: Vec<Resolutions>,
    served: decls::ServedDecls,
    diags: Vec<Diagnostic>,
    imports: &crate::import::ImportGraph,
) -> Analyzed {
    analyze_served_over(
        files,
        asts,
        package,
        resolutions,
        served,
        diags,
        Some(imports),
        Arc::new(imports.artifacts().clone()),
    )
}

fn analyze_served_over(
    files: &Files,
    asts: Vec<Arc<Ast>>,
    package: Package,
    resolutions: Vec<Resolutions>,
    served: decls::ServedDecls,
    diags: Vec<Diagnostic>,
    imports: Option<&crate::import::ImportGraph>,
    artifacts: Arc<ArtifactSymbols>,
) -> Analyzed {
    let mut diags = diags;
    // The diagnostics seeded ahead of this call (the derive expansion's
    // over the trees) outlive the fallback below; the collection,
    // linking, and resolution diags the serve path produces rebuild
    // over the same trees when the serve refuses.
    let seed_len = diags.len();
    let mut package = package;
    assert!(
        resolutions.len() <= asts.len(),
        "one served resolution table per leading served tree, at most one per tree"
    );
    // The served trees never walk `add_file` in the member compile:
    // their own call shapes seed the inventory ahead of the member
    // files' collection, the call-formed-value gate's read spanning the
    // ambient's text too. The fresh fallback below re-collects every
    // tree through `add_file`, whose own seeding covers them there.
    for ast in &asts[..resolutions.len()] {
        package.note_call_forms(ast);
    }
    for ast in &asts[resolutions.len()..] {
        diags.extend(package.add_file(ast));
    }
    if let Some(imports) = imports {
        // The link pass runs over every tree of the unit, the served
        // trees too: the artifact carries no link-pass state (the
        // foreign map, the per-file bindings, the module refs are all
        // re-derived from the caller's fresh graph), and a served tree's
        // import-bound defs register at the same tail ids its served
        // resolutions name, so the re-run re-lands them and every later
        // pass sees the compile's own link facts exactly like the fresh
        // path's. A served tree with no imports (the ambient member) the
        // pass scans and skips.
        let trees: Vec<&Ast> = asts.iter().map(|ast| &**ast).collect();
        diags.extend(package.link_imports(&trees, imports));
    }
    let mut tables = resolutions;
    for ast in &asts[tables.len()..] {
        let (uses, mut file_diags) = package.resolve(ast);
        tables.push(uses);
        diags.append(&mut file_diags);
    }
    let checked = check_bodies(
        files,
        &asts[..],
        &package,
        &tables[..],
        &diags,
        Some(served),
    );
    let (decls, checked) = if let Ok(pair) = checked {
        pair
    } else {
        // The serve drifted: a name-addressed row refused to resolve
        // over this compile's own universe (a corrupt or foreign
        // artifact, a walk the rows' raw ids did not reproduce). The
        // artifact is a pure cache, so the analyze falls back to the
        // fully fresh path — re-collect, re-link, re-resolve, and
        // rebuild every declaration over the same trees — paying
        // the fresh cost once instead of serving a wrong fact.
        let mut fresh_package = Package::new();
        let trees: Vec<&Ast> = asts.iter().map(|ast| &**ast).collect();
        diags.truncate(seed_len);
        for ast in &trees {
            diags.extend(fresh_package.add_file(ast));
        }
        if let Some(imports) = imports {
            diags.extend(fresh_package.link_imports(&trees, imports));
        }
        let mut fresh_tables = Vec::new();
        for ast in &trees {
            let (uses, mut file_diags) = fresh_package.resolve(ast);
            fresh_tables.push(uses);
            diags.append(&mut file_diags);
        }
        package = fresh_package;
        tables = fresh_tables;
        let (decls, checked) = check_bodies(files, &asts[..], &package, &tables[..], &diags, None)
            .expect("a fresh build carries no serve to drift");
        (decls, checked)
    };
    let resolve_diag_count = u32::try_from(diags.len()).expect("diagnostic count fits u32");
    let checked = checked.with_diags(diags);
    Analyzed {
        asts: asts.into(),
        package: package.into(),
        resolutions: tables.into(),
        decls: Rc::new(decls),
        artifacts,
        checked: Rc::new(checked),
        resolve_diag_count,
        span_files: span_files_of(files),
    }
}

/// The declaration and body half of the check the analyze entries
/// bundle: the declaration tables the affine pass reads beside the
/// checked result.
/// Iterates `asts` and `resolutions` positionally: the files a caller
/// registers may leave holes in the file-id space (unparseable files
/// contribute no tree), so positions — not file ids — align the two.
/// `served` carries the checked-ambient prefix's declaration tables when
/// the caller analyzed through [`analyze_served`]. A drift refusal
/// answers [`Err`] with the count of diagnostics the serve-path's own
/// collection produced ahead of this pass, so the caller can fall back
/// to the fresh collection over the same trees — the artifact is a
/// pure cache, and a refused serve never serves a wrong fact.
#[allow(clippy::too_many_lines)]
fn check_bodies<T>(
    files: &Files,
    asts: &[T],
    package: &Package,
    resolutions: &[Resolutions],
    ahead: &[Diagnostic],
    served: Option<decls::ServedDecls>,
) -> Result<(Decls, Checked), ()>
where
    T: std::borrow::Borrow<Ast>,
{
    let trees: Vec<&Ast> = asts.iter().map(std::borrow::Borrow::borrow).collect();
    let (mut decls, mut diags) = decls::build_over(package, &trees, served).map_err(|_| ())?;
    let reported = ReportedSpans::new(ahead.iter().chain(diags.iter()));
    let res_by_file = FilePositions::new(&trees);
    let mut def_types = FxHashMap::default();
    let mut binders = FxHashMap::default();
    let mut self_fns = FxHashSet::default();
    let mut expr_types = FxHashMap::default();
    let mut generic_calls = FxHashMap::default();
    let mut trait_calls = FxHashMap::default();
    let mut inherent_calls = FxHashMap::default();
    let mut field_calls = FxHashSet::default();
    let mut method_selections: FxHashMap<Span, MethodId> = FxHashMap::default();
    let mut member_call_params: FxHashMap<Span, Vec<Ty>> = FxHashMap::default();
    let mut member_call_param_rows: FxHashMap<Span, Vec<Vec<Ty>>> = FxHashMap::default();
    let mut member_call_clauses: FxHashMap<Span, Vec<Ty>> = FxHashMap::default();
    let mut call_params: FxHashMap<Span, Vec<Ty>> = FxHashMap::default();
    let mut place_stores: FxHashMap<Span, PlaceStore> = FxHashMap::default();
    let mut inherent_call_bounds: FxHashMap<Span, InherentCallBounds> = FxHashMap::default();
    let mut generic_call_bounds: FxHashMap<Span, GenericCallBounds> = FxHashMap::default();
    let mut is_tests = FxHashMap::default();
    let mut directed_tags: FxHashMap<Span, TypeId> = FxHashMap::default();
    let mut handler_handled: FxHashMap<Span, Ty> = FxHashMap::default();
    let mut hole_show_dispatches: FxHashMap<Span, MethodId> = FxHashMap::default();
    let mut comptime_records: FxHashMap<(Vec<u32>, Span), CopyRecords> = FxHashMap::default();
    let mut comptime_loops: FxHashMap<Span, ComptimeLoop> = FxHashMap::default();
    let mut instance_records: ComptimeInstanceRecords = FxHashMap::default();
    let mut instance_loops: FxHashMap<(InstanceBody, Rc<Vec<Ty>>, Span), ComptimeLoop> =
        FxHashMap::default();
    let mut nested_loops: FxHashMap<(Option<InstanceScope>, Vec<u32>, Span), ComptimeLoop> =
        FxHashMap::default();
    let mut comptime_sites: FxHashMap<Span, Vec<(InstanceBody, Vec<Ty>)>> = FxHashMap::default();
    for (ast, res) in trees.iter().zip(resolutions) {
        let mut bodies = Bodies {
            files,
            trees: &trees[..],
            package,
            res,
            resolutions,
            reported: &reported,
            res_by_file: &res_by_file,
            file: Some(ast.file),
            decls: &mut decls,
            def_types: &mut def_types,
            binders: &mut binders,
            self_fns: &mut self_fns,
            expr_types: &mut expr_types,
            generic_calls: &mut generic_calls,
            trait_calls: &mut trait_calls,
            inherent_calls: &mut inherent_calls,
            field_calls: &mut field_calls,
            inherent_call_bounds: &mut inherent_call_bounds,
            generic_call_bounds: &mut generic_call_bounds,
            is_tests: &mut is_tests,
            directed_tags: &mut directed_tags,
            handler_handled: &mut handler_handled,
            hole_show_dispatches: &mut hole_show_dispatches,
            comptime_records: &mut comptime_records,
            comptime_loops: &mut comptime_loops,
            comptime_instance_records: &mut instance_records,
            comptime_instance_loops: &mut instance_loops,
            comptime_nested_loops: &mut nested_loops,
            comptime_sites: &mut comptime_sites,
            member_lambdas: FxHashMap::default(),
            borrowed_box_gets: FxHashSet::default(),
            instance: None,
            method_selections: &mut method_selections,
            member_call_params: &mut member_call_params,
            member_call_param_rows: &mut member_call_param_rows,
            member_call_clauses: &mut member_call_clauses,
            call_params: &mut call_params,
            place_stores: &mut place_stores,
            diags: Vec::new(),
            linear_vars: FxHashMap::default(),
            locals: ScopedMap::default(),
            for_iters: Vec::new(),
            nursery_scopes: Vec::new(),
            spawn_answers: Vec::new(),
            spawn_depth: 0,
            spawn_frames: Vec::new(),
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            refined: ScopedMap::default(),
            stale_narrows: FxHashMap::default(),
            type_vars: Vec::new(),
            assumptions: Vec::new(),
            assumption_marks: Vec::new(),
            ret: None,
            ret_unresolved: false,
            loop_depth: 0,
            loop_breaks: Vec::new(),
            frame_depth: 0,
            cond_depth: 0,
            visiting: Vec::new(),
            solve_reported: false,
            solve_span: None,
            pattern_label_reported: false,
            value_pos: true,
            expected_ty_span: None,
            comptime: ComptimeCtx::default(),
        };
        bodies.file(ast);
        diags.append(&mut bodies.diags);
    }
    // The import-bound functions' checked types: a foreign def has
    // no tree to walk, so its fn type mints here from the surface's
    // written signature — the same fn typing every later consumer reads
    // (the lowerer's parameter-word reads, a value use's fn typing). The
    // link pass already refused a signature naming a type this package
    // cannot spell, and a foreign def no use reaches mints quietly.
    {
        let empty_res = Resolutions::from_uses(Vec::new());
        let empty_tables: Vec<Resolutions> = Vec::new();
        let no_files = FilePositions(Vec::new());
        let mut bodies = Bodies {
            files,
            trees: &trees[..],
            package,
            res: &empty_res,
            resolutions: &empty_tables,
            reported: &reported,
            res_by_file: &no_files,
            file: None,
            decls: &mut decls,
            def_types: &mut def_types,
            binders: &mut binders,
            self_fns: &mut self_fns,
            expr_types: &mut expr_types,
            generic_calls: &mut generic_calls,
            trait_calls: &mut trait_calls,
            inherent_calls: &mut inherent_calls,
            field_calls: &mut field_calls,
            inherent_call_bounds: &mut inherent_call_bounds,
            generic_call_bounds: &mut generic_call_bounds,
            is_tests: &mut is_tests,
            directed_tags: &mut directed_tags,
            handler_handled: &mut handler_handled,
            hole_show_dispatches: &mut hole_show_dispatches,
            comptime_records: &mut comptime_records,
            comptime_loops: &mut comptime_loops,
            comptime_instance_records: &mut instance_records,
            comptime_instance_loops: &mut instance_loops,
            comptime_nested_loops: &mut nested_loops,
            comptime_sites: &mut comptime_sites,
            member_lambdas: FxHashMap::default(),
            borrowed_box_gets: FxHashSet::default(),
            instance: None,
            method_selections: &mut method_selections,
            member_call_params: &mut member_call_params,
            member_call_param_rows: &mut member_call_param_rows,
            member_call_clauses: &mut member_call_clauses,
            call_params: &mut call_params,
            place_stores: &mut place_stores,
            diags: Vec::new(),
            linear_vars: FxHashMap::default(),
            locals: ScopedMap::default(),
            for_iters: Vec::new(),
            nursery_scopes: Vec::new(),
            spawn_answers: Vec::new(),
            spawn_depth: 0,
            spawn_frames: Vec::new(),
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            refined: ScopedMap::default(),
            stale_narrows: FxHashMap::default(),
            type_vars: Vec::new(),
            assumptions: Vec::new(),
            assumption_marks: Vec::new(),
            ret: None,
            ret_unresolved: false,
            loop_depth: 0,
            loop_breaks: Vec::new(),
            frame_depth: 0,
            cond_depth: 0,
            visiting: Vec::new(),
            solve_reported: false,
            solve_span: None,
            pattern_label_reported: false,
            value_pos: true,
            expected_ty_span: None,
            comptime: ComptimeCtx::default(),
        };
        let mut linked: Vec<DefId> = package.foreign().keys().copied().collect();
        linked.sort_by_key(|def| def.index());
        let mut linked_types = Vec::with_capacity(linked.len());
        for def in linked {
            let Some(entry) = package.foreign().get(&def) else {
                continue;
            };
            let Some(sig) = &entry.sig else {
                continue;
            };
            // A generic signature mints its own variables and solves
            // under them — the same spelling an own-package generic fn's
            // def type carries: the declaration's written parameter
            // names name the variables, which a call site's structural
            // matching and the template replay's substitution both key.
            let ty = if sig.generics.is_empty() {
                bodies.fn_atom_of(sig).ty
            } else {
                let mut subst = FxHashMap::default();
                for param in &sig.generics {
                    let var = bodies.mint_var(&param.name);
                    if let Ok(var_ty) = bodies.decls.universe.atom_ty(var) {
                        subst.insert(param.name.clone(), var_ty);
                    }
                }
                let mut param_tys = Vec::with_capacity(sig.params.len());
                for param in &sig.params {
                    param_tys.push(
                        param
                            .ty
                            .as_ref()
                            .and_then(|t| bodies.solve_with(t, &subst, &sig.generics))
                            .unwrap_or_else(|| bodies.empty()),
                    );
                }
                let ret = sig
                    .ret
                    .as_ref()
                    .and_then(|r| bodies.solve_with(r, &subst, &sig.generics))
                    .unwrap_or_else(|| bodies.unit());
                bodies.fn_atom_of_solved(&param_tys, ret)
            };
            linked_types.push((def, ty));
        }
        def_types.extend(linked_types);
    }
    // The solved signatures of every struct application and the per-case
    // facts of every enum application: the whole package's resolution is
    // done, so every minted application atom is final and its
    // constructor's shape is installed. The lowering pass shapes the
    // applications' values through these tables.
    decls::record_applications(package, &mut decls);
    // The per-instance `for comptime` expansions: every solved call site
    // entering a fn whose body holds a loop over the fn's own type
    // variable re-walks that body under its own substitution, the
    // copies' facts landing in the instance tables. The worklist takes
    // the nested sites each walk re-records (a generic callee entered
    // through the walked body), so instances compose.
    let mut instance_tables = InstanceTables {
        comptime_loops,
        sites: comptime_sites,
        instance_records: FxHashMap::default(),
        instance_loops: FxHashMap::default(),
        nested_loops,
        self_fns,
    };
    let reported = ReportedSpans::new(ahead.iter().chain(diags.iter()));
    let instance_diags = expand_comptime_instances(
        files,
        &trees[..],
        package,
        resolutions,
        &reported,
        &mut decls,
        &def_types,
        &mut instance_tables,
    );
    diags.extend(instance_diags);
    Ok((decls, Checked {
        diags,
        def_types,
        binders,
        self_fns: instance_tables.self_fns,
        expr_types,
        generic_calls,
        trait_calls,
        hole_show_dispatches,
        inherent_calls,
        field_calls,
        inherent_call_bounds,
        generic_call_bounds,
        is_tests,
        directed_tags,
        handler_handled,
        comptime_records,
        comptime_loops: instance_tables.comptime_loops,
        comptime_instance_records: instance_tables.instance_records,
        comptime_instance_loops: instance_tables.instance_loops,
        comptime_nested_loops: instance_tables.nested_loops,
        method_selections,
        member_call_params,
        member_call_param_rows,
        member_call_clauses,
        call_params,
        place_stores,
    }))
}

/// The comptime instance tables the per-instance expansion fills: the
/// loops and call sites the walks recorded and the expansion re-records
/// under, and the instance outputs the lowering reads back. The analysis
/// assembles the bundle from its walks, hands the expansion one
/// `&mut`, and lifts the real tables into [`Checked`] after; the site
/// table itself dies with the analysis, its worklist serving the
/// expansion alone.
struct InstanceTables {
    comptime_loops: FxHashMap<Span, ComptimeLoop>,
    sites: FxHashMap<Span, Vec<(InstanceBody, Vec<Ty>)>>,
    instance_records: ComptimeInstanceRecords,
    instance_loops: FxHashMap<(InstanceBody, Rc<Vec<Ty>>, Span), ComptimeLoop>,
    nested_loops: FxHashMap<(Option<InstanceScope>, Vec<u32>, Span), ComptimeLoop>,
    self_fns: FxHashSet<Span>,
}

/// The instance expansions one free generic body plans. The cap mirrors
/// the lowering's own per-body instance bound: a self-entering recursion
/// over a growing shape refuses typed instead of expanding without end.
const MAX_INSTANCE_EXPANSIONS: usize = 256;

/// The ambient failure taxonomy's four tag names, one shared row: every
/// reader resolves the names through the type namespace
/// (`Package::lookup_type`), so a script's own shadowing of a name reads
/// exactly as a written annotation would, and the taxonomy's membership
/// has one spelling.
pub(in crate::type_of) const FAILURE_TAXONOMY: [&str; 4] =
    ["io_err", "net_err", "parse_err", "utf8_err"];

/// Whether `ty` names no minted type variable anywhere in its shape: a
/// solved argument the expansion worklist can walk, and an impl head the
/// affine pass can drive a default body's receiver fact from.
pub(crate) fn names_no_variable(universe: &crate::Universe, ty: Ty) -> bool {
    universe
        .members(ty)
        .iter()
        .all(|&atom| atom_is_concrete(universe, atom))
}

fn atom_is_concrete(universe: &crate::Universe, atom: TypeId) -> bool {
    let Ok(decl) = universe.atom_decl(atom) else {
        return false;
    };
    if decl.name.starts_with('$') {
        return false;
    }
    match &decl.kind {
        AtomKind::Apply(_, args) => args.iter().all(|&ty| names_no_variable(universe, ty)),
        AtomKind::Tuple(elements) => elements
            .iter()
            .all(|&atom| atom_is_concrete(universe, atom)),
        AtomKind::FnSig(params, ret) => {
            params.iter().all(|&ty| names_no_variable(universe, ty))
                && names_no_variable(universe, *ret)
        },
        AtomKind::Unit | AtomKind::Struct(_) | AtomKind::Enum(_) | AtomKind::Reserved => true,
    }
}

/// The lambda body one declared free fn's definition names: the
/// top-level Local item whose binder spans the definition's own name
/// occurrence (the same occurrence collection registered).
fn fn_lambda<'a>(trees: &[&'a Ast], package: &Package, def: DefId) -> Option<(&'a Ast, &'a Expr)> {
    let entry = package.def(def);
    let positions = FilePositions::new(trees);
    let ast = trees[positions.get(entry.span.file)?];
    let items = ast.blocks.iter().flat_map(|block| &block.items);
    let mut by_name = None;
    for item in items {
        let ItemKind::Local(local) = &item.kind else {
            continue;
        };
        let Pattern::Binding { span, name, .. } = &local.pat else {
            continue;
        };
        if *span == entry.span {
            return match &local.init {
                Expr::Lambda { .. } => Some((ast, &local.init)),
                _ => None,
            };
        }
        if name.name == entry.name && matches!(local.init, Expr::Lambda { .. }) {
            by_name = Some(&local.init);
        }
    }
    by_name.map(|lambda| (ast, lambda))
}

/// The span one expansion key's body occupies: a free fn's lambda, or a
/// member's declared body block.
fn walked_body_span(
    trees: &[&Ast],
    positions: &FilePositions,
    package: &Package,
    body: &InstanceBody,
) -> Option<Span> {
    match body {
        InstanceBody::Fn(def) => fn_lambda(trees, package, *def).map(|(_, lambda)| lambda.span()),
        InstanceBody::Member { impl_site, member } => {
            member_lambda(trees, positions, *impl_site, member)
                .and_then(|(_, decl)| decl.body())
                .map(|body| body.span)
        },
    }
}

/// The bodies the expansion worklist walks for reachability alone: every
/// body holding a per-instance loop, plus every body whose span contains
/// a recorded site into one of those (transitive through generic calls).
/// A transit body's walk holds no expansion of its own; it re-records its
/// nested sites under the entering shape's substitution, which is what
/// the fresh-site diff queues the nested expansion from. Member dispatch
/// sites record only under concrete shapes, so a chain whose only link is
/// such a site inside a not-yet-walked body stays outside this set until
/// a walk of its own records the edge.
fn transit_walk_bodies(
    trees: &[&Ast],
    positions: &FilePositions,
    package: &Package,
    sites: &FxHashMap<Span, Vec<(InstanceBody, Vec<Ty>)>>,
    per_instance: &[Span],
) -> FxHashSet<InstanceBody> {
    // Every distinct recorded callee resolves to its span once; the sort
    // keeps the edge scan independent of the table's iteration order.
    let mut candidates: Vec<(InstanceBody, Span)> = Vec::new();
    let mut resolved: FxHashSet<InstanceBody> = FxHashSet::default();
    for rows in sites.values() {
        for (body, _) in rows {
            if resolved.insert(body.clone())
                && let Some(span) = walked_body_span(trees, positions, package, body)
            {
                candidates.push((body.clone(), span));
            }
        }
    }
    candidates.sort_by_key(|(_, span)| (span.file.as_u32(), span.start, span.end));
    let holds_loop = |span: Span| {
        per_instance.iter().any(|&loop_span| {
            loop_span.file == span.file
                && loop_span.start >= span.start
                && loop_span.end <= span.end
        })
    };
    // Reverse edges, callee to caller: a site's caller is the innermost
    // candidate body containing its span.
    let mut callers: FxHashMap<InstanceBody, Vec<InstanceBody>> = FxHashMap::default();
    for (span, rows) in sites {
        for (callee, _) in rows {
            let owner = candidates
                .iter()
                .filter(|(_, at)| {
                    span.file == at.file && span.start >= at.start && span.end <= at.end
                })
                .max_by_key(|(_, at)| (at.start, std::cmp::Reverse(at.end)));
            if let Some((owner, _)) = owner {
                callers
                    .entry(callee.clone())
                    .or_default()
                    .push(owner.clone());
            }
        }
    }
    let mut transit: FxHashSet<InstanceBody> = FxHashSet::default();
    let mut spread: Vec<InstanceBody> = Vec::new();
    for (body, span) in &candidates {
        if holds_loop(*span) && transit.insert(body.clone()) {
            spread.push(body.clone());
        }
    }
    while let Some(needed) = spread.pop() {
        for caller in callers.get(&needed).into_iter().flatten() {
            if transit.insert(caller.clone()) {
                spread.push(caller.clone());
            }
        }
    }
    transit
}

/// One member body's declaring item: the generic scope its body walks
/// under, plus the member fn itself.
#[derive(Clone, Copy)]
enum MemberDecl<'a> {
    Impl {
        imp: &'a ImplDecl,
        fn_decl: &'a FnDecl,
    },
    Trait {
        tr: &'a TraitDecl,
        fn_decl: &'a FnDecl,
    },
}

impl<'a> MemberDecl<'a> {
    fn fn_decl(&self) -> &'a FnDecl {
        match self {
            Self::Impl { fn_decl, .. } | Self::Trait { fn_decl, .. } => fn_decl,
        }
    }

    fn body(&self) -> Option<&'a BlockExpr> {
        self.fn_decl().body.as_ref()
    }
}

/// The body one expansion walk enters: a free generic fn's lambda, or a
/// generic member's declared body.
enum WalkBody<'a> {
    Fn(&'a Expr),
    Member(MemberDecl<'a>),
}

/// The member body one `InstanceBody::Member` key names: the impl item at
/// `impl_site` (or the trait whose own name span keys a declared default
/// body), its member fn by name. The body block rides the fn
/// declaration.
fn member_lambda<'a>(
    trees: &[&'a Ast],
    positions: &FilePositions,
    impl_site: Span,
    member: &str,
) -> Option<(&'a Ast, MemberDecl<'a>)> {
    let ast = trees[positions.get(impl_site.file)?];
    for item in ast.blocks.iter().flat_map(|block| &block.items) {
        match &item.kind {
            ItemKind::Impl(imp) if item.span == impl_site => {
                let fn_decl = imp.fns.iter().find(|f| f.name.name == member)?;
                return Some((ast, MemberDecl::Impl { imp, fn_decl }));
            },
            ItemKind::Trait(tr) if tr.name.span == impl_site => {
                let fn_decl = tr.members.iter().find_map(|entry| match entry {
                    TraitMember::Fn(f) if f.name.name == member && f.body.is_some() => Some(&**f),
                    _ => None,
                })?;
                return Some((ast, MemberDecl::Trait { tr, fn_decl }));
            },
            _ => {},
        }
    }
    None
}

impl<'a> Bodies<'a> {
    /// The member's declaring item over the walk's own trees, memoized
    /// per declaring span and member name: every solved member dispatch
    /// site seeds through this lookup, so the declaring file's item scan
    /// runs once per pair per walk.
    pub(in crate::type_of) fn member_decl_at(
        &mut self,
        impl_site: Span,
        member: &str,
    ) -> Option<(&'a Ast, MemberDecl<'a>)> {
        let key = (impl_site, member.to_owned());
        if let Some(found) = self.member_lambdas.get(&key).copied() {
            return found;
        }
        let found = member_lambda(self.trees, self.res_by_file, impl_site, member);
        self.member_lambdas.insert(key, found);
        found
    }
}

/// The per-instance `for comptime` expansions: every solved call site
/// entering a body whose own per-instance loop walks a type variable
/// re-walks that body under the site's substitution, the copies' checked
/// facts landing in the instance tables keyed by the walked body's
/// identity (a free fn's definition, or an impl member's item span plus
/// name) and solved arguments. The worklist takes the nested sites each
/// walk re-records (a generic callee entered through the walked body), so
/// instances compose. A walk's body-wide facts run to scratch tables —
/// the once-check's variable-typed rows are the ones every instance reads
/// through the lowering's lens — and a written loop inside the walked
/// body records its copies into the instance tables too, its projection
/// never having depended on the walked variable. The walks' diagnostics
/// dedupe by (code, primary span) across sites, first wins: two
/// instances checking the same source line re-derive the same refusal.
#[allow(clippy::too_many_arguments)]
fn expand_comptime_instances(
    files: &Files,
    trees: &[&Ast],
    package: &Package,
    resolutions: &[Resolutions],
    reported: &ReportedSpans,
    decls: &mut Decls,
    def_types: &FxHashMap<DefId, Ty>,
    tables: &mut InstanceTables,
) -> Vec<Diagnostic> {
    let per_instance: Vec<Span> = tables
        .comptime_loops
        .iter()
        .filter(|(_, info)| info.per_instance.is_some())
        .map(|(&span, _)| span)
        .collect();
    if per_instance.is_empty() {
        return Vec::new();
    }
    // Sites seeded in walk order; each walk's own nested sites join in
    // span order, so the expansions, their atom mints, and the merged
    // diagnostics stay deterministic run to run.
    let mut seen: HashSet<(InstanceBody, Vec<Ty>)> = HashSet::new();
    let mut queue: Vec<(InstanceBody, Rc<Vec<Ty>>)> = Vec::new();
    let mut seeded: Vec<Span> = tables.sites.keys().copied().collect();
    seeded.sort_by_key(|span| (span.file.as_u32(), span.start));
    for span in seeded {
        let Some(rows) = tables.sites.get(&span) else {
            continue;
        };
        for (body, args) in rows {
            if seen.insert((body.clone(), args.clone()))
                && args
                    .iter()
                    .all(|&ty| names_no_variable(&decls.universe, ty))
            {
                queue.push((body.clone(), Rc::new(args.clone())));
            }
        }
    }
    let positions = FilePositions::new(trees);
    // The transit walks: a body holding no per-instance loop of its own
    // can still enter one through a call its body makes, and only a walk
    // under the entry's substitution re-records that nested site with the
    // arguments the fresh-site diff queues the real expansion from.
    // Reverse reachability over the recorded sites' static edges (each
    // site span sits in its enclosing walked body) picks the set, so a
    // chain of generic wrappers composes while a recursion the loop never
    // reaches plans no walk.
    let transit = transit_walk_bodies(trees, &positions, package, &tables.sites, &per_instance);
    let mut diags: Vec<Diagnostic> = Vec::new();
    let mut seen_diags: HashSet<(ErrorCode, Option<Span>)> = HashSet::new();
    let mut walked = 0usize;
    let mut at = 0usize;
    while at < queue.len() {
        let (body, args) = queue[at].clone();
        at += 1;
        let (ast, walk) = match &body {
            InstanceBody::Fn(def) => {
                let Some((ast, lambda)) = fn_lambda(trees, package, *def) else {
                    continue;
                };
                (ast, WalkBody::Fn(lambda))
            },
            InstanceBody::Member { impl_site, member } => {
                let Some((ast, decl)) = member_lambda(trees, &positions, *impl_site, member) else {
                    continue;
                };
                (ast, WalkBody::Member(decl))
            },
        };
        let Some(body_span) = (match &walk {
            WalkBody::Fn(lambda) => Some(lambda.span()),
            WalkBody::Member(decl) => decl.body().map(|body| body.span),
        }) else {
            continue;
        };
        // Only bodies holding a per-instance loop expand; a transit body
        // walks so its nested sites re-record under the entry's
        // substitution and the diff queues the real expansion. The
        // containment test stays first: it also serves loop-holding
        // bodies the reachability above never saw (a walk-discovered
        // member site's callee).
        if !per_instance.iter().any(|&span| {
            span.file == body_span.file
                && span.start >= body_span.start
                && span.end <= body_span.end
        }) && !transit.contains(&body)
        {
            continue;
        }
        walked += 1;
        if walked > MAX_INSTANCE_EXPANSIONS {
            diags.push(
                Diagnostic::error(
                    ErrorCode::InferenceFailed,
                    "a generic fn instantiates itself without end: its per-instance `fields` loop \
                     keeps entering new shapes"
                        .to_owned(),
                )
                .with_primary(body_span, "the expansion never reaches a fixed point"),
            );
            break;
        }
        let Some(position) = positions.get(ast.file) else {
            continue;
        };
        let res = &resolutions[position];
        // Scratch body-wide tables: reads seed from the once-check's
        // rows, writes die with the walk. `comptime_records` joins them
        // (the instance walk's written-loop copies land under the
        // instance key), `comptime_loops` stays the real table (the
        // walk re-projects written loops to identical rows), and the
        // per-instance tables plus the site table are the real ones the
        // lowering and the worklist read.
        let mut scratch_def_types = def_types.clone();
        let mut scratch_binders = FxHashMap::default();
        let mut scratch_expr_types = FxHashMap::default();
        let mut scratch_generic_calls = FxHashMap::default();
        let mut scratch_trait_calls = FxHashMap::default();
        let mut scratch_hole_show = FxHashMap::default();
        let mut scratch_inherent_calls = FxHashMap::default();
        let mut scratch_field_calls = FxHashSet::default();
        let mut scratch_inherent_bounds = FxHashMap::default();
        let mut scratch_generic_bounds = FxHashMap::default();
        let mut scratch_is_tests = FxHashMap::default();
        let mut scratch_directed_tags = FxHashMap::default();
        let mut scratch_handler = FxHashMap::default();
        let mut scratch_member_params = FxHashMap::default();
        let mut scratch_member_param_rows: FxHashMap<Span, Vec<Vec<Ty>>> = FxHashMap::default();
        let mut scratch_member_clauses: FxHashMap<Span, Vec<Ty>> = FxHashMap::default();
        let mut scratch_method_selections = FxHashMap::default();
        let mut scratch_place_stores = FxHashMap::default();
        let mut scratch_call_params: FxHashMap<Span, Vec<Ty>> = FxHashMap::default();
        let mut scratch_comptime_records: FxHashMap<(Vec<u32>, Span), CopyRecords> =
            FxHashMap::default();
        // The re-solve diff keys by the site's solved facts, not its
        // span alone: two caller expansions walking the same call
        // re-record it with different solved arguments, and each new
        // (callee, args) pair owes its own expansion — a span-keyed
        // snapshot would never re-queue the second shape's callee, the
        // instance tables then missing the rows its lowering reads.
        let sites_before: HashSet<(Span, InstanceBody, Vec<Ty>)> = tables
            .sites
            .iter()
            .flat_map(|(&span, rows)| {
                rows.iter()
                    .map(move |(body, args)| (span, body.clone(), args.clone()))
            })
            .collect();
        let mut bodies = Bodies {
            files,
            trees,
            package,
            res,
            resolutions,
            reported,
            res_by_file: &positions,
            file: Some(ast.file),
            decls,
            def_types: &mut scratch_def_types,
            binders: &mut scratch_binders,
            self_fns: &mut tables.self_fns,
            expr_types: &mut scratch_expr_types,
            generic_calls: &mut scratch_generic_calls,
            trait_calls: &mut scratch_trait_calls,
            inherent_calls: &mut scratch_inherent_calls,
            field_calls: &mut scratch_field_calls,
            inherent_call_bounds: &mut scratch_inherent_bounds,
            generic_call_bounds: &mut scratch_generic_bounds,
            is_tests: &mut scratch_is_tests,
            directed_tags: &mut scratch_directed_tags,
            handler_handled: &mut scratch_handler,
            hole_show_dispatches: &mut scratch_hole_show,
            comptime_records: &mut scratch_comptime_records,
            comptime_loops: &mut tables.comptime_loops,
            comptime_instance_records: &mut tables.instance_records,
            comptime_instance_loops: &mut tables.instance_loops,
            comptime_nested_loops: &mut tables.nested_loops,
            comptime_sites: &mut tables.sites,
            member_lambdas: FxHashMap::default(),
            borrowed_box_gets: FxHashSet::default(),
            method_selections: &mut scratch_method_selections,
            member_call_params: &mut scratch_member_params,
            member_call_param_rows: &mut scratch_member_param_rows,
            member_call_clauses: &mut scratch_member_clauses,
            call_params: &mut scratch_call_params,
            place_stores: &mut scratch_place_stores,
            diags: Vec::new(),
            linear_vars: FxHashMap::default(),
            locals: ScopedMap::default(),
            for_iters: Vec::new(),
            nursery_scopes: Vec::new(),
            spawn_answers: Vec::new(),
            spawn_depth: 0,
            spawn_frames: Vec::new(),
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            refined: ScopedMap::default(),
            stale_narrows: FxHashMap::default(),
            type_vars: Vec::new(),
            assumptions: Vec::new(),
            assumption_marks: Vec::new(),
            ret: None,
            ret_unresolved: false,
            loop_depth: 0,
            loop_breaks: Vec::new(),
            frame_depth: 0,
            cond_depth: 0,
            visiting: Vec::new(),
            solve_reported: false,
            solve_span: None,
            pattern_label_reported: false,
            value_pos: true,
            expected_ty_span: None,
            comptime: ComptimeCtx::default(),
            instance: Some(InstanceRun {
                body: body.clone(),
                args: Rc::clone(&args),
            }),
        };
        match &walk {
            WalkBody::Fn(lambda) => bodies.instance_fn_body(lambda, &args),
            WalkBody::Member(decl) => bodies.instance_member_body(decl, &args),
        }
        let mut walk_diags = std::mem::take(&mut bodies.diags);
        // The nested sites the walk re-recorded (a span whose rows grew
        // a shape it did not hold before counts), as (span, callee,
        // solved arguments) triples in walk order, stable-sorted by span.
        let mut fresh: Vec<(Span, InstanceBody, Vec<Ty>)> = tables
            .sites
            .iter()
            .flat_map(|(&span, rows)| {
                let before = &sites_before;
                rows.iter()
                    .filter(move |(body, args)| {
                        !before.contains(&(span, body.clone(), args.clone()))
                    })
                    .map(move |(body, args)| (span, body.clone(), args.clone()))
            })
            .collect();
        fresh.sort_by_key(|(span, ..)| (span.file.as_u32(), span.start));
        for (_, callee, callee_args) in fresh {
            if seen.insert((callee.clone(), callee_args.clone()))
                && callee_args
                    .iter()
                    .all(|&ty| names_no_variable(&decls.universe, ty))
            {
                queue.push((callee.clone(), Rc::new(callee_args.clone())));
            }
        }
        for diag in walk_diags.drain(..) {
            let key = (diag.code, diag.labels.first().map(|label| label.span));
            if seen_diags.insert(key) {
                diags.push(diag);
            }
        }
    }
    diags
}

/// The resolved graph's bound artifacts: artifact name to its
/// installed library's exported C symbols, in enumeration order.
pub type ArtifactSymbols = std::collections::BTreeMap<String, Arc<Vec<String>>>;

/// The bundle's span facts: one row per registered file, indexed by raw
/// file id.
fn span_files_of(files: &Files) -> Arc<[ds_diag::FileSpans]> {
    (0..files.len())
        .map(|at| files.file_spans(FileId::new(u32::try_from(at).expect("file count fits u32"))))
        .collect()
}

/// The tables of one analyzed package; see [`analyze`]. Every field is a
/// shared handle, so cloning the bundle clones pointers — the query layer
/// hands it out of a memo without copying the namespace — and a consumer
/// holding the bundle keeps the universe its `Ty`s were minted by alive.
#[must_use]
#[derive(Clone)]
pub struct Analyzed {
    /// The derive-expanded trees the tables were built over:
    /// consumed derive attributes became ordinary impl items here. The
    /// lowering pass consumes these trees, never the caller's originals.
    /// Shared handles one apiece, so a process's resident ambient tree
    /// serves to every member compile without a clone and a compile's
    /// teardown drops a refcount, never the tree.
    pub asts: Arc<[Arc<Ast>]>,
    /// The package namespace: definitions, name tables, method registry.
    pub package: Arc<Package>,
    /// Per-file name resolutions, aligning with the package's collected
    /// (parseable) files.
    pub resolutions: Arc<[Resolutions]>,
    /// The declaration tables, owning the universe that minted every
    /// `Ty`. Shared without atomics: the tables hold `Rc` sets (see
    /// `Universe`), so the bundle is not `Send` however it is shared.
    pub decls: Rc<Decls>,
    /// The resolved graph's bound artifacts: each `[artifacts]`
    /// name the run's manifest graph resolved mapped to its installed
    /// library's exported C symbols, in enumeration order — the fold a
    /// bound extern's declaration resolves through and the table the
    /// run installs as the artifact's native module. Empty on every
    /// graphless path (a plain script, the REPL), where a bound extern
    /// refuses at lowering naming the missing package fold.
    pub artifacts: Arc<ArtifactSymbols>,
    /// The typed result: diagnostics (resolve classes merged ahead of the
    /// declaration and body classes, like [`analyze`]), top-level types,
    /// binder facts, per-expression types.
    pub checked: Rc<Checked>,
    /// Per registered file, the span facts (name, text, line index) the
    /// bundle's spans resolve against, indexed by raw file id. The trees'
    /// byte offsets mean nothing without it, so the bundle carries it:
    /// the lowering pass builds the module's pc-to-span table from the
    /// same facts, and the registry itself never crosses this seam.
    pub span_files: Arc<[ds_diag::FileSpans]>,
    /// The count of leading resolve-half diagnostics in `checked.diags`
    /// (see [`check_diags`](Self::check_diags)): the merge order both
    /// analyze constructors build, kept private so the split stays this
    /// module's own contract.
    resolve_diag_count: u32,
}

impl Analyzed {
    /// The declaration and body diagnostics alone: the merged list in
    /// `checked.diags` minus its resolve-half prefix (expansion
    /// refusals, collection, and resolution — the classes the resolve
    /// half owns and reports through its own value). A consumer
    /// publishing the check family's classes reads them off the one
    /// bundle instead of re-running the check for the split.
    #[must_use]
    pub fn check_diags(&self) -> &[Diagnostic] {
        &self.checked.diags[self.resolve_diag_count as usize..]
    }

    /// The transitive supertrait ids of one trait def: the checker's
    /// own walk over the supers table the declaration tables hold, so
    /// the lowering side mirrors the trait walk's per-super assumptions
    /// (a default body's supertrait member call collects its demand
    /// pair) without re-deriving the names. Empty for a def that
    /// resolves to no trait or names no supers.
    #[must_use]
    pub fn trait_super_ids(&self, trait_def: DefId) -> Vec<TraitId> {
        decls::super_ids_of(&self.package, &self.decls, trait_def)
    }

    /// The transitive supertrait ids of the trait one trait id names:
    /// the same supers walk keyed by the id the bound records and the
    /// instance rows carry, for the sites holding no def. Empty for an
    /// id outside the trait table.
    #[must_use]
    pub fn trait_supers_of(&self, trait_id: TraitId) -> Vec<TraitId> {
        match decls::def_of_trait(&self.decls, trait_id) {
            Some(def) => decls::super_ids_of(&self.package, &self.decls, def),
            None => Vec::new(),
        }
    }

    /// Every top-level binding's solved type rendered through the
    /// bundle's own universe, keyed by definition id. Solved handles
    /// are meaningful only inside the universe that minted them, and
    /// consumers store values across computes, so the render belongs to
    /// the bundle's own surface.
    #[must_use]
    pub fn type_names(&self) -> FxHashMap<DefId, String> {
        self.checked
            .def_types
            .iter()
            .map(|(&id, &ty)| (id, self.decls.universe.render(ty)))
            .collect()
    }
}

/// The tree position of each file id: file ids index a `Files` registry
/// densely, and a file that contributed no tree holds no position.
struct FilePositions(Vec<Option<usize>>);

impl FilePositions {
    fn new(trees: &[&Ast]) -> Self {
        let mut positions: Vec<Option<usize>> = Vec::new();
        for (index, ast) in trees.iter().enumerate() {
            let file = ast.file.as_u32() as usize;
            if positions.len() <= file {
                positions.resize(file + 1, None);
            }
            positions[file] = Some(index);
        }
        Self(positions)
    }

    fn get(&self, file: FileId) -> Option<usize> {
        self.0.get(file.as_u32() as usize).copied().flatten()
    }
}

/// The action every unsolved written type's refusal names: the spelling
/// that would satisfy the solve.
const DECLARED_TYPE_ACTION: &str = "spell a declared type name";

/// The primary spans the type-system passes ahead of one body walk
/// already reported at, per file and sorted by start: a solve that fails
/// inside one of them repeats a root cause the pipeline has named
/// already. Refusals outside the type class (a private use, say) report
/// beside a resolution they still answered, so they never quiet a solve.
struct ReportedSpans {
    /// Per file, the `(start, end)` of every reported primary span.
    by_file: Vec<Vec<(u32, u32)>>,
}

impl ReportedSpans {
    fn new<'d>(diags: impl IntoIterator<Item = &'d Diagnostic>) -> Self {
        let mut by_file: Vec<Vec<(u32, u32)>> = Vec::new();
        for diag in diags {
            if diag.severity != Severity::Error || diag.code.class() != ErrorClass::Type {
                continue;
            }
            for label in &diag.labels {
                if label.style != LabelStyle::Primary {
                    continue;
                }
                let file = label.span.file.as_u32() as usize;
                if by_file.len() <= file {
                    by_file.resize(file + 1, Vec::new());
                }
                by_file[file].push((label.span.start, label.span.end));
            }
        }
        for spans in &mut by_file {
            spans.sort_unstable();
        }
        Self { by_file }
    }

    /// Whether a reported span lies inside `at`: the solve under it
    /// derives from a root cause that pass already named.
    fn covers(&self, at: Span) -> bool {
        let Some(spans) = self.by_file.get(at.file.as_u32() as usize) else {
            return false;
        };
        let from = spans.partition_point(|&(start, _)| start < at.start);
        spans[from..]
            .iter()
            .take_while(|&(start, _)| *start <= at.end)
            .any(|&(_, end)| end <= at.end)
    }
}

/// One bare label's directed outcome against an expected union.
enum DirectedLabel {
    /// Exactly one expected member carries the label: its atom.
    Directed(TypeId),
    /// None or several carried it, the diagnostic reported.
    Refused,
}

/// One binder's overlay face at a walk point: `None` is the declared
/// face (the overlay's top), `Some` a narrowed reading the walk proved.
pub(crate) type StickyFaces = FxHashMap<Span, Option<Ty>>;

/// One branch arm's or loop body's exit for the overlay join: the
/// sticky face map at the exit, and whether the arm diverged (its path
/// never reaches the join).
pub(crate) struct BranchExit {
    /// The sticky face map at the arm's exit.
    pub(crate) faces: StickyFaces,
    /// Whether the arm's walk diverges.
    pub(crate) diverges: bool,
}

/// The body checker over one file.
#[allow(clippy::struct_excessive_bools)]
struct Bodies<'a> {
    files: &'a Files,
    /// The package's trees, aligned with the resolutions by position: a
    /// member dispatch site reads its declaring impl item here.
    trees: &'a [&'a Ast],
    package: &'a Package,
    res: &'a Resolutions,
    /// Every file's resolutions, aligned with the trees by position; a
    /// lazily typed top-level binding walks under its OWN file's table,
    /// no matter which file's body triggered the memo fill.
    resolutions: &'a [Resolutions],
    res_by_file: &'a FilePositions,
    /// The primary spans the passes ahead of this walk already reported
    /// at: a solve that fails inside one under it is that report's
    /// cascade, so the walk stays quiet there.
    reported: &'a ReportedSpans,
    /// The file whose bodies this walk checks: a tag label resolves
    /// through the declaring file's shadow entry first, `None`
    /// in the foreign-defs pass where only linked names answer.
    file: Option<FileId>,
    decls: &'a mut Decls,
    def_types: &'a mut FxHashMap<DefId, Ty>,
    binders: &'a mut FxHashMap<Span, crate::linearity::BinderFact>,
    self_fns: &'a mut FxHashSet<Span>,
    expr_types: &'a mut FxHashMap<Span, Val>,
    generic_calls: &'a mut FxHashMap<Span, Vec<Ty>>,
    trait_calls: &'a mut FxHashMap<Span, TraitCall>,
    inherent_calls: &'a mut FxHashMap<Span, MethodId>,
    /// Every dot-call the field tier answered, keyed by the call's own
    /// span: the lowering's authority for routing the spelling to the
    /// computed-callee path (the record, not the resolution tier).
    field_calls: &'a mut FxHashSet<Span>,
    method_selections: &'a mut FxHashMap<Span, MethodId>,
    member_call_params: &'a mut FxHashMap<Span, Vec<Ty>>,
    member_call_param_rows: &'a mut FxHashMap<Span, Vec<Vec<Ty>>>,
    member_call_clauses: &'a mut FxHashMap<Span, Vec<Ty>>,
    call_params: &'a mut FxHashMap<Span, Vec<Ty>>,
    place_stores: &'a mut FxHashMap<Span, PlaceStore>,
    inherent_call_bounds: &'a mut FxHashMap<Span, InherentCallBounds>,
    generic_call_bounds: &'a mut FxHashMap<Span, GenericCallBounds>,
    is_tests: &'a mut FxHashMap<Span, Ty>,
    /// The member atom the directed probe resolved each directed
    /// label use to, keyed by the label's own span; exported through
    /// [`Checked::directed_tags`] for the lowering pass, which never
    /// re-derives the redirection.
    directed_tags: &'a mut FxHashMap<Span, TypeId>,
    handler_handled: &'a mut FxHashMap<Span, Ty>,
    /// Whether a qualified pattern label already reported its refusal,
    /// so the caller's unknown-pattern word stays quiet.
    pattern_label_reported: bool,
    hole_show_dispatches: &'a mut FxHashMap<Span, MethodId>,
    comptime_records: &'a mut FxHashMap<(Vec<u32>, Span), CopyRecords>,
    comptime_loops: &'a mut FxHashMap<Span, ComptimeLoop>,
    /// The per-instance expansions' per-copy records; the phase-1 walk
    /// never writes them (its copies are written-loop copies), so an
    /// empty table rides every construction but the expansion walks.
    comptime_instance_records: &'a mut ComptimeInstanceRecords,
    /// The per-instance expansions' projected fields, same keying.
    comptime_instance_loops: &'a mut FxHashMap<(InstanceBody, Rc<Vec<Ty>>, Span), ComptimeLoop>,
    /// The nested `fields(<record>.type)` loops' projections, keyed by
    /// the enclosing copy path and the nested loop's span.
    comptime_nested_loops: &'a mut FxHashMap<(Option<InstanceScope>, Vec<u32>, Span), ComptimeLoop>,
    /// Every solved free-fn call and member dispatch site: per span,
    /// the (callee body, solved arguments) rows in record order, the
    /// expansion worklist's source.
    comptime_sites: &'a mut FxHashMap<Span, Vec<(InstanceBody, Vec<Ty>)>>,
    /// The memoized member-decl lookups of this walk, keyed by the
    /// declaring item's span and the member name: the values borrow from
    /// `trees`, so the memo answers with the walk's own 'a lifetime.
    member_lambdas: FxHashMap<(Span, String), Option<(&'a Ast, MemberDecl<'a>)>>,
    /// The `box` `get` calls whose staged answer is a borrow (the held
    /// value carries a deinit claim, the container's hook fact owning
    /// it), keyed by the call's own span: a `var` binding or a var
    /// store of that answer would re-anchor the claim past the
    /// statement, so those doors refuse at their own spans.
    borrowed_box_gets: FxHashSet<Span>,
    /// The active per-instance expansion walk, if this walk is one.
    instance: Option<InstanceRun>,
    diags: Vec<Diagnostic>,
    /// Minted type variables whose generic parameter subtracts the
    /// copyability constraint (`[t: ~Copyable]`); the binder facts
    /// consult them while recording.
    linear_vars: FxHashMap<TypeId, bool>,
    /// Declared types of locals, keyed by binder span; snapshot/restore
    /// at scope boundaries runs through its undo log, never a clone.
    locals: ScopedMap<Binding>,
    /// The enclosing for-ins' iterated bindings, innermost last: the
    /// body's `mut` window over one of them refuses. Pushed and
    /// popped around each body walk, so the stack is empty at every
    /// frame boundary.
    for_iters: Vec<IterWindow>,
    /// The enclosing nursery blocks' scope entries, innermost last: the
    /// locals live at each block's entry are the bindings that outlive
    /// it, so a spawned body's `mut` window over one of them refuses.
    nursery_scopes: Vec<NurseryScope>,
    /// Each enclosing nursery block's spawned-body answers, innermost
    /// last: the block's value is the collected answers' list, so every
    /// `spawn` inside it records its body's answer here. A lambda frame
    /// clears the stack for its body — a `spawn` inside a lambda names
    /// no nursery.
    spawn_answers: Vec<Vec<Val>>,
    /// Depth of spawned-body frames being walked: gates the
    /// spawn-scoped refinements (a `cancel` arm never answers inside a
    /// spawned body) and the outlived-binding refusal.
    spawn_depth: usize,
    /// Each enclosing spawned body's own frame index (the
    /// `frame_depth` its `enter_frame` produced), innermost last. A
    /// `cancel` whose site sits in that innermost frame with no
    /// intervening lambda or block-fn frame answers the enclosing
    /// function's nursery boundary; a deeper frame's cancel answers its
    /// own frame instead.
    spawn_frames: Vec<usize>,
    /// The active `for comptime` copy path while a copy's body walks,
    /// outer-to-inner copy indices; empty outside one. Every record
    /// write routes through it.
    comptime_path: Vec<u32>,
    /// The enclosing `for comptime` loops' spans, innermost last; the
    /// loop's projected fields and binder span read from
    /// `comptime_loops` through it.
    comptime_stack: Vec<Span>,
    /// The refinement overlay, keyed by binder span.
    refined: ScopedMap<Ty>,
    /// The binders an assignment re-stored in this frame, with the face
    /// the store established (`None` = the declared face): the store is
    /// a runtime fact, so its face outruns every enclosing bracket's
    /// restore — each restore re-establishes these faces after its
    /// replay, and the frame entry takes the map so a child body's
    /// stores never disturb the enclosing frame's own readings. The
    /// branch joins merge the map per binder (union over the arms' exit
    /// faces over the entry state), so a store under one arm carries the
    /// stored value's face unioned with the untouched path's narrow.
    stale_narrows: StickyFaces,
    /// Type-variable scopes, innermost last (generic parameters, `Self`).
    type_vars: Vec<FxHashMap<String, Ty>>,
    /// In-scope trait assumptions from generic bounds (`[t: json]`), with
    /// per-scope truncation marks.
    assumptions: Vec<Assumption>,
    assumption_marks: Vec<usize>,
    /// The enclosing return union; `None` outside function bodies.
    ret: Option<Ty>,
    /// The enclosing declaration spells a return type the solver refused.
    /// The solve refusal is the root cause, so an explicit `return` in the
    /// body adds no second answer.
    ret_unresolved: bool,
    loop_depth: usize,
    /// Break counts per enclosing loop, innermost last: index
    /// `loop_depth - 1` is the count for the loop being walked. The stack
    /// follows `loop_depth` at every seam (frame entry resets both), so a
    /// `while true` body with a zero top can never break out of its loop.
    loop_breaks: Vec<usize>,
    /// Depth of enclosing lambda and spawned-body frames. Loop exits
    /// never cross such a frame, so a stray exit inside one reports the
    /// crossed boundary instead of a missing loop.
    frame_depth: usize,
    /// Depth of condition positions being walked (if/match-guard/while
    /// conditions). An `is` test there refines legitimately — a disjoint
    /// test narrows a branch to empty, which is sound dead code — so the
    /// always-false diagnostic fires only at value/assert depth.
    cond_depth: usize,
    /// Cycle guard for order-independent top-level typing.
    visiting: Vec<DefId>,
    /// Whether the failed solve just below already reported the tuple
    /// distribution cap precisely; the generic fallbacks around
    /// `solve_here` consume it so DS2012 never layers under another code.
    solve_reported: bool,
    /// The name span the last failed solve stopped on, when it is a
    /// written spelling: the region's primary site, never the whole
    /// type expression the refusal wraps.
    solve_span: Option<Span>,
    /// Whether the expression currently being checked has its value
    /// consumed (a binding's initializer, an argument, an operand, an
    /// if/match arm's answer). A `return` there is refused: the early
    /// exit is a statement, and the lowerer would emit the exit's
    /// dead answer into the consuming slot.
    value_pos: bool,
    /// Where the expectation currently fed to an expression was written,
    /// when the feeding site knows it (a callee's declared fn-typed
    /// parameter). A lambda-literal arity refusal cites it as the
    /// expected fn type's site; set immediately around the one `expr`
    /// call that carries the expectation, cleared after.
    expected_ty_span: Option<Span>,
    /// The comptime evaluation context flags, kept as one field
    /// so the walk's snapshot discipline treats them as a unit.
    comptime: ComptimeCtx,
}

/// The comptime evaluation context of one checker walk position.
///
/// `ctx` marks the walk inside a comptime function's body — the one
/// context where a type name is a value of the builtin `type` atom and
/// the reflection builtins answer. `args` marks the argument positions
/// of a comptime call (`schema(point)`), which open the same type-value
/// reading outside a comptime body. `declaring_fn` marks a top-level fn
/// declaration's initializer — the only surface a `comptime` parameter
/// takes here — consumed by the first lambda the walk enters.
#[derive(Clone, Copy, Default)]
struct ComptimeCtx {
    ctx: bool,
    args: bool,
    declaring_fn: bool,
}

// ---- free helpers -----------------------------------------------------------

/// The single identifier of a one-segment path expression, if it is one.
fn single_path_ident(expr: &Expr) -> Option<&Ident> {
    match expr {
        Expr::Path { path, .. } if path.segments.len() == 1 => path.segments.first(),
        _ => None,
    }
}

fn generic_of(param: &TypeParam) -> GenericParam {
    GenericParam {
        name: param.name.name.clone(),
        span: param.name.span,
        bound: param.bound.clone(),
    }
}

/// Whether a parameter binds a re-assignable place: only the `mut`
/// window re-binds — `move` transfers once, `comptime` is a compile-time
/// value, and a plain borrow is immutable — so assignment accepts a
/// `mut` parameter alone, exactly like a `var` local.
fn param_is_mut(param: &Param) -> bool {
    matches!(param.mode, ds_parse::ParamMode::Mut(_))
}

/// One comptime parameter's annotation: the
/// builtin `type` atom (the evaluator stages a reflection index) or one
/// of the four scalar atoms by name (it stages a plain literal word).
/// Anything else has no comptime staging and refuses at the declaration.
fn comptime_annotation(ty: Option<&Type>) -> bool {
    match ty {
        Some(Type::TypeKw(_)) => true,
        Some(Type::Path { path, args, .. }) if args.is_empty() => {
            let [only] = path.segments.as_slice() else {
                return false;
            };
            matches!(only.name.as_str(), "int" | "float" | "bool" | "string")
        },
        _ => false,
    }
}

/// A synthetic path type naming one identifier at `span` — the written
/// form of a bare fn-type parameter (`fn(t) -> r`), resolved through
/// scopes like any written type.
fn name_type(name: &str, span: Span) -> Type {
    Type::Path {
        span,
        path: Path {
            span,
            segments: vec![Ident {
                span,
                name: name.to_owned(),
            }],
        },
        args: Vec::new(),
        delim: Delim::Bracket,
    }
}

/// One integer literal's i64 value with its written sign folded in:
/// the digit text (radix prefixes kept, separators already stripped by
/// the parser) must fit the two's-complement range at that sign, so a
/// leading `-` widens the bound to `9223372036854775808` while the bare
/// magnitude refuses. `None` when the digits are out of range.
pub(crate) fn int_literal_value(text: &str, neg: bool) -> Option<i64> {
    let (radix, digits) = match text.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, &text[2..]),
        [b'0', b'b' | b'B', ..] => (2, &text[2..]),
        [b'0', b'o' | b'O', ..] => (8, &text[2..]),
        _ => (10, text),
    };
    let magnitude = u64::from_str_radix(digits, radix).ok()?;
    if neg {
        // The min magnitude alone wraps under negation; every smaller
        // one negates in range.
        if magnitude == 1u64 << 63 { Some(i64::MIN) } else { Some(-i64::try_from(magnitude).ok()?) }
    } else {
        i64::try_from(magnitude).ok()
    }
}

fn peel_paren(expr: &Expr) -> &Expr {
    match expr {
        Expr::Paren { inner, .. } => peel_paren(inner),
        other => other,
    }
}

/// Whether a diagnostic's primary label sits inside `range`: a walk that
/// typed exactly those sources owns the diagnostic, so a re-walk replaces
/// it; anything else (a lazily typed binding's initializer reached from
/// inside) reports from elsewhere and stays.
fn reported_in(diag: &Diagnostic, range: Span) -> bool {
    diag.labels
        .iter()
        .find(|label| label.style == LabelStyle::Primary)
        .is_some_and(|label| {
            label.span.file == range.file
                && label.span.start >= range.start
                && label.span.end <= range.end
        })
}

/// Whether a written type names `name` anywhere a path segment sits.
fn type_mentions(ty: &Type, name: &str) -> bool {
    match ty {
        Type::Path { path, args, .. } => {
            path.segments.iter().any(|segment| segment.name == name)
                || args.iter().any(|arg| type_mentions(arg, name))
        },
        Type::Optional { inner, .. } | Type::Negation { inner, .. } | Type::Paren { inner, .. } => {
            type_mentions(inner, name)
        },
        Type::Union { left, right, .. }
        | Type::Intersect { left, right, .. }
        | Type::Difference { left, right, .. } => {
            type_mentions(left, name) || type_mentions(right, name)
        },
        Type::Tuple { items, .. } => items.iter().any(|item| type_mentions(item, name)),
        Type::Fn { params, ret, .. } => {
            params.iter().any(|param| match &param.ty {
                // A bare fn-type parameter (`fn(t) -> r`) is the
                // in-scope variable its name spells.
                None => param.name.name == name,
                Some(ty) => type_mentions(ty, name),
            }) || ret.as_ref().is_some_and(|r| type_mentions(r, name))
        },
        _ => false,
    }
}

fn is_none_expr(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Path { path, .. }
            if path.segments.len() == 1 && path.segments[0].name == "none"
    )
}

/// Whether an expression is the literal `true` (a paren-wrapped spelling
/// included): the one condition a `while` never re-tests false.
fn is_true_expr(expr: &Expr) -> bool {
    matches!(peel_paren(expr), Expr::Literal {
        lit: Literal::Bool(true),
        ..
    })
}
