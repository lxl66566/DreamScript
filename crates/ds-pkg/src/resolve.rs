//! Minimal-version-set resolution over a provider seam. Every registry
//! dep entry declares a minimum version and pins the content hash of that
//! version's package; demands unify by taking each name's maximum declared
//! minimum, the provider answers name@version exactly (the load walk's
//! provider discipline) with the winning declarer's pin riding the demand
//! — the key a store-backed provider resolves straight from, no name-keyed
//! index needed beside the content-addressed files — the same pin
//! validating the fetched content, and the resolved graph — one version
//! per name — serializing as the byte-stable lock. The graph's
//! native artifacts fold the same way: one identity per artifact name,
//! every declarer's pin agreeing, the manifest texts (artifacts inside)
//! carrying them into the lock.
//!
//! A path-shaped dep entry demands no version: the demand names a
//! directory (the walk joining the declaring package's root with the
//! entry's relative path), the fetch reads the package from source, and
//! the answer carries the content identity the reading actually saw — the
//! store a cache layer the fetch fills, never the path dep's source of
//! truth. One demand shape per name: a name demanded both from a path and
//! through a registry pin refuses, a name demanded at two directories
//! refuses, and a package the store or registry served (no directory of
//! its own) declaring a path dep refuses — a fetched bundle has no root
//! to resolve a relative path against. Path deps nest (a path package's
//! own manifest declaring path deps, resolved against ITS directory), and
//! the cycle check reads the final graph's edges over both shapes.
//!
//! The settle recomputes every demand from the current selection — the
//! root plus each resolved package at its settled version — so a version a
//! later demand moved off contributes no edges: only the settled
//! selection's edges are demanded, and a dep the settled graph never
//! carries never resolves (nor refuses). The fixed point must carry
//! exactly the settled graph's demands: a selection no settled edge
//! demands — a cycle riding a transient edge can leave one behind —
//! refuses.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use ds_mod::Hash128;

use crate::{
    manifest::{ArtifactBound, ArtifactModel, DepBound, Manifest},
    package::Package,
    version::Version,
};

/// One resolution demand's shape: a registry row (the name's demanded
/// version carrying the winning declarer's content pin) or a local
/// directory (the path dep's root, the walk having joined the entry's
/// relative path against the declaring package's directory — the fetch
/// seam reads absolute paths alone).
#[derive(Clone, Copy, Debug)]
pub enum Demand<'a> {
    /// The registry demand: the exact version plus the winning
    /// declarer's pin.
    Registry {
        /// The demanded exact version.
        ver: &'a Version,
        /// The winning declarer's content pin.
        pin: Hash128,
    },
    /// The path demand: the dep's directory, a package manifest inside.
    Path {
        /// The dep's package root directory.
        dir: &'a Path,
    },
}

/// One row of provider metadata: the manifest the provider serves plus
/// the content hash of the package it names (a registry index row's
/// pin) and the member identity folded over the bundle's source
/// members where the provider decoded them — the two identities a
/// consumer may record, so asking for either never decodes a bundle.
/// The decoded bundle rides beside the identities: the provider read
/// and validated it to answer, so the consumer's member retention
/// never loads the same file again.
#[derive(Clone, Debug)]
pub struct ProvidedPackage {
    /// The served manifest; its name and version must match the demand.
    pub manifest: Manifest,
    /// The package's blake3-128 content identity at that version.
    pub content_hash: Hash128,
    /// The composed member identity over the package's source members,
    /// the reserved `@std` row's identity: a consumer records every
    /// other dep at the bundle content hash beside it, since a member
    /// fold cannot tell two transitive worlds apart.
    pub member_identity: Hash128,
    /// The decoded bundle the identities fold from: the store load,
    /// the hook fetch, and the directory read each held one in hand,
    /// so the consumer's members come from this and not a second load
    /// of the same content.
    pub bundle: Package,
}

/// The provider seam's answer for one demand. The distinction the
/// taxonomy needs is the provider's to report: an unknown name and a
/// known name whose demanded version is unoffered are different
/// refusals. A path demand answers `Found` or `Refused` alone — the
/// taxonomy is a registry concept (a directory either shapes a package
/// or reports why it cannot), and the walk maps a stray taxonomy answer
/// to a refusal naming it.
#[derive(Clone, Debug)]
pub enum Fetched {
    /// The package row for exactly this demand.
    Found(ProvidedPackage),
    /// No package under the name at all.
    UnknownName,
    /// The name exists but the exact version is unoffered; `best` is the
    /// provider's highest offered version of the name (`None`: the
    /// listing is empty), carried for the diagnostic, not the algorithm.
    Unoffered {
        /// The provider's highest offered version of the name.
        best: Option<Version>,
    },
    /// The fetch arrived but failed its own verification, or the
    /// provider's storage could not be read: a hard refusal carrying the
    /// hook's message verbatim, so resolution never guesses a taxonomy
    /// answer for content it could not validate.
    Refused(String),
}

/// Why a resolution refuses.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum ResolveError {
    /// The provider served nothing for the demanded pair: the name is
    /// unknown, or the answered content names another pair (the load
    /// walk's same-miss rule).
    MissingPackage {
        /// The demanded name.
        name: String,
        /// The demanded version.
        demanded: Version,
        /// The manifest whose dep entry demanded it.
        dependent: String,
    },
    /// The name is known but the demanded version is unoffered: nothing
    /// answers the declared minimum. The demanded version may sit above
    /// the highest offering or in a gap below it.
    UnsatisfiableBound {
        /// The demanded name.
        name: String,
        /// The demanded minimum.
        demanded: Version,
        /// The provider's highest offered version (`None`: the listing is
        /// empty), carried for the message, not the algorithm.
        best: Option<Version>,
        /// The manifest whose dep entry demanded it.
        dependent: String,
    },
    /// A hash pin disagrees: one `(name, ver)` pinned at two hashes, or a
    /// fetched package whose content hash is not the pin.
    HashMismatch {
        /// The demanded name.
        name: String,
        /// The version the pin covers.
        version: Version,
        /// The recorded pin.
        pinned: Hash128,
        /// The disagreeing hash (the other pin, or the fetched content).
        found: Hash128,
        /// The manifest that recorded the pin.
        dependent: String,
        /// The manifest that declared the disagreement (`None`: the
        /// disagreement is the fetched content, which has no declarer).
        declarer: Option<String>,
    },
    /// The resolved dependency graph carries a cross-package cycle.
    Cycle {
        /// The cycle's names, the repeated name first and last.
        cycle: Vec<String>,
    },
    /// The settle's fixed point disagrees with the settled graph: the
    /// resolved table carries a selection no settled edge demands, or a
    /// settled demand carries no row at all. The demand that picked the
    /// carried selection lived only on an edge the settle dropped — a
    /// cycle riding a transient edge — and the fetched-set guard kept the
    /// fixed point from returning to the surviving demand. The lock never
    /// serializes such a selection, so the disagreement refuses.
    StaleSelection {
        /// The name whose settled demand disagrees with the table.
        name: String,
        /// The surviving demand's first declarer.
        dependent: String,
        /// The selection the settled graph demands.
        demanded: Selection,
        /// The selection the resolved table carries instead (`None`: no
        /// row at all).
        carried: Option<Selection>,
    },
    /// One artifact name pinned at two identities across the graph —
    /// one version per name; multi-version coexistence is not served.
    ArtifactConflict {
        /// The conflicting artifact name.
        name: String,
        /// The pin already recorded, every declared target row with it.
        pinned: ArtifactModel,
        /// The disagreeing declaration, every declared target row with it.
        found: ArtifactModel,
        /// The manifest that recorded the pin.
        dependent: String,
        /// The manifest that declared the disagreement.
        declarer: String,
    },
    /// The provider's fetch refused hard: the fetched content failed its
    /// own verification or the provider's storage could not be read.
    /// The hook owns the message; the refusal names the demand it
    /// stopped.
    Refused {
        /// The demanded name.
        name: String,
        /// The demanded version.
        version: Version,
        /// The hook's refusal message.
        message: String,
    },
    /// One dep name demanded both from a local path and through a
    /// registry pin: one demand shape per name.
    MixedDemand {
        /// The demanded name.
        name: String,
        /// The manifest that demanded it from a path.
        path: String,
        /// The manifest that demanded it through a registry pin.
        pin: String,
    },
    /// One dep name demanded at two directories.
    PathConflict {
        /// The demanded name.
        name: String,
        /// The directory the first declarer named.
        dir: PathBuf,
        /// The first declarer.
        dependent: String,
        /// The directory the second declarer named.
        other: PathBuf,
        /// The second declarer.
        declarer: String,
    },
    /// A package the store or registry served — no directory of its own
    /// — declared a path dep: a fetched bundle carries no root to
    /// resolve a relative path against.
    OrphanPath {
        /// The path dep's name.
        name: String,
        /// The fetched package that declared it.
        dependent: String,
    },
    /// A path demand's fetch refused: the directory unreadable, its
    /// manifest drifting, or the member set refusing to bundle.
    PathRefused {
        /// The demanded name.
        name: String,
        /// The demanded directory.
        dir: PathBuf,
        /// The fetch's refusal message.
        message: String,
    },
}

impl core::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingPackage {
                name,
                demanded,
                dependent,
            } => write!(
                f,
                "`{dependent}` demands `{name}` at {demanded}, which the provider does not serve"
            ),
            Self::UnsatisfiableBound {
                name,
                demanded,
                best,
                dependent,
            } => match best {
                // the demanded version sits below the highest offering, so an
                // "above every offered version" claim would contradict the
                // version it names
                Some(best) if demanded < best => write!(
                    f,
                    "`{dependent}` demands `{name}` at {demanded}, which the provider does not \
                     offer (highest offered: {best})"
                ),
                best => {
                    let best = match best {
                        Some(best) => best.to_string(),
                        None => "none offered".to_owned(),
                    };
                    write!(
                        f,
                        "`{dependent}` demands `{name}` at {demanded}, above every offered \
                         version ({best})"
                    )
                },
            },
            Self::HashMismatch {
                name,
                version,
                pinned,
                found,
                dependent,
                declarer,
            } => {
                write!(
                    f,
                    "`{name}` at {version}: `{dependent}` pinned content {pinned}, "
                )?;
                match declarer {
                    // two declarers pinned one (name, ver): each names
                    // the hash it pinned, so the disagreeing manifest
                    // is openable
                    Some(declarer) => write!(f, "`{declarer}` declared content {found}"),
                    // a fetched package's content disagrees alone
                    None => write!(f, "but {found} arrived"),
                }
            },
            Self::Cycle { cycle } => {
                write!(f, "cross-package dependency cycle: {}", cycle.join(" -> "))
            },
            Self::StaleSelection {
                name,
                dependent,
                demanded,
                carried,
            } => match carried {
                Some(carried) => write!(
                    f,
                    "`{dependent}` demands `{name}` at {demanded}, but the settle carries \
                     `{name}` at {carried}, which no settled edge demands"
                ),
                None => write!(
                    f,
                    "`{dependent}` demands `{name}` at {demanded}, but the settle carries no \
                     `{name}` row"
                ),
            },
            Self::ArtifactConflict {
                name,
                pinned,
                found,
                dependent,
                declarer,
            } => write!(
                f,
                "artifact `{name}` pinned at two identities: `{dependent}` pins {} at {}, \
                 `{declarer}` declares {} at {}; one version per name this round",
                pinned.ver,
                targets_text(pinned),
                found.ver,
                targets_text(found)
            ),
            Self::Refused {
                name,
                version,
                message,
            } => write!(f, "`{name}` at {version}: {message}"),
            Self::MixedDemand { name, path, pin } => write!(
                f,
                "`{name}` is demanded both from a local path (by `{path}`) and through a registry \
                 pin (by `{pin}`); one demand shape per name"
            ),
            Self::PathConflict {
                name,
                dir,
                dependent,
                other,
                declarer,
            } => write!(
                f,
                "`{name}` is demanded at two directories: `{dependent}` declares {}, `{declarer}` \
                 declares {}",
                dir.display(),
                other.display()
            ),
            Self::OrphanPath { name, dependent } => write!(
                f,
                "`{dependent}` was served from the store and declares the path dep `{name}`; a \
                 fetched bundle carries no directory to resolve a path against — declare the dep \
                 in the root manifest, or repin `{dependent}` when publishing"
            ),
            Self::PathRefused { name, dir, message } => {
                write!(f, "`{name}` at {}: {message}", dir.display())
            },
        }
    }
}

/// One resolved dependency: the winning version, its validated content
/// identity, its member identity (the provider's fold over the decoded
/// bundle's source members), its manifest, and — for a path-resolved
/// package — the directory it read from (the base its own path deps
/// resolve against, and the root a dev loop watches).
#[derive(Clone, Debug)]
pub struct ResolvedPackage {
    /// The resolved version (the maximum declared minimum for a registry
    /// demand; the directory's own manifest version for a path demand).
    pub version: Version,
    /// The content pin that validated this package.
    pub content_hash: Hash128,
    /// The composed member identity over the package's source members,
    /// carried from the provider seam: the reserved `@std` row records
    /// it, every other row the transitive bundle identity beside it.
    pub member_identity: Hash128,
    /// The manifest at the resolved version.
    pub manifest: Manifest,
    /// The decoded bundle the provider served, carried from the
    /// seam's own answer: the consumer's member sets read it instead
    /// of reloading the identity's file from the store.
    pub bundle: Package,
    /// The directory a path demand read from; a registry-served package
    /// carries none.
    pub dir: Option<PathBuf>,
}

/// A finished resolution: the root manifest, every resolved dependency
/// name-keyed in canonical order, and the graph's folded artifacts —
/// one identity per name, every declarer's pin agreeing.
#[derive(Clone, Debug)]
pub struct Resolved {
    root: Manifest,
    deps: BTreeMap<String, ResolvedPackage>,
    /// Every folded artifact model, all declared targets.
    artifacts: BTreeMap<String, ArtifactModel>,
    /// The host-selected rows: each model's row for [`host_triple`].
    host: BTreeMap<String, ArtifactBound>,
}

impl Resolved {
    /// The root manifest the resolution started from.
    #[must_use]
    pub fn root(&self) -> &Manifest {
        &self.root
    }

    /// The resolved dependencies, name-keyed in canonical (name) order.
    #[must_use]
    pub fn deps(&self) -> &BTreeMap<String, ResolvedPackage> {
        &self.deps
    }

    /// The graph's native artifacts selected for the host, name-keyed in
    /// canonical order: each folded model's row for [`host_triple`]. A
    /// model declaring no row for the host answers no row here — the
    /// install path refuses it before any compile.
    #[must_use]
    pub fn artifacts(&self) -> &BTreeMap<String, ArtifactBound> {
        &self.host
    }

    /// The graph's native artifacts over every declared target, name-keyed
    /// in canonical order: the whole-table fold the host selection reads,
    /// and the map `ds bind --all` reports.
    #[must_use]
    pub fn all_artifacts(&self) -> &BTreeMap<String, ArtifactModel> {
        &self.artifacts
    }

    /// Every directory a resolved path dep read from, in ascending
    /// order: the transitive watch set a dev loop grows over the
    /// package tree.
    #[must_use]
    pub fn path_dirs(&self) -> Vec<PathBuf> {
        self.deps
            .values()
            .filter_map(|package| package.dir.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// The lock: every manifest of the resolved graph (root included),
    /// framed deterministically — u32-LE entry count, then per entry in
    /// ascending name order the u32-LE-framed name and canonical manifest
    /// text. Two resolutions of one graph produce identical bytes.
    ///
    /// The deliberate future-lockfile seam: the manifest is the lock
    /// today and no lockfile format exists, so ds-pkg's own tests are
    /// the only callers until the lockfile lands on this serializer.
    #[must_use]
    pub fn lock_bytes(&self) -> Vec<u8> {
        let entries: BTreeMap<&str, &Manifest> = self
            .deps
            .iter()
            .map(|(name, package)| (name.as_str(), &package.manifest))
            .chain([(self.root.name.as_str(), &self.root)])
            .collect();
        let texts: Vec<(&str, String)> = entries
            .into_iter()
            .map(|(name, manifest)| (name, manifest.to_text()))
            .collect();
        let size = 4 + texts
            .iter()
            .map(|(name, text)| 4 + name.len() + 4 + text.len())
            .sum::<usize>();
        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(
            &u32::try_from(texts.len())
                .expect("entry count fits u32")
                .to_le_bytes(),
        );
        for (name, text) in texts {
            out.extend_from_slice(
                &u32::try_from(name.len())
                    .expect("name fits u32")
                    .to_le_bytes(),
            );
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(
                &u32::try_from(text.len())
                    .expect("text fits u32")
                    .to_le_bytes(),
            );
            out.extend_from_slice(text.as_bytes());
        }
        out
    }
}

/// Resolves the root's dependency closure to the minimal version set.
/// Deterministic by construction: demands live in name-sorted maps, the
/// settle fetches in name order, and one demand is fetched at most once
/// while the selection carries it — a refetch happens only when the demand
/// itself moved. `root_dir` is the root package's own directory — the base
/// its path deps resolve against.
///
/// A version carries its pre-release and build segments inline (a
/// copyable value), so a refusal naming several of them is large; the
/// resolution walk is a cold path, so the size rides.
#[allow(clippy::result_large_err)]
/// # Errors
///
/// [`ResolveError::MissingPackage`] when the provider serves nothing for a
/// demand (content under another name or version included),
/// [`ResolveError::UnsatisfiableBound`] when a known name's demanded
/// version is unoffered, [`ResolveError::HashMismatch`] when one
/// `(name, version)` carries two pins or the fetched content disagrees
/// with the winning pin, [`ResolveError::Refused`] when a registry
/// fetch fails its own verification or cannot read its storage,
/// [`ResolveError::PathRefused`] when a path demand's directory will
/// not shape a package, [`ResolveError::MixedDemand`] when one name is
/// demanded at both shapes, [`ResolveError::PathConflict`] when one
/// name is demanded at two directories, [`ResolveError::OrphanPath`]
/// when a fetched package declares a path dep,
/// [`ResolveError::ArtifactConflict`] when one artifact name carries
/// two identities across the graph, [`ResolveError::Cycle`] when
/// the final graph carries a cross-package cycle, and
/// [`ResolveError::StaleSelection`] when the settle's fixed point
/// carries a selection no settled edge demands.
pub fn resolve(
    root: &Manifest,
    root_dir: &Path,
    mut fetch: impl FnMut(&str, Demand<'_>) -> Fetched,
) -> Result<Resolved, ResolveError> {
    let mut resolved: BTreeMap<String, ResolvedPackage> = BTreeMap::new();
    // The demand each unresolved name last failed at, so the fetch is
    // retried only once the demand moved; a failure the settle outlives is
    // the refusal the caller reads.
    let mut failures: BTreeMap<String, (DemandKey, ResolveError)> = BTreeMap::new();
    // Every demand the settle fetched: a second pick of one demand is
    // demand feedback (a raise dropping the edge that carried it lower),
    // so the selection keeps the version the max declared minimum picked.
    // A cycle keeps the feedback going, and a cycle riding a transient
    // edge can settle the name at a selection the surviving edges do not
    // demand — the settled-vs-table check after the loop refuses that.
    let mut fetched: BTreeSet<(String, DemandKey)> = BTreeSet::new();
    loop {
        let demands = demands_of(root, root_dir, &resolved);
        let mut changed = false;
        let stale: Vec<String> = resolved
            .keys()
            .filter(|name| !demands.contains_key(*name))
            .cloned()
            .collect();
        for name in stale {
            resolved.remove(&name);
            failures.remove(&name);
            changed = true;
        }
        let dropped: Vec<String> = failures
            .keys()
            .filter(|name| !demands.contains_key(*name))
            .cloned()
            .collect();
        for name in dropped {
            failures.remove(&name);
            changed = true;
        }
        for (name, row) in demands {
            let key = row.key();
            if resolved
                .get(&name)
                .is_some_and(|package| selection_of(package) == row.selection())
            {
                continue;
            }
            if failures
                .get(&name)
                .is_some_and(|(failed_at, _)| *failed_at == key)
            {
                continue;
            }
            if !fetched.insert((name.clone(), key.clone())) {
                continue;
            }
            match fetch_row(&mut fetch, &name, &row) {
                Ok(package) => {
                    failures.remove(&name);
                    resolved.insert(name, package);
                },
                Err(error) => {
                    resolved.remove(&name);
                    failures.insert(name, (key, error));
                },
            }
            changed = true;
        }
        if !changed {
            break;
        }
    }
    // Every refusal the settled edges report, over the selection the settle
    // picked and nothing else: an unselected version's edge cannot refuse.
    let mut settled = Settled {
        root: root.name.clone(),
        demands: BTreeMap::new(),
        pins: BTreeMap::new(),
    };
    for (name, bound) in &root.deps {
        settled.record(&root.name, Some(root_dir), name, bound)?;
    }
    for (name, package) in &resolved {
        for (dep, bound) in &package.manifest.deps {
            settled.record(name, package.dir.as_deref(), dep, bound)?;
        }
    }
    // A failure the settled graph still demands at its own key is the
    // refusal to report; one recorded at an obsolete demand key names a
    // declarer outside the settled graph and stays silent.
    let settled_failure = failures.iter().find(|(name, (key, _))| {
        settled
            .demands
            .get(*name)
            .is_some_and(|row| row.key() == *key)
    });
    if let Some((_, (_, error))) = settled_failure {
        return Err(error.clone());
    }
    // The lock never serializes a selection no settled edge demands: the
    // fetched-set guard can hold the fixed point at a selection a dropped
    // (transient) edge raised it to, so every settled demand must be
    // exactly the row the table carries.
    for (name, row) in &settled.demands {
        let demanded = row.selection();
        match resolved.get(name).map(selection_of) {
            Some(selection) if selection == demanded => {},
            carried => {
                return Err(ResolveError::StaleSelection {
                    name: name.clone(),
                    dependent: row.dependent().to_owned(),
                    demanded,
                    carried,
                });
            },
        }
    }
    refuse_cycles(root, &resolved)?;
    let artifacts = fold_artifacts(root, &resolved)?;
    let host = host_triple();
    let selected = artifacts
        .iter()
        .filter_map(|(name, model)| {
            model.targets.get(&host).map(|hash| {
                (name.clone(), ArtifactBound {
                    ver: model.ver,
                    target: host.clone(),
                    hash: *hash,
                })
            })
        })
        .collect();
    Ok(Resolved {
        root: root.clone(),
        deps: resolved,
        artifacts,
        host: selected,
    })
}

/// The selection a resolved package picked: the exact version a
/// registry demand settled, or the directory a path demand read.
#[must_use]
fn selection_of(package: &ResolvedPackage) -> Selection {
    match &package.dir {
        Some(dir) => Selection::Dir(dir.clone()),
        None => Selection::Version(package.version),
    }
}

/// Fetches one settled demand: the provider's answer for exactly the
/// demanded pair, the winning pin validating a registry row's content, and
/// the directory naming the demanded dep for a path row (its version is
/// whatever the directory's manifest declares — no pin validates a path).
#[allow(clippy::result_large_err)]
fn fetch_row(
    fetch: &mut impl FnMut(&str, Demand<'_>) -> Fetched,
    name: &str,
    row: &DemandRow,
) -> Result<ResolvedPackage, ResolveError> {
    match row {
        DemandRow::Registry {
            ver,
            pin,
            dependent,
        } => match fetch(name, Demand::Registry { ver, pin: *pin }) {
            Fetched::UnknownName => Err(ResolveError::MissingPackage {
                name: name.to_owned(),
                demanded: *ver,
                dependent: dependent.clone(),
            }),
            Fetched::Unoffered { best } => Err(ResolveError::UnsatisfiableBound {
                name: name.to_owned(),
                demanded: *ver,
                best,
                dependent: dependent.clone(),
            }),
            Fetched::Refused(message) => Err(ResolveError::Refused {
                name: name.to_owned(),
                version: *ver,
                message,
            }),
            Fetched::Found(provided) => {
                // content under another name or version is the demand
                // unserved, the load walk's same-miss rule
                if provided.manifest.name != name || provided.manifest.version != *ver {
                    return Err(ResolveError::MissingPackage {
                        name: name.to_owned(),
                        demanded: *ver,
                        dependent: dependent.clone(),
                    });
                }
                // the pin of the winning declared minimum validates the
                // recorded content identity
                if provided.content_hash != *pin {
                    return Err(ResolveError::HashMismatch {
                        name: name.to_owned(),
                        version: *ver,
                        pinned: *pin,
                        found: provided.content_hash,
                        dependent: dependent.clone(),
                        declarer: None,
                    });
                }
                Ok(ResolvedPackage {
                    version: *ver,
                    content_hash: *pin,
                    member_identity: provided.member_identity,
                    manifest: provided.manifest,
                    bundle: provided.bundle,
                    dir: None,
                })
            },
        },
        DemandRow::Path { dir, dependent: _ } => match fetch(name, Demand::Path { dir }) {
            Fetched::UnknownName | Fetched::Unoffered { .. } => Err(ResolveError::PathRefused {
                name: name.to_owned(),
                dir: dir.clone(),
                message: "the fetch answered a registry taxonomy for a path demand".to_owned(),
            }),
            Fetched::Refused(message) => Err(ResolveError::PathRefused {
                name: name.to_owned(),
                dir: dir.clone(),
                message,
            }),
            Fetched::Found(provided) => {
                if provided.manifest.name != name {
                    return Err(ResolveError::PathRefused {
                        name: name.to_owned(),
                        dir: dir.clone(),
                        message: format!("the package names itself `{}`", provided.manifest.name),
                    });
                }
                Ok(ResolvedPackage {
                    version: provided.manifest.version,
                    content_hash: provided.content_hash,
                    member_identity: provided.member_identity,
                    manifest: provided.manifest,
                    bundle: provided.bundle,
                    dir: Some(dir.clone()),
                })
            },
        },
    }
}

/// Recomputes every demand from the current selection: the root's manifest
/// plus each resolved package's own edges, so a version the settle moved
/// off carries none. The first declaration wins each name — the max
/// declared minimum for registry shapes, the first directory and the first
/// shape across declarers — and [`Settled`] reports the disagreements over
/// the picked selection.
fn demands_of(
    root: &Manifest,
    root_dir: &Path,
    resolved: &BTreeMap<String, ResolvedPackage>,
) -> BTreeMap<String, DemandRow> {
    let mut demands: BTreeMap<String, DemandRow> = BTreeMap::new();
    let mut record =
        |dependent: &str, declarer_dir: Option<&Path>, name: &str, bound: &DepBound| {
            if name == root.name {
                return;
            }
            match bound {
                DepBound::Pin { ver, hash } => match demands.get(name) {
                    Some(DemandRow::Path { .. }) => {},
                    Some(DemandRow::Registry { ver: seen, .. }) if seen >= ver => {},
                    _ => {
                        demands.insert(name.to_owned(), DemandRow::Registry {
                            ver: *ver,
                            pin: *hash,
                            dependent: dependent.to_owned(),
                        });
                    },
                },
                DepBound::Path { path } => {
                    if matches!(demands.get(name), Some(DemandRow::Registry { .. })) {
                        return;
                    }
                    // a served package carries no directory: the settled pass
                    // refuses the edge, and a path demand cannot resolve it
                    let Some(base) = declarer_dir else {
                        return;
                    };
                    if matches!(demands.get(name), Some(DemandRow::Path { .. })) {
                        return;
                    }
                    let dir = crate::dir::canonicalize_bare(&base.join(path));
                    demands.insert(name.to_owned(), DemandRow::Path {
                        dir,
                        dependent: dependent.to_owned(),
                    });
                },
            }
        };
    for (name, bound) in &root.deps {
        record(&root.name, Some(root_dir), name, bound);
    }
    for (name, package) in resolved {
        for (dep, bound) in &package.manifest.deps {
            record(name, package.dir.as_deref(), dep, bound);
        }
    }
    demands
}

/// The host's target triple, the spelling artifact selection matches
/// against: [`cfg_host_triple`], the whole spelling overridable through
/// the `DS_TARGET` variable — a musl-built toolchain folds to the gnu
/// spelling and must set `DS_TARGET`.
#[must_use]
pub fn host_triple() -> String {
    if let Ok(spelled) = std::env::var("DS_TARGET")
        && !spelled.is_empty()
    {
        return spelled;
    }
    cfg_host_triple()
}

/// The cfg-folded host spelling: arch-vendor-os with the ABI segment
/// defaulted (gnu on linux, msvc on windows). The physical host's triple
/// whatever `DS_TARGET` names — the text the loader's wrong-target hint
/// carries, where the override naming a foreign row is the failure to
/// explain.
#[must_use]
pub fn cfg_host_triple() -> String {
    let arch = if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "unknown"
    };
    let tail = if cfg!(target_os = "linux") {
        "unknown-linux-gnu"
    } else if cfg!(target_os = "windows") {
        "pc-windows-msvc"
    } else if cfg!(target_os = "macos") {
        "apple-darwin"
    } else {
        "unknown"
    };
    format!("{arch}-{tail}")
}

/// The declared target rows of one artifact model, one
/// `triple (blake3:hash)` per row in map order — the text a conflict
/// message carries beside the version.
fn targets_text(model: &ArtifactModel) -> String {
    model
        .targets
        .iter()
        .map(|(target, hash)| format!("{target} (blake3:{hash})"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Folds the graph's native artifacts over the settled resolution: the
/// root's manifest first, then every resolved package's in ascending
/// name order — only the versions the final graph resolved, so a
/// version a later demand moved off never pins. The first declarer of a
/// name records its whole model, and a later declarer's model must
/// equal it — the version beside every declared target row — one
/// identity per name, the dep walk's one-slot rule over exact pins
/// instead of declared minima.
#[allow(clippy::result_large_err)]
fn fold_artifacts(
    root: &Manifest,
    resolved: &BTreeMap<String, ResolvedPackage>,
) -> Result<BTreeMap<String, ArtifactModel>, ResolveError> {
    let mut folded: BTreeMap<String, (ArtifactModel, String)> = BTreeMap::new();
    let mut record = |dependent: &str,
                      artifacts: &BTreeMap<String, ArtifactModel>|
     -> Result<(), ResolveError> {
        for (name, bound) in artifacts {
            match folded.get(name) {
                Some((pinned, first)) if *pinned != *bound => {
                    return Err(ResolveError::ArtifactConflict {
                        name: name.clone(),
                        pinned: pinned.clone(),
                        found: bound.clone(),
                        dependent: first.clone(),
                        declarer: dependent.to_owned(),
                    });
                },
                Some(_) => {},
                None => {
                    folded.insert(name.clone(), (bound.clone(), dependent.to_owned()));
                },
            }
        }
        Ok(())
    };
    record(&root.name, &root.artifacts)?;
    for (name, package) in resolved {
        record(name, &package.manifest.artifacts)?;
    }
    Ok(folded
        .into_iter()
        .map(|(name, (bound, _))| (name, bound))
        .collect())
}

/// One name's settled demand: the shape and exact target its declarers
/// agree on, plus the first declarer (the refusal's subject).
#[derive(Clone, Debug)]
enum DemandRow {
    /// The registry demand: the max declared minimum and the winning
    /// declarer's content pin.
    Registry {
        /// The demanded version.
        ver: Version,
        /// The winning declarer's pin, validating the fetched content.
        pin: Hash128,
        /// The raising declarer.
        dependent: String,
    },
    /// The path demand: the resolved directory and the first declarer.
    Path {
        /// The dep's package directory.
        dir: PathBuf,
        /// The first declarer.
        dependent: String,
    },
}

impl DemandRow {
    /// The row a fetch of this demand lands on.
    fn selection(&self) -> Selection {
        match self {
            Self::Registry { ver, .. } => Selection::Version(*ver),
            Self::Path { dir, .. } => Selection::Dir(dir.clone()),
        }
    }

    /// The demand's first declarer: the subject a refusal about this
    /// demand names.
    fn dependent(&self) -> &str {
        match self {
            Self::Registry { dependent, .. } | Self::Path { dependent, .. } => dependent,
        }
    }

    /// The demand's whole identity for the settle's retry bookkeeping: a
    /// registry row carries its pin too, so one version demanded at two
    /// pins is two probes (the settled edge naming the one that counts).
    fn key(&self) -> DemandKey {
        match self {
            Self::Registry { ver, pin, .. } => DemandKey::Registry {
                ver: *ver,
                pin: *pin,
            },
            Self::Path { dir, .. } => DemandKey::Path(dir.clone()),
        }
    }
}

/// A name's selection: the exact version a registry demand settled on, or
/// the directory a path demand read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Selection {
    /// A registry-resolved row.
    Version(Version),
    /// A directory-resolved row.
    Dir(PathBuf),
}

impl core::fmt::Display for Selection {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Version(ver) => write!(f, "{ver}"),
            Self::Dir(dir) => write!(f, "{}", dir.display()),
        }
    }
}

/// One demand's whole identity: its selection plus a registry shape's pin.
/// A demand picked twice is demand feedback (a raise dropping the edge
/// that carried it lower) — usually a cycle's work, though a cycle riding
/// a transient edge can instead leave the fixed point at a selection no
/// settled edge demands, which the settled-vs-table check refuses.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum DemandKey {
    /// A registry demand.
    Registry {
        /// The demanded version.
        ver: Version,
        /// The winning declarer's content pin.
        pin: Hash128,
    },
    /// A path demand.
    Path(PathBuf),
}

/// The settled graph's edge replay.
struct Settled {
    /// The root package's name (a dep entry naming it records nothing —
    /// the cycle check refuses it as a graph edge).
    root: String,
    /// Each name's settled demand.
    demands: BTreeMap<String, DemandRow>,
    /// Every declared registry pin, keyed by the (name, version) it
    /// covers.
    pins: BTreeMap<(String, Version), (Hash128, String)>,
}

impl Settled {
    /// Records one dep bound over the settled selection: a registry pin
    /// records itself (one `(name, ver)` pinned at two hashes refuses); a
    /// path entry resolves against the declarer's directory (a declarer
    /// with none — a store- or registry-served package — refuses),
    /// agreeing with a prior identical path demand and refusing a
    /// different directory or the other shape. A bound naming the root
    /// package records nothing — the cycle check reads the final graph's
    /// edges, where the bound already appears.
    #[allow(clippy::result_large_err)]
    fn record(
        &mut self,
        dependent: &str,
        declarer_dir: Option<&Path>,
        name: &str,
        bound: &DepBound,
    ) -> Result<(), ResolveError> {
        if name == self.root {
            return Ok(());
        }
        match bound {
            DepBound::Pin { ver, hash } => {
                if let Some(DemandRow::Path {
                    dependent: first, ..
                }) = self.demands.get(name)
                {
                    return Err(ResolveError::MixedDemand {
                        name: name.to_owned(),
                        path: first.clone(),
                        pin: dependent.to_owned(),
                    });
                }
                let key = (name.to_owned(), *ver);
                match self.pins.get(&key) {
                    Some((pinned, first)) if *pinned != *hash => {
                        return Err(ResolveError::HashMismatch {
                            name: name.to_owned(),
                            version: *ver,
                            pinned: *pinned,
                            found: *hash,
                            dependent: first.clone(),
                            declarer: Some(dependent.to_owned()),
                        });
                    },
                    Some(_) => {},
                    None => {
                        self.pins.insert(key, (*hash, dependent.to_owned()));
                    },
                }
                let settled = self.demands.get(name);
                if !matches!(settled, Some(DemandRow::Registry { ver: seen, .. }) if *seen >= *ver)
                {
                    self.demands.insert(name.to_owned(), DemandRow::Registry {
                        ver: *ver,
                        pin: *hash,
                        dependent: dependent.to_owned(),
                    });
                }
            },
            DepBound::Path { path } => {
                if let Some(DemandRow::Registry {
                    dependent: first, ..
                }) = self.demands.get(name)
                {
                    return Err(ResolveError::MixedDemand {
                        name: name.to_owned(),
                        path: dependent.to_owned(),
                        pin: first.clone(),
                    });
                }
                let Some(base) = declarer_dir else {
                    return Err(ResolveError::OrphanPath {
                        name: name.to_owned(),
                        dependent: dependent.to_owned(),
                    });
                };
                // the canonical spelling compares directories whatever
                // relative path reached them, in the bare form the caller's
                // own spellings keep; a directory the platform
                // will not resolve keeps the lexical spelling and the
                // fetch reports the miss with its own words
                let joined = base.join(path);
                let dir = crate::dir::canonicalize_bare(&joined);
                match self.demands.get(name) {
                    Some(DemandRow::Path {
                        dir: seen,
                        dependent: first,
                    }) => {
                        if seen != &dir {
                            return Err(ResolveError::PathConflict {
                                name: name.to_owned(),
                                dir: seen.clone(),
                                dependent: first.clone(),
                                other: dir,
                                declarer: dependent.to_owned(),
                            });
                        }
                        // the same directory: the recorded demand
                        // already covers it
                        return Ok(());
                    },
                    Some(DemandRow::Registry { .. }) => unreachable!("the registry arm refused"),
                    None => {},
                }
                self.demands.insert(name.to_owned(), DemandRow::Path {
                    dir,
                    dependent: dependent.to_owned(),
                });
            },
        }
        Ok(())
    }
}

/// Refuses cross-package cycles over the final graph — the root's deps
/// plus every resolved manifest's deps, both shapes' edges alike,
/// neighbors in name order, an explicit stack (a long dep chain grows
/// the heap, not the call stack). The root itself is a node like any
/// other, so a dep naming it (from the root's own list or a resolved
/// manifest's) closes a cycle here; the root-dep of an unselected manifest
/// of a manifest the resolution did not select is not walked.
#[allow(clippy::result_large_err)]
fn refuse_cycles(
    root: &Manifest,
    resolved: &BTreeMap<String, ResolvedPackage>,
) -> Result<(), ResolveError> {
    let deps_of = |name: &str| -> Option<&BTreeMap<String, DepBound>> {
        if name == root.name {
            Some(&root.deps)
        } else {
            resolved.get(name).map(|pkg| &pkg.manifest.deps)
        }
    };
    // color by name: absent = unvisited, Some(false) = on the path,
    // Some(true) = done
    let mut done: BTreeMap<&str, bool> = BTreeMap::new();
    let mut path: Vec<&str> = Vec::new();
    let mut stack: Vec<(
        &str,
        std::collections::btree_map::Keys<'_, String, DepBound>,
    )> = Vec::new();
    done.insert(&root.name[..], false);
    path.push(&root.name[..]);
    stack.push((&root.name[..], root.deps.keys()));
    while let Some((name, neighbors)) = stack.last_mut() {
        let name: &str = name;
        if let Some(dep) = neighbors.next() {
            match done.get(dep.as_str()) {
                Some(false) => {
                    // the dep names a package on the path: report
                    // the cycle, repeated name first and last
                    let at = path
                        .iter()
                        .position(|entry| *entry == dep.as_str())
                        .expect("an on-path name is on the path");
                    let mut cycle: Vec<String> =
                        path[at..].iter().map(|entry| (*entry).to_owned()).collect();
                    cycle.push(dep.clone());
                    return Err(ResolveError::Cycle { cycle });
                },
                Some(true) => {},
                None => {
                    // every edge target other than the root was
                    // demanded, hence fetched and resolved
                    let deps = deps_of(dep).expect("an edge target is resolved");
                    done.insert(dep, false);
                    path.push(dep);
                    stack.push((dep, deps.keys()));
                },
            }
        } else {
            done.insert(name, true);
            stack.pop();
            path.pop();
        }
    }
    Ok(())
}
