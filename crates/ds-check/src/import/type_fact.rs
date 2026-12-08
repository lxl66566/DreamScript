//! The type link fact and the type-namespace export walk: the
//! structural vocabulary a linked data type crosses the seam with — a
//! struct's or payloaded tag's field signature, an enum's tag rows, a
//! tag's atom, an alias's resolved word, a bodiless struct's opaque
//! identity, and a plain trait's member rows — and the co-derivation
//! fixpoint that derives every declaration's fact over the eligible
//! set.

use super::*;

/// The per-target link fact a linked data type carries: its structural
/// word layout over the surface's trusted vocabulary, so the consuming
/// compile mints the same declaration products a local declaration
/// would — one atom, one field signature, one AST-shaped row per
/// declaration product. The vocabulary carries a flat struct's named
/// fields (a linear declaration's move-discipline bit riding beside
/// them), an enum's tag rows (the same bit), a lone tag's unit atom, a
/// non-generic alias's resolved word, a bodiless struct's opaque
/// identity, and a plain trait's member rows; every other
/// type-namespace shape (a generic declaration) and every field outside
/// the vocabulary carries no fact and keeps its selection refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TypeFact {
    /// A flat, non-generic struct: named fields over the word
    /// vocabulary, with the declaration's linearity (`~Copyable`)
    /// riding beside them — the consuming compile's mint carries the
    /// same move discipline a local declaration would. A deinit
    /// declaration rides its hook body's index beside the fields; a
    /// body the producer's own gate refused keeps the fact home.
    Struct {
        /// Named fields over the word vocabulary.
        fields: Vec<TypeField>,
        /// Whether the declaration subtracts copyability.
        linear: bool,
        /// The declared `deinit` member's hook body, by its index in the
        /// producer's function table (`$deinit` naming). A body the
        /// producer's own gate refused keeps the whole fact home.
        deinit: Option<u32>,
    },
    /// A non-generic enum: its tag rows, one per case, in declaration
    /// order — an empty enum rides its empty rows, so the name binds
    /// uninhabited exactly like the local spelling — with the
    /// declaration's linearity riding beside them. Every payload must
    /// spell in the vocabulary: a unit case, a struct payload of
    /// word-shaped fields, or a tuple payload of word-shaped positional
    /// members.
    Enum {
        /// Tag rows, one per case.
        cases: Vec<TypeCase>,
        /// Whether the declaration subtracts copyability.
        linear: bool,
    },
    /// A lone tag: the unit atom a local `tag` declaration mints, the
    /// name and identity alone — no layout, no case rows. Its values
    /// cross through the shared tag mapping exactly like a unit case's:
    /// the producer's tag-table row seeds the consuming compile's table
    /// at lowering.
    Tag,
    /// A payloaded tag: the struct-shaped atom a local
    /// `tag name { field: type }` declaration mints, its named fields
    /// over the word vocabulary riding beside it (the linearity bit the
    /// struct's own fact carries; a tag declaration spells no
    /// `~Copyable` supers today). The consuming compile's mint lays the
    /// same shape out, so the declaration constructs by call form and
    /// matches by struct pattern exactly like the local spelling, and
    /// the producer's tag-table row seeds the consuming compile's table
    /// at lowering — union-typed values crossing under ids both modules
    /// agree on. A tuple payload refuses at the fact like the local
    /// shape gate refuses the spelling (the atom never mints).
    PayloadedTag {
        /// Named fields over the word vocabulary.
        fields: Vec<TypeField>,
        /// Whether the declaration subtracts copyability.
        linear: bool,
    },
    /// One case minted by a linked enum: the case's own entry in the
    /// type namespace, naming its enum so the consuming compile's case
    /// row maps back. Registers only beside its enum's registration.
    Case(CaseFact),
    /// A non-generic alias whose body spells in the package's own
    /// linkable vocabulary — the same words a struct field spells, an
    /// alias chain expanding transparently, a union body carrying one
    /// word per member (the members a sibling member declares included,
    /// each riding its own fact): the resolved word rides, and the
    /// consuming compile's mint rewrites it as the written type a local
    /// alias of the same body would carry — the name expands in that
    /// compile's own universe exactly like a local spelling, the
    /// member names resolving through the linked surface. A generic
    /// alias and a body the vocabulary cannot spell (a tuple, an
    /// applied alias) carry no fact.
    Alias(Box<TypeWord>),
    /// A bodiless, non-generic, non-linear struct declaration: the
    /// opaque handle a local `struct x` with no body reserves — identity
    /// alone, no layout. The consuming compile's mint reserves the same
    /// shape-pending atom, so the name binds in signatures while every
    /// value use keeps the local spelling's own refusals (no
    /// construction lowers, no witness exists).
    Opaque,
    /// A plain trait: its member rows, one per declared `fn`, each
    /// carrying the written signature a call checks against — the rows
    /// the consuming compile's mint registers exactly like a local
    /// declaration's, so the trait's members join the method registry
    /// and a linked impl's dispatch resolves through them. A member's
    /// declared default body crosses as its own link row when it plans
    /// and stages no runtime evidence; a generic trait, a supertrait,
    /// and an associated type keep their selection refusals.
    Trait(TraitFact),
}

/// One linked trait's declaration fact: its member rows in declaration
/// order, each carrying the written signature. The signatures ride to
/// the decls table and are never compared — one source text determines
/// the fact, exactly like a linked fn's own signature.
#[derive(Clone, Debug)]
pub struct TraitFact {
    /// The trait's member rows, in declaration order.
    pub members: Vec<TraitMemberFact>,
    /// The trait's supertrait names, as written: each names a trait of
    /// the declaring package whose own fact crossed, so the consumer's
    /// impls owe the same obligations a local declaration carries.
    pub supers: Vec<String>,
    /// The declaration carries the `#[sealed]` origin attribute: the
    /// trait admits only its declaring package's own impls, so a
    /// consuming compile refuses its own impls over the trait and the
    /// install admits linked rows from the trait's own link position
    /// alone.
    pub sealed: bool,
}

/// One member row of a linked trait.
#[derive(Clone, Debug)]
pub struct TraitMemberFact {
    /// The declared member name.
    pub name: String,
    /// The member's name occurrence, rebased into the consuming
    /// compile's file space so method diagnostics render.
    pub span: Span,
    /// The written signature, as the declaring trait spells it.
    pub sig: Arc<FnSig>,
    /// The member's declared default body, when it crossed: the body's
    /// index in the linked module's table — the dispatch target a
    /// consumer reaches when its solving impl spells no member, the
    /// linked mirror of the plan's own default-body table. `None` for
    /// a bodiless member or a body the producer's walk refused.
    pub default_func: Option<u32>,
}

impl PartialEq for TraitFact {
    fn eq(&self, other: &Self) -> bool {
        self.members == other.members && self.sealed == other.sealed && self.supers == other.supers
    }
}

impl Eq for TraitFact {}

impl PartialEq for TraitMemberFact {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.span == other.span
            && self.default_func == other.default_func
    }
}

impl Eq for TraitMemberFact {}

/// One case of a linked enum: its name and payload shape.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TypeCase {
    /// The declared case name.
    pub name: String,
    /// The case's payload shape.
    pub payload: CasePayload,
}

/// A linked enum case's payload over the word vocabulary.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CasePayload {
    /// A bare case: the tag alone.
    Unit,
    /// A tuple payload: positional members over the word vocabulary,
    /// constructed by call form exactly like the local spelling.
    Tuple(Vec<TypeWord>),
    /// A struct payload: named fields over the word vocabulary,
    /// positionally constructed.
    Struct(Vec<TypeField>),
}

/// The fact one linked enum case carries: its enum's name (the case's
/// row maps back to the enum's def) and the payload shape.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CaseFact {
    /// The owning enum's declared name.
    pub enum_name: String,
    /// The case's payload shape.
    pub payload: CasePayload,
}

/// One field of a linked struct: its name and word kind.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TypeField {
    /// The declared field name.
    pub name: String,
    /// The field's word kind.
    pub word: TypeWord,
}

impl TypeFact {
    /// The link facts for every type declaration one package compile
    /// exports, as one co-derivation fixpoint: a field may name another
    /// declared type of the same compile (a sibling member's own
    /// declaration included — each eligible declaration exports its own
    /// fact row, the consumer resolving the name against them), and
    /// that reference's eligibility is the referenced declaration's own
    /// fact, so the per-def facts derive together over an eligible set
    /// that starts at every candidate and shrinks until stable — a pair
    /// of structs naming each other through container words co-derives
    /// in one pass, while an inline cycle never stabilizes and keeps
    /// its refusal. A Named reference may also name a type a `pub
    /// import` row re-exports, whose fact the origin package already
    /// derived — no co-derivation, only the row's same-member gate. The
    /// candidates are the compile's own type defs (the
    /// `ambient_files` leading trees are the ambient members, whose
    /// definitions never export; an import-bound def is another
    /// package's identity and rides its own re-export row). The map's
    /// keys are exactly the candidates whose fact survived.
    #[must_use]
    pub fn member_facts(
        analyzed: &crate::type_of::Analyzed,
        ambient_files: usize,
        carried: &std::collections::HashMap<String, u32, std::hash::RandomState>,
        functions: &[String],
    ) -> FxHashMap<crate::DefId, Arc<Self>> {
        let carried: FxHashMap<String, u32> =
            carried.iter().map(|(k, v)| (k.clone(), *v)).collect();
        let carried = &carried;
        let package = &analyzed.package;
        let decls = &analyzed.decls;
        // The defs whose declarations carry a `deinit` member: their
        // facts ride the hook body's table index (see `of_def`).
        let mut deinit = std::collections::HashSet::new();
        for ast in analyzed.asts.iter().skip(ambient_files) {
            for block in &ast.blocks {
                for item in &block.items {
                    let ds_parse::ItemKind::Struct(decl) = &item.kind else {
                        continue;
                    };
                    if decl
                        .members
                        .iter()
                        .any(|member| matches!(member, ds_parse::StructMember::Deinit { .. }))
                        && let Some(def) = package.lookup_type(&decl.name.name)
                    {
                        deinit.insert(def.index());
                    }
                }
            }
        }
        // The trait items keyed by their def: a trait's fact reads the
        // declaration itself (its written member rows), which no decls
        // table carries whole.
        let mut traits: FxHashMap<crate::DefId, (&ds_parse::TraitDecl, bool)> =
            FxHashMap::default();
        for ast in analyzed.asts.iter().skip(ambient_files) {
            for block in &ast.blocks {
                for item in &block.items {
                    let ds_parse::ItemKind::Trait(t) = &item.kind else {
                        continue;
                    };
                    if let Some(def) = package.lookup_type(&t.name.name)
                        && package.def(def).span == t.name.span
                    {
                        let sealed = item.attrs.iter().any(|a| a.name.name == "sealed");
                        traits.insert(def, (t, sealed));
                    }
                }
            }
        }
        let mut candidates = Vec::new();
        for (index, def) in package.defs().enumerate() {
            if (def.span.file.as_u32() as usize) < ambient_files {
                continue; // the ambient's own definitions never export
            }
            if !matches!(
                def.kind,
                crate::DefKind::Struct
                    | crate::DefKind::Enum
                    | crate::DefKind::Case
                    | crate::DefKind::TypeAlias
                    | crate::DefKind::Tag
                    | crate::DefKind::Trait
            ) {
                continue;
            }
            let id = crate::DefId::from_raw(u32::try_from(index).expect("def count fits u32"));
            if package.foreign().get(&id).is_some() {
                continue; // an import-bound def rides its own re-export row
            }
            candidates.push(id);
        }
        let mut eligible: FxHashSet<crate::DefId> = candidates.iter().copied().collect();
        loop {
            let mut facts = FxHashMap::default();
            let mut next = FxHashSet::default();
            for &def in &candidates {
                if let Some(fact) = Self::of_def(
                    package,
                    decls,
                    &deinit,
                    &eligible,
                    &traits,
                    traits.get(&def).copied(),
                    carried,
                    functions,
                    ambient_files,
                    def,
                ) {
                    next.insert(def);
                    facts.insert(def, Arc::new(fact));
                }
            }
            if next == eligible {
                return facts;
            }
            eligible = next;
        }
    }

    /// One declaration's fact over the eligible set: the kind dispatch
    /// the export walk owns, the struct deinit hook index included.
    #[allow(clippy::too_many_arguments)]
    fn of_def(
        package: &crate::resolve::Package,
        decls: &crate::Decls,
        deinit: &std::collections::HashSet<u32>,
        eligible: &FxHashSet<crate::DefId>,
        traits: &FxHashMap<crate::DefId, (&ds_parse::TraitDecl, bool)>,
        trait_decl: Option<(&ds_parse::TraitDecl, bool)>,
        carried: &FxHashMap<String, u32>,
        functions: &[String],
        ambient_files: usize,
        def: crate::DefId,
    ) -> Option<Self> {
        match package.def(def).kind {
            crate::DefKind::Struct => {
                let fact = Self::struct_fact(package, decls, eligible, ambient_files, def)?;
                if !deinit.contains(&def.index()) {
                    return Some(fact);
                }
                // The declared deinit rides its hook body's index: the
                // plan's `$deinit` naming over this module's own table,
                // carried only when the body stages no runtime
                // evidence — a body the plan refused keeps the whole
                // fact home, the consumer never binding a hook it
                // cannot fire.
                let mangle = format!("{}$deinit", package.def(def).name);
                let hook = functions
                    .iter()
                    .position(|row| *row == mangle)
                    .filter(|_| carried.contains_key(&mangle))
                    .map(|index| u32::try_from(index).expect("function index fits u32"));
                let Self::Struct { fields, linear, .. } = fact else {
                    return None;
                };
                hook.map(|deinit| Self::Struct {
                    fields,
                    linear,
                    deinit: Some(deinit),
                })
            },
            crate::DefKind::Enum => Self::enum_fact(package, decls, eligible, ambient_files, def),
            crate::DefKind::Case => {
                let enum_name = package.def(decls.cases.get(&def)?.enum_def).name.clone();
                let payload = WordSolver {
                    package,
                    decls,
                    eligible,
                    file: package.def(def).span.file,
                    ambient_files,
                }
                .case_payload(def)?;
                Some(Self::Case(CaseFact { enum_name, payload }))
            },
            crate::DefKind::TypeAlias => Self::alias_fact(
                package,
                decls,
                eligible,
                package.def(def).span.file,
                ambient_files,
                def,
            ),
            crate::DefKind::Tag => Self::tag_fact(package, decls, eligible, ambient_files, def),
            crate::DefKind::Trait => {
                let (decl, sealed) = trait_decl?;
                Self::trait_fact(
                    package,
                    eligible,
                    traits,
                    def,
                    decl,
                    carried,
                    sealed,
                    &mut FxHashSet::default(),
                )
            },
            _ => None,
        }
    }

    /// The fact one declared trait carries, when it stays plain: no
    /// generic parameters and no associated types, and every supertrait
    /// names a trait whose own fact crosses. Every row carries the
    /// written signature the member's registered method id already
    /// holds; a member declaring a default body carries the body's
    /// table index when the body crossed — the carried table names
    /// exactly the bodies that plan and stage no runtime evidence, so a
    /// body the walk refused keeps its member's row bodiless and the
    /// consumer's impls must spell it.
    fn trait_fact(
        package: &crate::resolve::Package,
        eligible: &FxHashSet<crate::DefId>,
        traits: &FxHashMap<crate::DefId, (&ds_parse::TraitDecl, bool)>,
        def: crate::DefId,
        t: &ds_parse::TraitDecl,
        carried: &FxHashMap<String, u32>,
        sealed: bool,
        visited: &mut FxHashSet<crate::DefId>,
    ) -> Option<Self> {
        if !t.generics.is_empty() {
            return None;
        }
        if !visited.insert(def) {
            return None;
        }
        let mut supers = Vec::with_capacity(t.supers.len());
        for super_ty in &t.supers {
            let ds_parse::Type::Path { path, .. } = super_ty else {
                return None;
            };
            let [only] = path.segments.as_slice() else {
                return None;
            };
            let super_def = package.lookup_type(&only.name)?;
            if !eligible.contains(&super_def)
                || !matches!(package.def(super_def).kind, crate::DefKind::Trait)
            {
                return None;
            }
            let (super_decl, super_sealed) = traits.get(&super_def).copied()?;
            Self::trait_fact(
                package,
                eligible,
                traits,
                super_def,
                super_decl,
                carried,
                super_sealed,
                visited,
            )?;
            supers.push(only.name.clone());
        }
        let mut members = Vec::with_capacity(t.members.len());
        for member in &t.members {
            let ds_parse::TraitMember::Fn(f) = member else {
                return None; // an associated type is member machinery of its own
            };
            let default_func = f
                .body
                .is_some()
                .then(|| {
                    carried
                        .get(&format!("{}#{}", t.name.name, f.name.name))
                        .copied()
                })
                .flatten();
            members.push(TraitMemberFact {
                name: f.name.name.clone(),
                span: f.name.span,
                sig: Arc::new(FnSig::of(f)),
                default_func,
            });
        }
        Some(Self::Trait(TraitFact {
            members,
            supers,
            sealed,
        }))
    }

    /// The fact one declared struct carries, when its whole shape
    /// spells in the vocabulary: non-generic, every field a word the
    /// vocabulary carries, the declaration's linearity riding beside
    /// them. A bodiless declaration (its atom still shape-pending)
    /// carries the opaque identity alone. Everything else — a generic
    /// parameterization, a field the vocabulary cannot spell — answers
    /// `None` and keeps its selection refused.
    fn struct_fact(
        package: &crate::resolve::Package,
        decls: &crate::Decls,
        eligible: &FxHashSet<crate::DefId>,
        ambient_files: usize,
        def: crate::DefId,
    ) -> Option<Self> {
        let shape = decls.structs.get(&def)?;
        if !shape.params.is_empty() {
            return None;
        }
        let atom = decls.atoms.get(&def)?;
        let fields = match decls.universe.atom_decl(*atom).ok()?.kind {
            crate::AtomKind::Struct(ref fields) => fields.clone(),
            // the bodiless declaration: identity reserved, no layout —
            // the atom stays shape-pending exactly like a local spelling
            crate::AtomKind::Reserved => return Some(Self::Opaque),
            _ => return None,
        };
        let solver = WordSolver {
            package,
            decls,
            eligible,
            file: package.def(def).span.file,
            ambient_files,
        };
        let mut out = Vec::with_capacity(fields.len());
        for field in fields {
            out.push(TypeField {
                name: field.name.clone()?,
                word: solver.word_of_expr(&field.ty)?,
            });
        }
        Some(Self::Struct {
            fields: out,
            linear: shape.linear,
            deinit: None,
        })
    }

    /// The fact one declared enum carries, when every case spells in
    /// the vocabulary: non-generic, every payload a unit, a struct
    /// payload of word-shaped fields, or a tuple payload of
    /// word-shaped positional members; an empty enum rides its empty
    /// rows. Every other shape answers `None` and keeps its selection
    /// refused.
    fn enum_fact(
        package: &crate::resolve::Package,
        decls: &crate::Decls,
        eligible: &FxHashSet<crate::DefId>,
        ambient_files: usize,
        def: crate::DefId,
    ) -> Option<Self> {
        let shape = decls.enums.get(&def)?;
        if !shape.params.is_empty() {
            return None;
        }
        let solver = WordSolver {
            package,
            decls,
            eligible,
            file: package.def(def).span.file,
            ambient_files,
        };
        let mut out = Vec::with_capacity(shape.cases.len());
        for (name, ..) in &shape.cases {
            // the case resolves scoped to this enum, not by global name:
            // two enums may share a case name, and either one's def
            // would answer the bare lookup
            let case_def = decls
                .cases
                .iter()
                .find_map(|(case, info)| {
                    (info.enum_def == def && package.def(*case).name == *name).then_some(*case)
                })
                .or_else(|| package.lookup_case(name))?;
            out.push(TypeCase {
                name: name.clone(),
                payload: solver.case_payload(case_def)?,
            });
        }
        Some(Self::Enum {
            cases: out,
            linear: shape.linear,
        })
    }

    /// The fact one declared alias carries, when its body spells in
    /// the package's own linkable vocabulary: non-generic (an alias with
    /// parameters resolves through use-site args and is no single
    /// word), its written body resolving through the same word solver
    /// a struct field's type does — the ambient spellings, an alias
    /// chain (transparently expanded, visit-stack-guarded), a declared
    /// type of any member as the Named word, and a union body over
    /// words. A tuple body and a generic alias keep their refusals.
    fn alias_fact(
        package: &crate::resolve::Package,
        decls: &crate::Decls,
        eligible: &FxHashSet<crate::DefId>,
        file: ds_diag::FileId,
        ambient_files: usize,
        def: crate::DefId,
    ) -> Option<Self> {
        let solver = WordSolver {
            package,
            decls,
            eligible,
            file,
            ambient_files,
        };
        let (params, body) = decls.aliases.get(&def)?;
        if !params.is_empty() {
            return None;
        }
        Some(Self::Alias(Box::new(solver.written_word(
            body,
            false,
            &mut Vec::new(),
        )?)))
    }

    /// The fact one declared tag carries: a unit atom rides the
    /// identity alone, a payloaded spelling rides its field signature —
    /// the same fields a struct fact solves, through the same word
    /// solver. A tag restating the predeclared `none` (the universe's
    /// distinguished unit atom) carries no fact — the consuming
    /// compile's own `none` is that same atom, so the selection keeps
    /// the reserved-name refusal the walk already spells. A tuple
    /// payload answers `None` the same way: the shape gate refused the
    /// spelling before any atom minted, so the def answers no atom here.
    fn tag_fact(
        package: &crate::resolve::Package,
        decls: &crate::Decls,
        eligible: &FxHashSet<crate::DefId>,
        ambient_files: usize,
        def: crate::DefId,
    ) -> Option<Self> {
        let atom = decls.atoms.get(&def).copied()?;
        match decls.universe.atom_decl(atom).ok()?.kind {
            crate::AtomKind::Unit if atom != crate::TypeId::NONE => Some(Self::Tag),
            crate::AtomKind::Struct(ref fields) => {
                let solver = WordSolver {
                    package,
                    decls,
                    eligible,
                    file: package.def(def).span.file,
                    ambient_files,
                };
                let mut out = Vec::with_capacity(fields.len());
                for field in fields {
                    out.push(TypeField {
                        name: field.name.clone()?,
                        word: solver.word_of_expr(&field.ty)?,
                    });
                }
                Some(Self::PayloadedTag {
                    fields: out,
                    linear: false,
                })
            },
            _ => None,
        }
    }
}
