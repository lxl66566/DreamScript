//! The link pass over the surface graph: what a linked import binds into
//! the importing file's namespace and what its selections refuse.
//!
//! Two passes over the import declarations the graph serves, after every
//! file collected and before any use resolves: registration makes a linked
//! member's exported definitions package defs first, so no selection's
//! validation depends on import order inside the file, then each selection
//! validates against its member's surface (a missing name, a non-`pub`
//! tier, or a shape the pass cannot bind refusing at the import). What
//! passes binds into the importing file's namespace, and an `as` alias
//! binds a module reference the file's qualified calls resolve through.
//! The package tables themselves live in the parent module.

use super::*;

impl Package {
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
        // the inherent-impl facts collect across the whole pass: the
        // admission runs once, after every registration the pass made,
        // in the layer order the gate owns
        let mut inherent_facts: Vec<&crate::import::InherentFact> = Vec::new();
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
                                    format!("`{member}` names no member of the linked package"),
                                )
                                .with_primary(imp.path.span, "no such member"),
                            );
                            self.poison_row(imp.span);
                            poison_row_names(self, ast.file, imp);
                        },
                        ImportSurface::NoSuchModule { module } => {
                            diags.push(crate::import::std_module_refusal(imp.path.span, module));
                            self.poison_row(imp.span);
                            poison_row_names(self, ast.file, imp);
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
                            // the shared tag mapping's rows collect
                            // here, each beside the import declaration
                            // whose member served it (a refusing row
                            // answers at its own import): the lowering
                            // seeds its table with them, so duplicate
                            // rows (two imports of one package) ride
                            // twice and the seed stays idempotent
                            self.linked_tags.extend(
                                member_surface
                                    .tags
                                    .iter()
                                    .map(|row| (row.clone(), imp.span)),
                            );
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
                                    imp.span,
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
                            // the inherent-impl facts collect across
                            // every linked import: the identity dedup
                            // and the registration run once, in the
                            // admission pass below, so an earlier
                            // import's third-party row never registers
                            // ahead of a later import's origin row
                            for fact in &member_surface.inherent {
                                if !inherent_facts.contains(&fact) {
                                    inherent_facts.push(fact);
                                }
                            }
                        },
                    }
                }
            }
        }
        // The collected inherent facts admit in the layer order the
        // gate owns: the owner's origin rows and the ambient-shared
        // records first, the third-party rows after — a loser never
        // registers, so nothing unwinds. The root's own registrations
        // beat every linked row here (the add-file walk registers root
        // methods before the link pass), and the method ids name the
        // rows the declaration pass installs.
        for fact in &inherent_facts {
            if let Some(layer @ (InherentLayer::Origin | InherentLayer::Shared)) =
                self.inherent_layer(fact)
            {
                self.admit_inherent_fact(fact, layer, &mut diags);
            }
        }
        for fact in &inherent_facts {
            if let Some(layer @ InherentLayer::ThirdParty { .. }) = self.inherent_layer(fact) {
                self.admit_inherent_fact(fact, layer, &mut diags);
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
                                    "a `pub import` with no selection list re-exports nothing"
                                        .to_owned(),
                                )
                                .with_primary(imp.span, "the import binds no name to re-export"),
                            );
                        }
                    }
                }
            }
        }
        // The merged-ambient rows' own refusal poison runs last: the
        // link pass's served and wholesale-refused rows are final by
        // now, so an unserved `@std` row's unbindable selections poison
        // ahead of any use resolving.
        self.poison_merged_refusals(asts);
        diags
    }

    /// The merged-ambient rows' refusal poison: an `@std` path no linked
    /// surface serves validates its selections against the compile
    /// unit's merged namespace at the resolving pass, and a selection
    /// the namespace does not serve (or does not export) refuses at the
    /// row while every use of the bound name would echo the miss — the
    /// names poison ahead of the walk, the per-use echoes silenced
    /// behind the row's own diagnostic.
    pub(crate) fn poison_merged_refusals(&mut self, asts: &[&Ast]) {
        for ast in asts {
            for block in &ast.blocks {
                for item in &block.items {
                    let ItemKind::Import(imp) = &item.kind else {
                        continue;
                    };
                    if !ds_parse::import_cond(imp).held() {
                        continue;
                    }
                    if !imp.path.at_sign
                        || imp.path.segments.first().is_none_or(|s| s.name != "std")
                    {
                        continue;
                    }
                    let file_imports = self.imports.get(&ast.file);
                    if file_imports.is_some_and(|imports| imports.linked.contains(&imp.span))
                        || self.row_refused(imp.span)
                    {
                        continue;
                    }
                    let alias_bound = file_imports.is_some_and(|imports| {
                        imports.modules.values().any(|&(_, span)| span == imp.span)
                    });
                    if let Some(alias) = &imp.alias
                        && !alias_bound
                    {
                        // the row's own shape refusal names the alias
                        self.poison_name(ast.file, &alias.name);
                    }
                    for sel in &imp.select {
                        let bound = sel.alias.as_ref().unwrap_or(&sel.name);
                        let served = match self.lookup(&sel.name.name) {
                            Some(def) => self.def(def).vis.exported(),
                            None => false,
                        };
                        if !served {
                            self.poison_name(ast.file, &bound.name);
                        }
                    }
                }
            }
        }
    }

    /// The package-identity layer one collected inherent fact arrives
    /// in at this compile: the owner's origin row when the owner's
    /// foreign entry names the fact's own link, a third-party row
    /// (carrying the owner's origin link the layering reads) when the
    /// entry names another package, and the ambient-shared layer when
    /// the owner is this compile's own ambient declaration. `None`
    /// when the owner's name binds nowhere — the row never admits.
    fn inherent_layer(&self, fact: &crate::import::InherentFact) -> Option<InherentLayer> {
        let (def, shared) = self.inherent_owner(&fact.target)?;
        match self.foreign().get(&def) {
            Some(entry) if entry.link == fact.link => Some(InherentLayer::Origin),
            Some(entry) => Some(InherentLayer::ThirdParty {
                owner_link: entry.link,
            }),
            None if shared => Some(InherentLayer::Shared),
            None => None,
        }
    }

    /// The def one collected inherent row's owner names at this compile,
    /// and whether that name is an ambient-shared declaration rather
    /// than an import-bound one: the linked record the register pass
    /// minted (beside the reserved package's shared row), or — for a
    /// head no import registers — the compile's own leading member's
    /// declaration, the ambient source every compile composes under the
    /// same name. `None` when the name binds nowhere, or names a
    /// declaration of this compile's own later files: a local type of
    /// that name is not the owner such a row crossed over.
    fn inherent_owner(&self, target: &str) -> Option<(DefId, bool)> {
        if let Some(&def) = self.foreign_type_defs.get(target) {
            return Some((def, self.foreign_type_shared.get(target) == Some(&def)));
        }
        let leading = self.files().next()?;
        self.lookup_type(target)
            .filter(|&def| self.def(def).span.file == leading)
            .map(|def| (def, true))
    }

    /// Admits one collected inherent fact over its owner: an
    /// identity-equal linked claim adopts the id its own row
    /// registered (a served prefix's replay, whose fact tables the
    /// prefix carries no copy of, included — the warm link lands
    /// exactly the rows the cold one did), the compile's own ambient
    /// band keeps its duplicate's local body silently, the root's own
    /// impl member owns every member it spells with the shadowing
    /// warning on the linked loser, the owner's origin row takes each
    /// member over a third-party row with the same warning naming the
    /// loser's `name@version` and the action, and two third-party rows
    /// of one member refuse naming both — a different package's row
    /// never merges into a registered method, and no loser ever
    /// registers.
    fn admit_inherent_fact(
        &mut self,
        fact: &crate::import::InherentFact,
        layer: InherentLayer,
        diags: &mut Vec<Diagnostic>,
    ) {
        if self.linked_inherent.iter().any(|(row, _)| row == fact) {
            return;
        }
        let Some((def, _)) = self.inherent_owner(&fact.target) else {
            return;
        };
        let owner = MethodOwner::Inherent(fact.target.clone());
        let owner_file = self.def(def).span.file;
        let mut methods = Vec::with_capacity(fact.members.len());
        for member in &fact.members {
            let claimed = self
                .method_candidates(&member.name)
                .find(|&id| self.method(id).owner == owner);
            let admitted = match claimed {
                Some(first) if self.method(first).linked => {
                    // the registering row decides the layer: this
                    // fact's own identity adopts its id, a foreign
                    // row's never merges
                    match self
                        .linked_inherent
                        .iter()
                        .find(|(_, rows)| rows.contains(&Some(first)))
                    {
                        None => Some(first),
                        Some((row, _)) if row.link == fact.link => Some(first),
                        Some((row, _)) => match layer {
                            // the owner's origin row takes the name
                            // from the third party's
                            InherentLayer::ThirdParty { owner_link } if row.link == owner_link => {
                                diags.push(
                                    Diagnostic::warning(
                                        ErrorCode::LinkShadowedInherentMember,
                                        format!(
                                            "{}'s impl member `{}` of `{}` is shadowed: {}'s impl \
                                             takes the name; drop {}'s impl to adopt it, or keep \
                                             the current selection",
                                            fact.pkg, member.name, fact.target, row.pkg, fact.pkg,
                                        ),
                                    )
                                    .with_secondary(
                                        self.method(first).span,
                                        "the winning origin member",
                                    )
                                    .with_primary(member.span, "the shadowed linked member"),
                                );
                                None
                            },
                            // two third parties, one member name: no
                            // package-identity layer separates them
                            _ => {
                                diags.push(
                                    Diagnostic::error(
                                        ErrorCode::LinkLayerConflict,
                                        format!(
                                            "{} and {} both declare impl member `{}` of `{}` in \
                                             the same layer: no package-identity layer separates \
                                             them, so the link takes neither and refuses naming \
                                             both packages",
                                            row.pkg, fact.pkg, member.name, fact.target,
                                        ),
                                    )
                                    .with_primary(member.span, "the refused impl"),
                                );
                                None
                            },
                        },
                    }
                },
                // An ambient-shared owner's row carries the same text
                // the compile's ambient band declares, so a local
                // registration beside the owner's own declaration is
                // that duplicate, never a shadow.
                Some(first)
                    if layer == InherentLayer::Shared
                        && self.method(first).span.file == owner_file =>
                {
                    None
                },
                Some(first) => {
                    // the root's own impl member owns the name: the
                    // linked member loses the root-over-deps layering,
                    // and the call sites keep the root's body
                    diags.push(
                        Diagnostic::warning(
                            ErrorCode::LinkShadowedInherentMember,
                            format!(
                                "the root package's impl member `{}` of `{}` shadows {}'s linked \
                                 member; drop the local impl to adopt it, or keep the current \
                                 selection",
                                member.name, fact.target, fact.pkg,
                            ),
                        )
                        .with_primary(self.method(first).span, "the winning local member")
                        .with_secondary(member.span, "the shadowed linked member"),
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
                    diags,
                )),
            };
            methods.push(admitted);
        }
        self.linked_inherent.push((fact.clone(), methods));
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
            // The name the selection would bind (an alias's spelling
            // included): every refusal below poisons it, the per-use
            // echoes silenced behind the row's own diagnostic.
            let bound = sel.alias.as_ref().unwrap_or(&sel.name);
            let Some(entry) = member_surface.entry(&sel.name.name) else {
                self.poison_name(file, &bound.name);
                diags.push(
                    Diagnostic::error(
                        ErrorCode::ImportNameMissing,
                        format!(
                            "`{}` names no definition the imported member exports",
                            sel.name.name
                        ),
                    )
                    .with_primary(sel.span, "no such exported name"),
                );
                continue;
            };
            if !entry.vis.exported() {
                self.poison_name(file, &bound.name);
                diags.push(
                    Diagnostic::error(
                        ErrorCode::ImportNotExported,
                        format!(
                            "`{}` is `pub(pkg)` or private in its package; only `pub` names export",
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
                    self.poison_name(file, &bound.name);
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ImportUnsupportedShape,
                            format!("`{}` cannot bind across packages: {what}", sel.name.name),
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
                                "`{}` cannot bind across packages: a generic function whose \
                                 linked module carries no template row for its body",
                                sel.name.name
                            ),
                        )
                        .with_primary(sel.span, "no template row serves the body")
                        .with_secondary(entry.decl_span, "declared here"),
                    );
                    self.poison_name(file, &bound.name);
                    continue;
                },
                ForeignKind::Fn => {
                    if let Some((bad, kind)) = self.unspellable_type(entry, member_surface) {
                        let (code, what, label) = match kind {
                            Unspellable::Unbound => (
                                ErrorCode::ImportUnsupportedShape,
                                format!(
                                    "`{}`'s signature names `{}`, a linked type whose name this \
                                     package or another linked package already owns",
                                    sel.name.name, bad
                                ),
                                "the signature names a foreign type",
                            ),
                            Unspellable::Unknown => (
                                ErrorCode::ImportUnsupportedShape,
                                format!(
                                    "`{}`'s signature names `{}`, which this package cannot \
                                     spell; cross-package types wait on the artifact round",
                                    sel.name.name, bad
                                ),
                                "the signature names a foreign type",
                            ),
                            Unspellable::Reference => (
                                ErrorCode::ReferenceUncarriable,
                                format!(
                                    "`{}`'s signature names the checked reference `{}`; a \
                                     reference's word names one store's own arena object, so no \
                                     package link carries it",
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
                        self.poison_name(file, &bound.name);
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
                                "`{}` cannot bind across packages: its value is no const fact — a \
                                 `var` binding evaluates in the linked module and no per-target \
                                 value exists for it",
                                sel.name.name
                            ),
                        )
                        .with_primary(sel.span, "not bindable across packages")
                        .with_secondary(entry.decl_span, "declared here"),
                    );
                    self.poison_name(file, &bound.name);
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
                                "its enum `{}` did not bind — the case registers only beside its \
                                 enum",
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
                                 shadow the linked type and mis-shape every signature spelling it ",
                                entry.name
                            )
                        } else {
                            format!(
                                "another linked package already binds the type `{}`",
                                entry.name
                            )
                        };
                        diags.push(
                            Diagnostic::error(
                                ErrorCode::ImportUnsupportedShape,
                                format!("`{}` cannot bind across packages: {what}", sel.name.name),
                            )
                            .with_primary(sel.span, "not bindable across packages")
                            .with_secondary(entry.decl_span, "declared here"),
                        );
                        self.poison_name(file, &bound.name);
                        continue;
                    }
                },
                ForeignKind::Type => {
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ImportUnsupportedShape,
                            format!(
                                "`{}` cannot bind across packages: a cross-package type's layout \
                                 and tag rows are the artifact round's link facts",
                                sel.name.name
                            ),
                        )
                        .with_primary(sel.span, "not bindable across packages")
                        .with_secondary(entry.decl_span, "declared here"),
                    );
                    self.poison_name(file, &bound.name);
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
                        format!("two imports bind the name `{}` into this file", name.name),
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
                        format!("two imports bind the name `{}` into this file", name.name),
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
                    format!("two imports bind the name `{}` into this file", alias.name),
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
                        "two imports bind the module alias `{}` into this file",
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
}

/// Poisons every name one wholesale-refused import row would have
/// bound: the selections' spellings (an alias's spelling included) and
/// the row's alias — the names a use site would resolve through the
/// refused row.
fn poison_row_names(package: &mut Package, file: ds_diag::FileId, imp: &ds_parse::ImportDecl) {
    for sel in &imp.select {
        let bound = sel.alias.as_ref().unwrap_or(&sel.name);
        package.poison_name(file, &bound.name);
    }
    if let Some(alias) = &imp.alias {
        package.poison_name(file, &alias.name);
    }
}

/// The package-identity layer one linked inherent fact arrives in at
/// the consuming compile: the owner's origin row (the fact's link is
/// the owner entry's own), the ambient-shared record (the owner is the
/// compile's own ambient declaration, no entry existing to compare
/// against), or a third-party row carrying the owner's origin link the
/// layering reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InherentLayer {
    Origin,
    Shared,
    ThirdParty { owner_link: u32 },
}
