//! The trait-impl link fact and its export walk: the member rows a
//! linked plain trait impl crosses the seam with, keyed by the trait
//! it implements and the head word it implements over.

use super::*;

/// One linked trait impl's member link fact: the impl that owns the
/// members, the one word its head implements them over, and each bodied
/// member's index in the linked module's table — the CALLG target a
/// consuming dispatch site addresses. A generic impl, a conditional
/// impl, and an impl whose members did not all plan keep their
/// refusals.
#[derive(Clone, Debug)]
pub struct ImplFact {
    /// The implemented trait's declared name.
    pub trait_name: String,
    /// The impl's vocabulary name (`impl show for int as fast`): a
    /// named instance sits outside the default vocabulary, reachable
    /// only through a consumer call site's selection.
    pub name: Option<String>,
    /// The implemented head, one word of the vocabulary.
    pub head: TypeWord,
    /// The impl's bodied members, one row per member fn.
    pub members: Vec<ImplMemberFact>,
    /// The impl item's span, rebased into the consuming compile's file
    /// space so coherence diagnostics render.
    pub span: Span,
    /// The linked dep entry's position in the consuming module's
    /// recorded list, assigned at the surface build: the module whose
    /// table holds the member bodies.
    pub link: u32,
    /// The declaring package's identity (`name@version`), stamped at
    /// the surface build: the link layering's package identity. Empty
    /// when no graph served the row.
    pub pkg: String,
    /// The declaring package's own artifact statically dispatches to
    /// this impl (a baked instance word names it), so a link cannot
    /// shadow it without the loser's body keeping its own behavior.
    pub exercised: bool,
    /// The implemented trait is the compile unit's own ambient
    /// declaration (the reserved `@std` core's row, every compile's
    /// leading member), not a package-declared or linked one. The
    /// identity key: the universe's trait registry admits one
    /// declaration per label per compile and the ambient composes
    /// first, so the declared name over the ambient registry is the
    /// same declaration both sides — the consumer resolves the row
    /// onto its own ambient trait id through that registry alone,
    /// never the foreign registrations, and no same-named local or
    /// linked declaration can hold the label to capture the crossing.
    pub ambient_trait: bool,
}

// PartialEq ignores the span: equality is the linked impl's identity
// (the trait, the head, the member rows, the owning module's link
// position, and the stamped package identity and exercise fact — all
// functions of one producer source), which one producer source
// determines; the span rides to the coherence diagnostic alone, and two
// surface builds of one package rebase it differently — the link pass's
// dedup keys on this equality, never the span.
impl PartialEq for ImplFact {
    fn eq(&self, other: &Self) -> bool {
        self.trait_name == other.trait_name
            && self.name == other.name
            && self.head == other.head
            && self.members == other.members
            && self.link == other.link
            && self.pkg == other.pkg
            && self.exercised == other.exercised
            && self.ambient_trait == other.ambient_trait
    }
}

impl Eq for ImplFact {}

/// One member row of a linked trait impl.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ImplMemberFact {
    /// The member's name, matching the trait's own row.
    pub name: String,
    /// The member body's index in the linked module's table.
    pub func: u32,
}
impl ImplFact {
    /// The member link facts for every plain trait impl one package
    /// compile declares: one row per impl item, the head one word of
    /// the vocabulary and each bodied member's index in the linked
    /// module's own table. A generic impl, a conditional impl, an impl
    /// whose members did not all plan (a member body over the impl's
    /// own variables) carry no row and keep the consumer's dispatch
    /// refused. The implemented trait may be this member's own
    /// declaration (its fact rode beside the row, the member rows a
    /// consumer checks against) or a linked one this member itself
    /// imports — a third party's impl of another package's trait over
    /// another package's type crosses the same row, the link layering
    /// resolving it against the origin's own.
    #[must_use]
    pub fn member_facts(
        analyzed: &crate::type_of::Analyzed,
        ambient_files: usize,
        functions: &[String],
        eligible: &std::collections::HashSet<crate::DefId>,
        traits: &FxHashMap<crate::DefId, Arc<TypeFact>>,
        exercised: &std::collections::HashSet<u32>,
    ) -> Vec<Self> {
        let package = &analyzed.package;
        let decls = &analyzed.decls;
        let eligible: &FxHashSet<crate::DefId> = &eligible.iter().copied().collect();
        let mut out = Vec::new();
        for ast in analyzed.asts.iter().skip(ambient_files) {
            for block in &ast.blocks {
                for item in &block.items {
                    let ds_parse::ItemKind::Impl(imp) = &item.kind else {
                        continue;
                    };
                    let Some(trait_ref) = &imp.trait_ref else {
                        continue; // an inherent impl belongs to the type-keyed seam
                    };
                    let [only] = trait_ref.path.segments.as_slice() else {
                        continue;
                    };
                    if !imp.generics.is_empty() {
                        continue;
                    }
                    // the trait reference resolves through the
                    // alias chain to the trait the impl implements —
                    // the same route the impl item's own declaration
                    // took, so an alias-spelled impl rides the row
                    // under the trait it names, and the consumer's
                    // own trait registration answers the member rows
                    let Some(def) = crate::decls::resolve_trait_def(package, decls, &only.name)
                    else {
                        continue;
                    };
                    let own_trait = package.foreign().get(&def).is_none();
                    // The ambient declaration: the impl's trait names the
                    // compile unit's own leading member's row. The
                    // consumer shares it under the same name — the
                    // identity seam's key — so the row rides with the
                    // ambient provenance and the consumer's own trait
                    // registration answers the member rows; the trait
                    // itself never crosses a fact.
                    let ambient_trait =
                        own_trait && (package.def(def).span.file.as_u32() as usize) < ambient_files;
                    if ambient_trait {
                        if decls.traits.get(&def).is_none() {
                            continue;
                        }
                    } else if own_trait {
                        // the producer's own trait must have crossed
                        // itself: its member rows are the rows a consumer
                        // checks against, so an impl of a refused trait
                        // rides no fact
                        if !traits.contains_key(&def)
                            || !matches!(&*traits[&def], TypeFact::Trait(_))
                        {
                            continue;
                        }
                    } else if !matches!(
                        package
                            .foreign()
                            .get(&def)
                            .and_then(|entry| entry.ty.as_deref()),
                        Some(TypeFact::Trait(_))
                    ) {
                        // a linked trait the surface never carried
                        // member rows for: the impl checked against no
                        // registration, so no row rides
                        continue;
                    }
                    // one instance per impl item, its written head one
                    // word over the eligible vocabulary — a conditional
                    // impl dispatches through condition evidence the
                    // consumer cannot stage
                    let mut heads = Vec::new();
                    for (instance, site) in &decls.instance_impls {
                        if *site != item.span {
                            continue;
                        }
                        if decls
                            .instances
                            .conditions(*instance)
                            .is_ok_and(|conditions| !conditions.is_empty())
                        {
                            heads.clear();
                            break;
                        }
                        let Ok(written) = decls.instances.written(*instance) else {
                            continue;
                        };
                        let Some(word) = WordSolver {
                            package,
                            decls,
                            eligible,
                            file: item.span.file,
                        }
                        .word_of_ty(written) else {
                            continue;
                        };
                        heads.push(word);
                    }
                    if heads.is_empty() {
                        continue;
                    }
                    let mut members = Vec::with_capacity(imp.fns.len());
                    let mut planned = true;
                    for f in &imp.fns {
                        let mut name = format!(
                            "{}#{}#{}",
                            only.name,
                            crate::decls::render_type(&imp.target),
                            f.name.name
                        );
                        // A named impl's mangled body name carries the
                        // vocabulary, mirroring the plan's own naming.
                        if let Some(impl_name) = &imp.name {
                            name.push('#');
                            name.push_str(&impl_name.name);
                        }
                        let Some(func) = functions.iter().position(|row| *row == name) else {
                            planned = false;
                            break;
                        };
                        members.push(ImplMemberFact {
                            name: f.name.name.clone(),
                            func: u32::try_from(func).expect("function index fits u32"),
                        });
                    }
                    if !planned {
                        continue;
                    }
                    for head in heads {
                        out.push(Self {
                            // the row rides under the trait's own
                            // name: the consumer resolves the trait
                            // through its own registration, and an
                            // alias's registration answers no trait
                            trait_name: package.def(def).name.clone(),
                            name: imp.name.as_ref().map(|n| n.name.clone()),
                            head,
                            members: members.clone(),
                            span: item.span,
                            link: 0,
                            pkg: String::new(),
                            exercised: impl_exercised(decls, item.span, exercised),
                            ambient_trait,
                        });
                    }
                }
            }
        }
        out
    }
}

/// Whether the package's own lowering statically resolved an instance
/// of the impl item: any of the item's instances among the statically
/// exercised set marks the row.
fn impl_exercised(
    decls: &crate::Decls,
    item_span: Span,
    exercised: &std::collections::HashSet<u32>,
) -> bool {
    exercised.iter().any(|index| {
        decls
            .instance_impls
            .get(&crate::InstanceId::from_raw(*index))
            .is_some_and(|site| *site == item_span)
    })
}
