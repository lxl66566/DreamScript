//! The package tables and their collection: the two tiers, the two namespaces,
//! and the method tier the per-file walk reads. The linked-import binding pass
//! completes the tables from the import graph before any use resolves
//! (`link`).
//!
//! # Method tier
//!
//! UFCS resolution is fixed: a dot-call `x.f(args)` feeds the receiver to
//! the first parameter of a FREE function named `f` if one exists (the
//! dot position is a function position — the VALUE namespace only), else
//! the registered method candidates (trait members, plus inherent impl
//! fns keyed by their target type — different owners may share one
//! method name); `Trait::f(x)` qualifies directly. Trait methods are
//! REGISTERED here only — selection among candidates is the checker's
//! type-directed work, and the true-ambiguity error therefore lives
//! there too, never as a priority search here. The fed parameter index is
//! recorded (always 0 today — capability parameters have no syntax yet,
//! so the first parameter IS the first data parameter; the checker
//! enforces the exclusion once they do).

use super::*;

mod link;

/// A package: the declarations of its files in the type and value
/// namespaces, plus the method-tier registries. Collection
/// (`add_file`) is order-independent; use resolution (`resolve`) runs
/// against the complete tables, which is what makes intra-package
/// definition cycles legal.
///
/// The collected tables are two-tier, the same shape [`IdTable`](crate::IdTable)
/// carries: an optional shared base — a checked-ambient serve's prefix,
/// parked per process and installed by refcount per serve — plus the
/// per-compile growth the compiled files' own collection builds. The base
/// is a leading run of the def and method id spaces (a served prefix
/// precedes the fresh files), a growth insert never shadows a base row
/// (a duplicate against the base reports at collection like any other),
/// and the name tables answer growth-first with the base below.
#[derive(Clone, Default, Debug)]
pub struct Package {
    pub(super) base: Option<Arc<PackageBase>>,
    pub(super) files: Vec<ds_diag::FileId>,
    pub(super) defs: Vec<Def>,
    pub(super) type_names: FxHashMap<String, DefId>,
    pub(super) value_names: FxHashMap<String, DefId>,
    /// The case namespace: an enum block's minted case defs. Cases
    /// claim no entry of the shared type namespace, so a struct or
    /// trait of the same label coexists beside them; the first
    /// declaration per label owns this table, a cross-file tag-family
    /// shadow the [`Package::file_tags`] map.
    pub(super) case_names: FxHashMap<String, DefId>,
    pub(super) methods: Vec<MethodDecl>,
    pub(super) method_index: FxHashMap<String, Vec<MethodId>>,
    /// The import-bound functions, keyed by their def: the
    /// signatures the declaration pass registers and the link facts the
    /// call lowering addresses. Foreign defs sit outside both name
    /// tables — only the importing file's bindings reach them.
    pub(super) foreign: FxHashMap<DefId, ForeignEntry>,
    /// Each file's import bindings: the selection names and module
    /// aliases the file's use sites resolve through.
    pub(super) imports: FxHashMap<ds_diag::FileId, FileImports>,
    /// The module references the files' import aliases bound, indexed by
    /// [`ModuleId`].
    pub(super) module_refs: Vec<ModuleRef>,
    /// Dedupes a foreign def per linked function: two imports of one
    /// package share the def the first registered.
    pub(super) foreign_defs: FxHashMap<(u32, String), DefId>,
    /// Dedupes a foreign const def per linked binding: a literal const
    /// has no module table index, so its name is the fact's identity.
    pub(super) foreign_const_defs: FxHashMap<(u32, String), DefId>,
    /// The registered foreign type defs, keyed by name alone: one
    /// linked type owns a name across the compile — the universe mints
    /// by name, so a second linked type of the same name refuses its
    /// selection instead of mis-shaping the first's spellings. A local
    /// declaration of the name appears only as the reserved package's
    /// ambient-shared record (the same declaration by construction), a
    /// genuinely shadowing local declaration still refusing at the
    /// registration gate, keeping the shadowing discipline the value
    /// namespace already follows.
    pub(super) foreign_type_defs: FxHashMap<String, DefId>,
    /// The ambient-shared records beside [`Package::foreign_type_defs`]:
    /// a reserved `@std` entry whose declaring text is this compile's
    /// own ambient declaration (the bundle's core member re-declares the
    /// ambient's source verbatim) maps to the ambient's own def. No mint
    /// and no second declaration exist — the map's membership is the
    /// provenance marker distinguishing the shared record from a minted
    /// foreign def, and the tag seed reads it to validate the one
    /// identity both sides compile.
    pub(super) foreign_type_shared: FxHashMap<String, DefId>,
    /// The selections a `pub import` row bound (a re-export): the
    /// import-bound defs that join this package's export surface, with
    /// the bound name (an alias's spelling included) and the row's own
    /// span — the definition site a dependent's diagnostics name, since
    /// the origin's declaring span lives in the origin package's file
    /// space. A def two pub rows alias twice rides twice, one export per
    /// bound name.
    pub(super) reexports: Vec<(DefId, String, Span)>,
    /// The linked modules' tag-table rows the link pass collected (the
    /// shared tag mapping), each beside the import declaration whose
    /// member served it: a union-typed word crossing a module
    /// boundary carries the producing module's tag ids as immediates,
    /// so the consuming compile's lowering seeds its own table with
    /// these rows — identity from the linked module's artifact, never a
    /// positional guess. A row that refuses to join answers at its own
    /// import. Duplicate rows (two imports of one package) ride twice;
    /// the seed is idempotent per name and id.
    pub(super) linked_tags: Vec<(ds_mod::MemberTag, Span)>,
    /// The linked members' trait-impl facts the link pass collected: the
    /// owner-keyed member links a consuming trait call site
    /// dispatches through, deduplicated per linked impl — two imports
    /// of one package share the row the first registered.
    pub(super) linked_impls: Vec<crate::import::ImplFact>,
    /// The linked members' generic bodies' template rows, keyed by the
    /// foreign def each selection registered beside the file map its
    /// spans rebase through and the import declaration that pulled the
    /// body in: the replay's seeding reads the tree and the checked-records
    /// bundle under the def the consumer's own namespace minted. Duplicate
    /// registrations (two imports of one package) ride twice on the same
    /// def; the seed is idempotent per def.
    pub(super) linked_templates: Vec<LinkedTemplates>,
    /// The linked members' inherent-impl facts the link pass collected,
    /// each member row beside the method id its own registration
    /// minted (`None` for a member a root registration owns — the
    /// root-over-deps layering's loser): the type-keyed member links a
    /// consuming static or value call site dispatches through,
    /// deduplicated per linked impl — two imports of one package share
    /// the row the first registered. The ids let the declaration pass
    /// install the sig and the member link over exactly the rows the
    /// link pass registered, never a root registration a member lost
    /// to.
    pub(super) linked_inherent: Vec<(crate::import::InherentFact, Vec<Option<MethodId>>)>,
    /// The tag declarations a file re-declares beside an earlier file's
    /// same-label tag or case: label to the shadowing def. The
    /// first declaration per label owns the type namespace's entry; a
    /// shadowing file's own uses resolve through here first, its atom
    /// a distinct declaration the directed probe reads beside the
    /// first's.
    pub(super) file_tags: FxHashMap<ds_diag::FileId, FxHashMap<String, DefId>>,
    /// The file currently collecting (`add_file`): the gate that tells
    /// a same-file redeclaration (refused, both namespaces) from a
    /// cross-file tag shadow (kept distinct).
    pub(super) collecting_file: Option<ds_diag::FileId>,
    /// The bare call-form callees this compile's own text spells: each
    /// collected file contributes its own shapes ahead of its claims,
    /// and the serve path seeds the served trees (the member compile
    /// never walks them through [`Package::add_file`]). The inventory
    /// the call-formed-value gate reads — a type claim over a name the
    /// text call-forms while the value namespace carries it would turn
    /// every written call form ambiguous. Derived from the trees, so it
    /// rides no namespace identity and no base tier: a compile's
    /// inventory is its own text's, recomputed per compile.
    pub(super) call_forms: FxHashSet<String>,
    /// The names an import row refused to bind, keyed by the importing
    /// file: the refusal-poisoned set. The row's own diagnostic names
    /// the import, so every per-use site naming a poisoned name stays
    /// silent — one root cause answers once, never once per use. A use
    /// failing independently of every poison (a different name, or a
    /// row that never refused) reports as always: the set is exact-name,
    /// per file.
    pub(super) poisoned_names: FxHashMap<ds_diag::FileId, FxHashSet<String>>,
    /// The import rows that refused wholesale (a module or member
    /// segment naming nothing): the surface the row's selections would
    /// validate against does not exist, so the selection checks skip
    /// these rows — the segment refusal is the one diagnostic.
    pub(super) refused_rows: FxHashSet<Span>,
    /// The package-scope value bindings whose value never materializes
    /// at runtime: a plain top-level `const`/`var` — a lambda initializer
    /// plans as a module function, everything else stays a declaration
    /// the runtime has no storage for. Only functions and unit tags
    /// materialize at package scope, so a member's read of one of these
    /// names refuses at the checker (the boundary the lowerer's own
    /// top-level refusal states, reported before any body lowers).
    pub(super) module_values: FxHashSet<DefId>,
}

impl Package {
    /// Records one name an import row refused to bind into the file's
    /// refusal-poisoned set.
    pub(crate) fn poison_name(&mut self, file: ds_diag::FileId, name: &str) {
        self.poisoned_names
            .entry(file)
            .or_default()
            .insert(name.to_owned());
    }

    /// Whether the file's use of this name sits under an import row's
    /// refusal: the per-use echo stays silent, the row's own diagnostic
    /// naming the import.
    #[must_use]
    pub(crate) fn name_poisoned(&self, file: ds_diag::FileId, name: &str) -> bool {
        self.poisoned_names
            .get(&file)
            .is_some_and(|set| set.contains(name))
    }

    /// Records one import row the link pass refused wholesale.
    pub(crate) fn poison_row(&mut self, span: Span) {
        self.refused_rows.insert(span);
    }

    /// Whether this import row refused wholesale (a module or member
    /// segment naming nothing): its selections validate against a
    /// surface that does not exist and echo nothing.
    #[must_use]
    pub(crate) fn row_refused(&self, span: Span) -> bool {
        self.refused_rows.contains(&span)
    }
}

/// The collected namespace tables a checked-ambient serve parks per
/// process: exactly the tables [`Package::add_file`] builds, with the
/// name tables as name/id maps (first-definition wins, the collection
/// rule). Shared behind one handle, so a serve installs it as a base and
/// every member compile's teardown drops a refcount, never the rows.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct PackageBase {
    /// The collected files, in addition order.
    pub(super) files: Vec<ds_diag::FileId>,
    /// The definitions, in collection order.
    pub(super) defs: Vec<Def>,
    /// The type namespace: name to definition.
    pub(super) type_names: FxHashMap<String, DefId>,
    /// The value namespace: name to definition.
    pub(super) value_names: FxHashMap<String, DefId>,
    /// The case namespace: an enum block's minted case defs.
    pub(super) case_names: FxHashMap<String, DefId>,
    /// The registered methods, in registration order.
    pub(super) methods: Vec<MethodDecl>,
    /// The method-name index: name to candidates.
    pub(super) method_index: FxHashMap<String, Vec<MethodId>>,
}

impl PackageBase {
    /// Builds a base from its collected parts (the checked-ambient
    /// artifact's converted namespace): the parts are exactly the tables
    /// [`Package::add_file`](Package::add_file) builds, with the name
    /// tables as name/id pairs.
    #[must_use]
    pub fn from_parts(
        files: Vec<ds_diag::FileId>,
        defs: Vec<Def>,
        type_names: Vec<(String, DefId)>,
        value_names: Vec<(String, DefId)>,
        case_names: Vec<(String, DefId)>,
        methods: Vec<MethodDecl>,
        method_index: Vec<(String, Vec<MethodId>)>,
    ) -> Self {
        Self {
            files,
            defs,
            type_names: type_names.into_iter().collect(),
            value_names: value_names.into_iter().collect(),
            case_names: case_names.into_iter().collect(),
            methods,
            method_index: method_index.into_iter().collect(),
        }
    }
}

/// One linked generic body's replay seed: the foreign def each
/// selection registered, the template row, the file map its spans
/// rebase through, and the import declaration that pulled the body into
/// this compile — the consumer program point a replay refusal answers to.
pub(super) type LinkedTemplates = (
    DefId,
    ds_mod::Template,
    std::rc::Rc<std::collections::HashMap<ds_diag::FileId, ds_diag::FileId>>,
    Span,
);

/// Two packages are equal when their effective tables answer the same: the
/// base and growth tiers flatten to the same def, method, and file runs and
/// the same name resolutions (the drift gates' served-vs-fresh comparison —
/// one side carries the served base, the other a flat walk).
impl PartialEq for Package {
    // A renewal compare holds the same parked base arc on both sides: its rows
    // are then the same rows by identity, so only the growth tier can still
    // disagree and the compare reads that tier alone instead of walking the
    // shared namespace.
    fn eq(&self, other: &Self) -> bool {
        if let (Some(left), Some(right)) = (&self.base, &other.base)
            && Arc::ptr_eq(left, right)
        {
            return self.growth_eq(other);
        }
        self.defs().eq(other.defs())
            && self.methods().eq(other.methods())
            && self.files().eq(other.files())
            && self.namespace_eq(other, Self::type_names_of)
            && self.namespace_eq(other, Self::value_names_of)
            && self.namespace_eq(other, Self::case_names_of)
            && self.method_index_eq(other)
    }
}

impl Eq for Package {}

/// A namespace tier pair: the package's growth tier plus the base tier
/// every growth insert leaves unshadowed.
pub(super) type NamespaceTiers<'a> = (
    &'a FxHashMap<String, DefId>,
    Option<&'a FxHashMap<String, DefId>>,
);

impl Package {
    /// The type namespace's growth tier and base tier.
    fn type_names_of(pkg: &Self) -> NamespaceTiers<'_> {
        (
            &pkg.type_names,
            pkg.base.as_deref().map(|base| &base.type_names),
        )
    }

    /// The value namespace's growth tier and base tier.
    fn value_names_of(pkg: &Self) -> NamespaceTiers<'_> {
        (
            &pkg.value_names,
            pkg.base.as_deref().map(|base| &base.value_names),
        )
    }

    /// The case namespace's growth tier and base tier.
    fn case_names_of(pkg: &Self) -> NamespaceTiers<'_> {
        (
            &pkg.case_names,
            pkg.base.as_deref().map(|base| &base.case_names),
        )
    }

    /// Whether both packages' selected namespace answers the same name/id
    /// pairs: the key counts match and every key of `self`'s tiers
    /// resolves the same through `other`'s (the tiers are disjoint — a
    /// growth insert never shadows a base row).
    fn namespace_eq(&self, other: &Self, of: fn(&Self) -> NamespaceTiers<'_>) -> bool {
        let count = |pkg: &Self| {
            let (growth, base) = of(pkg);
            growth.len() + base.map_or(0, FxHashMap::len)
        };
        if count(self) != count(other) {
            return false;
        }
        let (growth, base) = of(self);
        growth
            .iter()
            .chain(base.into_iter().flat_map(FxHashMap::iter))
            .all(|(name, id)| {
                let (other_growth, other_base) = of(other);
                other_growth
                    .get(name)
                    .copied()
                    .or_else(|| other_base.and_then(|names| names.get(name).copied()))
                    == Some(*id)
            })
    }

    /// Whether both packages' method-name indexes answer the same
    /// candidates per name over the same method count.
    fn method_index_eq(&self, other: &Self) -> bool {
        if self.method_len() != other.method_len() {
            return false;
        }
        let mut names = self.method_index.keys().chain(
            self.base
                .as_ref()
                .into_iter()
                .flat_map(|base| base.method_index.keys()),
        );
        names.all(|name| {
            self.method_candidates(name)
                .eq(other.method_candidates(name))
        })
    }

    /// Whether the growth tiers answer the same, their base tiers being one
    /// shared arc: the def, method, and file runs beyond the shared prefix, the
    /// growth name tables (a growth insert never shadows a base row, so a name
    /// outside them answers the shared base on both sides), and the method runs
    /// of every name either growth index carries (a growth entry seeds itself
    /// from the base, so a shadowed name answers alone).
    fn growth_eq(&self, other: &Self) -> bool {
        self.method_len() == other.method_len()
            && self.defs == other.defs
            && self.methods == other.methods
            && self.files == other.files
            && self.type_names == other.type_names
            && self.value_names == other.value_names
            && self.case_names == other.case_names
            && self
                .method_index
                .keys()
                .chain(other.method_index.keys())
                .all(|name| {
                    self.method_candidates(name)
                        .eq(other.method_candidates(name))
                })
    }

    /// Number of registered methods across both tiers.
    fn method_len(&self) -> usize {
        self.methods.len() + self.base.as_ref().map_or(0, |base| base.methods.len())
    }
}

/// One file's import bindings: the names its import declarations
/// selected (under their own or their per-symbol alias spelling), the
/// module aliases its `as` clauses bound, and the import declarations a
/// resolved graph served through a linked surface — the spans whose
/// selections the member surface validated, so the resolver's
/// merged-namespace check does not retry them. Imported names enter the
/// file's namespace alone — other files of the package see nothing.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FileImports {
    pub(super) names: FxHashMap<String, (DefId, Span)>,
    pub(super) modules: FxHashMap<String, (ModuleId, Span)>,
    pub(super) linked: Vec<Span>,
}

/// One module reference an import's `as` clause bound: the alias's name
/// and the surface its qualified member calls resolve through.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ModuleRef {
    /// The alias spelling, for diagnostics.
    pub(super) alias: String,
    /// The alias's surface.
    pub(super) surface: ModuleSurface,
}

/// The surface a module alias resolves through.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum ModuleSurface {
    /// An `@std` alias: the merged member's own declarations, resolved
    /// through the package namespace with the member's file filter.
    Merged { member: ds_diag::FileId },
    /// A linked package member: its exported surface, with the def each
    /// bound function registered.
    Linked {
        surface: MemberSurface,
        defs: FxHashMap<String, DefId>,
    },
}

/// Resolves one package: collects every file's declarations into one
/// namespace, then resolves every file's name uses against the complete
/// tables — collection is order-independent and resolution runs last,
/// which is what makes intra-package definition cycles legal. The
/// resolutions align with `asts` positionally. The diagnostics are the
/// collection class (duplicate definitions) and the resolution class; the
/// typed half ([`crate::type_of::analyze_resolved`]) adds the declaration
/// and body classes.
#[must_use]
pub fn resolve_package<T>(asts: &[T]) -> (Package, Vec<Resolutions>, Vec<Diagnostic>)
where
    T: std::borrow::Borrow<Ast>,
{
    let mut package = Package::new();
    let mut diags = Vec::new();
    for ast in asts {
        diags.extend(package.add_file(ast.borrow()));
    }
    let borrowed: Vec<&Ast> = asts.iter().map(std::borrow::Borrow::borrow).collect();
    // No link pass runs here (no import graph): the merged-ambient
    // rows' own refusal poison still collects ahead of the walk, so a
    // row-level refusal silences its uses' echoes.
    package.poison_merged_refusals(&borrowed);
    let mut resolutions = Vec::with_capacity(asts.len());
    for ast in asts {
        let (uses, mut file_diags) = package.resolve(ast.borrow());
        resolutions.push(uses);
        diags.append(&mut file_diags);
    }
    (package, resolutions, diags)
}

/// [`resolve_package`] with import surfaces linked: the same
/// collection and resolution, plus the link pass between them — one
/// pass over every file's import declarations that validates each
/// selection against its linked member's surface and binds what passes
/// (the selected names and module aliases the file's use sites resolve
/// through). A graph that names no import keeps the pass inert.
#[must_use]
pub fn resolve_package_linked<T>(
    asts: &[T],
    imports: &ImportGraph,
) -> (Package, Vec<Resolutions>, Vec<Diagnostic>)
where
    T: std::borrow::Borrow<Ast>,
{
    let mut package = Package::new();
    let mut diags = Vec::new();
    for ast in asts {
        diags.extend(package.add_file(ast.borrow()));
    }
    diags.extend(
        package.link_imports(
            &asts
                .iter()
                .map(std::borrow::Borrow::borrow)
                .collect::<Vec<_>>(),
            imports,
        ),
    );
    let mut resolutions = Vec::with_capacity(asts.len());
    for ast in asts {
        let (uses, mut file_diags) = package.resolve(ast.borrow());
        resolutions.push(uses);
        diags.append(&mut file_diags);
    }
    (package, resolutions, diags)
}

impl ModuleRef {
    /// The alias spelling the import bound.
    #[must_use]
    pub fn alias(&self) -> &str {
        &self.alias
    }

    /// Whether the alias references a linked package member: its
    /// qualified consts bind through the linked surface's literal
    /// facts, while a merged alias keeps the call-only reading.
    #[must_use]
    pub fn linked(&self) -> bool {
        matches!(self.surface, ModuleSurface::Linked { .. })
    }
}

impl Package {
    /// An empty package.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A package over one served prefix's collected tables: the base is
    /// the parked namespace (one [`Park`](crate::Park) cell's rows, an
    /// [`Arc`] refcount) a checked-ambient serve hands every member
    /// compile, and the growth the compile's own files build. A package
    /// installed this way continues collecting
    /// and resolving user files like any other — the base only replaces
    /// the collection walk over the served member's own items.
    #[must_use]
    pub fn with_base(base: Arc<PackageBase>) -> Self {
        Self {
            base: Some(base),
            ..Self::default()
        }
    }

    /// Collects one parsed file's declarations into the namespace,
    /// returning duplicate-definition diagnostics as they are met (both
    /// spans named; the first definition is the secondary label). Imports
    /// contribute nothing yet.
    pub fn add_file(&mut self, ast: &Ast) -> Vec<Diagnostic> {
        self.files.push(ast.file);
        self.collecting_file = Some(ast.file);
        self.note_call_forms(ast);
        let mut diags = Vec::new();
        for block in &ast.blocks {
            for item in &block.items {
                self.collect_item(item, &mut diags);
            }
        }
        self.collecting_file = None;
        diags
    }

    /// Notes one file's bare call-form callees into the inventory,
    /// ahead of collecting the file's own claims — a file's own call
    /// shapes speak at its own claims, exactly as its declarations do.
    pub fn note_call_forms(&mut self, ast: &Ast) {
        ds_parse::call_forms(ast, &mut |name| {
            self.call_forms.insert(name.to_owned());
        });
    }

    /// Resolves one parsed file's name uses against the complete package
    /// tables, returning the side table and the diagnostics in walk order.
    #[must_use]
    pub fn resolve(&self, ast: &Ast) -> (Resolutions, Vec<Diagnostic>) {
        let mut resolver = FileResolver {
            package: self,
            uses: Vec::new(),
            diags: Vec::new(),
            file: ast.file,
            imports: self.imports.get(&ast.file),
            scopes: vec![FxHashMap::default()],
            type_scopes: vec![FxHashMap::default()],
            quiet_projection_args: 0,
            in_module_init: false,
        };
        for block in &ast.blocks {
            for item in &block.items {
                resolver.item(item);
            }
        }
        let mut uses = resolver.uses;
        uses.sort_by_key(|(span, _)| span_key(*span));
        debug_assert!(uses.windows(2).all(|pair| pair[0].0 != pair[1].0));
        (
            Resolutions {
                uses: Arc::from(uses),
            },
            resolver.diags,
        )
    }

    fn collect_item(&mut self, item: &Item, diags: &mut Vec<Diagnostic>) {
        let vis = Vis::of(item.vis);
        if let Some(modifier) = item.vis.filter(|_| {
            matches!(item.kind, ItemKind::Impl(_) | ItemKind::Platform(_))
                || matches!(&item.kind, ItemKind::Import(_))
                    && matches!(item.vis, Some(ds_parse::Vis::PubPkg(_)))
        }) {
            // An impl or platform declaration names no package-level
            // name, and `pub(pkg)` on an import names nothing — imports
            // are already package-wide (one namespace per package).
            // A `pub import`'s meaning is the link pass's: its bound
            // selections join the export surface there, so collection
            // alone cannot judge the modifier.
            let pkg = matches!(modifier, ds_parse::Vis::PubPkg(_))
                .then(|| "(pkg)")
                .unwrap_or("");
            diags.push(
                Diagnostic::error(
                    ErrorCode::VisNoTarget,
                    format!("`pub{pkg}` names no package-level definition here"),
                )
                .with_primary(modifier.span(), "the visibility modifier"),
            );
        }
        match &item.kind {
            ItemKind::Import(_) | ItemKind::Platform(_) => {},
            ItemKind::Local(local) => {
                // A bodied top-level `fn` converts onto a
                // const-of-lambda declaration: the converter records the
                // head as a plain binding pattern, so the head bypasses
                // the fn arm above. A written binder never spells `none`
                // (the atom pattern occupies the spelling and binds
                // nothing), so a top-level binding named `none` here is
                // exactly that conversion — refuse it like any other
                // head, at the head's own span.
                if let Pattern::Binding { name, .. } = &local.pat
                    && Self::refuse_reserved_none(name, "a fn", diags)
                {
                    return;
                }
                let kind = if local.mutable { DefKind::Var } else { DefKind::Const };
                // A lambda initializer plans as a module function (the
                // value use lowers as its callable word); every other
                // initializer stays a declaration the runtime never
                // materializes, so its binders join the module-value set
                // the value-use door refuses on.
                let materializes = matches!(local.init, Expr::Lambda { .. });
                for (span, name) in crate::pattern::pattern_binders(&local.pat) {
                    let def = self.declare_name(name, span, kind, vis, diags);
                    if !materializes {
                        self.module_values.insert(def);
                    }
                }
            },
            ItemKind::Fn(f) | ItemKind::ExternFn(f) => {
                // A fn head claims the value namespace: the claim alone
                // flips the package-wide "declares `none`" bit, so the
                // sentinel readings flip with it.
                let what = if matches!(item.kind, ItemKind::ExternFn(_)) {
                    "an extern fn"
                } else {
                    "a fn"
                };
                if Self::refuse_reserved_none(&f.name, what, diags) {
                    return;
                }
                self.declare(&f.name, DefKind::Fn, vis, diags);
            },
            ItemKind::Struct(s) => {
                if Self::refuse_reserved_none(&s.name, "a struct", diags) {
                    return;
                }
                if self.refuse_reserved_conversion(&s.name, diags) {
                    return;
                }
                if self.refuse_call_formed_value(&s.name, "a struct", diags) {
                    return;
                }
                self.declare(&s.name, DefKind::Struct, vis, diags);
            },
            ItemKind::Enum(e) => {
                if Self::refuse_reserved_none(&e.name, "an enum", diags) {
                    return;
                }
                if self.refuse_reserved_conversion(&e.name, diags) {
                    return;
                }
                if self.refuse_call_formed_value(&e.name, "an enum", diags) {
                    return;
                }
                self.declare(&e.name, DefKind::Enum, vis, diags);
                // A case carries its enum's tier: the case is the enum's
                // own surface. A generic enum's unit cases collect beside
                // the others — a unit word carries no substitution, so its
                // name resolves over every application of the head — and
                // a payloaded case's name collects too: the shape is a
                // per-instantiation fact the application's own derivation
                // mints, and every door (the construction, the member
                // arm) resolves the case's def first.
                for case in &e.cases {
                    // `none` is the universe's predeclared unit atom: a
                    // unit case restating the name maps onto it at the
                    // reserve mint, staying transparent. A payloaded case
                    // claiming the name claims no atom, yet the def alone
                    // claims the case namespace's `none` entry — every
                    // `none` sentinel in the package flips on it and all
                    // the predeclared `t | none` unions stop solving, the
                    // flood pointing into files that never spelled the
                    // case. The declaration refuses here, ahead of the
                    // namespace claim, so the poisoned universe never
                    // forms and the refusal stands at the case's own line.
                    if case.name.name == "none" && !matches!(case.payload, EnumPayload::None) {
                        diags.push(
                            Diagnostic::error(
                                ErrorCode::ReservedNoneName,
                                "`none` is the predeclared unit atom; a case named `none` cannot \
                                 carry a payload"
                                    .to_owned(),
                            )
                            .with_primary(case.name.span, "payload on the unit atom"),
                        );
                        continue;
                    }
                    self.declare(&case.name, DefKind::Case, vis, diags);
                }
            },
            ItemKind::Tag(t) => {
                // A tag mints a fresh nominal atom and claims its label
                // in the type namespace whatever its payload — unlike a
                // bare enum case, which restates an existing unit atom
                // of its own enum and maps onto the predeclared `none`
                // transparently — so the head gate refuses it on every
                // face, ahead of the namespace claim.
                if Self::refuse_reserved_none(&t.name, "a tag", diags) {
                    return;
                }
                self.declare(&t.name, DefKind::Tag, vis, diags);
            },
            ItemKind::TypeAlias(a) => {
                if Self::refuse_reserved_none(&a.name, "a type alias", diags) {
                    return;
                }
                if self.refuse_reserved_conversion(&a.name, diags) {
                    return;
                }
                if self.refuse_call_formed_value(&a.name, "a type alias", diags) {
                    return;
                }
                self.declare(&a.name, DefKind::TypeAlias, vis, diags);
            },
            ItemKind::Trait(t) => {
                if Self::refuse_reserved_none(&t.name, "a trait", diags) {
                    return;
                }
                if self.refuse_reserved_conversion(&t.name, diags) {
                    return;
                }
                if self.refuse_call_formed_value(&t.name, "a trait", diags) {
                    return;
                }
                let id = self.declare(&t.name, DefKind::Trait, vis, diags);
                for member in &t.members {
                    if let TraitMember::Fn(f) = member {
                        self.register_method(&f.name, MethodOwner::Trait(id), false, diags);
                    }
                }
            },
            ItemKind::Impl(imp) => {
                // Trait impls do not re-register: the trait's signatures
                // already provide the candidate names.
                if imp.trait_ref.is_none() {
                    let owner = inherent_owner(&imp.target);
                    for f in &imp.fns {
                        self.register_method(
                            &f.name,
                            MethodOwner::Inherent(owner.clone()),
                            false,
                            diags,
                        );
                    }
                }
            },
        }
    }

    /// The reserved-`none` gate every declaration head reads:
    /// `none` is the universe's predeclared unit atom, and the
    /// checker's sentinel readings guard on "the package declares
    /// `none`" — a bit any namespace claim flips. A head spells a def
    /// into the type or the value namespace, so the claim alone turns
    /// every `none` sentinel in the package over to the claimant and
    /// all the predeclared `t | none` unions stop solving, the flood
    /// pointing into files that never spelled the declaration. A head
    /// never restates the atom the way a bare enum case does (the case
    /// maps onto its own enum's unit atom and stays transparent), so
    /// every family refuses here, ahead of the namespace claim, the
    /// refusal standing at the head's own line. `what` carries the
    /// family's article and noun for the message.
    fn refuse_reserved_none(name: &Ident, what: &str, diags: &mut Vec<Diagnostic>) -> bool {
        if name.name != "none" {
            return false;
        }
        diags.push(
            Diagnostic::error(
                ErrorCode::ReservedNoneName,
                format!("`none` is the predeclared unit atom; {what} cannot claim the name"),
            )
            .with_primary(name.span, "the reserved unit atom"),
        );
        true
    }

    /// The reserved-conversion gate every type-namespace head reads:
    /// `str` is the ambient conversion's call form — the recognition row
    /// routes every `str(v)` spelling to the value declaration by name
    /// and shape — so a struct, enum, alias, or trait claiming the
    /// spelling turns every already-written call form ambiguous, the
    /// refusals landing at the readers' sites (the ambient's own show
    /// impls included) while the only offense is the claim. The gate
    /// refuses here, ahead of the namespace claim, while the value
    /// namespace carries the conversion: exactly one diagnostic, at the
    /// head's own line, the conversion's declaration the first
    /// definition. A tag head keeps its yield — tag names left the value
    /// namespace, so the call form always means the fn. Without the
    /// conversion's declaration (a compile that registers no ambient)
    /// the spelling claims nothing and the gate stays silent.
    fn refuse_reserved_conversion(&self, name: &Ident, diags: &mut Vec<Diagnostic>) -> bool {
        if name.name != crate::STR_CONVERSION.0 {
            return false;
        }
        let Some(value) = self.lookup_value(&name.name) else {
            return false;
        };
        let first_span = self.def(value).span;
        diags.push(
            Diagnostic::error(
                ErrorCode::DuplicateDefinition,
                format!("`{}` is already defined", name.name),
            )
            .with_secondary(first_span, "first defined here")
            .with_primary(name.span, "redefined here"),
        );
        true
    }

    /// The call-formed-value gate every type-namespace head reads
    /// beside the reserved-conversion one: a name the compile's own
    /// text spells as a bare call form cannot carry both namespaces
    /// while the value namespace holds it — the resolver's call-form
    /// door consults the value and type namespaces together, so every
    /// already-written call form turns ambiguous (DS2014), the
    /// refusals landing at the readers' sites (the ambient's own
    /// bodies included) while the only offense is the claim. The gate
    /// reads the collection-time inventory of the trees' call shapes
    /// ([`Package::call_forms`]) — never a measured-name table — so a
    /// name the text merely declares (the ambient's `println`,
    /// `fields`) claims nothing here and the cross-namespace
    /// coexistence keeps its clean face. Without a value of the name,
    /// or without any call form of it, the claim collides with nothing
    /// and the gate stays silent. `what` carries the family's article
    /// and noun for the message.
    fn refuse_call_formed_value(
        &self,
        name: &Ident,
        what: &str,
        diags: &mut Vec<Diagnostic>,
    ) -> bool {
        if !self.call_forms.contains(name.name.as_str()) {
            return false;
        }
        let Some(value) = self.lookup_value(&name.name) else {
            return false;
        };
        let first_span = self.def(value).span;
        diags.push(
            Diagnostic::error(
                ErrorCode::DuplicateDefinition,
                format!(
                    "`{}` is already defined; the compile's own text call-forms the name, so \
                     {what} claiming it would leave every call form ambiguous",
                    name.name
                ),
            )
            .with_secondary(first_span, "first defined here")
            .with_primary(name.span, "the claim over a call-formed value"),
        );
        true
    }

    /// Declares one name into its kind's namespace; a duplicate
    /// WITHIN that namespace reports both spans and keeps the first
    /// definition — the same name in the other namespace coexists.
    fn declare(
        &mut self,
        name: &Ident,
        kind: DefKind,
        vis: Vis,
        diags: &mut Vec<Diagnostic>,
    ) -> DefId {
        self.declare_name(&name.name, name.span, kind, vis, diags)
    }

    fn declare_name(
        &mut self,
        name: &str,
        span: Span,
        kind: DefKind,
        vis: Vis,
        diags: &mut Vec<Diagnostic>,
    ) -> DefId {
        // A case reads its own namespace first and a TAG declaration
        // beside it second: the two tag families still refuse or shadow
        // each other per label ("within one module a label names at most
        // one tag declaration"), while a struct, enum, trait, alias, or
        // value of the label coexists. A tag reads both namespaces the
        // same way, the case-first order keeping the families symmetric.
        let existing = match kind {
            DefKind::Case => self.lookup_case(name).or_else(|| {
                self.lookup_type(name)
                    .filter(|&d| matches!(self.def(d).kind, DefKind::Tag))
            }),
            DefKind::Tag => self.lookup_type(name).or_else(|| self.lookup_case(name)),
            _ if kind.in_type_namespace() => self.lookup_type(name),
            _ => self.lookup_value(name),
        };
        if let Some(first) = existing {
            // Within one module a label names at most one tag
            // declaration: the file's own shadow is the duplicate the
            // refusal names.
            if matches!(kind, DefKind::Tag | DefKind::Case)
                && let Some(file) = self.collecting_file
                && let Some(prev) = self.file_tags.get(&file).and_then(|tags| tags.get(name))
            {
                let prev = *prev;
                let prev_span = self.def(prev).span;
                diags.push(
                    Diagnostic::error(
                        ErrorCode::DuplicateDefinition,
                        format!("`{name}` is already defined"),
                    )
                    .with_secondary(prev_span, "first defined here")
                    .with_primary(span, "redefined here"),
                );
                return prev;
            }
            // A tag family declaration shadowing an earlier FILE's
            // same-label declaration stays distinct: the def
            // registers, the shared namespace keeps the first, and the
            // declaring file's own uses resolve through the shadow map.
            // Every other family keeps the refusal.
            let tag_shadow = matches!(kind, DefKind::Tag | DefKind::Case)
                && matches!(self.def(first).kind, DefKind::Tag | DefKind::Case)
                && self.collecting_file.is_some()
                && Some(self.def(first).span.file) != self.collecting_file;
            if !tag_shadow {
                let first_span = self.def(first).span;
                diags.push(
                    Diagnostic::error(
                        ErrorCode::DuplicateDefinition,
                        format!("`{name}` is already defined"),
                    )
                    .with_secondary(first_span, "first defined here")
                    .with_primary(span, "redefined here"),
                );
                return first;
            }
            // The shadow registers its def row beside the first's; the
            // shared namespace keeps the first.
            let id = DefId::from_raw(u32::try_from(self.len()).expect("table index fits u32"));
            self.defs.push(Def {
                name: name.to_owned(),
                kind,
                vis,
                span,
            });
            if let Some(file) = self.collecting_file {
                self.file_tags
                    .entry(file)
                    .or_default()
                    .insert(name.to_owned(), id);
            }
            return id;
        }
        // The growth path: a fresh name lands in its namespace. The
        // shadow map carries only cross-file tag shadows, never a
        // namespace's own entries.
        let id = DefId::from_raw(u32::try_from(self.len()).expect("table index fits u32"));
        self.defs.push(Def {
            name: name.to_owned(),
            kind,
            vis,
            span,
        });
        match kind {
            DefKind::Case => {
                self.case_names.insert(name.to_owned(), id);
            },
            _ if kind.in_type_namespace() => {
                self.type_names.insert(name.to_owned(), id);
            },
            _ => {
                self.value_names.insert(name.to_owned(), id);
            },
        }
        id
    }

    /// Registers one method name; a same-name same-owner registration is a
    /// duplicate (two impls of one type, or one trait declaring a member
    /// twice) that reports both spans and keeps the first — the discipline
    /// of [`Self::declare`]. Different owners may share a method name —
    /// two traits, or two inherent impls on different target types; call
    /// sites disambiguate by receiver.
    fn register_method(
        &mut self,
        name: &Ident,
        owner: MethodOwner,
        linked: bool,
        diags: &mut Vec<Diagnostic>,
    ) -> MethodId {
        if let Some(id) = self
            .method_candidates(&name.name)
            .find(|&id| self.method(id).owner == owner)
        {
            let first_span = self.method(id).span;
            diags.push(
                Diagnostic::error(
                    ErrorCode::DuplicateDefinition,
                    format!("method `{}` is already defined", name.name),
                )
                .with_secondary(first_span, "first defined here")
                .with_primary(name.span, "redefined here"),
            );
            return id;
        }
        // A growth id continues the method space past the base tier's run,
        // and a growth entry for a name the base carries seeds with the
        // base's candidates so the growth list alone stays the complete
        // one in declaration order.
        let id =
            MethodId::from_raw(u32::try_from(self.method_len()).expect("table index fits u32"));
        let seeded = self
            .base
            .as_deref()
            .and_then(|base| base.method_index.get(&name.name))
            .is_some();
        if seeded {
            let mut candidates = self.method_candidates(&name.name).collect::<Vec<_>>();
            candidates.push(id);
            self.method_index.insert(name.name.clone(), candidates);
        } else {
            self.method_index
                .entry(name.name.clone())
                .or_default()
                .push(id);
        }
        self.methods.push(MethodDecl {
            name: name.name.clone(),
            owner,
            span: name.span,
            linked,
        });
        id
    }
}

/// The owner identity of an inherent impl: the target's head path name
/// (`impl stack[t]` owns `stack`). Any other written target (a union, a
/// qualified path) keys by its rendered spelling; such an owner names no
/// single declared type, so its methods match no receiver and the call
/// reports at the dot — the honest refusal.
fn inherent_owner(target: &Type) -> String {
    match target {
        Type::Paren { inner, .. } => inherent_owner(inner),
        Type::Path { path, .. } if path.segments.len() == 1 => path.segments[0].name.clone(),
        other => crate::decls::render_type(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: ds_diag::FileId = ds_diag::FileId::new(0);

    fn def(name: &str, at: u32) -> Def {
        Def {
            name: name.to_owned(),
            kind: DefKind::Fn,
            vis: Vis::Pub,
            span: Span::new(
                FILE,
                at,
                at + u32::try_from(name.len()).expect("the fixture fits u32"),
            ),
        }
    }

    /// A package whose rows sit in its own growth tier, the fresh walk's
    /// shape.
    fn growth_package(names: &[&str]) -> Package {
        let mut package = Package::new();
        package.files.push(FILE);
        for (slot, name) in names.iter().enumerate() {
            let slot = u32::try_from(slot).expect("the fixture fits u32");
            let id = DefId::from_raw(slot);
            package.defs.push(def(name, slot));
            package.value_names.insert((*name).to_owned(), id);
        }
        package
    }

    /// The same rows in a base tier: the served tier a member compile
    /// installs.
    fn base_over(names: &[&str]) -> PackageBase {
        PackageBase {
            files: vec![FILE],
            defs: names
                .iter()
                .enumerate()
                .map(|(slot, name)| def(name, u32::try_from(slot).expect("the fixture fits u32")))
                .collect(),
            value_names: names
                .iter()
                .enumerate()
                .map(|(slot, name)| {
                    let slot = u32::try_from(slot).expect("the fixture fits u32");
                    ((*name).to_owned(), DefId::from_raw(slot))
                })
                .collect(),
            ..PackageBase::default()
        }
    }

    /// Equality is over the effective tables, not the tiers: a served base and
    /// a flat walk over the same rows answer equal, which is what the drift
    /// gates compare.
    #[test]
    fn a_served_base_equals_the_flat_walk_over_the_same_rows() {
        let served = Package::with_base(Arc::new(base_over(&["speak"])));
        assert_eq!(served, growth_package(&["speak"]));
        assert_ne!(served, growth_package(&["listen"]));
    }

    /// A renewal compare holds the same base arc on both sides: the growth
    /// tier alone decides it.
    #[test]
    fn a_shared_base_answers_by_the_growth_tier() {
        let base = Arc::new(base_over(&["speak"]));
        let mut grown = Package::with_base(Arc::clone(&base));
        grown.defs.push(def("listen", 1));
        grown
            .value_names
            .insert("listen".to_owned(), DefId::from_raw(1));

        let empty = Package::with_base(Arc::clone(&base));
        assert_eq!(Package::with_base(Arc::clone(&base)), empty);
        assert_ne!(grown, Package::with_base(base));
    }

    /// Distinct base arcs still compare their rows.
    #[test]
    fn distinct_base_arcs_compare_their_rows() {
        let rows = base_over(&["speak"]);
        let left = Package::with_base(Arc::new(rows.clone()));
        let right = Package::with_base(Arc::new(rows));
        assert!(!Arc::ptr_eq(
            left.base.as_ref().expect("the fixture carries a base"),
            right.base.as_ref().expect("the fixture carries a base"),
        ));
        assert_eq!(left, right);
    }
}
