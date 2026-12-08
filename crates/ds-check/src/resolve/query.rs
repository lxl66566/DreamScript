//! The read-only surface of the package tables: the lookups, iterators, and
//! linked-member facts every later pass reads them through.

use super::*;

impl Package {
    /// Callable-ish names for the dot-call suggestions: value-namespace
    /// declarations plus registered method names. The resolver and the
    /// checker's field-tier miss read one list, so a refused dot names
    /// the same nearest candidate both passes would.
    #[must_use]
    pub fn callable_candidates(&self) -> Vec<String> {
        let mut names: Vec<String> = self.value_names.keys().cloned().collect();
        names.extend(self.method_index.keys().cloned());
        if let Some(base) = self.base.as_deref() {
            names.extend(base.value_names.keys().cloned());
            names.extend(base.method_index.keys().cloned());
        }
        names
    }

    /// The linked modules' tag-table rows the link pass collected (the
    /// shared tag mapping), each beside the import declaration whose
    /// member served it: the lowering seeds its own table with them
    /// before any body mints, so a union-typed word crossing a module
    /// boundary carries ids both modules agree on. Each row carries the
    /// producing declaration's name beside the label.
    #[must_use]
    pub fn linked_tag_rows(&self) -> &[(ds_mod::MemberTag, Span)] {
        &self.linked_tags
    }

    /// The linked members' trait-impl facts, deduplicated per linked
    /// impl: the declaration pass declares each row's instance and the
    /// lowering reads the member links a solved dispatch addresses.
    #[must_use]
    pub fn linked_impl_facts(&self) -> &[crate::import::ImplFact] {
        &self.linked_impls
    }

    /// The linked members' inherent-impl facts with the method ids the
    /// link pass registered, deduplicated per linked impl: the
    /// declaration pass installs each member's sig and member link
    /// over its recorded id, skipping a member a root registration owns.
    #[must_use]
    pub fn linked_inherent_facts(&self) -> &[(crate::import::InherentFact, Vec<Option<MethodId>>)] {
        &self.linked_inherent
    }

    /// The alias spelling one module reference bound.
    #[must_use]
    pub fn module_alias(&self, id: ModuleId) -> &str {
        &self.module_ref(id).alias
    }

    /// The module id one alias spelling bound in this compile, if any.
    #[must_use]
    pub fn module_by_alias(&self, alias: &str) -> Option<ModuleId> {
        self.module_refs
            .iter()
            .position(|reference| reference.alias == alias)
            .map(|at| ModuleId::from_raw(u32::try_from(at).expect("module count fits u32")))
    }

    /// The linked members' generic bodies' template rows, keyed by the
    /// foreign def each selection registered: the lowering seeds its
    /// replay from these, decoding each tree and records bundle under
    /// the def the consumer's own namespace minted.
    #[must_use]
    pub fn linked_templates(&self) -> &[LinkedTemplates] {
        &self.linked_templates
    }

    /// One linked type name's def: the link table's row, which the
    /// local `type_names` walk never holds — a name resolves through
    /// both before a local declaration's own row wins. A reserved
    /// package's ambient-shared record answers the ambient's own def.
    #[must_use]
    pub fn foreign_type_def(&self, name: &str) -> Option<DefId> {
        self.foreign_type_defs.get(name).copied()
    }

    /// The ambient-shared record one name carries: a reserved `@std`
    /// entry the registration gate proved to be this compile's own
    /// ambient declaration, keyed to the ambient's def. `None` for a
    /// minted foreign def — the shared identity the tag seed validates
    /// against, never a second declaration.
    #[must_use]
    pub fn shared_foreign_type_def(&self, name: &str) -> Option<DefId> {
        self.foreign_type_shared.get(name).copied()
    }

    /// Every link-bound type def the compile registered, in no set
    /// order: the impl-fact walk's foreign-head vocabulary, the crossed
    /// fact on each registration the structural proof.
    pub fn foreign_type_defs(&self) -> impl Iterator<Item = DefId> + '_ {
        self.foreign_type_defs.values().copied()
    }

    /// The ambient's own def one shared name answers at this compile:
    /// the leading ambient files' declaration of the name, the type
    /// namespace first and the case namespace beside it — the text
    /// every compile composes identically, so the name keys the same
    /// declaration a producer's ambient-shared word carries. `None`
    /// when the ambient owns no such name or the def names a later
    /// file's own declaration, which is never the ambient's identity.
    #[must_use]
    pub fn ambient_type_def(&self, name: &str) -> Option<DefId> {
        let leading = self.files().next()?;
        let def = self.lookup_type(name).or_else(|| self.lookup_case(name))?;
        (self.def(def).span.file == leading).then_some(def)
    }

    /// The import-bound functions, keyed by their def.
    #[must_use]
    pub fn foreign(&self) -> &FxHashMap<DefId, ForeignEntry> {
        &self.foreign
    }

    /// The selections a `pub import` row bound (a re-export): the
    /// def, the bound name it exports under, and the row's span — in
    /// binding order, a def bound by two pub rows riding twice.
    #[must_use]
    pub fn reexports(&self) -> &[(DefId, String, Span)] {
        &self.reexports
    }

    /// Every import-bound selection, in a deterministic order: the
    /// bound def and its import row's span, one row per file in file
    /// order and span-sorted inside a file — the site an unbindable
    /// selection's refusal names. A `pub import` row's bindings ride
    /// here like a private row's.
    #[must_use]
    pub fn import_selections(&self) -> Vec<(DefId, Span)> {
        let mut out = Vec::new();
        for file in self.files() {
            let Some(imports) = self.imports.get(&file) else {
                continue;
            };
            let mut rows: Vec<(DefId, Span)> = imports.names.values().copied().collect();
            rows.sort_by_key(|(_, span)| (span.start, span.end));
            out.extend(rows);
        }
        out
    }

    /// The module reference an id names.
    #[must_use]
    pub fn module_ref(&self, id: ModuleId) -> &ModuleRef {
        &self.module_refs[id.index() as usize]
    }

    /// The base tier's definition count: the boundary of the served
    /// prefix's leading run of the def id space (a compile's own files
    /// continue past it).
    #[must_use]
    pub fn base_def_count(&self) -> usize {
        self.base.as_ref().map_or(0, |base| base.defs.len())
    }

    /// The declaration of a definition: the base answers a served prefix
    /// id, the growth tier a compiled file's own.
    #[must_use]
    pub fn def(&self, id: DefId) -> &Def {
        let slot = id.index() as usize;
        match self.base.as_deref() {
            Some(base) if slot < base.defs.len() => &base.defs[slot],
            Some(base) => &self.defs[slot - base.defs.len()],
            None => &self.defs[slot],
        }
    }

    /// Whether `file`'s reads resolve through `def`: a private def
    /// serves its defining file alone. Readers that answer through the
    /// shared namespace call this at the read, so a foreign private
    /// name never claims the reading — an arm label keeps its binder
    /// reading instead of overriding through a head it cannot reach.
    #[must_use]
    pub fn vis_serves(&self, def: DefId, file: Option<ds_diag::FileId>) -> bool {
        let decl = self.def(def);
        decl.vis != Vis::Private || Some(decl.span.file) == file
    }

    /// Every declaration, in collection order: the base tier's run first,
    /// the growth tier's after it.
    pub fn defs(&self) -> impl Iterator<Item = &Def> + '_ {
        self.base
            .as_ref()
            .into_iter()
            .flat_map(|base| base.defs.iter())
            .chain(self.defs.iter())
    }

    /// The declaration of a registered method: the base answers a served
    /// prefix id, the growth tier a compiled file's own.
    #[must_use]
    pub fn method(&self, id: MethodId) -> &MethodDecl {
        let slot = id.index() as usize;
        match self.base.as_deref() {
            Some(base) if slot < base.methods.len() => &base.methods[slot],
            Some(base) => &self.methods[slot - base.methods.len()],
            None => &self.methods[slot],
        }
    }

    /// The registered methods, in registration order: the base tier's run
    /// first, the growth tier's after it.
    pub fn methods(&self) -> impl Iterator<Item = &MethodDecl> + '_ {
        self.base
            .as_ref()
            .into_iter()
            .flat_map(|base| base.methods.iter())
            .chain(self.methods.iter())
    }

    /// The definition of a type-namespace name, if any: the growth
    /// tier answers first, the shared base below.
    #[must_use]
    pub fn lookup_type(&self, name: &str) -> Option<DefId> {
        self.type_names.get(name).copied().or_else(|| {
            self.base
                .as_deref()
                .and_then(|base| base.type_names.get(name).copied())
        })
    }

    /// The type declaration a name carries for ONE FILE's uses:
    /// the file's own shadowing tag declaration beats the first
    /// declaration per label, whose entry owns the shared namespace.
    #[must_use]
    pub fn lookup_type_in(&self, file: ds_diag::FileId, name: &str) -> Option<DefId> {
        if let Some(shadow) = self.file_tags.get(&file).and_then(|tags| tags.get(name)) {
            return Some(*shadow);
        }
        self.lookup_type(name)
    }

    /// The definition of a value-namespace name, if any: the growth
    /// tier answers first, the shared base below.
    #[must_use]
    pub fn lookup_value(&self, name: &str) -> Option<DefId> {
        self.value_names.get(name).copied().or_else(|| {
            self.base
                .as_deref()
                .and_then(|base| base.value_names.get(name).copied())
        })
    }

    /// The definition of a case-namespace name, if any: the growth
    /// tier answers first, the shared base below. Cases live outside
    /// the shared type namespace; only this lookup (and the file-scoped
    /// one below) answers them.
    #[must_use]
    pub fn lookup_case(&self, name: &str) -> Option<DefId> {
        self.case_names.get(name).copied().or_else(|| {
            self.base
                .as_deref()
                .and_then(|base| base.case_names.get(name).copied())
        })
    }

    /// The case declaration a name carries for ONE FILE's uses: the
    /// file's own tag-family shadow beats the first declaration per
    /// label, mirroring [`Self::lookup_type_in`].
    #[must_use]
    pub fn lookup_case_in(&self, file: ds_diag::FileId, name: &str) -> Option<DefId> {
        if let Some(shadow) = self.file_tags.get(&file).and_then(|tags| tags.get(name)) {
            return Some(*shadow);
        }
        self.lookup_case(name)
    }

    /// Whether any namespace declares the name — the sentinel checks
    /// (`none`, `self`) that must not shadow universe spellings.
    #[must_use]
    pub fn declares(&self, name: &str) -> bool {
        self.lookup_type(name).is_some()
            || self.lookup_value(name).is_some()
            || self.lookup_case(name).is_some()
    }

    /// Whether the name is declared for ONE FILE's readings: some
    /// namespace's holding serves the file ([`Self::vis_serves`]). The
    /// reserved-atom sentinel reads (`none`) answer through this
    /// instead of [`Self::declares`], so a private claim stays its
    /// defining file's vocabulary — a foreign file's private `none`
    /// never flips the reading file's universe spelling.
    #[must_use]
    pub fn declares_serving(&self, file: Option<ds_diag::FileId>, name: &str) -> bool {
        [
            self.lookup_type(name),
            self.lookup_value(name),
            self.lookup_case(name),
        ]
        .into_iter()
        .flatten()
        .any(|def| self.vis_serves(def, file))
    }

    /// The namespace-agnostic lookup: the type declaration when the name
    /// has one, else the value declaration. For consumers that cannot say
    /// which namespace they mean (a name's atom, a legacy plan); call
    /// sites that know their position use [`Self::lookup_type`] or
    /// [`Self::lookup_value`].
    #[must_use]
    pub fn lookup(&self, name: &str) -> Option<DefId> {
        self.lookup_type(name).or_else(|| self.lookup_value(name))
    }

    /// The ids of the files collected so far, in addition order: the base
    /// tier's run first, the growth tier's after it.
    pub fn files(&self) -> impl Iterator<Item = ds_diag::FileId> + '_ {
        self.base
            .as_ref()
            .into_iter()
            .flat_map(|base| base.files.iter().copied())
            .chain(self.files.iter().copied())
    }

    /// The position of one file in the addition order (the resolutions'
    /// tree alignment).
    #[must_use]
    pub fn file_position(&self, file: ds_diag::FileId) -> Option<usize> {
        self.files().position(|candidate| candidate == file)
    }

    /// The registered candidates for a method name, in declaration order:
    /// the base tier's run first, the growth tier's after it (a growth
    /// entry for a name the base carries is seeded with the base's
    /// candidates, so its list alone is the complete one).
    pub fn method_candidates<'a>(&'a self, name: &str) -> impl Iterator<Item = MethodId> + 'a {
        let growth = self.method_index.get(name).map_or(&[][..], Vec::as_slice);
        let base = if self.method_index.contains_key(name) {
            &[][..]
        } else {
            self.base
                .as_deref()
                .and_then(|base| base.method_index.get(name))
                .map_or(&[][..], Vec::as_slice)
        };
        base.iter().chain(growth).copied()
    }

    /// Number of package-level definitions across both tiers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.defs.len() + self.base.as_ref().map_or(0, |base| base.defs.len())
    }

    /// Whether the package has no definitions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
