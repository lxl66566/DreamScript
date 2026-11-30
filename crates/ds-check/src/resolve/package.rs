//! The package tables and their collection: the two tiers, the two namespaces,
//! and the method tier the per-file walk reads.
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
    /// shared tag mapping): a union-typed word crossing a module
    /// boundary carries the producing module's tag ids as immediates,
    /// so the consuming compile's lowering seeds its own table with
    /// these rows — identity from the linked module's artifact, never a
    /// positional guess. Duplicate rows (two imports of one package)
    /// ride twice; the seed is idempotent per name and id.
    pub(super) linked_tags: Vec<ds_mod::MemberTag>,
    /// The linked members' trait-impl facts the link pass collected: the
    /// owner-keyed member links a consuming trait call site
    /// dispatches through, deduplicated per linked impl — two imports
    /// of one package share the row the first registered.
    pub(super) linked_impls: Vec<crate::import::ImplFact>,
    /// The linked members' generic bodies' template rows, keyed by the
    /// foreign def each selection registered beside the file map its
    /// spans rebase through: the replay's seeding reads the tree and the
    /// checked-records bundle under the def the consumer's own namespace
    /// minted. Duplicate registrations (two imports of one package) ride
    /// twice on the same def; the seed is idempotent per def.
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
/// selection registered, the template row, and the file map its spans
/// rebase through.
pub(super) type LinkedTemplates = (
    DefId,
    ds_mod::Template,
    std::rc::Rc<std::collections::HashMap<ds_diag::FileId, ds_diag::FileId>>,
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
        let mut diags = Vec::new();
        for block in &ast.blocks {
            for item in &block.items {
                self.collect_item(item, &mut diags);
            }
        }
        self.collecting_file = None;
        diags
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

    /// The link pass: after every file collected and before any
    /// use resolves, two passes over the import declarations the graph
    /// serves — every linked member's exported definitions register as
    /// package defs first (so no selection's validation depends on
    /// import order inside the file), then each selection validates
    /// against its linked member's surface (a missing name, a non-`pub`
    /// tier, or a shape this pass cannot bind refusing at the import),
    /// what passes binds into the importing file's namespace, and an
    /// `as` alias binds a module reference the file's qualified calls
    /// resolve through. Running after collection keeps the pass
    /// order-independent: a use before its import declaration in
    /// the same file still binds.
    pub fn link_imports(&mut self, asts: &[&Ast], imports: &ImportGraph) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        for ast in asts {
            for block in &ast.blocks {
                for item in &block.items {
                    let ItemKind::Import(imp) = &item.kind else {
                        continue;
                    };
                    let Some(surface) = imports.get(imp.span) else {
                        continue;
                    };
                    match surface {
                        ImportSurface::NoSuchMember { member } => {
                            diags.push(
                                Diagnostic::error(
                                    ErrorCode::ImportNameMissing,
                                    format!(
                                        "`{member}` names no member of the linked package [G4]"
                                    ),
                                )
                                .with_primary(imp.path.span, "no such member"),
                            );
                        },
                        ImportSurface::Merged { member } => {
                            if let Some(alias) = &imp.alias {
                                self.bind_module_alias(
                                    ast.file,
                                    alias,
                                    imp.span,
                                    ModuleSurface::Merged { member: *member },
                                    &mut diags,
                                );
                            }
                        },
                        ImportSurface::Linked(member_surface) => {
                            self.register_member(ast.file, imp, member_surface, &mut diags);
                            // the span the linked surface served: the
                            // resolver's merged-namespace check skips it (a
                            // linked selection validates against the member
                            // surface alone — the link pass above)
                            self.imports
                                .entry(ast.file)
                                .or_default()
                                .linked
                                .push(imp.span);
                            // the shared tag mapping's rows collect here:
                            // the lowering seeds its table with them, so
                            // duplicate rows (two imports of one package)
                            // ride twice and the seed stays idempotent
                            self.linked_tags.extend(member_surface.tags.iter().cloned());
                            // the generic bodies' template rows collect
                            // keyed by the def each selection registered:
                            // the replay seeds the plan's generics under
                            // the def the consumer's namespace minted, and
                            // two imports of one package register the same
                            // def, so the seed stays idempotent
                            for entry in &member_surface.entries {
                                if entry.kind != ForeignKind::Fn || !entry.generic {
                                    continue;
                                }
                                let Some(&def) =
                                    self.foreign_defs.get(&(entry.link, entry.name.clone()))
                                else {
                                    continue;
                                };
                                let Some(row) = member_surface.template(&entry.name) else {
                                    continue;
                                };
                                self.linked_templates.push((
                                    def,
                                    row.template.clone(),
                                    std::rc::Rc::clone(&row.files),
                                ));
                            }
                            // the trait-impl facts collect deduplicated:
                            // the declaration pass declares one instance
                            // per row, so a second registration of the
                            // same linked impl would trip coherence
                            // against itself
                            for fact in &member_surface.impls {
                                if !self.linked_impls.contains(fact) {
                                    self.linked_impls.push(fact.clone());
                                }
                            }
                            // the inherent-impl facts register and
                            // collect the same way: the consumer's own
                            // root registration beat every member row
                            // here (the add-file walk registers root
                            // methods before the link pass), and the
                            // method ids name the rows the declaration
                            // pass installs. A claim on a method the
                            // link pass itself registered (a served
                            // prefix's replay, whose fact tables the
                            // prefix carries no copy of) is no shadow:
                            // the replayed id is adopted, so the warm
                            // link lands exactly the rows the cold one
                            // did
                            for fact in &member_surface.inherent {
                                if self.linked_inherent.iter().any(|(row, _)| row == fact) {
                                    continue;
                                }
                                let Some(&def) = self.foreign_type_defs.get(&fact.target) else {
                                    continue;
                                };
                                // the owner must be this package's own
                                // registration: another package's
                                // same-named type never owns the row
                                let Some(entry) = self.foreign().get(&def) else {
                                    continue;
                                };
                                if entry.link != fact.link {
                                    continue;
                                }
                                let owner = MethodOwner::Inherent(fact.target.clone());
                                let mut methods = Vec::with_capacity(fact.members.len());
                                for member in &fact.members {
                                    let claimed = self
                                        .method_candidates(&member.name)
                                        .find(|&id| self.method(id).owner == owner);
                                    methods.push(match claimed {
                                        Some(first) if self.method(first).linked => Some(first),
                                        Some(first) => {
                                            // the root's own impl
                                            // member owns the name:
                                            // the linked member loses
                                            // the root-over-deps
                                            // layering, and the call
                                            // sites keep the root's
                                            // body
                                            diags.push(
                                                Diagnostic::warning(
                                                    ErrorCode::LinkShadowedInherentMember,
                                                    format!(
                                                        "the root package's impl member `{}` of \
                                                         `{}` shadows {}'s linked member; drop \
                                                         the local impl to adopt it, or keep the \
                                                         current selection",
                                                        member.name, fact.target, fact.pkg,
                                                    ),
                                                )
                                                .with_secondary(
                                                    self.method(first).span,
                                                    "the winning local member",
                                                )
                                                .with_primary(
                                                    member.span,
                                                    "the shadowed linked member",
                                                ),
                                            );
                                            None
                                        },
                                        None => Some(self.register_method(
                                            &Ident {
                                                span: member.span,
                                                name: member.name.clone(),
                                            },
                                            owner.clone(),
                                            true,
                                            &mut diags,
                                        )),
                                    });
                                }
                                self.linked_inherent.push((fact.clone(), methods));
                            }
                        },
                    }
                }
            }
        }
        for ast in asts {
            for block in &ast.blocks {
                for item in &block.items {
                    let ItemKind::Import(imp) = &item.kind else {
                        continue;
                    };
                    // A `pub import` row re-exports: its bound selections
                    // join the export surface (validate_member records
                    // them), while a selectionless row binds nothing to
                    // re-export and the modifier names nothing. An `@std`
                    // path skips the selectionless check — the resolving
                    // pass's own `pub import` refusal owns the word there.
                    let reexport = matches!(item.vis, Some(ds_parse::Vis::Pub(_)));
                    let std_path = imp.path.at_sign
                        && imp.path.segments.first().is_some_and(|s| s.name == "std");
                    if let Some(ImportSurface::Linked(member_surface)) = imports.get(imp.span) {
                        self.validate_member(ast.file, imp, member_surface, reexport, &mut diags);
                        if reexport && imp.select.is_empty() && !std_path {
                            diags.push(
                                Diagnostic::error(
                                    ErrorCode::VisNoTarget,
                                    "a `pub import` with no selection list re-exports nothing [G4]"
                                        .to_owned(),
                                )
                                .with_primary(imp.span, "the import binds no name to re-export"),
                            );
                        }
                    }
                }
            }
        }
        diags
    }

    /// Registers one linked member's surface at its import: the
    /// exported definitions become package defs — callables and literal
    /// consts deduped per linked definition so two imports of one
    /// package share them, a type by its name alone (the universe mints
    /// by name, so a local declaration or another linked package owning
    /// the name gates the registration and the selection refuses) — and
    /// the alias binds a module reference the file's qualified calls
    /// resolve through.
    fn register_member(
        &mut self,
        file: ds_diag::FileId,
        imp: &ds_parse::ImportDecl,
        member_surface: &MemberSurface,
        diags: &mut Vec<Diagnostic>,
    ) {
        let mut callables: FxHashMap<String, DefId> = FxHashMap::default();
        for entry in &member_surface.entries {
            match entry.kind {
                ForeignKind::Fn => {
                    // the dedup key names the linked definition, not its
                    // table slot: two bodiless externs of one package
                    // share no func index, so the name is the identity
                    let key = (entry.link, entry.name.clone());
                    let def = if let Some(&def) = self.foreign_defs.get(&key) {
                        def
                    } else {
                        let def = DefId::from_raw(
                            u32::try_from(self.len()).expect("definition count fits u32"),
                        );
                        self.defs.push(Def {
                            name: entry.name.clone(),
                            kind: DefKind::Fn,
                            vis: entry.vis,
                            span: entry.decl_span,
                        });
                        self.foreign.insert(def, entry.clone());
                        self.foreign_defs.insert(key, def);
                        def
                    };
                    callables.insert(entry.name.clone(), def);
                },
                ForeignKind::Binding if entry.value.is_some() => {
                    let key = (entry.link, entry.name.clone());
                    if !self.foreign_const_defs.contains_key(&key) {
                        let def = DefId::from_raw(
                            u32::try_from(self.len()).expect("definition count fits u32"),
                        );
                        self.defs.push(Def {
                            name: entry.name.clone(),
                            kind: DefKind::Const,
                            vis: entry.vis,
                            span: entry.decl_span,
                        });
                        self.foreign.insert(def, entry.clone());
                        self.foreign_const_defs.insert(key, def);
                    }
                },
                // A fact-carrying type registers when its name is free:
                // the universe mints by name, so a local declaration (or
                // a universe-predeclared spelling) or another linked
                // package's type of the same name skips the registration
                // and the selection refuses naming the collision — a
                // silent skip here would mis-shape every signature the
                // local spelling answers instead. A case registers only
                // beside its enum's registration (the entries declare the
                // enum first), so an enum that refuses takes its cases'
                // selections down with it — the case's row maps back to
                // the enum's def.
                ForeignKind::Type if entry.ty.is_some() => {
                    // The reserved package's ambient-shared declaration:
                    // the bundle's core member re-declares this compile's
                    // own ambient text, so the entry and the ambient
                    // declaration are one declaration by construction.
                    // The ambient's own def answers every use — recorded
                    // as the shared identity instead of a mint, the
                    // selection binding it and no second declaration
                    // existing. A case records only beside its own
                    // enum's shared record; a name the ambient does not
                    // own keeps the mint-or-refuse paths below.
                    let shared = if entry.std {
                        match entry.ty.as_deref() {
                            Some(crate::import::TypeFact::Case(fact)) => self
                                .foreign_type_shared
                                .get(&fact.enum_name)
                                .and_then(|_| self.lookup_case(&entry.name)),
                            _ => self.lookup_type(&entry.name),
                        }
                    } else {
                        None
                    };
                    if let Some(def) = shared {
                        self.foreign_type_shared.insert(entry.name.clone(), def);
                        self.foreign_type_defs.insert(entry.name.clone(), def);
                        continue;
                    }
                    let kind = match entry.ty.as_deref() {
                        Some(
                            crate::import::TypeFact::Struct { .. }
                            | crate::import::TypeFact::Opaque,
                        ) => Some(DefKind::Struct),
                        Some(crate::import::TypeFact::Enum { .. }) => Some(DefKind::Enum),
                        Some(crate::import::TypeFact::Case(fact)) => self
                            .foreign_type_defs
                            .contains_key(&fact.enum_name)
                            .then_some(DefKind::Case),
                        Some(crate::import::TypeFact::Alias(..)) => Some(DefKind::TypeAlias),
                        Some(
                            crate::import::TypeFact::Tag
                            | crate::import::TypeFact::PayloadedTag { .. },
                        ) => Some(DefKind::Tag),
                        Some(crate::import::TypeFact::Trait(..)) => Some(DefKind::Trait),
                        None => None,
                    };
                    // A case may carry the reserved spellings `none`
                    // (and, where a producer could spell it, `type`):
                    // the mint's reserved-atom mapping owns both sides,
                    // mapping the colliding unit case onto the
                    // predeclared atom exactly like a local case's mint.
                    // Every other shape keeps the reserved-name refusal —
                    // its mint would silently skip the predeclared
                    // collision and mis-shape every use.
                    let reserved_ok =
                        matches!(entry.ty.as_deref(), Some(crate::import::TypeFact::Case(_)));
                    // A local case label blocks the registration like
                    // a local type: the case namespace sits beside the
                    // shared type namespace, so the type lookup alone
                    // would let a linked type silently shadow it.
                    let free = (reserved_ok || (entry.name != "none" && entry.name != "type"))
                        && self.lookup_type(&entry.name).is_none()
                        && self.lookup_case(&entry.name).is_none()
                        && !self.foreign_type_defs.contains_key(&entry.name);
                    if let (Some(kind), true) = (kind, free) {
                        let def = DefId::from_raw(
                            u32::try_from(self.len()).expect("definition count fits u32"),
                        );
                        self.defs.push(Def {
                            name: entry.name.clone(),
                            kind,
                            vis: entry.vis,
                            span: entry.decl_span,
                        });
                        self.foreign.insert(def, entry.clone());
                        self.foreign_type_defs.insert(entry.name.clone(), def);
                        // a trait's members join the method registry as
                        // its own foreign rows: the candidates a
                        // consuming dot-call selects over, owner-keyed
                        // by the trait def the registration just minted
                        if let Some(crate::import::TypeFact::Trait(fact)) = entry.ty.as_deref() {
                            for member in &fact.members {
                                self.register_method(
                                    &Ident {
                                        span: member.span,
                                        name: member.name.clone(),
                                    },
                                    MethodOwner::Trait(def),
                                    false,
                                    diags,
                                );
                            }
                        }
                    }
                },
                ForeignKind::Binding | ForeignKind::Type => {},
            }
        }
        // the alias serves the callables alone: a qualified member use is
        // a call site, so only function defs reach its surface
        if let Some(alias) = &imp.alias {
            self.bind_module_alias(
                file,
                alias,
                imp.span,
                ModuleSurface::Linked {
                    surface: member_surface.clone(),
                    defs: callables.clone(),
                },
                diags,
            );
        }
    }

    /// Validates one linked member's selections: each names an exported
    /// definition whose shape binds, and what passes binds
    /// into the importing file's namespace. A `pub import` row's
    /// bindings record as re-exports — the export surface's transitive
    /// closure — under the name the row bound (an alias's spelling
    /// included), the row's own span the definition site a dependent's
    /// diagnostics name.
    fn validate_member(
        &mut self,
        file: ds_diag::FileId,
        imp: &ds_parse::ImportDecl,
        member_surface: &MemberSurface,
        reexport: bool,
        diags: &mut Vec<Diagnostic>,
    ) {
        for sel in &imp.select {
            let Some(entry) = member_surface.entry(&sel.name.name) else {
                diags.push(
                    Diagnostic::error(
                        ErrorCode::ImportNameMissing,
                        format!(
                            "`{}` names no definition the imported member exports [G4]",
                            sel.name.name
                        ),
                    )
                    .with_primary(sel.span, "no such exported name"),
                );
                continue;
            };
            if !entry.vis.exported() {
                diags.push(
                    Diagnostic::error(
                        ErrorCode::ImportNotExported,
                        format!(
                            "`{}` is `pub(pkg)` or private in its package; only `pub` names \
                             export                              [G4]",
                            sel.name.name
                        ),
                    )
                    .with_primary(sel.span, "not exported to dependents")
                    .with_secondary(entry.decl_span, "declared here"),
                );
                continue;
            }
            // The bindable def this selection names, when its shape binds:
            // a function through its signature's spellability,
            // a literal const through its value fact, a flat struct
            // through its registered structural fact.
            let bindable = match entry.kind {
                ForeignKind::Fn if entry.defaulted => {
                    let what = "a function with a defaulted parameter: the default stages at the \
                                linked module's own call sites";
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ImportUnsupportedShape,
                            format!(
                                "`{}` cannot bind across packages this round: {what} [G4]",
                                sel.name.name
                            ),
                        )
                        .with_primary(sel.span, "not bindable across packages")
                        .with_secondary(entry.decl_span, "declared here"),
                    );
                    continue;
                },
                ForeignKind::Fn
                    if entry.generic && member_surface.template(&entry.name).is_none() =>
                {
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ImportUnsupportedShape,
                            format!(
                                "`{}` cannot bind across packages this round: a generic function \
                                 whose linked module carries no template row for its body [G4]",
                                sel.name.name
                            ),
                        )
                        .with_primary(sel.span, "no template row serves the body")
                        .with_secondary(entry.decl_span, "declared here"),
                    );
                    continue;
                },
                ForeignKind::Fn => {
                    if let Some((bad, kind)) = self.unspellable_type(entry, member_surface) {
                        let (code, what, label) = match kind {
                            Unspellable::Unbound => (
                                ErrorCode::ImportUnsupportedShape,
                                format!(
                                    "`{}`'s signature names `{}`, a linked type whose name this \
                                     package or another linked package already owns [G4]",
                                    sel.name.name, bad
                                ),
                                "the signature names a foreign type",
                            ),
                            Unspellable::Unknown => (
                                ErrorCode::ImportUnsupportedShape,
                                format!(
                                    "`{}`'s signature names `{}`, which this package cannot \
                                     spell; cross-package types wait on the artifact round [G4]",
                                    sel.name.name, bad
                                ),
                                "the signature names a foreign type",
                            ),
                            Unspellable::Reference => (
                                ErrorCode::ReferenceUncarriable,
                                format!(
                                    "`{}`'s signature names the checked reference `{}`; a \
                                     reference's word names one store's own arena object, so no \
                                     package link carries it [C4b]",
                                    sel.name.name, bad
                                ),
                                "a reference word cannot cross a package link",
                            ),
                        };
                        diags.push(
                            Diagnostic::error(code, what)
                                .with_primary(sel.span, label)
                                .with_secondary(entry.decl_span, "declared here"),
                        );
                        continue;
                    }
                    self.foreign_defs
                        .get(&(entry.link, entry.name.clone()))
                        .copied()
                },
                ForeignKind::Binding if entry.value.is_some() => self
                    .foreign_const_defs
                    .get(&(entry.link, entry.name.clone()))
                    .copied(),
                ForeignKind::Binding => {
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ImportUnsupportedShape,
                            format!(
                                "`{}` cannot bind across packages this round: its value is no \
                                 const fact — a `var` binding evaluates in the linked module and \
                                 no per-target value exists for it [G4]",
                                sel.name.name
                            ),
                        )
                        .with_primary(sel.span, "not bindable across packages")
                        .with_secondary(entry.decl_span, "declared here"),
                    );
                    continue;
                },
                ForeignKind::Type if entry.ty.is_some() => {
                    if let Some(&def) = self.foreign_type_defs.get(&entry.name) {
                        Some(def)
                    } else {
                        let what = if let Some(crate::import::TypeFact::Case(fact)) =
                            entry.ty.as_deref()
                            && !self.foreign_type_defs.contains_key(&fact.enum_name)
                        {
                            format!(
                                "its enum `{}` did not bind this round — the case registers only \
                                 beside its enum [G4]",
                                fact.enum_name
                            )
                        } else if self.lookup_type(&entry.name).is_some()
                            || self.lookup_case(&entry.name).is_some()
                            || (!matches!(
                                entry.ty.as_deref(),
                                Some(crate::import::TypeFact::Case(_))
                            ) && (entry.name == "none" || entry.name == "type"))
                        {
                            format!(
                                "this package already declares `{}`; the local declaration would \
                                 shadow the linked type and mis-shape every signature spelling it \
                                 [G4]",
                                entry.name
                            )
                        } else {
                            format!(
                                "another linked package already binds the type `{}` [G4]",
                                entry.name
                            )
                        };
                        diags.push(
                            Diagnostic::error(
                                ErrorCode::ImportUnsupportedShape,
                                format!(
                                    "`{}` cannot bind across packages this round: {what}",
                                    sel.name.name
                                ),
                            )
                            .with_primary(sel.span, "not bindable across packages")
                            .with_secondary(entry.decl_span, "declared here"),
                        );
                        continue;
                    }
                },
                ForeignKind::Type => {
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ImportUnsupportedShape,
                            format!(
                                "`{}` cannot bind across packages this round: a cross-package \
                                 type's layout and tag rows are the artifact round's link facts \
                                 [G4]",
                                sel.name.name
                            ),
                        )
                        .with_primary(sel.span, "not bindable across packages")
                        .with_secondary(entry.decl_span, "declared here"),
                    );
                    continue;
                },
            };
            let Some(def) = bindable else {
                continue;
            };
            let name = sel.alias.as_ref().unwrap_or(&sel.name);
            let file_imports = self.imports.entry(file).or_default();
            if let Some((_, first)) = file_imports.names.get(&name.name) {
                diags.push(
                    Diagnostic::error(
                        ErrorCode::ImportDuplicate,
                        format!(
                            "two imports bind the name `{}` into this file [G4]",
                            name.name
                        ),
                    )
                    .with_primary(name.span, "bound again here")
                    .with_secondary(*first, "first bound here"),
                );
                continue;
            }
            if let Some(&(_, first)) = file_imports.modules.get(&name.name) {
                diags.push(
                    Diagnostic::error(
                        ErrorCode::ImportDuplicate,
                        format!(
                            "two imports bind the name `{}` into this file [G4]",
                            name.name
                        ),
                    )
                    .with_primary(name.span, "bound again here")
                    .with_secondary(first, "the module alias bound it here"),
                );
                continue;
            }
            file_imports
                .names
                .insert(name.name.clone(), (def, imp.span));
            if reexport {
                self.reexports.push((def, name.name.clone(), imp.span));
            }
        }
    }

    /// The first type-name head a linked function's written signature
    /// spells that this compile cannot spell as the linked package
    /// means it: a head naming a type the member itself exports must
    /// have registered (a fact-carrying type that bound), anything else
    /// must live in this package's own type namespace — the ambient's
    /// atoms included. A registered foreign type spells in every
    /// position, unions included: the shared tag mapping seeds this
    /// compile's tag table with the linked module's own rows at
    /// lowering, so a union's tag word carries ids both modules agree
    /// on.
    fn unspellable_type(
        &self,
        entry: &ForeignEntry,
        surface: &MemberSurface,
    ) -> Option<(String, Unspellable)> {
        let sig = entry.sig.as_ref()?;
        // A generic signature's own type parameters spell in the fn's
        // scope alone: the declaration's written `[t]` names them, the
        // call sites' structural matching solves them, and a template
        // row's replay lowers the body over their substitution — none
        // of which the package's own namespace answers.
        let own: Vec<&str> = sig
            .generics
            .iter()
            .map(|param| param.name.as_str())
            .collect();
        for param in &sig.params {
            if let Some(ty) = &param.ty
                && let Some(found) = self.type_refusal(ty, false, surface, &own)
            {
                return Some(found);
            }
        }
        if let Some(ret) = &sig.ret {
            return self.type_refusal(ret, false, surface, &own);
        }
        None
    }

    /// One written signature type's first refusal, walking the tree: a
    /// union or optional node marks everything under it union-carried,
    /// where the @std equivalence arm stays refused.
    fn type_refusal(
        &self,
        ty: &Type,
        in_union: bool,
        surface: &MemberSurface,
        own_generics: &[&str],
    ) -> Option<(String, Unspellable)> {
        match ty {
            Type::Path { path, args, .. } => {
                if let [only] = path.segments.as_slice() {
                    let head = &only.name;
                    // the checked reference spells in every local
                    // position but names one store's own arena object:
                    // the link translates no word for it
                    if is_reference_word(head) {
                        return Some((head.clone(), Unspellable::Reference));
                    }
                    // the signature's own generic parameter: the fn's
                    // scope names it, no package namespace answers
                    if own_generics.contains(&head.as_str()) {
                        return None;
                    }
                    let refusal = if let Some(entry) = surface.entry(head) {
                        // The linked package's own type spells when its
                        // fact registered; a local declaration of the same
                        // name would otherwise answer the spelling with
                        // the wrong shape. Unions spell too — the tag
                        // mapping owns the crossing words.
                        let registered = entry.kind != ForeignKind::Type
                            || self.foreign_type_defs.contains_key(head);
                        // The @std equivalence: the reserved package's
                        // first member is the ambient core itself (a
                        // declaring compile registers that same core as
                        // its ambient, the migrated members riding beside
                        // the core inside the package), so a word-shaped
                        // atom head the consuming ambient also declares is
                        // the same declaration — the spelling resolves
                        // through the consumer's own atom, the same
                        // base-aware lookup the registered foreign types
                        // read. Union positions keep the tag-seam refusal
                        // (the two modules' private tag tables), and every
                        // tag- or struct-bearing head keeps its Unbound
                        // refusal.
                        let std_equivalent = entry.std
                            && !in_union
                            && args.is_empty()
                            && self.word_shaped_ambient_atom(head);
                        (!registered && !std_equivalent).then_some(Unspellable::Unbound)
                    } else {
                        (head != "none" && self.lookup_type(head).is_none())
                            .then_some(Unspellable::Unknown)
                    };
                    if let Some(kind) = refusal {
                        return Some((head.clone(), kind));
                    }
                }
                args.iter()
                    .find_map(|arg| self.type_refusal(arg, false, surface, own_generics))
            },
            // the optional marker adds `none` to the union, so everything
            // under it rides a tag word
            Type::Optional { inner, .. } => self.type_refusal(inner, true, surface, own_generics),
            Type::Union { left, right, .. }
            | Type::Intersect { left, right, .. }
            | Type::Difference { left, right, .. } => self
                .type_refusal(left, true, surface, own_generics)
                .or_else(|| self.type_refusal(right, true, surface, own_generics)),
            Type::Paren { inner, .. } | Type::Negation { inner, .. } | Type::Ptr { inner, .. } => {
                self.type_refusal(inner, in_union, surface, own_generics)
            },
            Type::Tuple { items, .. } => items
                .iter()
                .find_map(|item| self.type_refusal(item, in_union, surface, own_generics)),
            Type::Fn { params, ret, .. } => params
                .iter()
                .filter_map(|param| param.ty.as_ref())
                .find_map(|ty| self.type_refusal(ty, in_union, surface, own_generics))
                .or_else(|| {
                    ret.as_ref()
                        .and_then(|ty| self.type_refusal(ty, in_union, surface, own_generics))
                }),
            Type::Unit(_) | Type::TypeKw(_) | Type::Foreign { .. } => None,
        }
    }

    /// Whether `name` is one of the ambient's word-shaped atoms — the
    /// scalar words plus the two Ref-word collections whose values cross
    /// modules as plain words with no tag id inside. The closed set the
    /// @std spelling equivalence trusts: a value of these types built in
    /// either module reads identically in the other, where a tag-bearing
    /// or struct value keeps its cross-package refusals. The lookup is
    /// the package's own base-aware one, so a parked serve's atoms and a
    /// fresh walk's answer alike.
    fn word_shaped_ambient_atom(&self, name: &str) -> bool {
        matches!(
            name,
            "int" | "float" | "bool" | "string" | "char" | "byte" | "u32" | "bytes"
        ) && self.lookup_type(name).is_some()
    }

    /// Binds one import's module alias, refusing a second binding of
    /// the same name into the file.
    fn bind_module_alias(
        &mut self,
        file: ds_diag::FileId,
        alias: &Ident,
        import_span: Span,
        surface: ModuleSurface,
        diags: &mut Vec<Diagnostic>,
    ) {
        let file_imports = self.imports.entry(file).or_default();
        if let Some((_, first)) = file_imports.names.get(&alias.name) {
            diags.push(
                Diagnostic::error(
                    ErrorCode::ImportDuplicate,
                    format!(
                        "two imports bind the name `{}` into this file [G4]",
                        alias.name
                    ),
                )
                .with_primary(alias.span, "bound again here")
                .with_secondary(*first, "first bound here"),
            );
            return;
        }
        // The duplicate check runs before the id exists: an insert that
        // overwrites first would leave the new id dangling over a
        // module_refs slot the early return never pushes.
        if file_imports.modules.contains_key(&alias.name) {
            diags.push(
                Diagnostic::error(
                    ErrorCode::ImportDuplicate,
                    format!(
                        "two imports bind the module alias `{}` into this file [G4]",
                        alias.name
                    ),
                )
                .with_primary(alias.span, "bound again here")
                .with_secondary(import_span, "the import bound it here"),
            );
            return;
        }
        let id = ModuleId::from_raw(
            u32::try_from(self.module_refs.len()).expect("module count fits u32"),
        );
        file_imports
            .modules
            .insert(alias.name.clone(), (id, import_span));
        self.module_refs.push(ModuleRef {
            alias: alias.name.clone(),
            surface,
        });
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
                let kind = if local.mutable { DefKind::Var } else { DefKind::Const };
                self.collect_pattern_defs(&local.pat, kind, vis, diags);
            },
            ItemKind::Fn(f) | ItemKind::ExternFn(f) => {
                self.declare(&f.name, DefKind::Fn, vis, diags);
            },
            ItemKind::Struct(s) => {
                self.declare(&s.name, DefKind::Struct, vis, diags);
            },
            ItemKind::Enum(e) => {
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
                    self.declare(&case.name, DefKind::Case, vis, diags);
                }
            },
            ItemKind::Tag(t) => {
                self.declare(&t.name, DefKind::Tag, vis, diags);
            },
            ItemKind::TypeAlias(a) => {
                self.declare(&a.name, DefKind::TypeAlias, vis, diags);
            },
            ItemKind::Trait(t) => {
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

    /// Top-level binding patterns declare one def per bound name, through
    /// the shared binder walker so pun fields and case sub-patterns
    /// declare like any other binder shape.
    fn collect_pattern_defs(
        &mut self,
        pat: &Pattern,
        kind: DefKind,
        vis: Vis,
        diags: &mut Vec<Diagnostic>,
    ) {
        for (span, name) in crate::pattern::pattern_binders(pat) {
            self.declare_name(name, span, kind, vis, diags);
        }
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
