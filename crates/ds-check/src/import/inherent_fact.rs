//! The inherent link fact and its export walk: the member rows a
//! linked inherent impl crosses the seam with, keyed by the owner type
//! the consumer's method registry registers.

use super::*;

/// One linked inherent impl's member link fact (the type-keyed receiver
/// seam): the impl's owner type name, each served member body's index in
/// the linked module's table, and the written signature a consumer's
/// call checks against — the inherent mirror of [`ImplFact`], keyed by
/// the owner the consumer's method registry registers instead of an
/// instance. A generic impl, a generic or defaulted member, and an
/// unplanned body keep their refusals: the row simply does not cross,
/// and the consumer's call site refuses at resolution. An inherent row
/// carries no exercise fact: an inherent call site addresses the body
/// directly (no instance word exists to bake), so a losing row's own
/// package keeps its behavior whatever the consumer shadows.
#[derive(Clone, Debug)]
pub struct InherentFact {
    /// The impl's target type's declared name: the owner identity the
    /// consuming compile's registry keys (`MethodOwner::Inherent`), the
    /// same head path name the local registration spells.
    pub target: String,
    /// The impl's served member rows, one per crossing member fn.
    pub members: Vec<InherentMemberFact>,
    /// The impl item's span, rebased into the consuming compile's file
    /// space so shadowing diagnostics render.
    pub span: Span,
    /// The linked dep entry's position in the consuming module's
    /// recorded list, assigned at the surface build: the module whose
    /// table holds the member bodies. The row layering reads it
    /// against the owner's own entry: equality is the owner origin's
    /// row, a difference a third party's.
    pub link: u32,
    /// The declaring package's identity (`name@version`), stamped at
    /// the surface build: the link layering's package identity, the
    /// loser's name a shadowing warning spells. Empty when no graph
    /// served the row.
    pub pkg: String,
}

/// One member row of a linked inherent impl.
#[derive(Clone, Debug)]
pub struct InherentMemberFact {
    /// The member's name as called after the dot or behind the type
    /// name.
    pub name: String,
    /// The member's name occurrence, rebased into the consuming
    /// compile's file space so method diagnostics render.
    pub span: Span,
    /// The written signature, as the declaring impl spells it.
    pub sig: Arc<FnSig>,
    /// The member body's index in the linked module's table.
    pub func: u32,
}

// PartialEq ignores the span and the signature, exactly like
// [`ImplFact`]'s own: equality is the linked impl's identity (the
// owner, the member names, the body indexes, the owning module's link
// position, and the stamped package identity), which one producer
// source determines; two surface builds of one package rebase the
// spans differently, so the link pass's dedup keys on this equality,
// never the span. The signature rides to the consumer's call check
// and is never compared.
impl PartialEq for InherentMemberFact {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.func == other.func
    }
}

impl Eq for InherentMemberFact {}

impl PartialEq for InherentFact {
    fn eq(&self, other: &Self) -> bool {
        self.target == other.target
            && self.members == other.members
            && self.link == other.link
            && self.pkg == other.pkg
    }
}

impl Eq for InherentFact {}

impl InherentFact {
    /// The member link facts for every plain inherent impl one package
    /// compile declares over a type its surface serves: one row per
    /// impl item, the owner the type's declared name, each bodied
    /// member's index in the linked module's own table. The owner
    /// resolves through the package's own namespace, or — when the
    /// namespace misses — through the package's own link-bound names
    /// (the impl crosses beside the declaring package's rows whatever
    /// package owns the type, the consumer's owner-binding gate still
    /// proving a consumer can spell it). The owner type's own `pub`
    /// tier is the members' export gate (a member carries no vis of
    /// its own), and the row crosses only when the owner's structural
    /// fact crossed — the own type's co-derived fact, the bound
    /// selection's registered def, or the ambient head the compile
    /// itself declares. A generic impl, an applied or qualified
    /// target, a generic or defaulted member, and a body the module
    /// never planned keep their refusals.
    #[must_use]
    pub fn member_facts(
        analyzed: &crate::type_of::Analyzed,
        ambient_files: usize,
        functions: &[String],
        types: &FxHashMap<crate::DefId, Arc<TypeFact>>,
    ) -> Vec<Self> {
        let package = &analyzed.package;
        let mut out = Vec::new();
        for ast in analyzed.asts.iter().skip(ambient_files) {
            for block in &ast.blocks {
                for item in &block.items {
                    let ds_parse::ItemKind::Impl(imp) = &item.kind else {
                        continue;
                    };
                    if imp.trait_ref.is_some() || !imp.generics.is_empty() {
                        continue;
                    }
                    let ds_parse::Type::Path { path, args, .. } = &imp.target else {
                        continue;
                    };
                    let [only] = path.segments.as_slice() else {
                        continue;
                    };
                    if !args.is_empty() {
                        continue;
                    }
                    // the owner resolves through the package namespace,
                    // or through the package's own link-bound names: a
                    // namespace miss naming a bound import's type rides
                    // the row the same as an own type, the bound def
                    // itself the structural proof (its registration
                    // validated the owner's crossed fact), so the
                    // declaring package's row exists to layer beside
                    // the owner origin's own. A def the compile's own
                    // ambient holds is the ambient-shared head: every
                    // compile mints it from that same leading source,
                    // so its structural fact needs no carried row.
                    if let Some(def) = package.lookup_type(&only.name) {
                        let shared = (package.def(def).span.file.as_u32() as usize) < ambient_files;
                        if package.def(def).vis != Vis::Pub
                            || (!shared && !types.contains_key(&def))
                        {
                            continue;
                        }
                    } else if let Some(def) = package.foreign_type_def(&only.name) {
                        if package.def(def).vis != Vis::Pub {
                            continue;
                        }
                    } else {
                        continue;
                    }
                    let mut members = Vec::new();
                    for f in &imp.fns {
                        if !f.generics.is_empty()
                            || f.params.iter().any(|param| param.default.is_some())
                        {
                            continue;
                        }
                        let name = format!("{}#{}", only.name, f.name.name);
                        let Some(func) = functions.iter().position(|row| *row == name) else {
                            continue;
                        };
                        members.push(InherentMemberFact {
                            name: f.name.name.clone(),
                            span: f.name.span,
                            sig: Arc::new(FnSig::of(f)),
                            func: u32::try_from(func).expect("function index fits u32"),
                        });
                    }
                    if members.is_empty() {
                        continue;
                    }
                    out.push(Self {
                        target: only.name.clone(),
                        members,
                        span: item.span,
                        link: 0,
                        pkg: String::new(),
                    });
                }
            }
        }
        out
    }
}
