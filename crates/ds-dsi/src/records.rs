//! The checked-records bundle: one declared generic body's span-keyed
//! checked records, encoded beside the derive-expanded tree a dependent
//! package replays the body from.
//!
//! The records are the facts the lowering's lens reads (`expr_types`,
//! `binders`, the call-site dispatch records, the place stores, and the
//! `for comptime` copies). Their keys are spans and their values name
//! solved types, definitions, methods, traits, and instances — every one
//! of which is a raw id inside the producer's universe. The consumer's
//! universe is unrelated, so the bundle writes each type as its
//! atom-name set and each definition, method, trait, and instance by
//! name, and the decoder resolves those names onto the consumer's own
//! tables, refusing loud on a name it cannot resolve.
//!
//! The payload rides the template row's `records` field behind
//! [`RECORDS_VERSION`], so the dsmod section never sees its shape.

use std::collections::HashMap;

use ds_check::{
    Analyzed, BinderFact, DefId, DotRes, GenericCallBounds, InherentCallBounds, InstanceEnv,
    InstanceId, MethodId, MethodOwner, Package, PlaceStep, PlaceStore, Res, StoreIndex, TraitCall,
    TraitId, Ty, TypeId, Universe, Val,
    type_of::{ComptimeLoop, CopyRecords},
};
use ds_diag::Span;
use serde::{Deserialize, Serialize};

use crate::encode::Names;

mod decode;

/// The checked-records bundle's payload version. A later reshape bumps
/// it; the template section's version stays put, since it treats the
/// bytes as opaque. Version 2 adds the body's name uses (the
/// resolutions a replayed body resolves through) and the interpolation
/// holes' show dispatches; version 3 keys each evidence bound's answer
/// kind (frame, one-word cover, or the member-keyed table) beside the
/// types it serves through.
pub const RECORDS_VERSION: u8 = 3;

/// Why a body's checked-records bundle could not be decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordsError {
    /// The payload is not a bundle this reader understands.
    Decode(&'static str),
    /// A name the bundle carries has no declaration in the consumer's
    /// tables: each row names a fact the consumer's link surface does
    /// not bind.
    Unresolved {
        /// What the name addresses (an atom, a trait, a method, ...).
        kind: &'static str,
        /// The name the bundle carries.
        name: String,
    },
    /// More than one declaration answers the bundle's name, so the
    /// remap would pick one arbitrarily.
    Ambiguous {
        /// What the name addresses.
        kind: &'static str,
        /// The ambiguous name.
        name: String,
    },
}

/// The written parameter name to the consumer's own minted variable
/// atom: the map a cross-package decode resolves the body's minted type
/// variables through. A same-universe round trip carries none and
/// resolves every name exactly.
pub type VarMap = HashMap<String, TypeId>;

impl std::fmt::Display for RecordsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(why) => write!(f, "the checked-records bundle is malformed: {why}"),
            Self::Unresolved {
                kind: "type variable",
                name,
            } => {
                write!(
                    f,
                    "the checked-records bundle names the type variable `{name}`, which this \
                     body's own parameters do not name"
                )
            },
            Self::Unresolved { kind, name } => {
                write!(
                    f,
                    "the checked-records bundle names an unknown {kind}: {name}"
                )
            },
            Self::Ambiguous { kind, name } => {
                write!(
                    f,
                    "the checked-records bundle names an ambiguous {kind}: {name}"
                )
            },
        }
    }
}

impl std::error::Error for RecordsError {}

impl RecordsError {
    /// Whether the refusal names a declaration — a definition, a
    /// method, a trait, an instance, a module alias — instead of an
    /// atom. A replay's typed doors split on exactly this line: an
    /// unbound declaration is the link surface's own refusal to own,
    /// while an atom name nothing answers is the universe's.
    #[must_use]
    pub fn names_declaration(&self) -> bool {
        matches!(
            self,
            Self::Unresolved {
                kind: "definition" | "method" | "trait" | "instance" | "module alias",
                ..
            } | Self::Ambiguous {
                kind: "definition" | "method" | "trait" | "instance" | "module alias",
                ..
            }
        )
    }
}

/// The key of one per-instance copy row: the walked body's identity,
/// the entering site's solved arguments, the copy path, and the span.
type InstanceCopyKey = (
    ds_check::type_of::InstanceBody,
    std::rc::Rc<Vec<Ty>>,
    Vec<u32>,
    Span,
);

/// The key of one per-instance loop row.
type InstanceLoopKey = (ds_check::type_of::InstanceBody, std::rc::Rc<Vec<Ty>>, Span);

/// The key of one nested `fields(...)` loop row.
type NestedLoopKey = (Option<ds_check::type_of::InstanceScope>, Vec<u32>, Span);

/// One per-instance copy row's sortable form.
type InstanceCopyRow<'a> = (&'a DefId, &'a [Ty], &'a [u32], Span, &'a CopyRecords);

/// One nested loop row's sortable form.
type NestedLoopRow<'a> = (
    Option<(&'a DefId, &'a [Ty])>,
    &'a [u32],
    Span,
    &'a ComptimeLoop,
);

/// One generic body's checked records, resolved onto the consumer's own
/// universe and tables: the tables the lowering's lens reads, filtered
/// to the body's span.
#[derive(Clone, Debug, Default)]
pub struct BodyRecords {
    /// The checked value of every expression, by span.
    pub expr_types: HashMap<Span, Val>,
    /// The affine fact of every local binder, by binder span.
    pub binders: HashMap<Span, BinderFact>,
    /// The block-local `fn` declarations' own name spans.
    pub self_fns: std::collections::HashSet<Span>,
    /// The solved generic arguments of every generic call, by call span.
    pub generic_calls: HashMap<Span, Vec<Ty>>,
    /// The solved dispatch of every trait-method call, by call span.
    pub trait_calls: HashMap<Span, TraitCall>,
    /// The selected inherent method of every inherent dot-call.
    pub inherent_calls: HashMap<Span, MethodId>,
    /// Every dot-call the field tier answered.
    pub field_calls: std::collections::HashSet<Span>,
    /// The runtime evidence a generic inherent call needs.
    pub inherent_call_bounds: HashMap<Span, InherentCallBounds>,
    /// The runtime evidence a free generic call needs.
    pub generic_call_bounds: HashMap<Span, GenericCallBounds>,
    /// The solved tested type of every `is` expression.
    pub is_tests: HashMap<Span, Ty>,
    /// The atom every directed label use resolved to.
    pub directed_tags: HashMap<Span, TypeId>,
    /// The handled member set of every extraction handler site.
    pub handler_handled: HashMap<Span, Ty>,
    /// The member every dot-call's selection settled on.
    pub method_selections: HashMap<Span, MethodId>,
    /// The solved parameter types of every member call site.
    pub member_call_params: HashMap<Span, Vec<Ty>>,
    /// The solved clause types of every clause-carrying member call.
    pub member_call_clauses: HashMap<Span, Vec<Ty>>,
    /// The solved parameter types of every non-generic free fn call.
    pub call_params: HashMap<Span, Vec<Ty>>,
    /// Every checked assignment place chain.
    pub place_stores: HashMap<Span, PlaceStore>,
    /// Every interpolation hole's solved show dispatch, by the hole's
    /// own span.
    pub hole_show: HashMap<Span, MethodId>,
    /// Every name use's resolution inside the body, in span order: the
    /// rows a replayed body's own paths resolve through, since the
    /// producer's resolution table is not the consumer's.
    pub resolutions: Vec<(Span, Res)>,
    /// The per-copy records of the written `for comptime` bodies.
    pub comptime_records: HashMap<(Vec<u32>, Span), CopyRecords>,
    /// The projected fields of every written `for comptime` loop.
    pub comptime_loops: HashMap<Span, ComptimeLoop>,
    /// The per-copy records of the per-instance `for comptime` expansions.
    pub comptime_instance_records: HashMap<InstanceCopyKey, CopyRecords>,
    /// The projected fields of every per-instance expansion.
    pub comptime_instance_loops: HashMap<InstanceLoopKey, ComptimeLoop>,
    /// The projected fields of every nested `fields(...)` loop.
    pub comptime_nested_loops: HashMap<NestedLoopKey, ComptimeLoop>,
}

// ---- the wire form -------------------------------------------------------

/// The bundle's payload: the name table plus one row per record, every
/// row sorted by its content so two encodings of one body's records
/// write identical bytes whatever order the producer's maps iterate in.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct RecordsData {
    names: Vec<String>,
    expr_types: Vec<SpanValData>,
    binders: Vec<SpanBinderData>,
    self_fns: Vec<Span>,
    generic_calls: Vec<SpanSetsData>,
    trait_calls: Vec<SpanTraitCallData>,
    inherent_calls: Vec<SpanMethodData>,
    field_calls: Vec<Span>,
    inherent_call_bounds: Vec<SpanInherentBoundsData>,
    generic_call_bounds: Vec<SpanGenericBoundsData>,
    is_tests: Vec<SpanTypeData>,
    directed_tags: Vec<SpanAtomData>,
    handler_handled: Vec<SpanSetData>,
    method_selections: Vec<SpanMethodData>,
    member_call_params: Vec<SpanSetsData>,
    member_call_clauses: Vec<SpanSetsData>,
    call_params: Vec<SpanSetsData>,
    place_stores: Vec<SpanPlaceStoreData>,
    hole_show: Vec<SpanMethodData>,
    resolutions: Vec<SpanResData>,
    comptime_records: Vec<CopyRowData>,
    comptime_loops: Vec<LoopRowData>,
    comptime_instance_records: Vec<InstanceCopyRowData>,
    comptime_instance_loops: Vec<InstanceLoopRowData>,
    comptime_nested_loops: Vec<NestedLoopRowData>,
}

/// One expression's checked value.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct ValData {
    ty: Vec<u32>,
    diverges: bool,
    poisoned: bool,
}

/// One binder's affine fact.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct BinderData {
    copyable: bool,
    ty: Vec<u32>,
    mutable: bool,
}

/// One span-keyed checked value.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanValData {
    at: Span,
    val: ValData,
}

/// One span-keyed binder fact.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanBinderData {
    at: Span,
    binder: BinderData,
}

/// One span-keyed list of solved types.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanSetsData {
    at: Span,
    sets: Vec<Vec<u32>>,
}

/// One span-keyed solved type.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanSetData {
    at: Span,
    set: Vec<u32>,
}

/// One span-keyed nominal atom.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanAtomData {
    at: Span,
    atom: u32,
}

/// One span-keyed solved type, read as a single atom (an `is` test's
/// tested type, a handler's handled member).
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanTypeData {
    at: Span,
    ty: Vec<u32>,
}

/// One span-keyed member.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanMethodData {
    at: Span,
    method: MethodRefData,
}

/// One method reference by name: its owner's identity plus the member
/// name, since two impls over distinct heads share one member label.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct MethodRefData {
    owner: MethodOwnerData,
    name: u32,
}

/// The owner of a registered method.
#[derive(Serialize, Deserialize, Clone, Debug)]
enum MethodOwnerData {
    /// A trait's member, by the trait's declared name.
    Trait(u32),
    /// A function of an inherent impl over the named target type.
    Inherent(String),
}

/// One instance reference by name: the trait, the impl's vocabulary
/// name, and the solved head's atom-name set.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct InstanceRefData {
    trait_id: u32,
    name: Option<String>,
    head: Vec<u32>,
}

/// One runtime-evidence bound's instance answer: the frame slot, one
/// baked serving instance, or the member-keyed cover's per-member
/// table (the receiver's member order).
#[derive(Serialize, Deserialize, Clone, Debug)]
enum BoundAnswerData {
    Frame,
    One(InstanceRefData),
    Members(Vec<InstanceRefData>),
}

/// One runtime-evidence bound.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct BoundData {
    variable: u32,
    trait_id: u32,
    answer: BoundAnswerData,
}

/// One free generic call's bound, carrying the solved type.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct GenericBoundData {
    variable: u32,
    trait_id: u32,
    answer: BoundAnswerData,
    ty: Vec<u32>,
}

/// One span-keyed inherent bound list.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanInherentBoundsData {
    at: Span,
    bounds: Vec<BoundData>,
}

/// One span-keyed free generic bound list.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanGenericBoundsData {
    at: Span,
    bounds: Vec<GenericBoundData>,
}

/// One span-keyed trait-method dispatch.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanTraitCallData {
    at: Span,
    call: TraitCallData,
}

/// One trait-method dispatch.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct TraitCallData {
    method: MethodRefData,
    trait_id: u32,
    instance: InstanceRefData,
    impl_site: Option<Span>,
    recv: Vec<u32>,
    bounds: Vec<BoundData>,
}

/// One span-keyed place chain.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanPlaceStoreData {
    at: Span,
    store: PlaceStoreData,
}

/// One span-keyed name use: the resolution the producer's resolver
/// recorded at the use, every definition and method by name.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct SpanResData {
    at: Span,
    res: ResRowData,
}

/// One name use's resolution, name-mapped.
#[derive(Serialize, Deserialize, Clone, Debug)]
enum ResRowData {
    /// A package-level definition, by name, in the namespace the
    /// producer's resolver bound through: a package keeps one name
    /// table per namespace, so a tag and a fn may share one label and
    /// the row must say which table answers it.
    Def {
        /// The definition's name.
        name: u32,
        /// Whether the use resolved through the type namespace.
        type_ns: bool,
    },
    /// A local binder; `bind` is the introducing binder's span.
    Local {
        /// The introducing binder's span.
        bind: Span,
    },
    /// The `Trait::f` escape hatch: the member by owner and name.
    TraitMethod(MethodRefData),
    /// The dot-call method position's resolution.
    Dot(DotResRowData),
    /// The `.err(h)`/`.ok(h)` handler surface form.
    Handler,
    /// A module alias an import bound, by the alias's spelling.
    Module(u32),
}

/// One dot-call resolution, name-mapped.
#[derive(Serialize, Deserialize, Clone, Debug)]
enum DotResRowData {
    /// The free tier won: the winning definition and the parameter the
    /// receiver feeds.
    Free {
        /// The winning definition, by name.
        func: u32,
        /// The fed parameter's index.
        fed_param: u32,
    },
    /// The registered method candidates, by owner and name.
    Methods {
        /// The candidates in declaration order.
        candidates: Vec<MethodRefData>,
    },
    /// The type-keyed tier's candidates, by owner and name.
    Static {
        /// The candidates in declaration order.
        candidates: Vec<MethodRefData>,
    },
    /// The receiver is a module alias: the member's definition by name.
    Module {
        /// The linked member's definition, by name.
        func: u32,
    },
    /// The indirect field-call reading.
    Field,
}

/// One assignment place chain.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct PlaceStoreData {
    binder: Span,
    root_ty: Vec<u32>,
    steps: Vec<PlaceStepData>,
}

/// One step of a place chain.
#[derive(Serialize, Deserialize, Clone, Debug)]
enum PlaceStepData {
    /// A field projection by its declared name.
    Field {
        /// The field's declared name.
        name: String,
        /// The field's solved type.
        ty: Vec<u32>,
    },
    /// An index over a list or map.
    Index {
        /// The collection the subscript addresses.
        native: StoreIndexData,
        /// The element (a list's) or value (a map's) type.
        elem: Vec<u32>,
    },
}

/// The collection a subscript store addresses.
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
enum StoreIndexData {
    /// A list receiver.
    List,
    /// A map receiver.
    Map,
}

/// One copy's checked records.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct CopyRecordsData {
    val: Option<ValData>,
    binder: Option<BinderData>,
    generic_call: Option<Vec<Vec<u32>>>,
    trait_call: Option<TraitCallData>,
    is_test: Option<Vec<u32>>,
    place_store: Option<PlaceStoreData>,
    member_params: Option<Vec<Vec<u32>>>,
    member_clause: Option<Vec<Vec<u32>>>,
    handler_handled: Option<Vec<u32>>,
    inherent_call: Option<MethodRefData>,
    hole_show: Option<MethodRefData>,
    directed_tag: Option<u32>,
    generic_bounds: Option<Vec<GenericBoundData>>,
    inherent_bounds: Option<Vec<BoundData>>,
}

/// One written `for comptime` copy's row.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct CopyRowData {
    path: Vec<u32>,
    at: Span,
    records: CopyRecordsData,
}

/// One written `for comptime` loop's row.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct LoopRowData {
    at: Span,
    looped: ComptimeLoopData,
}

/// One per-instance copy's row.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct InstanceCopyRowData {
    scope: InstanceScopeData,
    path: Vec<u32>,
    at: Span,
    records: CopyRecordsData,
}

/// One per-instance loop's row.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct InstanceLoopRowData {
    scope: InstanceScopeData,
    at: Span,
    looped: ComptimeLoopData,
}

/// One nested `fields(...)` loop's row.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct NestedLoopRowData {
    scope: Option<InstanceScopeData>,
    path: Vec<u32>,
    at: Span,
    looped: ComptimeLoopData,
}

/// The walked body's identity plus the entering site's solved arguments.
/// Only the Fn arm crosses the artifact: the bundle addresses a free
/// generic body's definition by name, and a member row never reaches
/// the encoder (`scope_def`'s assertion).
#[derive(Serialize, Deserialize, Clone, Debug)]
struct InstanceScopeData {
    def: u32,
    args: Vec<Vec<u32>>,
}

/// One `for comptime` loop's projected fields.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct ComptimeLoopData {
    fields: Vec<String>,
    tags: Vec<String>,
    tys: Vec<Vec<u32>>,
    per_instance: Option<Vec<u32>>,
    binder: Span,
}

// ---- the encoder ---------------------------------------------------------

/// One declared generic body's checked records, filtered to the body's
/// own span: the facts the producer's walk recorded inside it, which a
/// consumer replays the body under.
#[must_use]
pub fn body_records(analyzed: &Analyzed, body: Span) -> BodyRecords {
    let checked = &analyzed.checked;
    BodyRecords {
        expr_types: span_rows(checked.expr_types.iter(), body)
            .into_iter()
            .map(|(at, val)| (at, *val))
            .collect(),
        binders: span_rows(checked.binders.iter(), body)
            .into_iter()
            .map(|(at, fact)| (at, *fact))
            .collect(),
        self_fns: span_set(checked.self_fns.iter(), body)
            .into_iter()
            .collect(),
        generic_calls: span_rows(checked.generic_calls.iter(), body)
            .into_iter()
            .map(|(at, sets)| (at, sets.clone()))
            .collect(),
        trait_calls: span_rows(checked.trait_calls.iter(), body)
            .into_iter()
            .map(|(at, call)| (at, call.clone()))
            .collect(),
        inherent_calls: span_rows(checked.inherent_calls.iter(), body)
            .into_iter()
            .map(|(at, id)| (at, *id))
            .collect(),
        field_calls: span_set(checked.field_calls.iter(), body)
            .into_iter()
            .collect(),
        inherent_call_bounds: span_rows(checked.inherent_call_bounds.iter(), body)
            .into_iter()
            .map(|(at, bounds)| (at, bounds.clone()))
            .collect(),
        generic_call_bounds: span_rows(checked.generic_call_bounds.iter(), body)
            .into_iter()
            .map(|(at, bounds)| (at, bounds.clone()))
            .collect(),
        is_tests: span_rows(checked.is_tests.iter(), body)
            .into_iter()
            .map(|(at, ty)| (at, *ty))
            .collect(),
        directed_tags: span_rows(checked.directed_tags.iter(), body)
            .into_iter()
            .map(|(at, id)| (at, *id))
            .collect(),
        handler_handled: span_rows(checked.handler_handled.iter(), body)
            .into_iter()
            .map(|(at, ty)| (at, *ty))
            .collect(),
        method_selections: span_rows(checked.method_selections.iter(), body)
            .into_iter()
            .map(|(at, id)| (at, *id))
            .collect(),
        member_call_params: span_rows(checked.member_call_params.iter(), body)
            .into_iter()
            .map(|(at, sets)| (at, sets.clone()))
            .collect(),
        member_call_clauses: span_rows(checked.member_call_clauses.iter(), body)
            .into_iter()
            .map(|(at, sets)| (at, sets.clone()))
            .collect(),
        call_params: span_rows(checked.call_params.iter(), body)
            .into_iter()
            .map(|(at, sets)| (at, sets.clone()))
            .collect(),
        place_stores: span_rows(checked.place_stores.iter(), body)
            .into_iter()
            .map(|(at, store)| (at, store.clone()))
            .collect(),
        hole_show: span_rows(checked.hole_show_dispatches.iter(), body)
            .into_iter()
            .map(|(at, id)| (at, *id))
            .collect(),
        resolutions: analyzed
            .resolutions
            .get(body.file.as_u32() as usize)
            .map(|res| {
                res.uses()
                    .iter()
                    .filter(|(at, _)| inside(body, *at))
                    .map(|(at, res)| (*at, res.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        comptime_records: checked
            .comptime_records
            .iter()
            .filter(|((_, at), _)| inside(body, *at))
            .map(|((path, at), records)| ((path.clone(), *at), records.clone()))
            .collect(),
        comptime_loops: span_rows(checked.comptime_loops.iter(), body)
            .into_iter()
            .map(|(at, looped)| (at, looped.clone()))
            .collect(),
        comptime_instance_records: checked
            .comptime_instance_records
            .iter()
            .filter(|((_, _, _, at), _)| inside(body, *at))
            .map(|((def, args, path, at), records)| {
                (
                    (def.clone(), std::rc::Rc::clone(args), path.clone(), *at),
                    records.clone(),
                )
            })
            .collect(),
        comptime_instance_loops: checked
            .comptime_instance_loops
            .iter()
            .filter(|((_, _, at), _)| inside(body, *at))
            .map(|((def, args, at), looped)| {
                ((def.clone(), std::rc::Rc::clone(args), *at), looped.clone())
            })
            .collect(),
        comptime_nested_loops: checked
            .comptime_nested_loops
            .iter()
            .filter(|((_, _, at), _)| inside(body, *at))
            .map(|((scope, path, at), looped)| ((scope.clone(), path.clone(), *at), looped.clone()))
            .collect(),
    }
}

/// Whether one span lies inside the body's own span: the filter every
/// table takes, so a bundle carries the body's facts alone.
fn inside(body: Span, at: Span) -> bool {
    at.file == body.file && at.start >= body.start && at.end <= body.end
}

/// One table's rows, filtered to the body and sorted by span.
fn span_rows<'a, T>(
    rows: impl Iterator<Item = (&'a Span, &'a T)>,
    body: Span,
) -> Vec<(Span, &'a T)> {
    let mut out: Vec<(Span, &T)> = rows
        .filter(|(at, _)| inside(body, **at))
        .map(|(at, value)| (*at, value))
        .collect();
    out.sort_unstable_by_key(|(at, _)| (at.start, at.end));
    out
}

/// One span set, filtered to the body and sorted.
fn span_set<'a>(rows: impl Iterator<Item = &'a Span>, body: Span) -> Vec<Span> {
    let mut out: Vec<Span> = rows.filter(|at| inside(body, **at)).copied().collect();
    out.sort_unstable_by_key(|at| (at.start, at.end));
    out
}

/// Encodes one declared generic body's checked records: every table the
/// lowering's lens reads, filtered to the body's span. The body's own
/// tree rides beside these bytes in the template row, so a consumer
/// replays the body under the records the producer's walk produced.
#[must_use]
pub fn encode_records(analyzed: &Analyzed, body: Span) -> Vec<u8> {
    let records = body_records(analyzed, body);
    encode_body_records(
        &records,
        &analyzed.decls.universe,
        &analyzed.package,
        &analyzed.decls.instances,
    )
}

/// Encodes one body's records against the tables that minted them. Two
/// encodings of one set of records write identical bytes: every row is
/// sorted by its content and the name table is interned in that order,
/// never in a map's iteration order.
#[must_use]
pub fn encode_body_records(
    records: &BodyRecords,
    universe: &Universe,
    package: &Package,
    instances: &InstanceEnv,
) -> Vec<u8> {
    let mut names = Names::default();
    let data = records_data(records, universe, package, instances, &mut names);
    let mut bytes = vec![RECORDS_VERSION];
    bytes.extend(postcard::to_allocvec(&data).expect("the records serialize"));
    bytes
}

/// One table's rows, sorted by span.
fn sorted_rows<T>(rows: impl Iterator<Item = (Span, T)>) -> Vec<(Span, T)> {
    let mut out: Vec<(Span, T)> = rows.collect();
    out.sort_unstable_by_key(|(at, _)| (at.start, at.end));
    out
}

/// One atom's name-table index.
fn atom_of(universe: &Universe, names: &mut Names, id: TypeId) -> u32 {
    names.intern(&universe.atom_decl(id).expect("every id has a decl").name)
}

/// One trait's name-table index.
fn trait_of(universe: &Universe, names: &mut Names, id: TraitId) -> u32 {
    names.intern(
        &universe
            .trait_decl(id)
            .expect("registered traits exist")
            .name,
    )
}

/// One definition's name-table index.
fn def_of(package: &Package, names: &mut Names, id: DefId) -> u32 {
    names.intern(&package.def(id).name)
}

/// One solved type as its atom-name set, sorted so the name table's
/// order is a function of the content alone. Two atoms sharing
/// a label collapse into one name: the name is the bundle's address, so
/// a set no name can tell apart is written once.
fn set_of(universe: &Universe, names: &mut Names, ty: Ty) -> Vec<u32> {
    let mut members: Vec<&str> = universe
        .members(ty)
        .iter()
        .map(|id| {
            universe
                .atom_decl(*id)
                .expect("every id has a decl")
                .name
                .as_str()
        })
        .collect();
    members.sort_unstable();
    members.dedup();
    members.into_iter().map(|name| names.intern(name)).collect()
}

fn sets_of(universe: &Universe, names: &mut Names, sets: &[Ty]) -> Vec<Vec<u32>> {
    sets.iter().map(|ty| set_of(universe, names, *ty)).collect()
}

fn val_data(universe: &Universe, names: &mut Names, val: Val) -> ValData {
    ValData {
        ty: set_of(universe, names, val.ty),
        diverges: val.diverges,
        poisoned: val.poisoned,
    }
}

fn binder_data(universe: &Universe, names: &mut Names, fact: BinderFact) -> BinderData {
    BinderData {
        copyable: fact.copyable,
        ty: set_of(universe, names, fact.ty),
        mutable: fact.mutable,
    }
}

fn method_data(package: &Package, names: &mut Names, id: MethodId) -> MethodRefData {
    let method = package.method(id);
    let owner = match &method.owner {
        MethodOwner::Trait(def) => MethodOwnerData::Trait(def_of(package, names, *def)),
        MethodOwner::Inherent(target) => MethodOwnerData::Inherent(target.clone()),
    };
    MethodRefData {
        owner,
        name: names.intern(&method.name),
    }
}

/// One name use's name-mapped resolution: the definitions and methods
/// by name, a module alias by its spelling.
fn res_row(res: &Res, package: &Package, names: &mut Names) -> ResRowData {
    match res {
        Res::Def(def) => ResRowData::Def {
            name: def_of(package, names, *def),
            type_ns: crate::encode::type_namespaced(package.def(*def).kind),
        },
        Res::Local { bind } => ResRowData::Local { bind: *bind },
        Res::TraitMethod(method) => ResRowData::TraitMethod(method_data(package, names, *method)),
        Res::Dot(dot) => ResRowData::Dot(match dot {
            DotRes::Free { func, fed_param } => DotResRowData::Free {
                func: def_of(package, names, *func),
                fed_param: u32::try_from(*fed_param).expect("fed parameter fits u32"),
            },
            DotRes::Methods { candidates } => DotResRowData::Methods {
                candidates: candidates
                    .iter()
                    .map(|id| method_data(package, names, *id))
                    .collect(),
            },
            DotRes::Static { candidates } => DotResRowData::Static {
                candidates: candidates
                    .iter()
                    .map(|id| method_data(package, names, *id))
                    .collect(),
            },
            DotRes::Module { func } => DotResRowData::Module {
                func: def_of(package, names, *func),
            },
            DotRes::Field => DotResRowData::Field,
        }),
        Res::Handler => ResRowData::Handler,
        Res::Module(module) => ResRowData::Module(names.intern(package.module_alias(*module))),
    }
}

fn instance_data(
    universe: &Universe,
    names: &mut Names,
    env: &InstanceEnv,
    id: InstanceId,
) -> InstanceRefData {
    InstanceRefData {
        trait_id: trait_of(
            universe,
            names,
            env.trait_of(id).expect("every instance names its trait"),
        ),
        name: env.name(id).map(str::to_owned),
        head: set_of(
            universe,
            names,
            env.head(id).expect("every instance stores its head"),
        ),
    }
}

fn bounds_data(
    universe: &Universe,
    names: &mut Names,
    env: &InstanceEnv,
    bounds: &InherentCallBounds,
) -> Vec<BoundData> {
    bounds
        .iter()
        .map(|(variable, trait_id, answer)| BoundData {
            variable: atom_of(universe, names, *variable),
            trait_id: trait_of(universe, names, *trait_id),
            answer: answer_data(universe, names, env, answer),
        })
        .collect()
}

/// The record form of one bound's instance answer.
fn answer_data(
    universe: &Universe,
    names: &mut Names,
    env: &InstanceEnv,
    answer: &ds_check::BoundAnswer,
) -> BoundAnswerData {
    match answer {
        ds_check::BoundAnswer::Frame => BoundAnswerData::Frame,
        ds_check::BoundAnswer::One(id) => {
            BoundAnswerData::One(instance_data(universe, names, env, *id))
        },
        ds_check::BoundAnswer::Members(table) => BoundAnswerData::Members(
            table
                .iter()
                .map(|id| instance_data(universe, names, env, *id))
                .collect(),
        ),
    }
}

fn generic_bounds_data(
    universe: &Universe,
    names: &mut Names,
    env: &InstanceEnv,
    bounds: &GenericCallBounds,
) -> Vec<GenericBoundData> {
    bounds
        .iter()
        .map(|(variable, trait_id, answer, ty)| GenericBoundData {
            variable: atom_of(universe, names, *variable),
            trait_id: trait_of(universe, names, *trait_id),
            answer: answer_data(universe, names, env, answer),
            ty: set_of(universe, names, *ty),
        })
        .collect()
}

fn trait_call_data(
    universe: &Universe,
    names: &mut Names,
    env: &InstanceEnv,
    package: &Package,
    call: &TraitCall,
) -> TraitCallData {
    TraitCallData {
        method: method_data(package, names, call.method),
        trait_id: trait_of(universe, names, call.trait_id),
        instance: instance_data(universe, names, env, call.instance),
        impl_site: call.impl_site,
        recv: set_of(universe, names, call.recv),
        bounds: bounds_data(universe, names, env, &call.bounds),
    }
}

fn step_data(universe: &Universe, names: &mut Names, step: &PlaceStep) -> PlaceStepData {
    match step {
        PlaceStep::Field { name, ty } => PlaceStepData::Field {
            name: name.clone(),
            ty: set_of(universe, names, *ty),
        },
        PlaceStep::Index { native, elem } => PlaceStepData::Index {
            native: match native {
                StoreIndex::List => StoreIndexData::List,
                StoreIndex::Map => StoreIndexData::Map,
            },
            elem: set_of(universe, names, *elem),
        },
    }
}

fn store_data(universe: &Universe, names: &mut Names, store: &PlaceStore) -> PlaceStoreData {
    PlaceStoreData {
        binder: store.binder,
        root_ty: set_of(universe, names, store.root_ty),
        steps: store
            .steps
            .iter()
            .map(|step| step_data(universe, names, step))
            .collect(),
    }
}

fn loop_data(universe: &Universe, names: &mut Names, looped: &ComptimeLoop) -> ComptimeLoopData {
    ComptimeLoopData {
        fields: looped.fields.clone(),
        tags: looped.tags.clone(),
        tys: sets_of(universe, names, &looped.tys),
        per_instance: looped.per_instance.map(|ty| set_of(universe, names, ty)),
        binder: looped.binder,
    }
}

fn copy_data(
    universe: &Universe,
    names: &mut Names,
    env: &InstanceEnv,
    package: &Package,
    records: &CopyRecords,
) -> CopyRecordsData {
    CopyRecordsData {
        val: records.val.map(|val| val_data(universe, names, val)),
        binder: records
            .binder
            .map(|fact| binder_data(universe, names, fact)),
        generic_call: records
            .generic_call
            .as_ref()
            .map(|sets| sets_of(universe, names, sets)),
        trait_call: records
            .trait_call
            .as_ref()
            .map(|call| trait_call_data(universe, names, env, package, call)),
        is_test: records.is_test.map(|ty| set_of(universe, names, ty)),
        place_store: records
            .place_store
            .as_ref()
            .map(|store| store_data(universe, names, store)),
        member_params: records
            .member_params
            .as_ref()
            .map(|sets| sets_of(universe, names, sets)),
        member_clause: records
            .member_clause
            .as_ref()
            .map(|sets| sets_of(universe, names, sets)),
        handler_handled: records
            .handler_handled
            .map(|ty| set_of(universe, names, ty)),
        inherent_call: records
            .inherent_call
            .map(|id| method_data(package, names, id)),
        hole_show: records.hole_show.map(|id| method_data(package, names, id)),
        directed_tag: records.directed_tag.map(|id| atom_of(universe, names, id)),
        generic_bounds: records
            .generic_bounds
            .as_ref()
            .map(|bounds| generic_bounds_data(universe, names, env, bounds)),
        inherent_bounds: records
            .inherent_bounds
            .as_ref()
            .map(|bounds| bounds_data(universe, names, env, bounds)),
    }
}

fn records_data(
    records: &BodyRecords,
    universe: &Universe,
    package: &Package,
    env: &InstanceEnv,
    names: &mut Names,
) -> RecordsData {
    let expr_types = sorted_rows(records.expr_types.iter().map(|(at, val)| (*at, *val)))
        .into_iter()
        .map(|(at, val)| SpanValData {
            at,
            val: val_data(universe, names, val),
        })
        .collect();
    let binders = sorted_rows(records.binders.iter().map(|(at, fact)| (*at, *fact)))
        .into_iter()
        .map(|(at, binder)| SpanBinderData {
            at,
            binder: binder_data(universe, names, binder),
        })
        .collect();
    let generic_calls = sorted_rows(
        records
            .generic_calls
            .iter()
            .map(|(at, sets)| (*at, sets.clone())),
    )
    .into_iter()
    .map(|(at, sets)| SpanSetsData {
        at,
        sets: sets_of(universe, names, &sets),
    })
    .collect();
    let trait_calls = sorted_rows(
        records
            .trait_calls
            .iter()
            .map(|(at, call)| (*at, call.clone())),
    )
    .into_iter()
    .map(|(at, call)| SpanTraitCallData {
        at,
        call: trait_call_data(universe, names, env, package, &call),
    })
    .collect();
    let mut inherent_calls: Vec<SpanMethodData> = Vec::with_capacity(records.inherent_calls.len());
    for (at, id) in sorted_rows(records.inherent_calls.iter().map(|(at, id)| (*at, *id))) {
        inherent_calls.push(SpanMethodData {
            at,
            method: method_data(package, names, id),
        });
    }
    let mut method_selections: Vec<SpanMethodData> =
        Vec::with_capacity(records.method_selections.len());
    for (at, id) in sorted_rows(records.method_selections.iter().map(|(at, id)| (*at, *id))) {
        method_selections.push(SpanMethodData {
            at,
            method: method_data(package, names, id),
        });
    }
    let mut member_call_params: Vec<SpanSetsData> =
        Vec::with_capacity(records.member_call_params.len());
    for (at, sets) in sorted_rows(
        records
            .member_call_params
            .iter()
            .map(|(at, sets)| (*at, sets.clone())),
    ) {
        member_call_params.push(SpanSetsData {
            at,
            sets: sets_of(universe, names, &sets),
        });
    }
    let mut member_call_clauses: Vec<SpanSetsData> =
        Vec::with_capacity(records.member_call_clauses.len());
    for (at, sets) in sorted_rows(
        records
            .member_call_clauses
            .iter()
            .map(|(at, sets)| (*at, sets.clone())),
    ) {
        member_call_clauses.push(SpanSetsData {
            at,
            sets: sets_of(universe, names, &sets),
        });
    }
    let mut call_params: Vec<SpanSetsData> = Vec::with_capacity(records.call_params.len());
    for (at, sets) in sorted_rows(
        records
            .call_params
            .iter()
            .map(|(at, sets)| (*at, sets.clone())),
    ) {
        call_params.push(SpanSetsData {
            at,
            sets: sets_of(universe, names, &sets),
        });
    }
    let spans_sorted = |rows: &std::collections::HashSet<Span>| {
        let mut out: Vec<Span> = rows.iter().copied().collect();
        out.sort_unstable_by_key(|at| (at.start, at.end));
        out
    };
    let self_fns = spans_sorted(&records.self_fns);
    let field_calls = spans_sorted(&records.field_calls);
    let inherent_call_bounds = sorted_rows(
        records
            .inherent_call_bounds
            .iter()
            .map(|(at, bounds)| (*at, bounds.clone())),
    )
    .into_iter()
    .map(|(at, bounds)| SpanInherentBoundsData {
        at,
        bounds: bounds_data(universe, names, env, &bounds),
    })
    .collect();
    let generic_call_bounds = sorted_rows(
        records
            .generic_call_bounds
            .iter()
            .map(|(at, bounds)| (*at, bounds.clone())),
    )
    .into_iter()
    .map(|(at, bounds)| SpanGenericBoundsData {
        at,
        bounds: generic_bounds_data(universe, names, env, &bounds),
    })
    .collect();
    let is_tests = sorted_rows(records.is_tests.iter().map(|(at, ty)| (*at, *ty)))
        .into_iter()
        .map(|(at, ty)| SpanTypeData {
            at,
            ty: set_of(universe, names, ty),
        })
        .collect();
    let directed_tags = sorted_rows(records.directed_tags.iter().map(|(at, id)| (*at, *id)))
        .into_iter()
        .map(|(at, id)| SpanAtomData {
            at,
            atom: atom_of(universe, names, id),
        })
        .collect();
    let handler_handled = sorted_rows(records.handler_handled.iter().map(|(at, ty)| (*at, *ty)))
        .into_iter()
        .map(|(at, ty)| SpanSetData {
            at,
            set: set_of(universe, names, ty),
        })
        .collect();
    let place_stores = sorted_rows(
        records
            .place_stores
            .iter()
            .map(|(at, store)| (*at, store.clone())),
    )
    .into_iter()
    .map(|(at, store)| SpanPlaceStoreData {
        at,
        store: store_data(universe, names, &store),
    })
    .collect();
    let hole_show = sorted_rows(records.hole_show.iter().map(|(at, id)| (*at, *id)))
        .into_iter()
        .map(|(at, id)| SpanMethodData {
            at,
            method: method_data(package, names, id),
        })
        .collect();
    let resolutions = records
        .resolutions
        .iter()
        .map(|(at, res)| SpanResData {
            at: *at,
            res: res_row(res, package, names),
        })
        .collect();
    let comptime_records = copy_rows(records, names, universe, package, env);
    let comptime_loops = loop_rows(records, names, universe);
    let comptime_instance_records = instance_copy_rows(records, names, universe, package, env);
    let comptime_instance_loops = instance_loop_rows(records, names, universe, package);
    let comptime_nested_loops = nested_loop_rows(records, names, universe, package);

    RecordsData {
        names: names.table(),
        expr_types,
        binders,
        self_fns,
        generic_calls,
        trait_calls,
        inherent_calls,
        field_calls,
        inherent_call_bounds,
        generic_call_bounds,
        is_tests,
        directed_tags,
        handler_handled,
        method_selections,
        member_call_params,
        member_call_clauses,
        call_params,
        place_stores,
        hole_show,
        resolutions,
        comptime_records,
        comptime_loops,
        comptime_instance_records,
        comptime_instance_loops,
        comptime_nested_loops,
    }
}

fn copy_rows(
    records: &BodyRecords,
    names: &mut Names,
    universe: &Universe,
    package: &Package,
    env: &InstanceEnv,
) -> Vec<CopyRowData> {
    let mut rows: Vec<(&[u32], Span, &CopyRecords)> = records
        .comptime_records
        .iter()
        .map(|((path, at), records)| (path.as_slice(), *at, records))
        .collect();
    rows.sort_unstable_by(|a, b| (a.1.start, a.1.end, a.0).cmp(&(b.1.start, b.1.end, b.0)));
    rows.into_iter()
        .map(|(path, at, records)| CopyRowData {
            path: path.to_vec(),
            at,
            records: copy_data(universe, names, env, package, records),
        })
        .collect()
}

fn loop_rows(records: &BodyRecords, names: &mut Names, universe: &Universe) -> Vec<LoopRowData> {
    sorted_rows(
        records
            .comptime_loops
            .iter()
            .map(|(at, looped)| (*at, looped.clone())),
    )
    .into_iter()
    .map(|(at, looped)| LoopRowData {
        at,
        looped: loop_data(universe, names, &looped),
    })
    .collect()
}

/// The deterministic order of one instantiation's solved args: each
/// arg's member set in declaration order, so two rows that differ only
/// in args (the same body instantiated twice at one site) never tie and
/// fall to hash iteration order.
fn args_key<'u>(universe: &'u Universe, args: &[Ty]) -> Vec<&'u [TypeId]> {
    args.iter().map(|ty| universe.members(*ty)).collect()
}

/// The free-fn definition one encoded per-instance row's scope names.
/// A member scope row never reaches the encoder: `body_records` filters
/// every table to the declared generic body's own span, and a member
/// body's rows sit inside its impl item, outside every free body —
/// so the Member arm asserts that invariant and the row drops.
fn scope_def(body: &ds_check::type_of::InstanceBody) -> Option<&DefId> {
    match body {
        ds_check::type_of::InstanceBody::Fn(def) => Some(def),
        ds_check::type_of::InstanceBody::Member { .. } => {
            debug_assert!(
                false,
                "a member instance row never reaches the encoder: body_records filters rows to \
                 the declared generic body's own span, and a member body's rows sit inside its \
                 impl item"
            );
            None
        },
    }
}

fn instance_copy_rows(
    records: &BodyRecords,
    names: &mut Names,
    universe: &Universe,
    package: &Package,
    env: &InstanceEnv,
) -> Vec<InstanceCopyRowData> {
    let mut rows: Vec<InstanceCopyRow> = records
        .comptime_instance_records
        .iter()
        .filter_map(|((body, args, path, at), records)| {
            Some((
                scope_def(body)?,
                args.as_slice(),
                path.as_slice(),
                *at,
                records,
            ))
        })
        .collect();
    rows.sort_unstable_by(|a, b| {
        (
            a.3.start,
            a.3.end,
            package.def(*a.0).name.as_str(),
            a.2,
            args_key(universe, a.1),
        )
            .cmp(&(
                b.3.start,
                b.3.end,
                package.def(*b.0).name.as_str(),
                b.2,
                args_key(universe, b.1),
            ))
    });
    rows.into_iter()
        .map(|(def, args, path, at, records)| InstanceCopyRowData {
            scope: InstanceScopeData {
                def: def_of(package, names, *def),
                args: sets_of(universe, names, args),
            },
            path: path.to_vec(),
            at,
            records: copy_data(universe, names, env, package, records),
        })
        .collect()
}

fn instance_loop_rows(
    records: &BodyRecords,
    names: &mut Names,
    universe: &Universe,
    package: &Package,
) -> Vec<InstanceLoopRowData> {
    let mut rows: Vec<(&DefId, &[Ty], Span, &ComptimeLoop)> = records
        .comptime_instance_loops
        .iter()
        .filter_map(|((body, args, at), looped)| {
            Some((scope_def(body)?, args.as_slice(), *at, looped))
        })
        .collect();
    rows.sort_unstable_by(|a, b| {
        (
            a.2.start,
            a.2.end,
            package.def(*a.0).name.as_str(),
            args_key(universe, a.1),
        )
            .cmp(&(
                b.2.start,
                b.2.end,
                package.def(*b.0).name.as_str(),
                args_key(universe, b.1),
            ))
    });
    rows.into_iter()
        .map(|(def, args, at, looped)| InstanceLoopRowData {
            scope: InstanceScopeData {
                def: def_of(package, names, *def),
                args: sets_of(universe, names, args),
            },
            at,
            looped: loop_data(universe, names, looped),
        })
        .collect()
}

fn nested_loop_rows(
    records: &BodyRecords,
    names: &mut Names,
    universe: &Universe,
    package: &Package,
) -> Vec<NestedLoopRowData> {
    let mut rows: Vec<NestedLoopRow> = records
        .comptime_nested_loops
        .iter()
        .map(|((scope, path, at), looped)| {
            let scope = scope
                .as_ref()
                .and_then(|(body, args)| scope_def(body).map(|def| (def, args.as_slice())));
            (scope, path.as_slice(), *at, looped)
        })
        .collect();
    rows.sort_unstable_by(|a, b| {
        let scope =
            |row: &Option<(&DefId, &[Ty])>| row.map(|(def, _)| package.def(*def).name.clone());
        let args = |row: &Option<(&DefId, &[Ty])>| {
            row.map_or_else(Vec::new, |(_, args)| args_key(universe, args))
        };
        (a.2.start, a.2.end, scope(&a.0), args(&a.0), a.1).cmp(&(
            b.2.start,
            b.2.end,
            scope(&b.0),
            args(&b.0),
            b.1,
        ))
    });
    rows.into_iter()
        .map(|(scope, path, at, looped)| NestedLoopRowData {
            scope: scope.map(|(def, args)| InstanceScopeData {
                def: def_of(package, names, *def),
                args: sets_of(universe, names, args),
            }),
            path: path.to_vec(),
            at,
            looped: loop_data(universe, names, looped),
        })
        .collect()
}

/// Decodes one body's checked-records bundle onto the consumer's own
/// universe, package, and instance environment. Every name must resolve:
/// a record naming a producer declaration the consumer's link surface
/// does not bind refuses here rather than lowering over a wrong word.
/// `vars` carries the body's own parameter names to the consumer's
/// minted variable atoms over a cross-package decode — every `$`-spelled
/// name resolves through it and nothing else, so a producer-internal
/// variable refuses instead of landing on a same-spelled atom; `None`
/// is the same-universe round trip, every name resolving exactly.
pub fn decode_records(
    bytes: &[u8],
    universe: &mut Universe,
    package: &Package,
    instances: &InstanceEnv,
    vars: Option<&VarMap>,
) -> Result<BodyRecords, RecordsError> {
    let Some((&version, payload)) = bytes.split_first() else {
        return Err(RecordsError::Decode("an empty bundle"));
    };
    if version != RECORDS_VERSION {
        return Err(RecordsError::Decode("an unsupported bundle version"));
    }
    let data: RecordsData = postcard::from_bytes(payload)
        .map_err(|_| RecordsError::Decode("the payload does not decode"))?;
    decode::resolve(&data, universe, package, instances, vars)
}

/// Rebases one decoded body's records onto another compile's file
/// space: every span key and every span a value carries (a place
/// chain's root binder, a loop's record binder, a trait call's impl
/// site, a name use's local binder) maps through `map`. The producer's
/// file ids name its own registry, so a consumer re-registers the
/// declaring files and rewrites both halves — the tree beside these
/// records takes the same map.
pub fn rebase_records(records: &mut BodyRecords, map: &impl Fn(Span) -> Span) {
    let span = |at: &Span| map(*at);
    records.expr_types = take_mapped(&mut records.expr_types, span);
    records.binders = take_mapped(&mut records.binders, span);
    records.self_fns = take_set(&mut records.self_fns, span);
    records.field_calls = take_set(&mut records.field_calls, span);
    records.generic_calls = take_mapped(&mut records.generic_calls, span);
    records.trait_calls = records
        .trait_calls
        .iter()
        .map(|(at, call)| {
            (map(*at), TraitCall {
                impl_site: call.impl_site.map(map),
                ..call.clone()
            })
        })
        .collect();
    records.inherent_calls = take_mapped(&mut records.inherent_calls, span);
    records.inherent_call_bounds = take_mapped(&mut records.inherent_call_bounds, span);
    records.generic_call_bounds = take_mapped(&mut records.generic_call_bounds, span);
    records.is_tests = take_mapped(&mut records.is_tests, span);
    records.directed_tags = take_mapped(&mut records.directed_tags, span);
    records.handler_handled = take_mapped(&mut records.handler_handled, span);
    records.method_selections = take_mapped(&mut records.method_selections, span);
    records.member_call_params = take_mapped(&mut records.member_call_params, span);
    records.member_call_clauses = take_mapped(&mut records.member_call_clauses, span);
    records.call_params = take_mapped(&mut records.call_params, span);
    records.hole_show = take_mapped(&mut records.hole_show, span);
    records.place_stores = records
        .place_stores
        .iter()
        .map(|(at, store)| {
            (map(*at), PlaceStore {
                binder: map(store.binder),
                ..store.clone()
            })
        })
        .collect();
    for (_, res) in &mut records.resolutions {
        if let Res::Local { bind } = res {
            *bind = map(*bind);
        }
    }
    for (at, _) in &mut records.resolutions {
        *at = map(*at);
    }
    records.comptime_records = records
        .comptime_records
        .iter()
        .map(|((path, at), rec)| ((path.clone(), map(*at)), rec.clone()))
        .collect();
    records.comptime_loops = records
        .comptime_loops
        .iter()
        .map(|(at, looped)| {
            (map(*at), ComptimeLoop {
                binder: map(looped.binder),
                ..looped.clone()
            })
        })
        .collect();
    records.comptime_instance_records = records
        .comptime_instance_records
        .iter()
        .map(|((def, args, path, at), rec)| {
            (
                (
                    def.clone(),
                    std::rc::Rc::clone(args),
                    path.clone(),
                    map(*at),
                ),
                rec.clone(),
            )
        })
        .collect();
    records.comptime_instance_loops = records
        .comptime_instance_loops
        .iter()
        .map(|((def, args, at), looped)| {
            (
                (def.clone(), std::rc::Rc::clone(args), map(*at)),
                ComptimeLoop {
                    binder: map(looped.binder),
                    ..looped.clone()
                },
            )
        })
        .collect();
    records.comptime_nested_loops = records
        .comptime_nested_loops
        .iter()
        .map(|((scope, path, at), looped)| {
            ((scope.clone(), path.clone(), map(*at)), ComptimeLoop {
                binder: map(looped.binder),
                ..looped.clone()
            })
        })
        .collect();
}

/// One span-keyed table rebuilt over the map (a `HashMap` cannot map
/// in place when keys collide, and the rebase keeps rows distinct the
/// producer's span space already proved distinct).
fn take_mapped<V>(table: &mut HashMap<Span, V>, map: impl Fn(&Span) -> Span) -> HashMap<Span, V> {
    std::mem::take(table)
        .into_iter()
        .map(|(at, value)| (map(&at), value))
        .collect()
}

fn take_set(
    set: &mut std::collections::HashSet<Span>,
    map: impl Fn(&Span) -> Span,
) -> std::collections::HashSet<Span> {
    std::mem::take(set).into_iter().map(|at| map(&at)).collect()
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use ds_check::{DefId, InstanceEnv, Package, Universe, type_of::InstanceBody};
    use ds_diag::{FileId, Span};

    use super::{BodyRecords, CopyRecords, encode_body_records};

    /// A package whose first collected definition is `probe`, so a
    /// fabricated `DefId(0)` names it.
    fn package() -> Package {
        let mut files = ds_diag::Files::new();
        let file = files.add_source("records_probe.ds", "fn probe() { }\n");
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let mut package = Package::new();
        assert!(
            package.add_file(&ast).is_empty(),
            "the declaration collects clean"
        );
        package
    }

    /// The instance-copy rows of one body instantiated several times at
    /// one site (the same def, path, and span, differing solved args)
    /// encode byte-identically whatever order the source maps iterate
    /// in: the args' member sets order the tie.
    #[test]
    fn rows_tying_on_span_def_and_path_order_by_their_args() {
        let mut universe = Universe::new();
        let args: Vec<_> = (0..12)
            .map(|index| {
                let label = format!("tie{index}");
                let atom = universe.declare_tag(&label).expect("the tag declares");
                universe.set_ty(&[atom])
            })
            .collect();
        let package = package();
        let env = InstanceEnv::new();
        let at = Span::new(FileId::new(0), 10, 20);
        let build = |reverse: bool| {
            let mut records = BodyRecords::default();
            for index in 0..12 {
                let index = if reverse { 11 - index } else { index };
                records.comptime_instance_records.insert(
                    (
                        InstanceBody::Fn(DefId::from_raw(0)),
                        Rc::new(vec![args[index]]),
                        Vec::new(),
                        at,
                    ),
                    CopyRecords::default(),
                );
            }
            encode_body_records(&records, &universe, &package, &env)
        };
        let forward = build(false);
        let backward = build(true);
        assert_eq!(
            forward, backward,
            "two encodings of one body's records write identical bytes"
        );
    }
}
