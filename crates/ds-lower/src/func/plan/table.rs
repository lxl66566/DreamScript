//! The module plan table: lowered functions in function-table order, the planned-fn indexes, and
//! the minting API the planning pushes call.

use super::*;

impl Plan {
    pub(crate) fn new() -> Self {
        Self {
            functions: Vec::new(),
            index: HashMap::new(),
            impl_index: HashMap::new(),
            default_index: HashMap::new(),
            default_bodies: HashSet::new(),
            default_instances: HashSet::new(),
            carried_defaults: HashMap::new(),
            deinits: HashMap::new(),
            declared_deinits: HashSet::new(),
            foreign_deinits: HashMap::new(),
            demands: Demands::default(),
            chains: Vec::new(),
            chain_memo: HashMap::new(),
            one_body_seeds: HashMap::new(),
            mints: HashMap::new(),
            const_defs: HashSet::new(),
            generics: HashMap::new(),
            generic_members: HashMap::new(),
            generic_defaults: HashMap::new(),
            member_instances: HashMap::new(),
            member_instance_args: HashMap::new(),
            member_types: HashMap::new(),
            instances: HashMap::new(),
            instance_args: HashMap::new(),
            body_types: HashMap::new(),
            exercised: HashSet::new(),
        }
    }

    /// Records one instance's evidence word as statically baked: the
    /// internal-exercise fact a consuming link reads before shadowing.
    pub(crate) fn mark_exercised(&mut self, instance: u32) {
        self.exercised.insert(instance);
    }

    /// The statically baked instances, in no order.
    #[must_use]
    pub fn exercised(&self) -> &HashSet<u32> {
        &self.exercised
    }

    /// Installs the package's propagated demand table before any body
    /// plans.
    pub(crate) fn set_demands(&mut self, demands: Demands) {
        self.demands = demands;
    }

    /// One generic body's final demands: a body outside the table (a
    /// boundless one) demands nothing.
    pub(crate) fn demand(&self, id: &BodyId) -> Rc<Vec<RuntimePair>> {
        self.demands.rc(id).unwrap_or_else(|| Rc::new(Vec::new()))
    }

    /// Registers one dep-side evaluation site's initializer as its own
    /// zero-parameter module function: the declared-body shape the
    /// fenced run drives for the const's value, the const's checked type
    /// its solved return (no fn def type names it).
    pub(crate) fn push_const(
        &mut self,
        name: String,
        def: DefId,
        local: &LocalDecl,
        analyzed: &Analyzed,
    ) {
        self.index.insert(
            def,
            u32::try_from(self.functions.len()).expect("function index fits u32"),
        );
        self.const_defs.insert(def);
        let ret = analyzed
            .checked
            .def_types
            .get(&def)
            .copied()
            .expect("the planning gate checked a typed value");
        let lambda = Rc::new(local.init.clone());
        self.functions.push(PlannedFn {
            name,
            lambda: Rc::clone(&lambda),
            def: Some(def),
            deinit: None,
            captures: Rc::new(Vec::new()),
            decl: Some(Rc::new(DeclFn {
                params: Rc::new(Vec::new()),
                body: Rc::clone(&lambda),
            })),
            ret: Some(ret),
            evidence: Rc::new(Vec::new()),
            bounds: Rc::new(HashMap::new()),
            spawn_child: false,
            free_generic: false,
            instance: None,
            subst: None,
            comptime_instance: None,
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            replay: None,
            next_synthetic: 0,
        });
    }

    pub(crate) fn push(&mut self, name: String, def: DefId, local: &LocalDecl) {
        self.index.insert(
            def,
            u32::try_from(self.functions.len()).expect("function index fits u32"),
        );
        self.functions.push(PlannedFn {
            name,
            lambda: Rc::new(local.init.clone()),
            def: Some(def),
            deinit: None,
            captures: Rc::new(Vec::new()),
            decl: None,
            ret: None,
            evidence: Rc::new(Vec::new()),
            bounds: Rc::new(HashMap::new()),
            spawn_child: false,
            free_generic: false,
            instance: None,
            subst: None,
            comptime_instance: None,
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            replay: None,
            next_synthetic: 0,
        });
    }

    /// One synthesized child's stable name: the enclosing entry's own
    /// name plus the mint ordinal — the count of synthesized children
    /// (lambdas and spawned children) minted inside it so far, shared
    /// across the `for comptime` copy paths, each mint taking the next
    /// number in walk order. The ordinal replays identically on every
    /// plan of the same body, so a declaration planned ahead of the
    /// enclosing entry shifts the child's table index while the name —
    /// the identity a module swap re-keys a staged word by — stays put.
    fn mint_name(&mut self, enclosing: u32) -> String {
        let slot = &mut self.functions[enclosing as usize];
        let ordinal = slot.next_synthetic;
        slot.next_synthetic = ordinal + 1;
        format!("{}${ordinal}", slot.name)
    }

    /// Registers one value-position lambda as a synthesized function
    /// inside the enclosing entry and returns its table index. The
    /// captures list was collected by the caller: the discovery and the
    /// body share the one list, so the staged block and the frame layout
    /// cannot drift. The minted name keys off the enclosing function's
    /// name and the mint ordinal — never the table index, which a
    /// declaration planned ahead of the entry shifts — and `$` is
    /// outside the identifier charset, so the name never shadows a
    /// user-declared one.
    pub(crate) fn push_lambda(
        &mut self,
        scope: MintScope,
        lambda: &Expr,
        captures: Rc<Vec<(Span, Ty)>>,
        evidence: Rc<Vec<RuntimePair>>,
    ) -> u32 {
        let enclosing = scope.enclosing;
        let index = u32::try_from(self.functions.len()).expect("function index fits u32");
        let name = self.mint_name(enclosing);
        let comptime_instance = self.functions[enclosing as usize].comptime_instance.clone();
        self.functions.push(PlannedFn {
            name,
            lambda: Rc::new(lambda.clone()),
            def: None,
            deinit: None,
            captures: captures.clone(),
            decl: None,
            ret: None,
            evidence: evidence.clone(),
            bounds: scope.bounds,
            spawn_child: false,
            free_generic: false,
            instance: None,
            subst: scope.subst,
            comptime_instance,
            comptime_path: scope.comptime_path.clone(),
            comptime_stack: scope.comptime_stack,
            // a lambda value minted inside a replayed body inherits the
            // body's bundle, its reads routing the same tables
            replay: self.functions[enclosing as usize].replay.clone(),
            next_synthetic: 0,
        });
        let Expr::Lambda { span, .. } = lambda else {
            unreachable!("push_lambda receives a lambda");
        };
        self.mints
            .insert((*span, enclosing, scope.comptime_path), Minted {
                index,
                captures,
                evidence,
            });
        index
    }

    /// Registers one `spawn` expression's block as a synthesized child
    /// function inside the enclosing entry and returns its table index:
    /// the block becomes a zero-parameter lambda over the capture list
    /// the caller collected. The plan entry's return is the body's answer
    /// type — the value the frame's exit carries out for the join to
    /// collect in spawn order. A child lexically inside a generic body
    /// carries its own runtime-evidence pairs (staged from the spawning
    /// frame's slots into the entry argument area) and inherits the
    /// body's bounds so its nested lambdas and spawns collect their
    /// demands the same way.
    pub(crate) fn push_spawn(
        &mut self,
        scope: MintScope,
        spawn: &Expr,
        captures: Rc<Vec<(Span, Ty)>>,
        ret: Ty,
        evidence: Rc<Vec<RuntimePair>>,
    ) -> u32 {
        let enclosing = scope.enclosing;
        let Expr::Spawn { span, body, .. } = spawn else {
            unreachable!("push_spawn receives a spawn expression");
        };
        let index = u32::try_from(self.functions.len()).expect("function index fits u32");
        let lambda = Expr::Lambda {
            span: *span,
            generics: Vec::new(),
            params: Vec::new(),
            ret: None,
            arrow: false,
            body: Box::new(Expr::Block(body.clone())),
        };
        let name = self.mint_name(enclosing);
        let comptime_instance = self.functions[enclosing as usize].comptime_instance.clone();
        self.functions.push(PlannedFn {
            name,
            lambda: Rc::new(lambda),
            def: None,
            deinit: None,
            captures: captures.clone(),
            decl: None,
            ret: Some(ret),
            evidence: evidence.clone(),
            bounds: scope.bounds,
            spawn_child: true,
            free_generic: false,
            instance: None,
            subst: scope.subst,
            comptime_instance,
            comptime_path: scope.comptime_path.clone(),
            comptime_stack: scope.comptime_stack,
            replay: None,
            next_synthetic: 0,
        });
        self.mints
            .insert((*span, enclosing, scope.comptime_path), Minted {
                index,
                captures,
                evidence,
            });
        index
    }

    /// One mint site's plan answer: the record the discovery pushed for
    /// this lambda's or spawn's own span inside the entry `enclosing`,
    /// for the walk that reaches the site to stage instead of minting.
    pub(crate) fn minted(&self, enclosing: u32, span: Span, path: &[u32]) -> Option<MintSite> {
        let minted = self.mints.get(&(span, enclosing, path.to_vec()))?;
        Some(MintSite {
            index: minted.index,
            captures: minted.captures.clone(),
            evidence: minted.evidence.clone(),
        })
    }

    /// Records one declared free generic fn: its body holds no table
    /// entry until a call site enters it, the discovery planning the
    /// instance (or the ONE body) each site needs.
    pub(crate) fn register_generic(&mut self, generic: GenericFn) {
        self.generics.insert(generic.def, Rc::new(generic));
    }

    /// The declared free generic fn one definition names.
    pub(crate) fn generic_fn(&self, def: DefId) -> Option<Rc<GenericFn>> {
        self.generics.get(&def).cloned()
    }

    /// Registers one free generic fn's ONE body under its own name
    /// (a package def is unique, and the impl members' `#` mangles sit
    /// outside the identifier charset) and returns its table index: the
    /// fn lowers once over its variables' single Raw words, the form a
    /// call site still naming a variable enters. Its parameters and block
    /// become the declared body the walk lowers like an impl member's.
    /// `None` return: the checker's def type carries the fn's signature
    /// over its minted variables.
    pub(crate) fn push_free_generic(&mut self, generic: &GenericFn) -> u32 {
        let index = u32::try_from(self.functions.len()).expect("function index fits u32");
        self.index.insert(generic.def, index);
        self.functions.push(PlannedFn {
            name: generic.name.clone(),
            lambda: Rc::clone(&generic.lambda),
            def: Some(generic.def),
            deinit: None,
            captures: Rc::new(Vec::new()),
            decl: Some(Rc::clone(&generic.decl)),
            ret: None,
            evidence: generic.pairs.clone(),
            bounds: generic.bounds.clone(),
            spawn_child: false,
            free_generic: true,
            instance: None,
            subst: None,
            comptime_instance: None,
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            replay: generic.replay.clone(),
            next_synthetic: 0,
        });
        index
    }

    /// Registers one impl-member function under its mangled table name
    /// and returns its index. The mangle `<trait>#<target>#<member>` is
    /// deterministic, and `#` sits outside the identifier charset, so a
    /// user-declared name can never collide; two impls of one trait over
    /// intersecting heads cannot both check clean, so the mangle is
    /// unique per body.
    pub(crate) fn push_declared(
        &mut self,
        name: String,
        impl_site: Span,
        member: String,
        params: Rc<Vec<Param>>,
        body: Rc<Expr>,
        ret: Ty,
        evidence: EvidenceEnv,
    ) -> u32 {
        let index = u32::try_from(self.functions.len()).expect("function index fits u32");
        self.impl_index.insert((impl_site, member), index);
        self.functions.push(PlannedFn {
            name,
            lambda: Rc::clone(&body),
            def: None,
            captures: Rc::new(Vec::new()),
            decl: Some(Rc::new(DeclFn { params, body })),
            ret: Some(ret),
            deinit: None,
            evidence: evidence.pairs,
            bounds: evidence.bounds,
            spawn_child: false,
            free_generic: false,
            instance: None,
            subst: None,
            comptime_instance: None,
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            replay: None,
            next_synthetic: 0,
        });
        index
    }

    /// Registers one trait's declared default body under its mangled
    /// table name and returns its index. The mangle `<trait>#<member>`
    /// cannot collide with an impl member's three-part mangle or an
    /// inherent impl's two-part one (a trait and a type share one
    /// namespace, and `#` sits outside the identifier charset). The
    /// body is the ONE generic shape over the trait's own variables:
    /// its declared parameters may sit over them (`self` typed `Self`
    /// among them — one Raw word each, the runtime kind the caller's
    /// fact), and the dispatch sites entering it stage the body's
    /// runtime-evidence demands as trailing words after the true
    /// arguments, the same shape a free generic fn's entering sites
    /// stage.
    pub(crate) fn push_default_body(
        &mut self,
        name: String,
        trait_def: DefId,
        member: String,
        params: Rc<Vec<Param>>,
        body: Rc<Expr>,
        ret: Option<Ty>,
        evidence: EvidenceEnv,
    ) -> u32 {
        let index = u32::try_from(self.functions.len()).expect("function index fits u32");
        self.default_index.insert((trait_def, member), index);
        self.default_bodies.insert(index);
        if evidence.pairs.is_empty() {
            self.carried_defaults.insert(name.clone(), index);
        }
        self.functions.push(PlannedFn {
            name,
            lambda: Rc::clone(&body),
            def: None,
            deinit: None,
            captures: Rc::new(Vec::new()),
            decl: Some(Rc::new(DeclFn { params, body })),
            ret,
            evidence: evidence.pairs,
            bounds: evidence.bounds,
            spawn_child: false,
            free_generic: true,
            instance: None,
            subst: None,
            comptime_instance: None,
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            replay: None,
            next_synthetic: 0,
        });
        index
    }

    /// The impl-member body a solved instance plus member name address.
    pub(crate) fn impl_body(&self, impl_site: Span, member: &str) -> Option<u32> {
        self.impl_index
            .get(&(impl_site, member.to_owned()))
            .copied()
    }

    /// The trait's declared default body for one member.
    pub(crate) fn default_body(&self, trait_def: DefId, member: &str) -> Option<u32> {
        self.default_index
            .get(&(trait_def, member.to_owned()))
            .copied()
    }

    /// Whether one function-table entry is a trait's declared default
    /// body.
    pub(crate) fn is_default_body(&self, index: u32) -> bool {
        self.default_bodies.contains(&index)
    }

    /// Whether one table entry is a trait default body's per-shape
    /// instance: the Self-keyed demands stage through the default chain
    /// resolution like the ONE body's.
    pub(crate) fn is_default_instance(&self, index: u32) -> bool {
        self.default_instances.contains(&index)
    }

    /// The trait default bodies a link surface may carry, keyed by
    /// mangled name: the rows staging no runtime evidence.
    pub(crate) fn carried_defaults(&self) -> &HashMap<String, u32> {
        &self.carried_defaults
    }

    /// Registers one struct's `deinit` member as a synthesized module
    /// function: one `self` parameter (borrowed, the dying instance)
    /// whose body is the declared block, named after the struct — `$`
    /// sits outside the identifier charset, so the name never shadows a
    /// user one. Every declared deinit registers here, planned or not:
    /// a struct whose deinit carries no plan (a generic struct's) makes
    /// binding its values refuse instead of silently skipping the hook.
    pub(crate) fn push_deinit(&mut self, struct_def: DefId, name: &str, lambda: Expr, body: Span) {
        let index = u32::try_from(self.functions.len()).expect("function index fits u32");
        self.declared_deinits.insert(struct_def);
        self.deinits.insert(struct_def, index);
        let name = format!("{name}$deinit");
        self.carried_defaults.insert(name.clone(), index);
        self.functions.push(PlannedFn {
            name,
            lambda: Rc::new(lambda),
            def: None,
            deinit: Some(body),
            captures: Rc::new(Vec::new()),
            decl: None,
            ret: None,
            evidence: Rc::new(Vec::new()),
            bounds: Rc::new(HashMap::new()),
            spawn_child: false,
            free_generic: false,
            instance: None,
            subst: None,
            comptime_instance: None,
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            replay: None,
            next_synthetic: 0,
        });
    }

    /// Records a struct whose declaration carries a `deinit` member but
    /// whose body has no synthesized function (a generic struct's).
    pub(crate) fn declare_deinit(&mut self, struct_def: DefId) {
        self.declared_deinits.insert(struct_def);
    }

    /// The function-table index of a struct's planned deinit.
    pub(crate) fn deinit_index(&self, def: DefId) -> Option<u32> {
        self.deinits.get(&def).copied()
    }

    /// A foreign struct's linked deinit hook: the dep position and the
    /// linked module's own table index.
    pub(crate) fn foreign_deinit(&self, def: DefId) -> Option<ds_check::ForeignLink> {
        self.foreign_deinits.get(&def).copied()
    }

    /// Whether a struct's declaration carries a `deinit` member.
    pub(crate) fn declares_deinit(&self, def: DefId) -> bool {
        self.declared_deinits.contains(&def)
    }

    /// Every struct whose declaration carries a `deinit` member.
    pub(crate) fn declared_deinits(&self) -> HashSet<DefId> {
        self.declared_deinits.clone()
    }

    /// The planned function at one table index (the worklist read; the
    /// queue grows while function bodies lower).
    pub(crate) fn function(&self, index: usize) -> Option<&PlannedFn> {
        self.functions.get(index)
    }

    /// The function-table index of a planned DefId.
    pub(crate) fn index_of(&self, def: DefId) -> Option<u32> {
        self.index.get(&def).copied()
    }

    /// The instance one generic fn's concrete argument types entered, when
    /// the plan's discovery planned one: the call-site walk's target,
    /// shared with every other site solving the same shape.
    pub(crate) fn instance_target(&self, def: DefId, args: &[Ty]) -> Option<u32> {
        self.instance_args.get(&(def, args.to_vec())).copied()
    }

    pub(crate) fn functions(&self) -> &[PlannedFn] {
        &self.functions
    }

    /// The module's finished evidence-chain table, drained by the module
    /// build after every body lowered.
    pub(crate) fn take_chains(&mut self) -> Vec<ds_mod::EvidenceChain> {
        std::mem::take(&mut self.chains)
    }

    /// Records the entering call site one ONE body's lowering blames a
    /// refusal on: the first seeding site wins, so the blame names the
    /// earliest program point the body answers to.
    pub(crate) fn note_one_body_seed(&mut self, index: u32, site: Span) {
        self.one_body_seeds.entry(index).or_insert(site);
    }

    /// The seeding site recorded for one planned body, if any.
    pub(crate) fn one_body_seed(&self, index: u32) -> Option<Span> {
        self.one_body_seeds.get(&index).copied()
    }

    /// The widest evidence-pair count any planned body claims: a nested
    /// runtime dispatch site cannot know its runtime-resolved serving
    /// body's demand count, so its overlay reserves this bound (the
    /// dispatch itself stages exactly what the chain object carries).
    pub(crate) fn max_evidence_pairs(&self) -> usize {
        self.functions
            .iter()
            .map(|planned| planned.evidence.len())
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.functions.iter().map(|f| f.name.clone()).collect()
    }

    /// The templates the finished module carries beside its lowered
    /// bodies: one row per declared free generic fn, in definition order,
    /// holding the derive-expanded body tree a dependent package
    /// re-instantiates from and the checked records it replays under. A
    /// generic body holds no table entry of its own, so the row addresses
    /// it by the fn's source name.
    pub(crate) fn template_rows(&self, analyzed: &Analyzed) -> Vec<ds_mod::Template> {
        let mut defs: Vec<DefId> = self.generics.keys().copied().collect();
        defs.sort_by_key(|def| def.index());
        defs.into_iter()
            // a replayed linked body rides no row here: its producer's
            // artifact carries the body, and re-emitting one under this
            // compile's name would offer a foreign declaration the
            // package does not own
            .filter(|def| !analyzed.package.foreign().contains_key(def))
            .filter_map(|def| {
                let generic = self.generics.get(&def)?;
                let span = generic.lambda.span();
                let file = &analyzed.span_files[span.file.as_u32() as usize];
                Some(ds_mod::Template {
                    name: generic.name.clone(),
                    file: file.name().to_owned(),
                    tree: postcard::to_allocvec(&*generic.lambda)
                        .expect("the body tree serializes"),
                    // the checked-records bundle: the template payload's
                    // version 1, the name-mapped tables of this body's span
                    records: ds_dsi::encode_records(analyzed, span),
                })
            })
            .collect()
    }

    pub(crate) fn has_main(&self) -> bool {
        self.functions.iter().any(|f| f.name == "main")
    }
}
