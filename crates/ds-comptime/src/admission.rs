//! The fence's admission: the walk deciding which bodies join the
//! comptime slice's plan set. The row gate ([`row_admits`]) admits the
//! pure and trap-only rows, the member door admits own-package impl
//! bodies over the solved dispatch tables, and every refusal names the
//! owner declaration, the callee, and the call. The fence's remaining
//! seams — install, argument staging, embedding, reflection — stay in
//! the crate root.

use std::collections::{HashMap, HashSet};

use ds_check::{Analyzed, DefId, DotRes, Effect, EffectRow, MethodId, MethodOwner, Res};
use ds_diag::{Diagnostic, ErrorCode, Span};
use ds_parse::{Ast, BlockExpr, Expr, ItemKind, ParamMode, StrPart};

use crate::{ComptimeFn, ConstSite, items_of, walk_expr};
/// The fence's row predicate: a pure row
/// admits, and a row of `trap` alone admits — trap is deterministic and
/// never the fence's business, a trap the fenced run hits reporting as
/// the comptime call's own compile error. Every other row (a world row,
/// an error row, a nursery internal, or any of them beside `trap`)
/// refuses.
pub(super) fn row_admits(row: EffectRow) -> bool {
    row.minus(EffectRow::of(Effect::Trap)).is_pure()
}

/// The fence's callee admission: an ordinary runtime callee admits by its
/// own solved row — an empty (pure) row and a row of `trap` alone admit the
/// callee's body into the slice ([`row_admits`]), every other row refusing at
/// the fence naming the comptime fn, the callee, and the call. The rows
/// are the effects pass's solved fixpoint, so a direct callee's row
/// already carries its transitive closure: one refusing reach anywhere
/// behind a callee refuses that callee here. Trap never refuses here —
/// a trap the fenced run hits reports as the comptime call's own
/// compile error — so the pass's unsolved-type over-approximation (every
/// trapping operator rows `trap`) fences nothing. A generic callee admits
/// the same way: its per-shape instances plan into the slice at the
/// entering call sites (the call sites inside comptime bodies and
/// admitted helpers always name concrete shapes), its body walking the
/// same doors a free fn's does. A member call admits through the solved
/// dispatch tables when the dispatch names an own-package impl body —
/// the body joins the walk and the (impl site, member) pair joins the
/// slice's plan set; a linked body, a trait's declared default body,
/// and the runtime-evidence form (a dispatch resolving at run over a
/// type variable) refuse. An admitted callee still refuses when the
/// slice cannot plan what it reaches — a binding shape no module
/// function lowers. The slice's lowering keeps its belt refusal for the
/// shapes this walk does not match (a fn-value indirection), and the
/// install seam keeps the world refusal (DS2033's capability
/// diagnostic) behind the admission.
/// One fence refusal's owner: the declaration the diagnostic names — a
/// comptime function or an exported const — with the error code its own
/// seam refuses under.
struct Owner {
    name: String,
    span: Span,
    kind: &'static str,
    code: ErrorCode,
}

pub(super) struct Admission<'a> {
    analyzed: &'a Analyzed,
    effects: &'a ds_check::Effects,
    /// One plannable ordinary fn per def: its file and its lambda body.
    bodies: HashMap<DefId, (usize, &'a Expr)>,
    /// The comptime declarations the walk starts from: def, file, body.
    roots: Vec<(DefId, usize, &'a Expr)>,
    /// The dep-side evaluation sites the walk starts from: the const's
    /// name, its binding span, its file, and its initializer.
    const_roots: Vec<(String, Span, usize, &'a Expr)>,
    /// The admitted defs, in first-admit order — the slice's plan set.
    admitted: Vec<DefId>,
    /// Per-def admission state: present while a def is walked (a cycle
    /// admits, the fenced VM's stack bounding it), the value marking a
    /// finished admission.
    states: HashMap<DefId, bool>,
    /// Every struct whose declaration carries a `deinit` member:
    /// the slice plans no hooks, so a literal of one refuses at the
    /// fence — the hook's side effects cannot silently skip at comptime.
    deinits: HashSet<DefId>,
    /// The impl items' member bodies: impl item span -> member name ->
    /// (file, fn-name span, body). The member door admits these into the
    /// walk, and the (impl site, member) pair joins the slice's plan set.
    impl_bodies: HashMap<Span, HashMap<String, (usize, Span, &'a BlockExpr)>>,
    /// The member bodies the walk admitted, as (impl item span, member
    /// name) in first-admit order — the slice's plan set beside
    /// `admitted`.
    members: Vec<(Span, String)>,
    /// Member bodies already walked, keyed by the fn name's span (one
    /// declaration one key): the member half of `states`' cycle guard.
    member_states: HashSet<Span>,
}

impl<'a> Admission<'a> {
    pub(super) fn new<T>(
        asts: &'a [T],
        analyzed: &'a Analyzed,
        effects: &'a ds_check::Effects,
        sites: &[ConstSite],
    ) -> Self
    where
        T: std::borrow::Borrow<Ast>,
    {
        let mut bodies = HashMap::default();
        let mut roots = Vec::new();
        let mut const_roots = Vec::new();
        let mut deinits = HashSet::default();
        let mut impl_bodies: HashMap<Span, HashMap<String, (usize, Span, &BlockExpr)>> =
            HashMap::default();
        for ast in asts.iter().map(std::borrow::Borrow::<Ast>::borrow) {
            for item in items_of(ast) {
                let ItemKind::Struct(decl) = &item.kind else {
                    continue;
                };
                if !decl
                    .members
                    .iter()
                    .any(|member| matches!(member, ds_parse::StructMember::Deinit { .. }))
                {
                    continue;
                }
                if let Some(def) = analyzed.package.lookup_type(&decl.name.name) {
                    deinits.insert(def);
                }
            }
        }
        for (index, ast) in asts
            .iter()
            .enumerate()
            .map(|(index, ast)| (index, std::borrow::Borrow::borrow(ast)))
        {
            for item in items_of(ast) {
                if let ItemKind::Impl(imp) = &item.kind {
                    for f in &imp.fns {
                        let Some(body) = &f.body else {
                            continue;
                        };
                        impl_bodies
                            .entry(item.span)
                            .or_default()
                            .insert(f.name.name.clone(), (index, f.name.span, body));
                    }
                    continue;
                }
                let ItemKind::Local(local) = &item.kind else {
                    continue;
                };
                let ds_parse::Pattern::Binding { name, .. } = &local.pat else {
                    continue;
                };
                let Some(def) = analyzed.package.lookup_value(&name.name) else {
                    continue;
                };
                let Expr::Lambda { params, .. } = &local.init else {
                    // a dep-side evaluation site's root: the initializer
                    // the fence walks the same way a comptime fn's body
                    if sites.iter().any(|site| site.def == def) {
                        const_roots.push((name.name.clone(), name.span, index, &local.init));
                    }
                    continue;
                };
                if params
                    .iter()
                    .any(|p| matches!(p.mode, ParamMode::Comptime(_)))
                {
                    roots.push((def, index, &local.init));
                } else if !local.mutable && is_runtime_fn(def, analyzed) {
                    bodies.insert(def, (index, &local.init));
                }
            }
        }
        Self {
            analyzed,
            effects,
            bodies,
            roots,
            const_roots,
            admitted: Vec::new(),
            states: HashMap::default(),
            deinits,
            impl_bodies,
            members: Vec::new(),
            member_states: HashSet::default(),
        }
    }

    /// The slice's plan set: every row-admitted callee the walk admitted.
    pub(super) fn admitted(&self) -> &[DefId] {
        &self.admitted
    }

    /// Walks every comptime fn's and evaluation site's reaches; the
    /// first refusal wins.
    pub(super) fn check(&mut self, fns: &[ComptimeFn]) -> Option<Diagnostic> {
        let roots = self.roots.clone();
        for (def, file, body) in roots {
            let Some(f) = fns.iter().find(|f| f.def == def) else {
                continue;
            };
            let owner = Owner {
                name: f.name.clone(),
                span: f.span,
                kind: "comptime function",
                code: ErrorCode::ComptimeCalleeRefusal,
            };
            if let Some(diagnostic) = self.walk_body(&owner, file, body, None) {
                return Some(diagnostic);
            }
        }
        let roots = self.const_roots.clone();
        for (name, span, file, body) in roots {
            let owner = Owner {
                name,
                span,
                kind: "exported const",
                code: ErrorCode::LinkedConstEvalRefusal,
            };
            if let Some(diagnostic) = self.walk_body(&owner, file, body, None) {
                return Some(diagnostic);
            }
        }
        None
    }

    /// One body's reach walk: the deinit-literal gate, the
    /// interpolation-hole gate, the callee admissions, and the member
    /// door, the first refusal winning. `via` names the enclosing
    /// helper a refusal rides inside, shaping the messages.
    fn walk_body(
        &mut self,
        owner: &Owner,
        file: usize,
        body: &Expr,
        via: Option<&str>,
    ) -> Option<Diagnostic> {
        let analyzed = self.analyzed;
        let res = &analyzed.resolutions[file];
        let mut found: Option<Diagnostic> = None;
        walk_expr(body, &mut |expr: &Expr, is_callee: bool| {
            if found.is_some() {
                return;
            }
            if let Some(diagnostic) = self.deinit_literal(expr, res, owner, via) {
                found = Some(diagnostic);
                return;
            }
            if let Some(diagnostic) = self.hole_gate(expr, owner, via) {
                found = Some(diagnostic);
                return;
            }
            // a member call opens through its call node's solved
            // dispatch tables; the callee spelling's own reach is the
            // call's business, so only a member reach off a non-callee
            // node is a standalone member value
            if let Expr::Call {
                span: call_span,
                callee,
                ..
            } = expr
                && member_callee(res, callee)
            {
                let name = callee_name(res, callee).unwrap_or_default();
                if let Some(diagnostic) = self.member_door(owner, *call_span, &name, via) {
                    found = Some(diagnostic);
                }
                return;
            }
            for (span, name, target) in reaches(res, expr) {
                match target {
                    Target::Fn(callee) => {
                        if is_runtime_fn(callee, analyzed)
                            && let Err(diagnostic) = self.admit(owner, callee, span)
                        {
                            found = Some(diagnostic);
                            return;
                        }
                    },
                    Target::Member if !is_callee => {
                        let inside = via
                            .map(|helper| format!(" inside `{helper}`"))
                            .unwrap_or_default();
                        found = Some(member_refusal(
                            owner,
                            span,
                            format!(
                                "the {} `{}` reaches the member spelling `{name}`{inside} outside \
                                 a call; the slice plans no binding for a member value",
                                owner.kind, owner.name
                            ),
                        ));
                        return;
                    },
                    Target::Member => {},
                }
            }
        });
        found
    }

    /// The slice's plan set for impl members: the (impl item span,
    /// member name) pairs the walk admitted, in first-admit order.
    pub(super) fn slice_members(&self) -> &[(Span, String)] {
        &self.members
    }

    /// One interpolation hole whose operand carries a solved `show`
    /// dispatch: the implicit dispatch keeps the lowering's belt
    /// refusal (a printable primitive or a spelled member call still
    /// lowers), so the fence refuses it ahead of the slice.
    fn hole_gate(&self, expr: &Expr, owner: &Owner, via: Option<&str>) -> Option<Diagnostic> {
        let Expr::Str { parts, .. } = expr else {
            return None;
        };
        for part in parts {
            let span = match part {
                StrPart::Expr { span, .. } | StrPart::Ident { span, .. } => *span,
                StrPart::Text { .. } => continue,
            };
            if self
                .analyzed
                .checked
                .hole_show_dispatches
                .contains_key(&span)
            {
                let inside = via
                    .map(|helper| format!(" inside `{helper}`"))
                    .unwrap_or_default();
                return Some(
                    Diagnostic::error(
                        owner.code,
                        format!(
                            "the {} `{}` reaches an interpolation hole whose implicit `show` \
                             dispatch{inside}; the dispatch has no slice lowering — print a \
                             printable primitive or spell the member call",
                            owner.kind, owner.name
                        ),
                    )
                    .with_primary(span, "this hole")
                    .with_secondary(owner.span, owner.kind),
                );
            }
        }
        None
    }

    /// A bodiless builtin member's native seam: the fenced VM's pure
    /// core serves it (a world seam refusing at the fenced builtin
    /// row), so the walk admits it like a spelled body.
    fn native_seam_serves(&self, method: MethodId) -> bool {
        let decl = self.analyzed.package.method(method);
        matches!(&decl.owner, MethodOwner::Inherent(target)
            if ds_lower::member_seam(target, &decl.name).is_some())
    }

    /// The member door: the solved dispatch at the call span decides.
    /// An own-package impl body joins the walk and the slice's plan
    /// set; a linked body, a trait's declared default body, and the
    /// runtime-evidence form (a dispatch the checker recorded nothing
    /// for — it resolves at run over a type variable) refuse, each
    /// naming its own seam.
    fn member_door(
        &mut self,
        owner: &Owner,
        call_span: Span,
        name: &str,
        via: Option<&str>,
    ) -> Option<Diagnostic> {
        let checked = &self.analyzed.checked;
        let decls = &self.analyzed.decls;
        if let Some(&method) = checked.inherent_calls.get(&call_span) {
            let member = self.analyzed.package.method(method).name.clone();
            if decls.linked_inherent.get(&method).is_some() {
                return Some(member_refusal(
                    owner,
                    call_span,
                    format!(
                        "the {} `{}` reaches the member call `{name}`, whose body lives in a \
                         linked package{ride}; the fenced run installs no dep module, so the call \
                         refuses here",
                        owner.kind,
                        owner.name,
                        ride = via
                            .map(|helper| format!(" (inside `{helper}`)"))
                            .unwrap_or_default()
                    ),
                ));
            }
            if let Some(&site) = decls.inherent_impls.get(&method) {
                if self
                    .impl_bodies
                    .get(&site)
                    .is_some_and(|m| m.contains_key(&member))
                {
                    return self.admit_member_body(owner, site, &member, call_span, via);
                }
                // the body miss: a builtin face's bodiless member routes
                // to its native seam (the fenced VM's pure core serves
                // it, a world seam refusing at the fenced builtin row)
                if self.native_seam_serves(method) {
                    return None;
                }
                return Some(member_refusal(
                    owner,
                    call_span,
                    format!(
                        "the {} `{}` reaches the member call `{name}`, whose body no walked tree \
                         spells and no native seam serves; the call refuses here",
                        owner.kind, owner.name
                    ),
                ));
            }
            // no own-package impl item and no linked row: a bodiless
            // builtin member serves through its native seam the same way
            // as the body miss above; everything else refuses
            if self.native_seam_serves(method) {
                return None;
            }
            return Some(member_refusal(
                owner,
                call_span,
                format!(
                    "the {} `{}` reaches the member call `{name}`, whose body no walked tree \
                     spells and no native seam serves; the call refuses here",
                    owner.kind, owner.name
                ),
            ));
        }
        if let Some(tc) = checked.trait_calls.get(&call_span) {
            let member = self.analyzed.package.method(tc.method).name.clone();
            if let Some(site) = tc.impl_site {
                return self.admit_member_body(owner, site, &member, call_span, via);
            }
            return Some(member_refusal(
                owner,
                call_span,
                format!(
                    "the {} `{}` reaches the member call `{name}`, whose solving impl lives in a \
                     linked package or whose dispatch enters the trait's declared default body; \
                     the fenced run installs no dep module and the slice plans no default copy, \
                     so the call refuses here",
                    owner.kind, owner.name
                ),
            ));
        }
        Some(member_refusal(
            owner,
            call_span,
            format!(
                "the {} `{}` reaches the member call `{name}`, whose dispatch resolves at run \
                 over a type variable; the fence plans no runtime dispatch, so the call refuses \
                 here",
                owner.kind, owner.name
            ),
        ))
    }

    /// Admits one own-package impl member body: the recorded rows under
    /// the body gate it like a free fn's row, the reaches walk recurses
    /// through the same doors, and the (impl site, member) pair joins
    /// the slice's plan set. An impl omitting the member dispatches
    /// into the trait's declared default body — no copy plans in the
    /// slice, so the call refuses.
    fn admit_member_body(
        &mut self,
        owner: &Owner,
        site: Span,
        member: &str,
        call_span: Span,
        via: Option<&str>,
    ) -> Option<Diagnostic> {
        let Some((file, name_span, body)) = self
            .impl_bodies
            .get(&site)
            .and_then(|m| m.get(member))
            .copied()
        else {
            return Some(member_refusal(
                owner,
                call_span,
                format!(
                    "the {} `{}` reaches the member call `{member}`, whose body no walked tree \
                     spells (the solving impl omits the member); the dispatch enters the trait's \
                     declared default body, whose copy the slice plans no page of this round",
                    owner.kind, owner.name
                ),
            ));
        };
        if self.member_states.contains(&name_span) {
            return None; // admitted, or a cycle re-entering a walk in progress
        }
        if let Some(row) = self
            .effects
            .rows_under(body.span)
            .find(|row| !row_admits(*row))
        {
            return Some(member_refusal(
                owner,
                call_span,
                format!(
                    "the {} `{}` reaches the member call `{member}`, whose body carries the row \
                     `{}`; the evaluation fence admits only pure or trap-only bodies",
                    owner.kind,
                    owner.name,
                    row.render()
                ),
            ));
        }
        self.member_states.insert(name_span);
        let pair = (site, member.to_owned());
        if !self.members.contains(&pair) {
            self.members.push(pair);
        }
        let wrapped = Expr::Block(body.clone());
        let helper = via.map(str::to_owned).or_else(|| Some(member.to_owned()));
        self.walk_body(owner, file, &wrapped, helper.as_deref())
    }

    /// Admits one ordinary callee: row-pure and slice-plannable, its own
    /// reaches admitting the same way (the rows close the loop, so a
    /// cycle only re-enters a def already proven pure).
    fn admit(&mut self, owner: &Owner, def: DefId, span: Span) -> Result<(), Diagnostic> {
        if self.states.contains_key(&def) {
            return Ok(()); // admitted, or a cycle re-entering a walk in progress
        }
        self.states.insert(def, false);
        let analyzed = self.analyzed;
        let name = analyzed.package.def(def).name.clone();
        let Some(row) = self.effects.of(def) else {
            return Err(self.refusal(
                owner,
                span,
                def,
                format!(
                    "the {} `{}` reaches `{name}`, whose effect row the fence cannot read; the \
                     callee refuses here",
                    owner.kind, owner.name
                ),
            ));
        };
        if !row_admits(row) {
            let origin = self.origin(def);
            let origin_clause = (origin != def).then(|| {
                let origin_name = analyzed.package.def(origin).name.clone();
                format!(" — the row turns refusing at `{origin_name}` first")
            });
            let message = format!(
                "the {} `{}` reaches `{name}`, whose effect row is `{}`; the evaluation fence \
                 admits only callees with a pure or trap-only row{}",
                owner.kind,
                owner.name,
                row.render(),
                origin_clause.as_deref().unwrap_or("")
            );
            let mut diagnostic = self.refusal(owner, span, def, message);
            if origin != def {
                diagnostic = diagnostic.with_secondary(
                    analyzed.package.def(origin).span,
                    "the row's first refusing hop",
                );
            }
            return Err(diagnostic);
        }
        let Some((file, body)) = self.bodies.get(&def).copied() else {
            return Err(self.refusal(
                owner,
                span,
                def,
                format!(
                    "the {} `{}` reaches `{name}`, whose body the evaluation slice cannot plan (a \
                     `var`-bound or import-bound callee refuses here)",
                    owner.kind, owner.name
                ),
            ));
        };
        if let Some(diagnostic) = self.walk_body(owner, file, body, Some(&name)) {
            return Err(diagnostic);
        }
        self.states.insert(def, true);
        self.admitted.push(def);
        Ok(())
    }

    /// One struct literal of a deinit-carrying struct: the slice
    /// plans no deinit hooks, so the value's death would silently skip
    /// the hook inside the fence — the literal refuses here, inside the
    /// comptime fn's own body or inside the helper `via` names.
    fn deinit_literal(
        &self,
        expr: &Expr,
        res: &ds_check::Resolutions,
        owner: &Owner,
        via: Option<&str>,
    ) -> Option<Diagnostic> {
        let Expr::Struct { path, span, .. } = expr else {
            return None;
        };
        let head = path.segments.first()?;
        let def = match res.get(head.span) {
            Some(Res::Def(def)) => *def,
            _ => return None,
        };
        if !self.deinits.contains(&def) {
            return None;
        }
        let name = self.analyzed.package.def(def).name.clone();
        let inside = match via {
            Some(helper) => format!(" inside `{helper}`"),
            None => String::new(),
        };
        Some(
            Diagnostic::error(
                ErrorCode::ComptimeEvalRefusal,
                format!(
                    "the {} `{}` reaches a deinit-carrying `{name}` construction{inside}, and the \
                     evaluation slice plans no deinit hooks; deinit-carrying parts refuse inside \
                     the fence",
                    owner.kind, owner.name
                ),
            )
            .with_primary(*span, "this construction")
            .with_secondary(owner.span, owner.kind),
        )
    }

    /// One refusal over the shared code: the call's span primary, the
    /// comptime fn and the callee secondary.
    fn refusal(&self, owner: &Owner, span: Span, callee: DefId, message: String) -> Diagnostic {
        Diagnostic::error(owner.code, message)
            .with_primary(span, "this call")
            .with_secondary(owner.span, owner.kind)
            .with_secondary(self.analyzed.package.def(callee).span, "the callee")
    }

    /// The row's first refusing hop: drilling through body order, the
    /// first non-admitting use of each admitting caller names the next
    /// hop, and a definition whose own body holds no refusing use (its
    /// refusing effect is intrinsic) or a revisited definition is the
    /// hop.
    fn origin(&self, def: DefId) -> DefId {
        let analyzed = self.analyzed;
        let mut visited = vec![def];
        let mut def = def;
        loop {
            let Some((file, body)) = self.bodies.get(&def).copied() else {
                return def;
            };
            let res = &analyzed.resolutions[file];
            let mut next: Option<DefId> = None;
            walk_expr(body, &mut |expr: &Expr, _| {
                if next.is_some() {
                    return;
                }
                for (_, _, target) in reaches(res, expr) {
                    if let Target::Fn(callee) = target
                        && is_runtime_fn(callee, analyzed)
                        && self.effects.of(callee).is_some_and(|row| !row_admits(row))
                    {
                        next = Some(callee);
                        return;
                    }
                }
            });
            match next {
                None => return def,
                Some(callee) => {
                    if visited.contains(&callee) {
                        return def;
                    }
                    visited.push(callee);
                    def = callee;
                },
            }
        }
    }
}

/// One refusal over the member door's shared code: the call's span
/// primary, the comptime fn (or const) secondary.
fn member_refusal(owner: &Owner, span: Span, message: String) -> Diagnostic {
    Diagnostic::error(owner.code, message)
        .with_primary(span, "this call")
        .with_secondary(owner.span, owner.kind)
}

/// One named reach of an expression node: a path segment's or dot-name's
/// resolution. A free fn (or a const binding of one) is a def reach; a
/// registered member call is a member reach; everything else (a local, a
/// handler, a bare name) reaches nothing.
#[derive(Clone, Copy)]
enum Target {
    /// The resolved free-fn def.
    Fn(DefId),
    /// A registered member call: trait or inherent candidates, or the
    /// qualified `Trait::f` escape hatch.
    Member,
}

/// The reaches of one expression node, in source order.
fn reaches<'n>(res: &ds_check::Resolutions, expr: &'n Expr) -> Vec<(Span, &'n str, Target)> {
    let mut out = Vec::new();
    match expr {
        Expr::Path { path, .. } => {
            for seg in &path.segments {
                match res.get(seg.span) {
                    Some(Res::Def(def)) => {
                        out.push((seg.span, seg.name.as_str(), Target::Fn(*def)));
                    },
                    Some(Res::TraitMethod(_)) => {
                        out.push((seg.span, seg.name.as_str(), Target::Member));
                    },
                    _ => {},
                }
            }
        },
        Expr::Field { name, .. } => match res.get(name.span) {
            Some(Res::Def(def)) => out.push((name.span, name.name.as_str(), Target::Fn(*def))),
            Some(Res::Dot(DotRes::Free { func, .. })) => {
                out.push((name.span, name.name.as_str(), Target::Fn(*func)));
            },
            Some(
                Res::Dot(DotRes::Methods { .. } | DotRes::Static { .. }) | Res::TraitMethod(_),
            ) => {
                out.push((name.span, name.name.as_str(), Target::Member));
            },
            _ => {},
        },
        _ => {},
    }
    out
}

/// Whether a call's callee spelling resolves to a member (trait or
/// inherent candidates, or the qualified `Trait::f` escape hatch) —
/// the shape the member door reads the solved dispatch tables against.
fn member_callee(res: &ds_check::Resolutions, callee: &Expr) -> bool {
    match callee {
        Expr::Path { path, .. } => path
            .segments
            .iter()
            .any(|seg| matches!(res.get(seg.span), Some(Res::TraitMethod(_)))),
        Expr::Field { name, .. } => matches!(
            res.get(name.span),
            Some(Res::Dot(DotRes::Methods { .. } | DotRes::Static { .. }) | Res::TraitMethod(_))
        ),
        _ => false,
    }
}

/// The member name a call's callee spelling resolves by: the dot name
/// or the qualified path's tail segment.
fn callee_name(res: &ds_check::Resolutions, callee: &Expr) -> Option<String> {
    match callee {
        Expr::Field { name, .. } => Some(name.name.clone()),
        Expr::Path { path, .. } => path
            .segments
            .iter()
            .rev()
            .find(|seg| matches!(res.get(seg.span), Some(Res::TraitMethod(_))))
            .map(|seg| seg.name.clone()),
        _ => None,
    }
}

/// Whether a resolved callee is the package's runtime half: a declared
/// free fn with a typed value (an extern carries none, so the pure
/// builtin core and the world surface stay the install seam's own
/// classes) that no parameter marks comptime — exactly the functions
/// the slice plans only when the admission names them. A case
/// constructor is a value construction, not a call into the runtime
/// half.
fn is_runtime_fn(def: DefId, analyzed: &Analyzed) -> bool {
    if analyzed.decls.cases.get(&def).is_some() {
        return false;
    }
    let Some(sig) = analyzed.decls.fns.get(&def) else {
        return false;
    };
    analyzed.checked.def_types.contains_key(&def)
        && !sig
            .params
            .iter()
            .any(|p| matches!(p.mode, ParamMode::Comptime(_)))
}
