//! Per-shape instantiation of free generic fns: the plan's site
//! discovery, the shape key, and the instance records.
//!
//! A free generic fn holds no table entry of its own. Every call site
//! entering it plans the body it needs before anything lowers: an
//! instance over the types the checker solved for the site's generic
//! arguments, or the ONE body where the site still names a variable (a
//! call from inside a body that lowers over its variables' Raw words).
//! Instances key by shape, so two argument types that lower identically
//! share one body, and every instance, its nested instances, and its
//! minted records plan inside the item holding the first site that
//! entered it — the plan stays a pure function of the trees, which is
//! what the served splice pins.

use ds_mod::Hash128;

use super::*;

/// One free generic fn declared in the package: the body the entering
/// sites instantiate.
pub(crate) struct GenericFn {
    /// The fn's name, the ONE body's table name.
    pub(crate) name: String,
    /// The fn's package definition.
    pub(crate) def: DefId,
    /// The fn's lambda shape: its parameters and block, held once for
    /// the ONE body and every instance the plan pushes.
    pub(crate) lambda: Rc<Expr>,
    /// The declared-body view of the same tree, planned per entry.
    pub(crate) decl: Rc<DeclFn>,
    /// The body's runtime-evidence demands after the package-wide
    /// propagation, the same list for the ONE body and every instance.
    pub(crate) pairs: Rc<Vec<RuntimePair>>,
    /// The fn's declared bounds, by parameter name.
    pub(crate) bounds: Rc<HashMap<String, HashSet<TraitId>>>,
    /// The decoded replayed body: the producer's checked records and
    /// name resolutions rebased onto this compile's own file space and
    /// tables. `None` on every own-package declaration, whose facts the
    /// analyzed package carries.
    pub(crate) replay: Option<Rc<ReplayBody>>,
}

impl GenericFn {
    /// One free generic fn: the lambda shape the ONE body and every instance
    /// plan from, and the declared-body view of that same tree — its
    /// parameter list and block, built once here instead of per entry.
    pub(crate) fn new(
        name: String,
        def: DefId,
        lambda: Expr,
        pairs: Rc<Vec<RuntimePair>>,
        bounds: Rc<HashMap<String, HashSet<TraitId>>>,
        replay: Option<Rc<ReplayBody>>,
    ) -> Self {
        let lambda = Rc::new(lambda);
        let decl = {
            let Expr::Lambda { params, body, .. } = &*lambda else {
                unreachable!("a free generic fn registers a lambda-armed local");
            };
            Rc::new(DeclFn {
                params: Rc::new(params.clone()),
                body: Rc::new((**body).clone()),
            })
        };
        Self {
            name,
            def,
            lambda,
            decl,
            pairs,
            bounds,
            replay,
        }
    }
}

/// One linked generic body the plan replays: the decoded checked-records
/// bundle beside the decoded name resolutions, both rebased onto this
/// compile's own file ids. The discovery and the lens read these where
/// an own-package body reads `analyzed.checked`, since a producer body
/// holds no consumer-checked span-keyed row at all.
pub(crate) struct ReplayBody {
    /// The decoded records.
    pub(crate) records: ds_dsi::BodyRecords,
    /// The decoded resolutions, span-sorted.
    pub(crate) res: Resolutions,
}

/// One instantiation of a free generic fn: the body lowered over the
/// types one entering site solved. The plan keys the body by the
/// generic fn's definition and the solved argument types, and the entry
/// carries the substitution the body lowers under and the substituted
/// return on its own `ret` row, so the instance record itself holds the
/// one fact the plan entry cannot: the concrete parameter types the
/// entering site stages and re-spans its arguments against.
pub(crate) struct Instance {
    /// The body's parameter types under the substitution.
    pub(crate) params: Rc<[Ty]>,
}

/// The key instances share a body by: the shape every type the checker
/// recorded for the body takes under the substitution, in the body's
/// fixed type order. Two substitutions agreeing on it lower the same
/// code, so they share one body.
pub(crate) type InstanceKey = [ShapeKey];

/// The most instances one generic body plans. A body entering itself
/// over an argument shape that keeps growing (a tuple over its own
/// variable) never reaches a fixed point; the cap refuses it typed,
/// where the frame width alone would never.
pub(super) const MAX_INSTANCES_OF_ONE_BODY: usize = 256;

/// Walks one planned entry's body: its lambda and spawn sites mint their
/// records and its calls entering a free generic fn plan their targets.
/// Each entry walks once, when the plan pushes it.
pub(super) fn walk_entry(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    at: u32,
) -> Result<(), LowerError> {
    let analyzed = found.analyzed;
    let (bounds, subst, file, body, comptime_instance, comptime_path, comptime_stack, replay) = {
        let entry = &plan.functions[at as usize];
        (
            entry.bounds.clone(),
            entry.subst.clone(),
            entry.lambda.span().file,
            WalkedBody::of(entry),
            entry.comptime_instance.clone(),
            entry.comptime_path.clone(),
            entry.comptime_stack.clone(),
            entry.replay.clone(),
        )
    };
    // The walked entry's expansion scope and mint site ride the walk: a
    // per-instance `for comptime` loop inside descends the instance
    // tables' copies, a lambda or spawned child minted inside one
    // inherits the scope exactly as it inherits the substitution, and a
    // record minted inside a written copy starts at that copy's path so
    // its synthesized body reads the same per-copy tables the minting
    // copy does. A named body starts empty; nested loops push their own
    // indices past the seed.
    let saved_path = std::mem::replace(&mut found.comptime_path, comptime_path);
    let saved_stack = std::mem::replace(&mut found.comptime_stack, comptime_stack);
    let saved_scope = found.comptime_instance.take();
    found.comptime_instance = comptime_instance;
    let ctx = MintCtx {
        enclosing: at,
        bounds,
        subst,
        replay: replay.as_deref(),
        res: match &replay {
            // a replayed body reads the producer's resolutions, rebased
            // onto this compile's own file space; the file the tree's
            // spans name indexes an own-file table it never holds rows in
            Some(body) => &body.res,
            None => &analyzed.resolutions[file.as_u32() as usize],
        },
    };
    let walked = discover_expr(plan, found, &ctx, body.expr());
    found.comptime_path = saved_path;
    found.comptime_stack = saved_stack;
    found.comptime_instance = saved_scope;
    walked
}

/// The body tree a walking entry reads, held as a shared handle: the walk
/// plans nested entries through `&mut plan`, so it cannot keep the plan's
/// own borrow of the entry.
enum WalkedBody {
    /// A declared entry's block.
    Block(Rc<Expr>),
    /// A const-arrow lambda, whose own block is the body.
    Lambda(Rc<Expr>),
}

impl WalkedBody {
    /// The handle for one planned entry.
    fn of(entry: &PlannedFn) -> Self {
        match &entry.decl {
            Some(decl) => Self::Block(Rc::clone(&decl.body)),
            None => Self::Lambda(Rc::clone(&entry.lambda)),
        }
    }

    /// The body tree the discovery walks.
    fn expr(&self) -> &Expr {
        match self {
            Self::Block(block) => block,
            Self::Lambda(lambda) => match &**lambda {
                Expr::Lambda { body, .. } => body,
                _ => unreachable!("a non-declared entry plans a lambda shape"),
            },
        }
    }
}

/// One call site entering a free generic fn: the instance over the
/// solved argument types when the site's substitution makes them
/// concrete, else the ONE body. A body pushed here walks at once, so
/// its own sites and mints plan inside the entry holding this site.
pub(super) fn enter_site(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    ctx: &MintCtx,
    callee: &Expr,
    call_span: Span,
) -> Result<(), LowerError> {
    let Some(def) = free_callee_def(found, ctx.res, ctx.replay, callee, call_span) else {
        return Ok(());
    };
    let Some(generic) = plan.generic_fn(def) else {
        return Ok(());
    };
    // The site's solved arguments, the copy-routed read: inside a
    // `for comptime` copy the record lives in the per-copy tables, and
    // inside a replayed body in the decoded bundle.
    let solved = copy_record_at(
        &found.analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        call_span,
    )
    .and_then(|rec| rec.generic_call.clone())
    .or_else(|| {
        ctx.replay
            .and_then(|replay| replay.records.generic_calls.get(&call_span))
            .cloned()
    })
    .or_else(|| {
        found
            .analyzed
            .checked
            .generic_calls
            .get(&call_span)
            .cloned()
    })
    .unwrap_or_default();
    let args = match &ctx.subst {
        Some(subst) => solved
            .iter()
            .map(|&ty| found.types.substitute(subst, ty, call_span))
            .collect::<Result<Vec<_>, _>>()?,
        None => solved,
    };
    let concrete = !args.is_empty()
        && args
            .iter()
            .all(|&ty| !crate::types::has_variables(found.types.universe(), ty));
    let (index, planned) = if concrete {
        plan.instance(found, &generic, &args, call_span)?
    } else {
        let (index, planned) = plan.one_body(&generic);
        plan.note_one_body_seed(index, call_span);
        (index, planned)
    };
    if planned {
        walk_seeded_body(plan, found, index, call_span)?;
    }
    Ok(())
}

/// Walks a freshly pushed ONE body, blaming a refusal minted inside it
/// on the seeding call site: the body lowers over the declaring file's
/// own spans (a stdlib's ambient body), which names no text the user
/// wrote — the site whose types stayed variable seeds the walk, so its
/// span is the program point the refusal answers to.
pub(super) fn walk_seeded_body(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    index: u32,
    seed: Span,
) -> Result<(), LowerError> {
    walk_entry(plan, found, index).map_err(|err| err.blamed_on(seed))
}

/// The free function one call's callee names, by the resolution rules the
/// call walk applies: a plain name, a UFCS dot-call the method tier did
/// not claim, or a module alias's qualified call.
fn free_callee_def(
    found: &Discovery<'_, '_>,
    res: &Resolutions,
    replay: Option<&ReplayBody>,
    callee: &Expr,
    call_span: Span,
) -> Option<DefId> {
    match callee {
        Expr::Path { span, .. } => match res.get(*span) {
            Some(Res::Def(def)) => Some(*def),
            _ => None,
        },
        Expr::Field { name, .. } => match res.get(name.span) {
            Some(Res::Dot(DotRes::Free { func, fed_param: 0 }))
                if !member_routed(found, replay, call_span) =>
            {
                Some(*func)
            },
            Some(Res::Dot(DotRes::Module { func })) => Some(*func),
            _ => None,
        },
        _ => None,
    }
}

/// The recorded types of one generic body, split by what the body does
/// with them. A value's type — an expression's, a binder's, a handler's
/// result, a place's — can meet a tag dispatch inside the body, so its
/// atom identity is part of the code. A callee instantiation's types —
/// a generic call's solved arguments, a member clause's — only name the
/// shape the site stages as words: the caller bakes no tag of them and
/// the callee's own body keys the dispatch it runs, so two shapes whose
/// staged types take one word span share the body.
///
/// Both lists sit in a fixed order (the type index, no duplicate), cover
/// the whole substitution domain, and the instance key reads exactly
/// them: a type the walk reads and these lists miss refuses at the walk
/// instead of lowering a variable's word.
#[derive(Default)]
pub(super) struct BodyTypes {
    /// Value types, the body's own reads.
    pub(super) values: Vec<Ty>,
    /// Callee instantiation types, staged as words.
    pub(super) staged: Vec<Ty>,
}

impl BodyTypes {
    /// Both lists in the type index order, no duplicate: the fixed order
    /// the instance key, its digest, and the substitution cache read.
    pub(super) fn sorted(mut self) -> Self {
        for list in [&mut self.values, &mut self.staged] {
            list.sort_unstable_by_key(|ty: &Ty| ty.index());
            list.dedup();
        }
        self
    }

    /// Both lists' types, the substitution domain.
    pub(super) fn iter(&self) -> impl Iterator<Item = &Ty> {
        self.values.iter().chain(self.staged.iter())
    }
}

/// Every type the checker recorded for one generic fn's body.
fn body_types(analyzed: &Analyzed, generic: &GenericFn) -> BodyTypes {
    let span = generic.lambda.span();
    let inside = |at: Span| at.file == span.file && at.start >= span.start && at.end <= span.end;
    let mut out = BodyTypes::default();
    if let Some(&fn_ty) = analyzed.checked.def_types.get(&generic.def)
        && let Some((params, ret)) = fn_sig_of(&analyzed.decls.universe, fn_ty)
    {
        out.values.extend_from_slice(params);
        out.values.push(ret);
    }
    // A replayed body reads the decoded bundle: the producer's records
    // rebased onto this compile's tables, never the consumer-checked
    // rows a producer body holds none of.
    let Some(replay) = &generic.replay else {
        fill_body_types(analyzed, &inside, &mut out);
        return out.sorted();
    };
    let checked = &replay.records;
    for val in checked.expr_types.values() {
        out.values.push(val.ty);
    }
    for fact in checked.binders.values() {
        out.values.push(fact.ty);
    }
    for solved in checked.generic_calls.values() {
        out.staged.extend(solved.iter().copied());
    }
    for bounds in checked.generic_call_bounds.values() {
        out.values.extend(bounds.iter().map(|(_, _, _, ty)| *ty));
    }
    for call in checked.trait_calls.values() {
        out.values.push(call.recv);
    }
    for params in checked.member_call_params.values() {
        out.values.extend(params.iter().copied());
    }
    for solved in checked.member_call_clauses.values() {
        out.staged.extend(solved.iter().copied());
    }
    for ty in checked.is_tests.values() {
        out.values.push(*ty);
    }
    for ty in checked.handler_handled.values() {
        out.values.push(*ty);
    }
    for store in checked.place_stores.values() {
        out.values.push(store.root_ty);
        for step in &store.steps {
            match step {
                PlaceStep::Field { ty, .. } | PlaceStep::Index { elem: ty, .. } => {
                    out.values.push(*ty);
                },
            }
        }
    }
    for rec in checked.comptime_records.values() {
        push_copy_types(rec, &mut out);
    }
    out.sorted()
}

/// The checked-record types of one `for comptime` copy record, the
/// body-walk's own order: every keyed read's type joins the
/// substitution domain.
fn push_copy_types(rec: &ds_check::type_of::CopyRecords, out: &mut BodyTypes) {
    if let Some(val) = &rec.val {
        out.values.push(val.ty);
    }
    if let Some(fact) = &rec.binder {
        out.values.push(fact.ty);
    }
    if let Some(solved) = &rec.generic_call {
        out.staged.extend(solved.iter().copied());
    }
    if let Some(bounds) = &rec.generic_bounds {
        out.values.extend(bounds.iter().map(|(_, _, _, ty)| *ty));
    }
    if let Some(call) = &rec.trait_call {
        out.values.push(call.recv);
    }
    if let Some(params) = &rec.member_params {
        out.values.extend(params.iter().copied());
    }
    if let Some(solved) = &rec.member_clause {
        out.staged.extend(solved.iter().copied());
    }
    if let Some(ty) = rec.is_test {
        out.values.push(ty);
    }
    if let Some(store) = &rec.place_store {
        out.values.push(store.root_ty);
        for step in &store.steps {
            match step {
                PlaceStep::Field { ty, .. } | PlaceStep::Index { elem: ty, .. } => {
                    out.values.push(*ty);
                },
            }
        }
    }
    if let Some(ty) = rec.handler_handled {
        out.values.push(ty);
    }
}

/// The atoms one type mentions, its declarations' nests included: the
/// one AtomKind recursion the instance planners share, the per-atom
/// callback deciding what each visit binds.
pub(super) fn walk_ty<S>(
    universe: &ds_check::Universe,
    ty: Ty,
    state: &mut S,
    visit: &impl Fn(TypeId, &mut S),
) {
    for &atom in universe.members(ty) {
        walk_atom(universe, atom, state, visit);
    }
}

/// One atom and the nested atoms its declaration carries.
pub(super) fn walk_atom<S>(
    universe: &ds_check::Universe,
    atom: TypeId,
    state: &mut S,
    visit: &impl Fn(TypeId, &mut S),
) {
    visit(atom, state);
    let Ok(decl) = universe.atom_decl(atom) else {
        return;
    };
    match decl.kind.clone() {
        AtomKind::Apply(_, args) => {
            for &arg in &args {
                walk_ty(universe, arg, state, visit);
            }
        },
        AtomKind::Tuple(elements) => {
            for &element in &elements {
                walk_atom(universe, element, state, visit);
            }
        },
        AtomKind::FnSig(params, ret) => {
            for &param in &params {
                walk_ty(universe, param, state, visit);
            }
            walk_ty(universe, ret, state, visit);
        },
        AtomKind::Unit | AtomKind::Struct(_) | AtomKind::Enum(_) | AtomKind::Reserved => {},
    }
}

/// The own-package body's recorded types: the analyzed tables filtered
/// to the body's span, in the fixed order the substitution domain reads.
pub(super) fn fill_body_types(
    analyzed: &Analyzed,
    inside: &impl Fn(Span) -> bool,
    out: &mut BodyTypes,
) {
    let checked = &analyzed.checked;
    for (at, val) in &checked.expr_types {
        if inside(*at) {
            out.values.push(val.ty);
        }
    }
    for (at, fact) in &checked.binders {
        if inside(*at) {
            out.values.push(fact.ty);
        }
    }
    for (at, solved) in &checked.generic_calls {
        if inside(*at) {
            out.staged.extend(solved);
        }
    }
    for (at, bounds) in &checked.generic_call_bounds {
        if inside(*at) {
            out.values.extend(bounds.iter().map(|(_, _, _, ty)| *ty));
        }
    }
    for (at, call) in &checked.trait_calls {
        if inside(*at) {
            out.values.push(call.recv);
        }
    }
    for (at, params) in &checked.member_call_params {
        if inside(*at) {
            out.values.extend(params);
        }
    }
    for (at, solved) in &checked.member_call_clauses {
        if inside(*at) {
            out.staged.extend(solved);
        }
    }
    for (at, ty) in &checked.is_tests {
        if inside(*at) {
            out.values.push(*ty);
        }
    }
    // the handler's handled set: the difference rule's tag dispatch, a
    // record the lowering reads through the lens like every other row
    for (at, ty) in &checked.handler_handled {
        if inside(*at) {
            out.values.push(*ty);
        }
    }
    for (at, store) in &checked.place_stores {
        if inside(*at) {
            out.values.push(store.root_ty);
            for step in &store.steps {
                match step {
                    PlaceStep::Field { ty, .. } | PlaceStep::Index { elem: ty, .. } => {
                        out.values.push(*ty);
                    },
                }
            }
        }
    }
    // The `for comptime` copies' per-span records: a copy's keyed reads
    // type as its own field, so two shapes whose copies differ key
    // different instances.
    for ((_, at), rec) in &checked.comptime_records {
        if !inside(*at) {
            continue;
        }
        if let Some(val) = &rec.val {
            out.values.push(val.ty);
        }
        if let Some(fact) = &rec.binder {
            out.values.push(fact.ty);
        }
        if let Some(solved) = &rec.generic_call {
            out.staged.extend(solved.iter().copied());
        }
        if let Some(bounds) = &rec.generic_bounds {
            out.values.extend(bounds.iter().map(|(_, _, _, ty)| *ty));
        }
        if let Some(call) = &rec.trait_call {
            out.values.push(call.recv);
        }
        if let Some(params) = &rec.member_params {
            out.values.extend(params.iter().copied());
        }
        if let Some(solved) = &rec.member_clause {
            out.staged.extend(solved.iter().copied());
        }
        if let Some(ty) = rec.is_test {
            out.values.push(ty);
        }
        if let Some(store) = &rec.place_store {
            out.values.push(store.root_ty);
            for step in &store.steps {
                match step {
                    PlaceStep::Field { ty, .. } | PlaceStep::Index { elem: ty, .. } => {
                        out.values.push(*ty);
                    },
                }
            }
        }
        if let Some(ty) = rec.handler_handled {
            out.values.push(ty);
        }
        // A copy's directed label atom is a TypeId, not a Ty — the
        // label's tag use lowers through the same shapes the val records
        // carry, so the key covers it transitively.
    }
}

/// The body's own variable atoms to the solved argument types: the fn's
/// generic parameters, in declaration order, bind to the variables the
/// body's checking minted, found by name anywhere in the fn's recorded
/// signature — the checker pushes the generics and solves the signature
/// and the body in one scope, so a variable nested inside a tuple
/// parameter, an application's arguments, or a nested fn type is one of
/// these atoms and the instance declaration's minting is bridged by the
/// written parameter name.
fn body_vars(analyzed: &Analyzed, generic: &GenericFn, args: &[Ty]) -> HashMap<TypeId, Ty> {
    let universe = &analyzed.decls.universe;
    let Some(sig) = analyzed.decls.fns.get(&generic.def) else {
        return HashMap::new();
    };
    let Some(&fn_ty) = analyzed.checked.def_types.get(&generic.def) else {
        return HashMap::new();
    };
    let Some((params, ret)) = fn_sig_of(universe, fn_ty) else {
        return HashMap::new();
    };
    let mut vars = HashMap::new();
    let bind = |atom: TypeId, vars: &mut HashMap<TypeId, Ty>| {
        let Some(name) = crate::shape::var_param_name(universe, atom) else {
            return;
        };
        if let Some(&arg) = sig
            .generics
            .iter()
            .position(|param| param.name == name)
            .and_then(|at| args.get(at))
        {
            vars.insert(atom, arg);
        }
    };
    for &ty in params {
        walk_ty(universe, ty, &mut vars, &bind);
    }
    walk_ty(universe, ret, &mut vars, &bind);
    vars
}

impl Plan {
    /// The free generic fn's ONE body, pushed when no site entered it
    /// yet: the body a call site still naming a variable targets.
    pub(crate) fn one_body(&mut self, generic: &GenericFn) -> (u32, bool) {
        match self.index.get(&generic.def) {
            Some(&index) => (index, false),
            None => (self.push_free_generic(generic), true),
        }
    }

    /// The instance of one generic fn over the solved argument types:
    /// the body lowered over that shape, shared with every site whose
    /// argument types take the same shape. The body's recorded types are
    /// substituted here in full, so the walk's reads are cache hits.
    /// `site` is the entering call's span, which a substitution refusal
    /// names.
    fn instance(
        &mut self,
        found: &mut Discovery<'_, '_>,
        generic: &Rc<GenericFn>,
        args: &[Ty],
        site: Span,
    ) -> Result<(u32, bool), LowerError> {
        if let Some(&index) = self.instance_args.get(&(generic.def, args.to_vec())) {
            return Ok((index, false));
        }
        let solved_args: Rc<Vec<Ty>> = Rc::new(args.to_vec());
        let body = self.generic_body_types(found.analyzed, generic);
        let subst = found.types.subst(body_vars(found.analyzed, generic, args));
        for &ty in body.iter() {
            found.types.substitute(&subst, ty, site)?;
        }
        let key = instance_key(
            self,
            found,
            &subst,
            &body,
            generic.lambda.span(),
            &generic.lambda,
            Some(&(ds_check::type_of::InstanceBody::Fn(generic.def), args)),
            generic.replay.as_deref(),
        )?;
        let key = reseat_key(
            key,
            generic.pairs.as_ref(),
            args,
            &found.analyzed.decls.universe,
        );
        let mut planned = false;
        let index = if let Some(&index) = self.instances.get(&(generic.def, key.clone())) {
            index
        } else {
            let count = self
                .instances
                .keys()
                .filter(|(def, _)| *def == generic.def)
                .count();
            if count >= MAX_INSTANCES_OF_ONE_BODY {
                return Err(LowerError::unsupported(
                    generic.lambda.span(),
                    "a generic fn instantiating itself without end",
                    "its body enters itself over an argument shape that keeps growing; name a \
                     fixed shape at some depth of the recursion",
                ));
            }
            let substituted = |ty: Ty| {
                if let Some(hit) = found.types.substituted(&subst, ty) {
                    return Ok(hit);
                }
                // a type naming no substituted variable is itself —
                // the substitution mints nothing for it — while one
                // naming a variable the discovery never resolved is
                // the belt this loud refusal owns
                if subst.mentions(found.types.universe(), ty) {
                    return Err(LowerError::unsupported(
                        generic.lambda.span(),
                        "a generic fn's signature",
                        "the discovery substituted every recorded type but this one; report the \
                         construct",
                    ));
                }
                Ok(ty)
            };
            let fn_ty = found
                .analyzed
                .checked
                .def_types
                .get(&generic.def)
                .copied()
                .expect("a planned generic fn carries a checked type");
            let (params, ret) = fn_sig_of(found.types.universe(), fn_ty)
                .expect("a generic fn's checked type is a function type");
            let params = params
                .iter()
                .map(|&ty| substituted(ty))
                .collect::<Result<Vec<_>, _>>()?;
            let ret = substituted(ret)?;
            let name = self.instance_name(found, &generic.name, &key);
            let index = self.push_fn(PlannedFn {
                def: Some(generic.def),
                decl: Some(Rc::clone(&generic.decl)),
                ret: Some(ret),
                evidence: generic.pairs.clone(),
                bounds: generic.bounds.clone(),
                instance: Some(Rc::new(Instance {
                    params: params.into(),
                })),
                subst: Some(subst),
                comptime_instance: Some(Rc::new((
                    ds_check::type_of::InstanceBody::Fn(generic.def),
                    Rc::clone(&solved_args),
                ))),
                replay: generic.replay.clone(),
                ..PlannedFn::skeleton(name, Rc::clone(&generic.lambda))
            });
            self.instances.insert((generic.def, key), index);
            planned = true;
            index
        };
        self.instance_args
            .insert((generic.def, args.to_vec()), index);
        Ok((index, planned))
    }

    /// One generic fn's recorded types, collected once.
    fn generic_body_types(&mut self, analyzed: &Analyzed, generic: &GenericFn) -> Rc<BodyTypes> {
        if let Some(types) = self.body_types.get(&generic.def) {
            return Rc::clone(types);
        }
        let types = Rc::new(body_types(analyzed, generic));
        self.body_types.insert(generic.def, Rc::clone(&types));
        types
    }

    /// One instance's table name: the generic fn's name at the shape
    /// key's digest, so a body keeps its name across compiles while its
    /// shape holds. A digest two keys share gets an ordinal. The free
    /// generic fn's and the impl member's planners share the mint.
    pub(super) fn instance_name(
        &self,
        found: &Discovery<'_, '_>,
        name: &str,
        key: &InstanceKey,
    ) -> String {
        let probe = Shapes::new(found.analyzed, found.types, HashSet::new());
        let rendered = probe.render_key(key);
        let digest = u64::from_le_bytes(
            Hash128::compute(rendered.as_bytes()).as_bytes()[..8]
                .try_into()
                .expect("a digest holds eight bytes"),
        );
        let base = format!("{name}@{digest:016x}");
        let mut candidate = base.clone();
        let mut ordinal = 1;
        while self.taken_names.contains(&candidate) {
            candidate = format!("{base}~{ordinal}");
            ordinal += 1;
        }
        candidate
    }
}

/// The instance key one re-seating body takes: a body carrying
/// runtime-evidence demands re-seats those seats statically under the
/// lens, and the baked dispatches answer the substitution's own types —
/// an answer the shape key cannot see (same-shaped distinct atoms
/// resolve different serving instances), so the substitution's argument
/// atoms join the key unshared, the ord seam's precedent.
pub(super) fn reseat_key(
    key: Rc<InstanceKey>,
    pairs: &[RuntimePair],
    args: &[Ty],
    universe: &ds_check::Universe,
) -> Rc<InstanceKey> {
    if pairs.is_empty() {
        return key;
    }
    let mut keyed = key.to_vec();
    keyed.push(ShapeKey::DispatchAtoms(
        args.iter()
            .map(|&ty| {
                let mut atoms = universe.members(ty).to_vec();
                atoms.sort_unstable();
                atoms
            })
            .collect(),
    ));
    Rc::from(keyed)
}

/// The shape key of one generic body under one substitution: every
/// recorded type's shape, over the substituted type the discovery
/// resolved it to, plus the ord seams the body bakes at lowering. A
/// callee instantiation's types key by their word span alone.
pub(super) fn instance_key(
    plan: &Plan,
    found: &mut Discovery<'_, '_>,
    subst: &Subst,
    body: &BodyTypes,
    within: Span,
    tree: &Expr,
    scope: Option<&(ds_check::type_of::InstanceBody, &[Ty])>,
    replay: Option<&ReplayBody>,
) -> Result<Rc<InstanceKey>, LowerError> {
    let mut fold = KeyFold::default();
    if let Some((body, args)) = scope {
        fold.in_flight.insert((body.clone(), args.to_vec()));
    }
    let keys = key_fold_keys(
        plan, found, subst, body, within, tree, scope, replay, true, &mut fold,
    )?;
    Ok(Rc::from(keys))
}

/// The per-fold recursion under one instance key: the (def, args) pairs
/// whose key this fold is computing above the current frame (a cycle
/// assumes the twin's contribution equal — the same (def, args) plans
/// the same body, so the skipped entry cannot split shapes agreeing
/// everywhere else), the completed callees' digests (the key is a pure
/// function of the checker's rows, so one computation serves every
/// caller), and the depth under the plan's own runaway guard.
#[derive(Default)]
struct KeyFold {
    in_flight: HashSet<(ds_check::type_of::InstanceBody, Vec<Ty>)>,
    memo: HashMap<(ds_check::type_of::InstanceBody, Vec<Ty>), u64>,
    depth: usize,
}

/// The depth the callee-key recursion reaches before it contributes
/// nothing further. A generic body instantiating itself over growing
/// argument shapes never reaches a fixed point; the plan's own instance
/// cap refuses that walk later, and this cap only keeps the key
/// computation finite under it.
const CALLEE_KEY_DEPTH: usize = 64;

/// One list of a body's recorded types keyed under the fold's
/// strictness rule: the substituted type, skipped where it still names a
/// variable the callee fold never binds. A staged list keys by its word
/// span alone ([`Shapes::staged_key`]).
fn fold_type_list(
    keys: &mut Vec<ShapeKey>,
    probe: &mut Shapes<'_>,
    found: &Discovery<'_, '_>,
    subst: &Subst,
    types: &[Ty],
    strict: bool,
    staged: bool,
) -> Result<(), LowerError> {
    for &ty in types {
        let ty = found.types.substituted(subst, ty).unwrap_or(ty);
        // The strict fold is the planned instance's own key: a type the
        // substitution never binds refuses there, the loud belt the
        // walk's reads lean on. The callee folds ride one level out —
        // their digests only split shapes, so a variable the callee's
        // own argument shapes never bind contributes nothing instead of
        // refusing a program whose walk never keys that callee.
        if !strict && crate::types::has_variables(found.types.universe(), ty) {
            continue;
        }
        keys.push(if staged { probe.staged_key(ty)? } else { probe.type_key(ty)? });
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn key_fold_keys(
    plan: &Plan,
    found: &mut Discovery<'_, '_>,
    subst: &Subst,
    body: &BodyTypes,
    within: Span,
    tree: &Expr,
    scope: Option<&(ds_check::type_of::InstanceBody, &[Ty])>,
    replay: Option<&ReplayBody>,
    strict: bool,
    fold: &mut KeyFold,
) -> Result<Vec<ShapeKey>, LowerError> {
    let deinits = found.deinits.clone();
    let mut probe = Shapes::new(found.analyzed, found.types, deinits);
    let mut keys = Vec::with_capacity(body.values.len() + body.staged.len());
    fold_type_list(
        &mut keys,
        &mut probe,
        found,
        subst,
        &body.values,
        strict,
        false,
    )?;
    fold_type_list(
        &mut keys,
        &mut probe,
        found,
        subst,
        &body.staged,
        strict,
        true,
    )?;
    ord_seam_keys(found, subst, within, &mut keys)?;
    copy_dispatch_keys(found, scope, within, &mut keys);
    copy_bound_keys(plan, found, subst, scope, within, tree, &mut keys)?;
    call_callee_keys(
        plan, found, subst, within, tree, scope, replay, fold, &mut keys,
    )?;
    member_dispatch_keys(found, subst, within, tree, replay, &mut keys)?;
    Ok(keys)
}

/// The expression one body-wide dispatch site at `at` names, by the
/// same descent the discovery walk runs: a call's callee, or an
/// interpolation hole's operand span.
enum SiteAt<'a> {
    Callee(&'a Expr),
    Hole(Span),
}

/// The callee expression of the call whose own span is `at`: the
/// generic-call keys read it through the same descent the discovery
/// walk runs, so the resolver answers the callee's definition from the
/// same name the walk read.
fn call_callee_at(e: &Expr, at: Span) -> Option<&Expr> {
    match site_at(e, at) {
        Some(SiteAt::Callee(callee)) => Some(callee),
        _ => None,
    }
}

fn site_at(e: &Expr, at: Span) -> Option<SiteAt<'_>> {
    if let Expr::Call { span, callee, .. } = e
        && *span == at
    {
        return Some(SiteAt::Callee(callee));
    }
    match e {
        Expr::Str { parts, .. } => {
            for part in parts {
                match part {
                    StrPart::Expr { span, expr } => {
                        if *span == at {
                            return Some(SiteAt::Hole(expr.span()));
                        }
                        if let Some(hit) = site_at(expr, at) {
                            return Some(hit);
                        }
                    },
                    StrPart::Ident { span, name } => {
                        if *span == at {
                            return Some(SiteAt::Hole(name.span));
                        }
                    },
                    StrPart::Text { .. } => {},
                }
            }
            None
        },
        Expr::Lambda { body, .. } => site_at(body, at),
        Expr::Struct { fields, .. } => {
            for (_, value) in fields {
                if let Some(value) = value
                    && let Some(hit) = site_at(value, at)
                {
                    return Some(hit);
                }
            }
            None
        },
        Expr::Tuple { items, .. } | Expr::List { items, .. } => {
            for item in items {
                if let Some(hit) = site_at(item, at) {
                    return Some(hit);
                }
            }
            None
        },
        Expr::Call {
            callee,
            args,
            trailing,
            ..
        } => {
            if let Some(hit) = site_at(callee, at) {
                return Some(hit);
            }
            for arg in args {
                if let Some(hit) = site_at(&arg.value, at) {
                    return Some(hit);
                }
            }
            if let Some(tail) = trailing {
                return site_at(tail, at);
            }
            None
        },
        Expr::Paren { inner, .. }
        | Expr::Unary { expr: inner, .. }
        | Expr::Is { expr: inner, .. }
        | Expr::Try { expr: inner, .. } => site_at(inner, at),
        Expr::Binary { left, right, .. }
        | Expr::Range {
            start: left,
            end: right,
            ..
        }
        | Expr::Assign { left, right, .. } => site_at(left, at).or_else(|| site_at(right, at)),
        Expr::Field { recv, .. } => site_at(recv, at),
        Expr::FieldKey { recv, name, .. } => site_at(recv, at).or_else(|| site_at(name, at)),
        Expr::Index { recv, index, .. } => site_at(recv, at).or_else(|| site_at(index, at)),
        Expr::MapApply { key, value, .. } => site_at(key, at).or_else(|| site_at(value, at)),
        Expr::If {
            cond, then, else_, ..
        } => {
            if let Some(hit) = site_at(cond, at) {
                return Some(hit);
            }
            if let Some(hit) = site_block(then, at) {
                return Some(hit);
            }
            else_.as_ref().and_then(|e| site_at(e, at))
        },
        Expr::Match {
            scrutinee, arms, ..
        } => {
            if let Some(hit) = site_at(scrutinee, at) {
                return Some(hit);
            }
            for arm in arms {
                if let Some(guard) = &arm.guard
                    && let Some(hit) = site_at(guard, at)
                {
                    return Some(hit);
                }
                if let Some(hit) = site_at(&arm.body, at) {
                    return Some(hit);
                }
            }
            None
        },
        Expr::While { cond, body, .. } => site_at(cond, at).or_else(|| site_block(body, at)),
        Expr::For { iter, body, .. } => site_at(iter, at).or_else(|| site_at(body, at)),
        Expr::Return { expr, .. } => expr.as_ref().and_then(|e| site_at(e, at)),
        Expr::Nursery { body, .. } | Expr::Defer { body, .. } | Expr::Spawn { body, .. } => {
            site_block(body, at)
        },
        Expr::Block(block) => site_block(block, at),
        Expr::Literal { .. }
        | Expr::RawStr { .. }
        | Expr::Path { .. }
        | Expr::FnType { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::Invalid(_) => None,
    }
}

/// The expression one dispatch site's receiver reads: a dot-call's
/// receiver expression, or an interpolation hole's operand.
fn site_receiver_span(tree: &Expr, at: Span) -> Option<Span> {
    match site_at(tree, at) {
        Some(SiteAt::Callee(Expr::Field { recv, .. })) => Some(recv.span()),
        Some(SiteAt::Hole(span)) => Some(span),
        _ => None,
    }
}

/// The block arm of the site scan.
fn site_block(block: &BlockExpr, at: Span) -> Option<SiteAt<'_>> {
    for stmt in &block.stmts {
        let found = match &stmt.kind {
            StmtKind::Expr(e) => site_at(e, at),
            StmtKind::Local(local) => site_at(&local.init, at),
            StmtKind::Fn(f) => f.body.as_ref().and_then(|b| site_block(b, at)),
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// The generic-call sites the body stages: each solved call into a fn
/// whose body could hold a per-instance loop bakes the callee's
/// function-table index, and the index follows the callee's planned
/// body — two entering shapes whose solved arguments take the same
/// shape plan distinct callee bodies when the callee's own copy
/// dispatch or its own callees differentiate, so the callee's
/// transitive key rides the caller's key as one digest per site. The
/// sites sort by span and the digests dedup, keeping the key (and the
/// instance names it digests) deterministic run to run, and the
/// recursion reads the checker's own rows only — no plan state moves,
/// which is what the served splice pins.
#[allow(clippy::too_many_arguments)]
fn call_callee_keys(
    plan: &Plan,
    found: &mut Discovery<'_, '_>,
    subst: &Subst,
    within: Span,
    tree: &Expr,
    scope: Option<&(ds_check::type_of::InstanceBody, &[Ty])>,
    replay: Option<&ReplayBody>,
    fold: &mut KeyFold,
    keys: &mut Vec<ShapeKey>,
) -> Result<(), LowerError> {
    if fold.depth >= CALLEE_KEY_DEPTH {
        return Ok(());
    }
    let inside =
        |at: Span| at.file == within.file && at.start >= within.start && at.end <= within.end;
    let mut sites: Vec<(Span, Vec<Ty>)> = Vec::new();
    // A replayed body reads the decoded bundle's call rows alone: its
    // spans address this compile's own files, and the comptime
    // expansion rows the own-body scope arm reads refuse at the seed
    // before a replayed body ever plans.
    if let Some(replay) = replay {
        for (at, solved) in &replay.records.generic_calls {
            if !inside(*at) {
                continue;
            }
            let mut args = Vec::with_capacity(solved.len());
            for &ty in solved {
                args.push(found.types.substitute(subst, ty, *at)?);
            }
            sites.push((*at, args));
        }
    } else {
        for (at, solved) in &found.analyzed.checked.generic_calls {
            if !inside(*at) {
                continue;
            }
            let mut args = Vec::with_capacity(solved.len());
            for &ty in solved {
                args.push(found.types.substitute(subst, ty, *at)?);
            }
            sites.push((*at, args));
        }
        if let Some((body, args)) = scope {
            let args: &[Ty] = args;
            for ((row_def, row_args, _, at), rec) in
                &found.analyzed.checked.comptime_instance_records
            {
                if *row_def != *body || row_args.as_slice() != args || !inside(*at) {
                    continue;
                }
                if let Some(solved) = &rec.generic_call {
                    sites.push((*at, solved.clone()));
                }
            }
        }
    }
    sites.sort_by(|left, right| {
        (left.0.file.as_u32(), left.0.start, left.0.end).cmp(&(
            right.0.file.as_u32(),
            right.0.start,
            right.0.end,
        ))
    });
    let res = match replay {
        Some(replay) => &replay.res,
        None => &found.analyzed.resolutions[within.file.as_u32() as usize],
    };
    let mut digests: Vec<u64> = Vec::new();
    for (at, args) in sites {
        let Some(callee) = call_callee_at(tree, at) else {
            continue;
        };
        let Some(callee_def) = free_callee_def(found, res, replay, callee, at) else {
            continue;
        };
        let Some(generic) = plan.generic_fn(callee_def) else {
            continue;
        };
        // The walk's own gate: an argument list naming a variable (or
        // absent) keeps the ONE body, its index the def's own — no
        // per-shape fact to key.
        let concrete = !args.is_empty()
            && args
                .iter()
                .all(|&ty| !crate::types::has_variables(found.types.universe(), ty));
        if !concrete {
            continue;
        }
        // The staging span's own belt: arguments whose value span
        // exceeds the u8 word index never stage — the walk refuses the
        // entering shape before any callee index bakes — so the fold
        // contributes nothing for them and a shape growing by self
        // entry stays finite under the depth cap.
        {
            let mut probe = Shapes::new(found.analyzed, found.types, found.deinits.clone());
            let mut width = 0usize;
            for &ty in &args {
                width += shape_words(probe.shape(ty)?.as_ref()).len();
            }
            if width > u8::MAX as usize {
                continue;
            }
        }
        if let Some(&digest) = fold.memo.get(&(
            ds_check::type_of::InstanceBody::Fn(callee_def),
            args.clone(),
        )) {
            digests.push(digest);
            continue;
        }
        if !fold.in_flight.insert((
            ds_check::type_of::InstanceBody::Fn(callee_def),
            args.clone(),
        )) {
            continue;
        }
        fold.depth += 1;
        let digest = callee_key_digest(plan, found, &generic, &args, fold)?;
        fold.depth -= 1;
        digests.push(digest);
    }
    digests.sort_unstable();
    digests.dedup();
    keys.extend(digests.into_iter().map(ShapeKey::CalleeShape));
    Ok(())
}

/// One callee's transitive instance key, digested: the same fold the
/// callee's own planning runs, over its own substitution and expansion
/// scope, rendered and hashed so the caller's key carries one
/// deterministic entry per staging site.
fn callee_key_digest(
    plan: &Plan,
    found: &mut Discovery<'_, '_>,
    generic: &Rc<GenericFn>,
    args: &[Ty],
    fold: &mut KeyFold,
) -> Result<u64, LowerError> {
    let body = body_types(found.analyzed, generic);
    let subst = found.types.subst(body_vars(found.analyzed, generic, args));
    let scope = (ds_check::type_of::InstanceBody::Fn(generic.def), args);
    let keys = key_fold_keys(
        plan,
        found,
        &subst,
        &body,
        generic.lambda.span(),
        &generic.lambda,
        Some(&scope),
        generic.replay.as_deref(),
        false,
        fold,
    )?;
    let deinits = found.deinits.clone();
    let probe = Shapes::new(found.analyzed, found.types, deinits);
    let rendered = probe.render_key(&keys);
    let digest = u64::from_le_bytes(
        Hash128::compute(rendered.as_bytes()).as_bytes()[..8]
            .try_into()
            .expect("a digest holds eight bytes"),
    );
    fold.memo.insert(
        (
            ds_check::type_of::InstanceBody::Fn(generic.def),
            args.to_vec(),
        ),
        digest,
    );
    Ok(digest)
}

/// The dispatch identities one planned instance's per-instance copy
/// expansions bake: the checker-solved trait instance, inherent method,
/// and interpolation-show method each copy-local dispatch stage rides.
/// Same-shaped receivers dispatching to different impls share a shape
/// key, so the identities join the key unshared — the ord seam's
/// precedent — and the rows sort by copy path and span, keeping the
/// key (and the instance names it digests) deterministic run to run. A
/// body with no expansion scope (the ONE Raw-word body alone) lowers
/// its per-instance copies as a refusal, so nothing bakes and the fold
/// reads none.
fn copy_dispatch_keys(
    found: &Discovery<'_, '_>,
    scope: Option<&(ds_check::type_of::InstanceBody, &[Ty])>,
    within: Span,
    keys: &mut Vec<ShapeKey>,
) {
    let Some((body, args)) = scope else {
        return;
    };
    let args: &[Ty] = args;
    let inside =
        |at: Span| at.file == within.file && at.start >= within.start && at.end <= within.end;
    let mut staged: Vec<(Vec<u32>, u32, u32, Vec<ShapeKey>)> = found
        .analyzed
        .checked
        .comptime_instance_records
        .iter()
        .filter(|((row_def, row_args, _, at), rec)| {
            *row_def == *body
                && row_args.as_slice() == args
                && inside(*at)
                && (rec.trait_call.is_some()
                    || rec.inherent_call.is_some()
                    || rec.hole_show.is_some())
        })
        .map(|((_, _, path, at), rec)| {
            let mut staged_keys = Vec::new();
            if let Some(call) = &rec.trait_call {
                staged_keys.push(ShapeKey::DispatchInstance(call.instance.index()));
            }
            if let Some(method) = rec.inherent_call {
                staged_keys.push(ShapeKey::DispatchMethod(method.index()));
            }
            if let Some(method) = rec.hole_show {
                staged_keys.push(ShapeKey::DispatchMethod(method.index()));
            }
            (path.clone(), at.start, at.end, staged_keys)
        })
        .collect();
    staged.sort_by(|left, right| (&left.0, left.1, left.2).cmp(&(&right.0, right.1, right.2)));
    for (_, _, _, staged_keys) in staged {
        keys.extend(staged_keys);
    }
}

/// The bound answers one planned instance's per-instance copy
/// expansions bake at copy-local seam and call sites: an ord row's
/// serving instance (the sort's comparator word, the ord-routed pick's
/// callable — the same bake the body-wide rows cover) and a served row
/// whose callee's frame stages a runtime-evidence chain for the bound
/// (the constant word the entering site bakes exactly when the callee's
/// demands name the pair). Same-shaped entering shapes whose copies
/// resolve different instances share a shape key, so the ids join the
/// key unshared — the ord seam's and the copy dispatch's precedent.
/// Rows the callee demands nothing for stay out: their served ids bake
/// nothing, and folding them would split shapes the sharing pins hold
/// together. A body with no expansion scope (the ONE Raw-word body
/// alone) reads none — its per-instance copies refuse at lowering.
/// Rows sort by copy path and span, keeping the key (and the instance
/// names it digests) deterministic run to run.
fn copy_bound_keys(
    plan: &Plan,
    found: &mut Discovery<'_, '_>,
    subst: &Subst,
    scope: Option<&(ds_check::type_of::InstanceBody, &[Ty])>,
    within: Span,
    tree: &Expr,
    keys: &mut Vec<ShapeKey>,
) -> Result<(), LowerError> {
    let Some((body, args)) = scope else {
        return Ok(());
    };
    let args: &[Ty] = args;
    let universe = &found.analyzed.decls.universe;
    let ord = universe.trait_by_name("ord");
    let inside =
        |at: Span| at.file == within.file && at.start >= within.start && at.end <= within.end;
    // the row list carries each record beside its kind: the chain demand
    // reads the same record's callee facts (the inherent call's method),
    // and the ord re-solve wants the row's own span
    let mut rows: Vec<(&Vec<u32>, Span, bool, &ds_check::type_of::CopyRecords)> = Vec::new();
    for ((row_def, row_args, path, at), rec) in &found.analyzed.checked.comptime_instance_records {
        if *row_def != *body || row_args.as_slice() != args || !inside(*at) {
            continue;
        }
        if rec.generic_bounds.is_some() {
            rows.push((path, *at, true, rec));
        }
        if rec.inherent_bounds.is_some() {
            rows.push((path, *at, false, rec));
        }
    }
    rows.sort_by(|left, right| {
        (&left.0, left.1.start, left.1.end).cmp(&(&right.0, right.1.start, right.1.end))
    });
    let mut baked: Vec<u32> = Vec::new();
    let mut chains: Vec<ShapeKey> = Vec::new();
    for (_, at, generic, rec) in rows {
        if generic {
            let bounds = rec.generic_bounds.as_ref().expect("the row filter ran");
            for &(var, bound, ref served, solved) in bounds {
                if Some(bound) == ord {
                    match served {
                        ds_check::instance_solve::BoundAnswer::One(instance) => {
                            baked.push(instance.index());
                        },
                        ds_check::instance_solve::BoundAnswer::Members(table) => {
                            for instance in table {
                                baked.push(instance.index());
                            }
                        },
                        ds_check::instance_solve::BoundAnswer::Frame => {
                            let Some(ord) = ord else { continue };
                            // the expansion's solved type is concrete; the
                            // substitution is the identity over it, the
                            // same resolve the site's own seam runs
                            ord_seam_instance(found, subst, universe, ord, solved, at, &mut baked)?;
                        },
                    }
                } else {
                    let servers: &[InstanceId] = match served {
                        ds_check::instance_solve::BoundAnswer::One(instance) => {
                            std::slice::from_ref(instance)
                        },
                        ds_check::instance_solve::BoundAnswer::Members(table) => table,
                        ds_check::instance_solve::BoundAnswer::Frame => &[],
                    };
                    if let Some(callee) = call_callee_at(tree, at)
                        && let Some(def) = free_callee_def(
                            found,
                            &found.analyzed.resolutions[within.file.as_u32() as usize],
                            None,
                            callee,
                            at,
                        )
                        && let Some(generic) = plan.generic_fn(def)
                        && generic
                            .pairs
                            .iter()
                            .any(|pair| pair_binds(found, pair, universe, var, bound))
                    {
                        for instance in servers {
                            chains.push(ShapeKey::DispatchInstance(instance.index()));
                        }
                    }
                }
            }
        } else {
            let bounds = rec.inherent_bounds.as_ref().expect("the row filter ran");
            for &(var, bound, ref served) in bounds {
                if Some(bound) == ord {
                    let servers: &[InstanceId] = match served {
                        // a concrete expansion target resolves the
                        // instance the site's own seam bakes; an
                        // unserved row belongs to a body the walk
                        // refused already (an ambiguous or unserved
                        // concrete target fires at the check)
                        ds_check::instance_solve::BoundAnswer::One(instance) => {
                            std::slice::from_ref(instance)
                        },
                        ds_check::instance_solve::BoundAnswer::Members(table) => table,
                        ds_check::instance_solve::BoundAnswer::Frame => &[],
                    };
                    for instance in servers {
                        baked.push(instance.index());
                    }
                } else {
                    let servers: &[InstanceId] = match served {
                        ds_check::instance_solve::BoundAnswer::One(instance) => {
                            std::slice::from_ref(instance)
                        },
                        ds_check::instance_solve::BoundAnswer::Members(table) => table,
                        ds_check::instance_solve::BoundAnswer::Frame => &[],
                    };
                    if let Some(&method) = rec.inherent_call.as_ref()
                        && let Some(&impl_site) = found.analyzed.decls.inherent_impls.get(&method)
                        && let Some(member) = plan
                            .generic_member(impl_site, &found.analyzed.package.method(method).name)
                        && member
                            .pairs
                            .iter()
                            .any(|pair| pair_binds(found, pair, universe, var, bound))
                    {
                        for instance in servers {
                            chains.push(ShapeKey::DispatchInstance(instance.index()));
                        }
                    }
                }
            }
        }
    }
    baked.sort_unstable();
    keys.extend(baked.into_iter().map(ShapeKey::OrdInstance));
    keys.extend(chains);
    Ok(())
}

/// Whether one runtime-evidence demand names the bound a copy-local
/// call's row records: the pair keys by the written parameter name the
/// row's variable bridges to, and the demand's member belongs to the
/// row's trait — the same match the entering site's staging runs.
fn pair_binds(
    found: &Discovery<'_, '_>,
    pair: &RuntimePair,
    universe: &ds_check::Universe,
    var: TypeId,
    bound: TraitId,
) -> bool {
    if crate::shape::var_param_name(universe, var).as_deref() != Some(pair.var.as_str()) {
        return false;
    }
    let MethodOwner::Trait(def) = found.analyzed.package.method(pair.method).owner else {
        return false;
    };
    found.analyzed.decls.traits.get(&def).copied() == Some(bound)
}

/// The ord instances the body-wide seam rows bake: an ord bound the
/// written walk answered only through an in-scope assumption (the
/// element type is the body's own variable) joins the key with the
/// serving instance the substitution resolves, whenever it concretizes
/// the variable.
/// The lowering's ord seams (the sort's comparator word, the ord-routed
/// picks) re-solve the same rows through the same resolve, so the key
/// must determine the baked callable — the entries sort ascending,
/// keeping the key (and the instance names it digests) deterministic
/// run to run. A variable the substitution never binds contributes
/// nothing: the ONE body's seams keep their refusal.
fn ord_seam_keys(
    found: &mut Discovery<'_, '_>,
    subst: &Subst,
    within: Span,
    keys: &mut Vec<ShapeKey>,
) -> Result<(), LowerError> {
    let universe = &found.analyzed.decls.universe;
    let Some(ord) = universe.trait_by_name("ord") else {
        return Ok(());
    };
    let inside =
        |at: Span| at.file == within.file && at.start >= within.start && at.end <= within.end;
    let mut baked: Vec<u32> = Vec::new();
    for (at, rows) in &found.analyzed.checked.generic_call_bounds {
        if !inside(*at) {
            continue;
        }
        for &(_, bound, ref served, solved) in rows {
            if matches!(served, ds_check::instance_solve::BoundAnswer::Frame) && bound == ord {
                ord_seam_instance(found, subst, universe, ord, solved, *at, &mut baked)?;
            }
        }
    }
    for (at, rows) in &found.analyzed.checked.inherent_call_bounds {
        if !inside(*at) {
            continue;
        }
        for &(var, bound, ref served) in rows {
            if matches!(served, ds_check::instance_solve::BoundAnswer::Frame) && bound == ord {
                // the bound row carries the serving impl's own
                // variable atom; the walked body's written parameter
                // name bridges it to the substitution's binding
                let Some(name) = crate::shape::var_param_name(universe, var) else {
                    continue;
                };
                let Some(ty) = subst.by_param_name(universe, &name) else {
                    continue;
                };
                ord_seam_instance(found, subst, universe, ord, ty, *at, &mut baked)?;
            }
        }
    }
    baked.sort_unstable();
    keys.extend(baked.into_iter().map(ShapeKey::OrdInstance));
    Ok(())
}

/// One seam's resolved instance under the substitution: a concrete
/// substituted type resolving through the package's own serving
/// instances (the same read the lowering's seam runs). A variable left,
/// or a type no unique instance serves, contributes nothing.
fn ord_seam_instance(
    found: &mut Discovery<'_, '_>,
    subst: &Subst,
    universe: &ds_check::Universe,
    ord: TraitId,
    ty: Ty,
    at: Span,
    out: &mut Vec<u32>,
) -> Result<(), LowerError> {
    let ty = found.types.substitute(subst, ty, at)?;
    if crate::types::has_variables(universe, ty) {
        return Ok(());
    }
    let env = &found.analyzed.decls.instances;
    if let Some(instance) =
        ds_check::instance_solve::resolve(universe, env, &[], ord, ty, None).solved()
    {
        out.push(instance.index());
    }
    Ok(())
}

/// The precise member types one body-wide dispatch inside the body
/// resolves through the body's own type variable: for every solved
/// trait-method, inherent dot-call, or interpolation-hole site whose
/// written receiver or solved clause names a variable the substitution
/// binds, the substituted receiver's and clause types' member atoms join
/// the key. Same-shaped distinct atoms share a shape key and reach
/// different member or impl bodies, so the key alone would bake the
/// first entering shape's dispatch into the twin's call — the ord seam's
/// precedent. A variable the substitution never binds contributes
/// nothing: a shared ONE body's site keeps its refusal.
fn member_dispatch_keys(
    found: &mut Discovery<'_, '_>,
    subst: &Subst,
    within: Span,
    tree: &Expr,
    replay: Option<&ReplayBody>,
    keys: &mut Vec<ShapeKey>,
) -> Result<(), LowerError> {
    let inside =
        |at: Span| at.file == within.file && at.start >= within.start && at.end <= within.end;
    let mut sites: Vec<(Span, Ty, Option<Vec<Ty>>)> = Vec::new();
    if let Some(replay) = replay {
        for (at, call) in &replay.records.trait_calls {
            if inside(*at) {
                sites.push((
                    *at,
                    call.recv,
                    replay.records.member_call_clauses.get(at).cloned(),
                ));
            }
        }
        for at in replay.records.inherent_calls.keys() {
            if !inside(*at) {
                continue;
            }
            let Some(recv) = site_receiver_span(tree, *at)
                .and_then(|span| replay.records.expr_types.get(&span).copied())
            else {
                continue;
            };
            sites.push((
                *at,
                recv.ty,
                replay.records.member_call_clauses.get(at).cloned(),
            ));
        }
    } else {
        let checked = &found.analyzed.checked;
        for (at, call) in &checked.trait_calls {
            if inside(*at) {
                sites.push((*at, call.recv, checked.member_call_clauses.get(at).cloned()));
            }
        }
        for at in checked.inherent_calls.keys() {
            if !inside(*at) {
                continue;
            }
            let Some(recv) = site_receiver_span(tree, *at)
                .and_then(|span| checked.expr_types.get(&span).copied())
            else {
                continue;
            };
            sites.push((*at, recv.ty, checked.member_call_clauses.get(at).cloned()));
        }
    }
    sites.sort_by_key(|(at, ..)| (at.file.as_u32(), at.start, at.end));
    for (at, recv, clause) in sites {
        let scoped = subst.mentions(&found.analyzed.decls.universe, recv)
            || clause.as_ref().is_some_and(|types| {
                types
                    .iter()
                    .any(|&ty| subst.mentions(&found.analyzed.decls.universe, ty))
            });
        if !scoped {
            continue;
        }
        let recv = found.types.substitute(subst, recv, at)?;
        if crate::types::has_variables(found.types.universe(), recv) {
            continue;
        }
        let mut groups = vec![sorted_members(found.types.universe(), recv)];
        let mut ready = true;
        for ty in clause.into_iter().flatten() {
            let ty = found.types.substitute(subst, ty, at)?;
            if crate::types::has_variables(found.types.universe(), ty) {
                ready = false;
                break;
            }
            groups.push(sorted_members(found.types.universe(), ty));
        }
        if ready {
            keys.push(ShapeKey::DispatchAtoms(groups));
        }
    }
    Ok(())
}

/// One solved type's member atoms in id order: the precise identity a
/// dispatch key carries.
fn sorted_members(universe: &ds_check::Universe, ty: Ty) -> Vec<TypeId> {
    let mut atoms = universe.members(ty).to_vec();
    atoms.sort_unstable();
    atoms
}
