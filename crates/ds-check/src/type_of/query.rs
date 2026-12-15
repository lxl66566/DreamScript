//! Queries and rendering: the nursery and scope-frame stacks, the atom
//! decomposition helpers, and the type names the diagnostics render.

use super::*;

impl Bodies<'_> {
    /// The method's registered signature, shared (the handle clones; the
    /// AST-shaped signature never deep-copies at call sites).
    pub(super) fn member_sig(&self, method: MethodId) -> Option<Arc<FnSig>> {
        self.decls
            .members
            .get(&method)
            .or_else(|| self.decls.inherent.get(&method))
            .cloned()
    }

    /// Whether the solve that just failed already reported its precise
    /// diagnostic (the tuple distribution cap); a generic fallback then
    /// stays silent so the golden carries one code, not two.
    /// Whether a qualified pattern label already reported its refusal,
    /// consumed by the caller about to print the unknown-pattern word.
    pub(super) fn take_pattern_label_reported(&mut self) -> bool {
        std::mem::take(&mut self.pattern_label_reported)
    }

    pub(super) fn take_solve_reported(&mut self) -> bool {
        std::mem::take(&mut self.solve_reported)
    }

    /// The type def a name carries for the walked file: the
    /// file's own shadowing tag declaration beats the first declaration
    /// per label; the foreign-defs pass reads the shared namespace.
    pub(super) fn type_def_of(&self, name: &str) -> Option<DefId> {
        match self.file {
            Some(file) => self.package.lookup_type_in(file, name),
            None => self.package.lookup_type(name),
        }
    }

    /// The case def a case label carries for the walking file: the case
    /// namespace, the file's own tag-family shadow first. Cases claim no
    /// entry of the shared type namespace.
    pub(super) fn case_def_of(&self, name: &str) -> Option<DefId> {
        match self.file {
            Some(file) => self.package.lookup_case_in(file, name),
            None => self.package.lookup_case(name),
        }
    }

    /// A nursery block: the body checks in a fresh scope over the
    /// block's own nursery scope entry, every `spawn` inside it records
    /// its body's answer, and the block's value is the collected
    /// answers' list — the join channel's checker face. The element
    /// type is the union of the spawned bodies' answers (a body that
    /// only cancels never answers, so it contributes nothing); a block
    /// whose spawns never answer at all keeps the unit element, the
    /// empty list's honest inhabitant.
    pub(super) fn nursery_block(&mut self, body: &BlockExpr, span: Span) -> Val {
        self.nursery_scopes.push(NurseryScope {
            outlived: self.locals.live_keys(),
            at: span,
        });
        self.spawn_answers.push(Vec::new());
        let saved = self.snapshot();
        // The nursery body runs in the same frame and sequence, so the
        // narrows that hold at the block's entry stay live in it.
        self.value_pos = false;
        self.block(body);
        self.restore(saved);
        self.nursery_scopes.pop();
        let answers = self
            .spawn_answers
            .pop()
            .expect("the nursery pushed its collector");
        let mut elem = self.empty();
        let mut answering = false;
        for answer in answers {
            if !answer.diverges {
                elem = self.decls.universe.union(elem, answer.ty);
                answering = true;
            }
        }
        // a block whose spawns never answer at all (every body cancels,
        // or no spawn stands) keeps the unit element — the empty list's
        // honest inhabitant
        if !answering {
            elem = self.unit();
        }
        let ty = self.applied_list_ty(elem).unwrap_or_else(|| self.unit());
        Val {
            ty,
            diverges: false,
            poisoned: false,
        }
    }

    /// A spawned body: its own frame, its tail checked as the
    /// child's answer, and the spawn-scoped `cancel` refinement — a
    /// `cancel` arm inside a spawned body never answers, so it drops
    /// out of the body's own unions instead of polluting the answer
    /// channel with the staging signature's unit. The expression itself
    /// stays unit: the answers collect at the enclosing nursery's join.
    pub(super) fn spawned_block(&mut self, body: &BlockExpr) -> Val {
        let saved = self.snapshot();
        // The child frame carries the entry overlay whole, the lambda
        // entry's inheritance. A copyable capture's copy stages at the
        // spawn site itself — the lowerer moves the capture words in the
        // parent's instruction stream there, exactly where the narrow
        // holds — so the child reads the copy under the same narrow
        // face; an owned non-copyable capture moves under its pinned
        // face; a borrowed capture stays the affine pass's refusal. The
        // saved mark rolls back whatever the child walk derives, so the
        // enclosing flow keeps its own reading.
        let frame = self.enter_frame();
        self.spawn_depth += 1;
        self.spawn_frames.push(self.frame_depth);
        self.value_pos = true;
        let val = self.block(body);
        self.spawn_frames.pop();
        self.spawn_depth -= 1;
        self.exit_frame(frame);
        self.restore(saved);
        // the body's answer lands on the span the lowerer plans the
        // child function's return from; the nursery's join delivers it
        // back across the fiber boundary, so a reference-carrying answer
        // gives no join
        self.record_val(body.span, val);
        match crate::linearity::ty_fiber_confined(self.decls, val.ty) {
            Some(crate::linearity::ConfinedWord::Reference) => self.error(
                ErrorCode::ReferenceAcrossFiber,
                "a spawned child's answer carries a checked reference; the nursery's join would \
                 deliver it to another fiber's store"
                    .to_owned(),
                body.span,
                "the fork-join answer carries a reference",
            ),
            Some(crate::linearity::ConfinedWord::Cell) => self.error(
                ErrorCode::ReferenceAcrossFiber,
                "a spawned child's answer carries a shared cell; the nursery's join would deliver \
                 it to another fiber's store"
                    .to_owned(),
                body.span,
                "the fork-join answer carries a cell",
            ),
            None => {},
        }
        if let Some(answers) = self.spawn_answers.last_mut() {
            answers.push(val);
        }
        Val {
            ty: self.unit(),
            diverges: false,
            poisoned: false,
        }
    }

    /// Enters one lambda or spawned-body frame: the lexical loop depth
    /// stays with the enclosing frame because loop exits never cross a
    /// function or lambda frame boundary. Returns the saved depth for the
    /// paired [`Self::exit_frame`].
    pub(super) fn enter_frame(&mut self) -> (usize, Vec<usize>, StickyFaces) {
        self.frame_depth += 1;
        (
            std::mem::replace(&mut self.loop_depth, 0),
            std::mem::take(&mut self.loop_breaks),
            std::mem::take(&mut self.stale_narrows),
        )
    }

    /// The paired exit of [`Self::enter_frame`].
    pub(super) fn exit_frame(&mut self, saved: (usize, Vec<usize>, StickyFaces)) {
        self.frame_depth -= 1;
        self.loop_depth = saved.0;
        self.loop_breaks = saved.1;
        self.stale_narrows = saved.2;
    }

    pub(super) fn snapshot(&self) -> ScopeMark {
        ScopeMark {
            locals: self.locals.mark(),
            refined: self.refined.mark(),
            assumptions: self.assumptions.len(),
            ret: self.ret,
            ret_unresolved: self.ret_unresolved,
        }
    }

    pub(super) fn restore(&mut self, saved: ScopeMark) {
        self.locals.restore_to(saved.locals);
        self.refined.restore_to(saved.refined);
        self.assumptions.truncate(saved.assumptions);
        self.ret = saved.ret;
        self.ret_unresolved = saved.ret_unresolved;
        // A store's face outruns the bracket: the store is a runtime
        // fact, and the replayed log would revive the pre-store reading
        // past it. The re-drop re-establishes each sticky binder's
        // face untracked, so no enclosing restore can replay over it;
        // binders the bracket itself declared are gone with `locals`
        // and skip the walk.
        let stale = std::mem::take(&mut self.stale_narrows);
        for (bind, face) in &stale {
            if self.locals.get(*bind).is_some() {
                match face {
                    Some(face) => {
                        self.refined.insert_untracked(*bind, *face);
                    },
                    None => {
                        self.refined.remove_untracked(*bind);
                    },
                }
            }
        }
        self.stale_narrows = stale;
    }

    /// Runs the closure under one file's shadow tables: the file is set
    /// for the closure's whole run and restored on every exit from it,
    /// early returns included. The hand-written save/set/restore pairs
    /// this replaces leaked the declaring file across a `?` inside the
    /// walked loop, and every later type/tag read then answered through
    /// the wrong file's tables.
    pub(super) fn with_file<R>(&mut self, file: FileId, f: impl FnOnce(&mut Self) -> R) -> R {
        let home = self.file;
        self.file = Some(file);
        let answer = f(self);
        self.file = home;
        answer
    }

    pub(super) fn local_ty(&self, bind: Span) -> Option<Ty> {
        self.refined
            .get(bind)
            .copied()
            .or_else(|| self.locals.get(bind).map(|b| b.ty))
    }

    /// Whether a solved type is exactly the builtin `type` atom: the
    /// comptime type-value type.
    pub(super) fn is_type_atom(&self, ty: Ty) -> bool {
        matches!(self.decls.universe.members(ty), [atom] if *atom == TypeId::TYPE)
    }

    /// Whether a package definition names a declared type — the type-
    /// namespace kinds a type value can denote (a struct, enum, tag, or
    /// alias; a case keeps its constructor-value reading).
    pub(super) fn names_declared_type(&self, def: DefId) -> bool {
        matches!(
            self.package.def(def).kind,
            DefKind::Struct | DefKind::Enum | DefKind::Tag | DefKind::TypeAlias
        )
    }

    /// The binder span when an expression is a local path.
    pub(super) fn path_local(&self, expr: &Expr) -> Option<Span> {
        let Expr::Path { path, .. } = peel_paren(expr) else {
            return None
        };
        let [only] = path.segments.as_slice() else {
            return None
        };
        match self.res.get(only.span) {
            Some(Res::Local { bind }) => Some(*bind),
            _ => None,
        }
    }

    pub(super) fn cover_ty(&mut self, covered: &[TypeId]) -> Ty {
        let mut ty = self.empty();
        for atom in covered {
            if let Ok(atom_ty) = self.decls.universe.atom_ty(*atom) {
                ty = self.decls.universe.union(ty, atom_ty);
            }
        }
        ty
    }

    /// The scrutinee members no arm covers.
    pub(super) fn missing_ty(&mut self, scrut: Ty, covered: &[TypeId]) -> Ty {
        let covered_ty = self.cover_ty(covered);
        self.decls.universe.diff(scrut, covered_ty)
    }

    pub(super) fn render_members(&mut self, members: &[TypeId]) -> String {
        let ty = self.cover_ty(members);
        format!("`{}`", self.decls.universe.render(ty))
    }

    pub(super) fn struct_shape_of(&self, atom: TypeId) -> Option<&decls::StructShape> {
        let def = self.decls.defs_of_atoms.get(&atom).copied()?;
        self.decls.structs.get(&def)
    }

    /// Payload types of a struct (named fields, positionally matched) or an
    /// enum case, for call patterns. A minted application case atom
    /// carries no def; its own field signature already holds the solved
    /// slot expressions.
    pub(super) fn payload_tys(&mut self, _path: &Path, atom: TypeId) -> Option<Vec<Ty>> {
        if !self.decls.defs_of_atoms.contains_key(&atom)
            && let Ok(decl) = self.decls.universe.atom_decl(atom)
            && let AtomKind::Struct(fields) = &decl.kind
        {
            let fields = fields.clone();
            let mut out = Vec::with_capacity(fields.len());
            for field in &fields {
                out.push(self.decls.universe.solve(&field.ty).ok()?);
            }
            return Some(out);
        }
        let def = self.decls.defs_of_atoms.get(&atom).copied()?;
        if let Some(shape) = self.decls.structs.get(&def).cloned() {
            let mut out = Vec::with_capacity(shape.fields.len());
            for field in &shape.fields {
                out.push(self.solve_here(&field.ty)?);
            }
            return Some(out);
        }
        // A minted tuple-payload case carries no struct shape; its
        // payload types come from the case table in declaration order.
        let tuple_payload = match self.decls.cases.get(&def).map(|c| &c.payload) {
            Some(EnumPayload::Tuple(types)) => Some(types.clone()),
            _ => None,
        };
        if let Some(types) = tuple_payload {
            let mut out = Vec::with_capacity(types.len());
            for ty in &types {
                out.push(self.solve_here(ty)?);
            }
            return Some(out);
        }
        None
    }

    pub(super) fn atom_name(&self, atom: TypeId) -> String {
        self.decls
            .universe
            .atom_decl(atom)
            .map_or_else(|_| "<unknown>".to_owned(), |d| d.name.clone())
    }

    /// The application shape of a singleton type, as constructor plus
    /// argument types.
    pub(super) fn single_apply_of(&self, atom: TypeId) -> Option<(TypeId, Vec<Ty>)> {
        match self.decls.universe.atom_decl(atom).ok()?.kind {
            AtomKind::Apply(ctor, ref args) => Some((ctor, args.to_vec())),
            _ => None,
        }
    }

    /// The application shape of a whole type, when it is one application.
    pub(super) fn single_apply(&mut self, ty: Ty) -> Option<(TypeId, Vec<Ty>)> {
        let [only] = self.decls.universe.members(ty) else {
            return None
        };
        self.single_apply_of(*only)
    }

    /// The applied enum heads among a whole type's members, each with
    /// its derived case atoms (`None` when the derivation refuses, so
    /// no case atom covers it). Applications stay opaque to the set
    /// algebra, so case patterns and case-wise exhaustiveness read these
    /// atoms instead of the application's own member. The case labels of
    /// a non-generic head are the enum's own written members: they
    /// resolve under the enum's declaring file through the case
    /// namespace, never the use site's shadow map.
    pub(super) fn applied_enum_case_sets(&mut self, ty: Ty) -> Vec<(TypeId, Option<Vec<TypeId>>)> {
        let apps: Vec<TypeId> = self
            .decls
            .universe
            .members(ty)
            .iter()
            .copied()
            .filter(|&member| {
                self.single_apply_of(member)
                    .and_then(|(ctor, _)| self.decls.defs_of_atoms.get(&ctor).copied())
                    .is_some_and(|def| self.decls.enums.contains_key(&def))
            })
            .collect();
        apps.into_iter()
            .map(|app| {
                let cases = self.applied_enum_case_set(app);
                (app, cases)
            })
            .collect()
    }

    /// One application's derived case atoms, memoized in the declaration
    /// tables per application: the derivation is a pure read of tables
    /// fixed before the walk (a non-generic head's reserved case atoms,
    /// a generic head's recorded rows), so the first query's outcome is
    /// every later query's answer.
    fn applied_enum_case_set(&mut self, app: TypeId) -> Option<Vec<TypeId>> {
        if let Some(cases) = self.decls.apply_enum_case_atoms.get(&app) {
            return cases.clone();
        }
        let cases = self.derive_applied_enum_case_set(app);
        self.decls.apply_enum_case_atoms.insert(app, cases.clone());
        cases
    }

    fn derive_applied_enum_case_set(&mut self, app: TypeId) -> Option<Vec<TypeId>> {
        let (ctor, _) = self.single_apply_of(app)?;
        let enum_def = self.decls.defs_of_atoms.get(&ctor).copied()?;
        let shape = self.decls.enums.get(&enum_def)?.clone();
        if !shape.params.is_empty() {
            return decls::applied_enum_cases(self.package, self.decls, app)
                .map(|cases| cases.iter().map(|case| case.atom).collect());
        }
        let decl_file = self.package.def(enum_def).span.file;
        let mut atoms = Vec::with_capacity(shape.cases.len());
        let mut unminted = false;
        self.with_file(decl_file, |this| {
            for (name, ..) in &shape.cases {
                match this
                    .case_def_of(name)
                    .or_else(|| this.decls.foreign_type(name))
                    .and_then(|def| this.decls.atoms.get(&def).copied())
                {
                    Some(atom) => atoms.push(atom),
                    None => unminted = true,
                }
            }
        });
        (!unminted).then_some(atoms)
    }

    pub(super) fn decompose_fn(&mut self, ty: Ty) -> Option<(Vec<Ty>, Ty)> {
        let [only] = self.decls.universe.members(ty) else {
            return None
        };
        self.decompose_fn_atom(*only)
    }

    pub(super) fn decompose_fn_atom(&self, atom: TypeId) -> Option<(Vec<Ty>, Ty)> {
        let (params, ret) = self.decls.universe.fn_sig(atom)?;
        Some((params.to_vec(), ret))
    }

    pub(super) fn fn_typed(&self, ty: Ty) -> bool {
        self.decls
            .universe
            .members(ty)
            .iter()
            .any(|atom| self.decls.universe.fn_sig(*atom).is_some())
    }

    /// Whether one solved type is one whole shared-cell application:
    /// the identity compare's operand shape. A cell reached through a
    /// record, collection element, or union side answers false — the
    /// flattened plans those shapes compare ride no cell word yet.
    pub(super) fn whole_cell_typed(&self, ty: Ty) -> bool {
        let [only] = self.decls.universe.members(ty) else {
            return false;
        };
        let Ok(decl) = self.decls.universe.atom_decl(*only) else {
            return false;
        };
        matches!(
            &decl.kind,
            AtomKind::Apply(ctor, args) if args.len() == 1 && {
                self.decls
                    .universe
                    .atom_decl(*ctor)
                    .is_ok_and(|head| {
                        crate::import::heap_ref(&head.name).is_some_and(|row| row.name == "cell")
                    })
            }
        )
    }

    /// The per-element expected types of one expected tuple type: the
    /// expectation must be a single tuple atom of the construction's
    /// arity (a union of tuples or a wider member set carries no
    /// element-wise expectation).
    pub(super) fn expected_tuple_elems(&mut self, expected: Ty, arity: usize) -> Option<Vec<Ty>> {
        let [only] = self.decls.universe.members(expected) else {
            return None;
        };
        let elements = self.tuple_elements(*only)?;
        if elements.len() != arity {
            return None;
        }
        elements
            .iter()
            .map(|e| self.decls.universe.atom_ty(*e).ok())
            .collect()
    }

    pub(super) fn tuple_elements(&self, atom: TypeId) -> Option<Vec<TypeId>> {
        match self.decls.universe.atom_decl(atom).ok()?.kind {
            AtomKind::Tuple(ref elements) => Some(elements.clone()),
            _ => None,
        }
    }

    pub(super) fn named_atom_ty(&mut self, span: Span, name: &str, what: &str) -> Option<Ty> {
        let ty = self
            .decls
            .universe
            .atom_by_name(name)
            .and_then(|atom| self.decls.universe.atom_ty(atom).ok());
        if ty.is_none() {
            self.error(
                ErrorCode::InferenceFailed,
                format!("`{what}` needs a declared `{name}` type"),
                span,
                "no such type",
            );
        }
        ty
    }

    pub(super) fn is_string_ty(&self, ty: Ty) -> bool {
        // By name through the atom table: `atom_ty` interns and needs
        // exclusivity this shared-context check does not have.
        match self.decls.universe.members(ty) {
            [only] => self
                .decls
                .universe
                .atom_decl(*only)
                .is_ok_and(|decl| decl.name == "string"),
            _ => false,
        }
    }

    pub(super) fn none_ty(&mut self) -> Ty {
        self.decls
            .universe
            .atom_ty(TypeId::NONE)
            .unwrap_or_else(|_| self.empty())
    }

    pub(super) fn bool_ty(&mut self) -> Ty {
        self.decls
            .universe
            .atom_by_name("bool")
            .and_then(|atom| self.decls.universe.atom_ty(atom).ok())
            .unwrap_or_else(|| self.empty())
    }

    pub(super) fn unit(&mut self) -> Ty {
        self.decls.universe.unit_ty()
    }

    pub(super) fn empty(&mut self) -> Ty {
        self.decls.universe.empty_ty()
    }

    /// The empty-typed value of an errored expression.
    /// The layout-less brace-less struct discriminator: a non-generic
    /// struct declaration whose atom never resolved a field signature
    /// (the declaration carries no `{ ... }` body, so the shape pass
    /// left the atom reserved). The form seeds the tag tables and
    /// carries no value layout, so the construction and the impl doors
    /// refuse at their own spans.
    /// The def's atom never resolved a field signature: the brace-less
    /// bodiless struct form, whose value layout the shape pass left
    /// reserved. A generic struct's head stays reserved too, its own
    /// shape parameters naming it.
    pub(super) fn layout_less_atom(&self, def: DefId) -> bool {
        self.package.def(def).kind == DefKind::Struct
            && self
                .decls
                .structs
                .get(&def)
                .is_none_or(|shape| shape.params.is_empty())
            && self.decls.atoms.get(&def).is_some_and(|&atom| {
                self.decls
                    .universe
                    .atom_decl(atom)
                    .is_ok_and(|decl| matches!(decl.kind, AtomKind::Reserved))
            })
    }

    pub(super) fn layout_less_struct(&self, ty: Ty) -> Option<(String, DefId)> {
        for atom in self.decls.universe.members(ty) {
            let Some(&def) = self.decls.defs_of_atoms.get(atom) else {
                continue;
            };
            if self.layout_less_atom(def) {
                return Some((self.package.def(def).name.clone(), def));
            }
        }
        None
    }

    pub(super) fn empty_val(&mut self) -> Val {
        Val {
            ty: self.empty(),
            diverges: false,
            poisoned: false,
        }
    }

    pub(super) fn fn_atom_of(&mut self, sig: &FnSig) -> Val {
        let mut param_tys = Vec::with_capacity(sig.params.len());
        for param in &sig.params {
            param_tys.push(
                param
                    .ty
                    .as_ref()
                    .and_then(|t| self.solve_here(t))
                    .unwrap_or_else(|| self.empty()),
            );
        }
        let ret = sig
            .ret
            .as_ref()
            .and_then(|r| self.solve_here(r))
            .unwrap_or_else(|| self.unit());
        Val {
            ty: self.fn_atom_of_solved(&param_tys, ret),
            diverges: false,
            poisoned: false,
        }
    }

    /// The fn type over already-solved parameter and return types: the
    /// foreign generic signature's own minting, whose variables the
    /// declaration's written parameter names name.
    pub(super) fn fn_atom_of_solved(&mut self, params: &[Ty], ret: Ty) -> Ty {
        let params_boxed: Box<[Ty]> = params.to_vec().into();
        self.decls
            .universe
            .fn_atom(&params_boxed, ret)
            .ok()
            .and_then(|atom| self.decls.universe.atom_ty(atom).ok())
            .unwrap_or_else(|| self.empty())
    }

    pub(super) fn span_text(&self, span: Span) -> String {
        self.files
            .source(span.file)
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
            .to_owned()
    }
}
