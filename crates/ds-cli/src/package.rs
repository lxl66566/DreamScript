//! The package-run wiring behind `ds run` and `ds build`: a `ds.pkg`
//! beside the entry file turns the subcommand over that source into a
//! package run. The manifest resolves over the store's provider seam —
//! `$DS_REGISTRY` naming a registry (a local index root or a git remote
//! URL; the git client's snapshot clone serves the same verified
//! content-addressed fetches) fills the store's misses, no registry
//! meaning the installed rows alone answer — the graph's `[artifacts]`
//! libraries install content-addressed beside the bundles, and the
//! deps-first load walk serves the graph:
//! `@std` from the checked-in ambient artifact, every other linked name
//! from its package's single source member compiled in-process under the
//! package's link name, the graph's identities feeding the dep-list
//! writer so the artifacts pin the content they link. The light key
//! entry [`resolve_identities`] serves the cache probes — `ds info`'s
//! prefix tier, the LSP's linked surfaces — the resolved graph's key
//! inputs alone, the deps' identities — a non-`@std` dep's transitive
//! bundle identity, the reserved row's member identity — carried from the
//! provider seam (answered where the provider decoded each demanded
//! bundle — one pinned file per demand, never a store-wide scan — so
//! beyond the resolution walk itself a probe loads and decodes no dep
//! bundle),
//! stopping ahead of the artifact installs and the graph assembly the
//! run paths pay.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::SystemTime,
};

use anyhow::{Context, Result, anyhow, bail};
use ds_check::{ForeignEntry, ForeignKind, ImportGraph, ImportSurface, MemberSurface};
use ds_diag::{Diagnostic, ErrorCode, FileId, Files};
use ds_mod::{Hash128, Module};
use ds_parse::{EntryKind, ItemKind};
use ds_pkg::{
    Demand, Fetched, Manifest, Package, ProvidedPackage, ResolveError, Store, StoreProvider,
    Version, fetch_path, resolve,
};

use crate::{
    report::{self, ErrorFormat},
    source::{self, CompiledSource, Export, ExportKind, rebase_sig, rebase_span},
};

/// The manifest's file name inside a package root.
pub(crate) const MANIFEST_FILE: &str = ds_pkg::MANIFEST_FILE;

/// The entry file a package root spells: the member every verb composes
/// first, beside the manifest — the file `ds run` over the root runs,
/// `ds check` checks first, and the member set hangs off.
pub(crate) const ENTRY_FILE: &str = "main.ds";

/// One package member file: the member's path inside the package — the
/// display path the compile registers and the identity fold records —
/// and its text.
#[derive(Clone)]
pub(crate) struct Member {
    path: String,
    text: String,
}

/// The member identity a package root's cache keys fold — and the
/// reserved `@std` dep row, since every other dep row records the
/// bundle content hash instead — delegated to the ds-pkg fold so a
/// root's walked members and a dep's resolved bundle share one identity
/// definition: a single member's source hash, or the composed fold over
/// every member in ascending path order — one length-prefixed path and
/// text pair per member, so the composition is byte-stable and a member
/// rename or text edit changes it. The package-root caches fold the
/// same identity over the root's own members, so a sibling edit
/// re-keys them exactly as a dep's moved content re-keys the dep folds.
pub(crate) fn member_identity(members: &[Member]) -> Hash128 {
    ds_pkg::member_identity(
        members
            .iter()
            .map(|member| (member.path.as_str(), member.text.as_bytes())),
    )
    .expect("a walked member set carries at least one UTF-8 member")
}

/// One linked package's compiled module and member surfaces: the
/// module the load walk installs, and the exports a dependent's imports
/// validate against, in the package compile's own file space.
struct LinkedPackage {
    module: Module,
    members: Arc<[Member]>,
    exports: Vec<Export>,
    impls: Vec<ds_check::import::ImplFact>,
    inherent: Vec<ds_check::import::InherentFact>,
}

/// The graph one package run serves from: each resolved dependency's
/// member files, keyed by link name and held as one shared slice
/// (the memoized compile reads the same members, no second copy), the
/// dep identities the dep-list writer records, the graph's native
/// artifacts (installed content-addressed ahead of the walk), and the
/// compiled packages those identities pin, memoized by link name so a
/// package the walk and the surface builder both demand compiles once.
/// The graph's bindable artifact loads: the modules whose bytes load
/// and enumerate, beside each load that refused with its rendered reason.
type BoundLoads = (Vec<(String, ds_vm::BoundModule)>, Vec<(String, String)>);

/// One graph's member sets by link name. A resolved graph read every dep's
/// bundle up front (the resolution walk decoded them); the implicit `@std`
/// graph defers its one embedded bundle to the first linked-name demand, so
/// a session that imports no linked name never copies or validates the
/// member texts, and every later reader shares the one built set.
enum MemberSets {
    /// Every resolved dep's member set, link-name keyed.
    Resolved(Members),
    /// The implicit `@std` graph's member set: the default bundle's member
    /// texts, copied and validated on first demand.
    ImplicitStd(OnceLock<Arc<[Member]>>),
}

impl MemberSets {
    /// The member set of one link name.
    fn of(&self, name: &str) -> Option<&Arc<[Member]>> {
        match self {
            Self::Resolved(members) => members.get(name),
            Self::ImplicitStd(members) => (name == ds_stdlib::STD_PACKAGE_NAME)
                .then(|| members.get_or_init(default_std_members)),
        }
    }

    /// Whether the reserved `@std` package resolves on this graph,
    /// answered without building a deferred member set.
    fn declares_std(&self) -> bool {
        match self {
            Self::Resolved(members) => members.contains_key(ds_stdlib::STD_PACKAGE_NAME),
            Self::ImplicitStd(_) => true,
        }
    }
}

pub(crate) struct Graph {
    members: MemberSets,
    identities: BTreeMap<String, Hash128>,
    /// Each resolved dep's version by link name: the `name@version`
    /// strings the impl rows' identity stamps carry.
    versions: BTreeMap<String, String>,
    artifacts: BTreeMap<String, ds_pkg::ArtifactBound>,
    /// Every declared artifact over all its targets: the whole-table fold
    /// the host selection reads, and the map `ds bind --all` reports.
    all_artifacts: BTreeMap<String, ds_pkg::ArtifactModel>,
    /// Every directory a resolved path dep read from (the transitive
    /// closure, ascending): the extra watch roots a dev loop grows over
    /// the package tree.
    path_dirs: Vec<PathBuf>,
    /// The store the resolution served and the artifact installs landed
    /// in: the run path reopens it per demand (the bound libraries and
    /// their export enumerations read from here).
    store: Store,
    no_ambient: bool,
    /// How diagnostics and refusals render: the verb's flag, carried to
    /// every linked package compile the graph's walk drives.
    error_format: ErrorFormat,
    linked: RefCell<BTreeMap<String, Arc<LinkedPackage>>>,
    /// The link names currently compiling: a source-import cycle (a
    /// package importing itself or a chain of packages importing each
    /// other — edges the manifest `[deps]` graph's cycle refusal never
    /// sees) re-enters `linked` for a name whose memo entry does not
    /// exist yet, so this set is the recursion's only guard.
    in_progress: RefCell<BTreeSet<String>>,
}

/// The resolved graph's cache-key inputs: each resolved dep's link name
/// over the identity it is recorded at — a non-`@std` dep's transitive
/// bundle identity, the reserved `@std` row's member identity — and each
/// declared native artifact's name over its content pin — the maps the
/// script and prefix cache keys fold. [`resolve_identities`] answers
/// these alone, so a cache probe pays no dep bundle load, no artifact
/// install, and no graph assembly.
#[derive(Clone, Debug)]
pub(crate) struct GraphKeys {
    /// Each resolved dep's recorded identity.
    pub(crate) identities: BTreeMap<String, Hash128>,
    /// Each declared native artifact's content pin, name-keyed.
    pub(crate) artifact_pins: BTreeMap<String, Hash128>,
    /// The resolution the two folds above were read off: a path dep's
    /// declaring directory — the root a served member's recorded member
    /// paths join against — answers here, so no derived map carries it.
    /// A registry-served dep records none, its members living inside the
    /// installed bundle.
    pub(crate) resolved: Arc<ds_pkg::Resolved>,
}

impl PartialEq for GraphKeys {
    fn eq(&self, other: &Self) -> bool {
        self.identities == other.identities
            && self.artifact_pins == other.artifact_pins
            && dep_dirs(&self.resolved).eq(dep_dirs(&other.resolved))
    }
}

impl Eq for GraphKeys {}

/// Each resolved dep's link name beside its declaring directory, in name
/// order: the pair the memo compares so a path dep moved to another
/// directory re-addresses every surface it serves even though its
/// content identity — and every key map entry — holds.
fn dep_dirs(resolved: &ds_pkg::Resolved) -> impl Iterator<Item = (&str, Option<&Path>)> {
    resolved
        .deps()
        .iter()
        .map(|(name, package)| (name.as_str(), package.dir.as_deref()))
}

/// The resolution front `open` and [`resolve_identities`] share: the
/// manifest read, the store and registry wiring, and the MVS graph
/// resolution (each demand carrying the winning declarer's pin, so the
/// store serves the one pinned file per demand without scanning its
/// installed rows) — everything the two entries answer before they
/// part, the run paths continuing into the artifact installs, the
/// member retention, and the graph's compile machinery.
struct Front<'a> {
    /// The store the resolution served and the artifact installs land
    /// in.
    store: Store,
    /// The registry behind `$DS_REGISTRY`, filling the store's misses;
    /// `None` resolves the installed rows alone. The client is the
    /// caller's: a command resolution births its own, the dev loop's
    /// session rides the one client every round.
    registry: Option<&'a ds_pkg::RegistryClient>,
    /// The resolved graph.
    resolved: ds_pkg::Resolved,
}

/// Applies the `--target` spelling as the `DS_TARGET` override the
/// resolution reads: one write on the dispatch thread, ahead of every
/// command work that reads the variable.
pub(crate) fn apply_target_override(target: Option<&str>) {
    let Some(target) = target else {
        return;
    };
    // Safety: the subcommand entry runs before any thread spawns, and
    // this is the process's only write to the variable
    unsafe { std::env::set_var("DS_TARGET", target) };
}

/// The shared resolution front over the manifest beside `entry`:
/// `None` names a manifest-free entry, which stays the plain script the
/// existing paths serve.
///
/// # Errors
///
/// An unreadable or drifting manifest, an unresolvable cache root, and
/// every resolution refusal the store's own knowledge reports.
fn resolve_front<'a>(
    entry: &Path,
    error_format: ErrorFormat,
    registry: Option<&'a ds_pkg::RegistryClient>,
) -> Result<Option<Front<'a>>> {
    let Some(manifest_path) = manifest_beside(entry) else {
        return Ok(None);
    };
    let manifest = read_manifest(&manifest_path, error_format)?;
    if manifest.name == ds_stdlib::STD_PACKAGE_NAME {
        bail!(
            "`{}` is the reserved standard-library package name; a user package cannot be run, \
             built, or saved under it",
            ds_stdlib::STD_PACKAGE_NAME
        );
    }
    let Some(root) = ds_pkg::store::cache_root() else {
        bail!(
            "no cache root resolves ($DS_CACHE unset, no user cache directory); a package run \
             needs the package store below it"
        );
    };
    let store = Store::open(&root);
    // the base a path dep's relative directory resolves against: the
    // manifest's own directory, the declaring package's root
    let root_dir = manifest_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    // the registry client fills the store's misses — a local index or
    // a git remote's snapshot clone, its verified bundles installing
    // before they serve; no registry means the installed rows answer,
    // the store's own knowledge carrying the taxonomy. The reserved
    // `@std` name never reaches either: the default install answers it
    // ahead of the store and the registry, so the toolchain's package
    // owns the name whatever a row claims
    let resolved = if let Some(registry) = &registry {
        let mut provider =
            StoreProvider::with_remote(&store, |name, ver| registry.fetch(name, ver));
        resolve(&manifest, &root_dir, |name, demand| match demand {
            Demand::Registry { ver, pin } => default_std_or(&store, &mut provider, name, ver, pin),
            Demand::Path { dir } => path_demand(&store, name, dir),
        })
        .map_err(|error| refuse(&error, true, error_format))?
    } else {
        let mut provider = StoreProvider::cached(&store);
        resolve(&manifest, &root_dir, |name, demand| match demand {
            Demand::Registry { ver, pin } => default_std_or(&store, &mut provider, name, ver, pin),
            Demand::Path { dir } => path_demand(&store, name, dir),
        })
        .map_err(|error| refuse(&error, false, error_format))?
    };
    Ok(Some(Front {
        store,
        registry,
        resolved,
    }))
}

/// The per-dep member sets the run's graph retains, link-name keyed.
type Members = BTreeMap<String, Arc<[Member]>>;
/// The per-dep identities the dep-list writer records, link-name keyed:
/// each non-`@std` dep's transitive bundle identity, the reserved row's
/// member identity.
type Identities = BTreeMap<String, Hash128>;

/// Each resolved dep's member set, the run path's own fold: the members
/// the run's graph retains, read off each resolved dep's carried bundle
/// — the resolution walk decoded the bundle once at the provider seam
/// (its identities answered there), so this fold never loads the same
/// file from the store again.
///
/// # Errors
///
/// A dep whose bundle frames no source member, and one member that is
/// not UTF-8 text.
fn dep_members(resolved: &ds_pkg::Resolved) -> Result<Members> {
    let mut members = BTreeMap::new();
    for (name, package) in resolved.deps() {
        let package_members = members_of(name, &package.bundle)?;
        members.insert(name.clone(), package_members.into());
    }
    Ok(members)
}

/// The resolved graph's per-dep identities, link-name keyed, one value
/// for the light key entry and the run's graph alike: each dep's
/// transitive bundle identity — the content hash over its bundle bytes,
/// its own manifest's dep pins included — so a repin anywhere below a
/// dep re-keys every dependent's recorded row. A dep's member fold keys
/// nothing of the consumer's: two worlds compiled against different
/// transitive content can share one member fold and would then share a
/// cache entry. The reserved `@std` row keeps the bundle's member
/// identity, the hash the checked-in ambient artifact serves under.
fn identities_of(resolved: &ds_pkg::Resolved) -> Identities {
    resolved
        .deps()
        .iter()
        .map(|(name, package)| {
            let identity = if name == ds_stdlib::STD_PACKAGE_NAME {
                package.member_identity
            } else {
                package.content_hash
            };
            (name.clone(), identity)
        })
        .collect()
}

/// The resolved graph's dep versions, keyed by link name: the identity
/// strings (`name@version`) the link layering's diagnostics spell.
fn versions_of(resolved: &ds_pkg::Resolved) -> BTreeMap<String, String> {
    resolved
        .deps()
        .iter()
        .map(|(name, package)| (name.clone(), package.version.to_string()))
        .collect()
}

/// The resolved graph's cache-key inputs, the light entry: the same
/// manifest read and resolution `open` runs, the deps' identities read
/// off the seam (the provider folded them where it decoded each
/// bundle, so no dep bundle loads here), stopping ahead of the
/// native-artifact installs (each `[artifacts]` entry's
/// `ensure_artifact`, a cold artifact store behind a git registry
/// paying a snapshot clone) and the graph assembly the run paths add —
/// a cache probe (`ds info`'s prefix tier, the LSP's linked surfaces)
/// reads its key inputs without touching the artifacts or a dep's
/// bundle. `None` names a manifest-free entry.
///
/// # Errors
///
/// Every refusal `open` reports ahead of its artifact installs: an
/// unreadable or drifting manifest, an unresolvable cache root, and a
/// resolution refusal (a dep whose bundle folds no servable member set
/// included, the provider's own refusal).
pub(crate) fn resolve_identities(
    entry: &Path,
    error_format: ErrorFormat,
) -> Result<Option<GraphKeys>> {
    let registry = ds_pkg::RegistryClient::from_env();
    let Some(front) = resolve_front(entry, error_format, registry.as_ref())? else {
        return Ok(None);
    };
    let identities = identities_of(&front.resolved);
    let artifact_pins = artifact_pins_of(front.resolved.artifacts());
    Ok(Some(GraphKeys {
        identities,
        artifact_pins,
        resolved: Arc::new(front.resolved),
    }))
}

/// The fold domain of the resolution-input fingerprint, so a
/// fingerprint never shares a spelling with another blake3 use.
const FINGERPRINT_DOMAIN: &[u8] = b"dreamscript-resolution-inputs";

/// The content fingerprint of the input set the root's resolution
/// consumes: the manifest's bytes — the registry pins, the artifact
/// pins, and the path dep directories all live inside them — plus each
/// path dep directory's own package content hash over the same edges
/// resolution walks, nested path deps included. The LSP's
/// linked-surface memo compares this once per hover ahead of every
/// map read: a match stands on the memo, a mismatch re-resolves, and
/// no mtime is read. `None` names a manifest-free entry (or one whose
/// reads refuse) — the shape the memo re-probes per hover anyway.
pub(crate) fn resolution_fingerprint(entry: &Path) -> Option<Hash128> {
    let manifest_path = manifest_beside(entry)?;
    let bytes = fs::read(&manifest_path).ok()?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(FINGERPRINT_DOMAIN);
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(&bytes);
    if let Ok(manifest) = Manifest::parse(&String::from_utf8_lossy(&bytes), FileId::new(0)) {
        // the base a path dep's relative directory resolves against:
        // the manifest's own directory, the declaring package's root
        let declaring_root = manifest_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        fold_path_deps(
            &mut hasher,
            &manifest,
            &declaring_root,
            &mut BTreeSet::new(),
        );
    }
    let digest = hasher.finalize();
    let mut hash = [0u8; 16];
    hash.copy_from_slice(&digest.as_bytes()[..16]);
    Some(Hash128::new(hash))
}

/// The path-dep fingerprint memo's per-directory row: the stat
/// signature of the manifest and every member the walk admits — path,
/// mtime, byte length — and the content hash that signature pinned.
struct DirHash {
    stats: Vec<(PathBuf, SystemTime, u64)>,
    hash: Hash128,
}

/// The per-directory memo behind [`fold_path_deps`]: a directory whose
/// stat signature still matches answers its pinned content hash without
/// re-reading or re-hashing a byte, so a hover's fingerprint compare
/// stats the tree instead of reading it. The guard covers reads and
/// writes alone; the derive and the hash run outside it.
static DIR_HASHES: Mutex<BTreeMap<PathBuf, DirHash>> = Mutex::new(BTreeMap::new());

/// The package content hash of one path-dep directory, memoized on the
/// walk's stat signature: the manifest and every walked member statted
/// (no content read), a matching signature answering the pinned hash,
/// any drift re-deriving through the directory's own package build.
/// `None` mirrors [`ds_pkg::dir_package`]'s refusals — an unreadable
/// tree folds nothing, the caller's `continue`.
fn path_dep_hash(dir: &Path) -> Option<Hash128> {
    let stats = dir_stats(dir)?;
    {
        let memo = DIR_HASHES.lock().ok()?;
        if let Some(row) = memo.get(dir)
            && row.stats == stats
        {
            return Some(row.hash);
        }
    }
    let package = ds_pkg::dir_package(dir).ok()?;
    let hash = package.content_hash().ok()?;
    if let Ok(mut memo) = DIR_HASHES.lock() {
        memo.insert(dir.to_path_buf(), DirHash { stats, hash });
    }
    Some(hash)
}

/// The (path, mtime, length) rows of one directory's manifest and every
/// member the walk admits: the cheap signature the memo keys on — stats
/// alone, no content read. `None` when the tree's shape refuses (no
/// manifest, an unreadable entry), the caller's miss.
fn dir_stats(dir: &Path) -> Option<Vec<(PathBuf, SystemTime, u64)>> {
    let mut stats = Vec::new();
    let manifest = dir.join(MANIFEST_FILE);
    let meta = fs::metadata(&manifest).ok()?;
    stats.push((manifest, meta.modified().ok()?, meta.len()));
    for path in ds_pkg::walk_sources(dir).ok()? {
        let meta = fs::metadata(&path).ok()?;
        stats.push((path, meta.modified().ok()?, meta.len()));
    }
    Some(stats)
}

/// The path dep half of the resolution fingerprint: each directory's
/// package content hash — the content-addressed fold the path-dep
/// round keys the store by, so a dep source edit moves the
/// fingerprint — followed by the dep's own manifest's path edges
/// against the dep's own root, the same relative resolution the graph
/// walk applies. Each directory folds once, so a cycle the resolution
/// refuses cannot loop the fold; the per-directory hash rides the stat
/// memo ([`path_dep_hash`]), so an unchanged tree costs stats alone.
fn fold_path_deps(
    hasher: &mut blake3::Hasher,
    manifest: &Manifest,
    declaring_root: &Path,
    visited: &mut BTreeSet<PathBuf>,
) {
    for bound in manifest.deps.values() {
        let ds_pkg::DepBound::Path { path } = bound else {
            continue;
        };
        let dir = declaring_root.join(path);
        if !visited.insert(dir.clone()) {
            continue;
        }
        let Some(hash) = path_dep_hash(&dir) else {
            continue;
        };
        hasher.update(hash.as_bytes());
        // the dep's own manifest drives the nested walk: the raw bytes
        // parse to the same dep edges the framed bundle's canonical
        // member would, and only the deps map feeds the fold
        if let Ok(text) = fs::read_to_string(dir.join(MANIFEST_FILE))
            && let Ok(dep_manifest) = Manifest::parse(&text, FileId::new(0))
        {
            fold_path_deps(hasher, &dep_manifest, &dir, visited);
        }
    }
}

/// The package run `entry` shapes, when a manifest sits beside it:
/// `None` is the plain script the existing paths serve unchanged.
///
/// # Errors
///
/// An unreadable or drifting manifest, an unresolvable cache root, and
/// every resolution refusal the store's own knowledge reports.
pub(crate) fn open(
    entry: &Path,
    no_ambient: bool,
    error_format: ErrorFormat,
) -> Result<Option<Graph>> {
    let registry = ds_pkg::RegistryClient::from_env();
    open_with_registry(entry, no_ambient, error_format, registry.as_ref())
}

/// [`open`] over one caller-held registry client: the dev loop's seam,
/// the session's client riding every reload round instead of one client
/// per round (one snapshot clone per session, not one per round — pins
/// still re-verify by their own hash whatever client serves them).
///
/// # Errors
///
/// Every refusal [`open`] reports.
pub(crate) fn open_with_registry(
    entry: &Path,
    no_ambient: bool,
    error_format: ErrorFormat,
    registry: Option<&ds_pkg::RegistryClient>,
) -> Result<Option<Graph>> {
    let Some(front) = resolve_front(entry, error_format, registry)? else {
        return Ok(None);
    };
    // the graph's native artifacts install before the walk serves: each
    // declared library validated against its content pin and landing in
    // the store's artifact segment, a registry's storage filling misses
    // — the `[artifacts]` entries are dependencies like `[deps]`, an
    // unserved one an unsatisfied demand
    // the host selection answers nothing for an artifact that declares
    // no row for this host: the refusal names the declared triples here,
    // ahead of any compile, the missing rows never silently vanishing
    for (name, model) in front.resolved.all_artifacts() {
        let Some(artifact) = front.resolved.artifacts().get(name) else {
            let declared = model.targets.keys().cloned().collect::<Vec<_>>().join(", ");
            bail!(
                "artifact `{name}` {} declares no build for host triple `{}` (declared: \
                 {declared}); set --target or pin a manifest row for this host",
                model.ver,
                ds_pkg::host_triple()
            );
        };
        ensure_artifact(&front.store, front.registry, name, artifact)?;
    }
    let members = dep_members(&front.resolved)?;
    let identities = identities_of(&front.resolved);
    let versions = versions_of(&front.resolved);
    let artifacts = front.resolved.artifacts().clone();
    let all_artifacts = front.resolved.all_artifacts().clone();
    let path_dirs = front.resolved.path_dirs();
    Ok(Some(Graph {
        members: MemberSets::Resolved(members),
        identities,
        versions,
        artifacts,
        all_artifacts,
        path_dirs,
        store: front.store,
        no_ambient,
        error_format,
        linked: RefCell::new(BTreeMap::new()),
        in_progress: RefCell::new(BTreeSet::new()),
    }))
}

/// The folded native-artifact pins over one artifact map: each declared
/// library's name over its content pin, the pairs the cache keys fold.
fn artifact_pins_of(
    artifacts: &BTreeMap<String, ds_pkg::ArtifactBound>,
) -> BTreeMap<String, Hash128> {
    artifacts
        .iter()
        .map(|(name, bound)| (name.clone(), bound.hash))
        .collect()
}

/// The manifest beside one entry file — the entry's directory is the
/// package root; a source with no manifest beside it stays a plain
/// script.
pub(crate) fn manifest_beside(entry: &Path) -> Option<PathBuf> {
    let manifest = match entry.parent() {
        Some(parent) => parent.join(MANIFEST_FILE),
        None => PathBuf::from(MANIFEST_FILE),
    };
    manifest.is_file().then_some(manifest)
}

/// The parse reading every CLI path gives one file argument: a manifest
/// beside it — the package-member or package-root shape — reads the
/// library grammar; none makes it the bare script entry, whose
/// top-level statements fold into the synthesized `main`. `ds run`
/// answers through `open`'s manifest probe; `ds fmt` asks this
/// directly, so the same bytes parse one way everywhere — a plain
/// top-level `const` cannot read as a package declaration on one verb
/// and as the entry's folded `main` binding on another.
pub(crate) fn reads_as_script(entry: &Path) -> bool {
    manifest_beside(entry).is_none()
}

/// The package graph behind one root directory: a manifest at the root
/// resolves exactly like a run beside it, `None` a manifest-free root
/// (the caller's bare-script shape). The `ds test` walk's entry.
///
/// # Errors
///
/// Every refusal [`open`] reports.
pub(crate) fn open_root(
    root: &Path,
    no_ambient: bool,
    error_format: ErrorFormat,
) -> Result<Option<Graph>> {
    open(&root.join(MANIFEST_FILE), no_ambient, error_format)
}

/// The save-time compile gate over one package root: the same linked
/// compile a consumer's walk runs when it demands the saved package.
/// The manifest's own deps resolve over the store's knowledge (`ds
/// save` of a dep filling the row, a `$DS_REGISTRY` registry filling
/// the misses) and the walked members compile under the link name and
/// bundle identity the install reports, `main_required` waived the
/// linked-member way, the recorded imports validating against the same
/// graph. A producer whose members refuse — syntax, check, linearity,
/// the comptime fence, lowering, or a link its own graph cannot
/// resolve — refuses the save naming its own error, where without the
/// gate the refusal surfaced only when a consumer's link compile
/// failed. The native `[artifacts]` installs stay the run path's step
/// (the gate installs and fetches nothing), but the compile itself
/// enumerates a bound extern's library from the store — the export
/// table the extern's declaration validates against — so a bound
/// artifact absent from the local store refuses the save naming the
/// install, exactly the refusal a consumer's resolution carries.
///
/// # Errors
///
/// Every resolution refusal the manifest's graph reports, and every
/// pipeline failure the linked compile and its link validation report.
pub(crate) fn compile_for_save(
    root: &Path,
    name: &str,
    sources: &[(String, String)],
    identity: Hash128,
    error_format: ErrorFormat,
) -> Result<()> {
    let registry = ds_pkg::RegistryClient::from_env();
    let Some(front) = resolve_front(&root.join(MANIFEST_FILE), error_format, registry.as_ref())?
    else {
        return Ok(());
    };
    let graph = Graph {
        members: MemberSets::Resolved(dep_members(&front.resolved)?),
        identities: identities_of(&front.resolved),
        versions: versions_of(&front.resolved),
        artifacts: front.resolved.artifacts().clone(),
        all_artifacts: front.resolved.all_artifacts().clone(),
        path_dirs: front.resolved.path_dirs(),
        store: front.store,
        no_ambient: false,
        error_format,
        linked: RefCell::new(BTreeMap::new()),
        in_progress: RefCell::new(BTreeSet::new()),
    };
    let compiled = source::compile_linked(
        name,
        sources,
        identity,
        EntryKind::Package,
        false,
        false,
        graph.identities(),
        Some(&graph),
        None,
        None,
        error_format,
        source::BundleAfter::Drop,
    )?;
    validate_links(name, compiled.lowered.module().deps(), graph.identities())
}

/// The default `@std` bundle's source members, built on the first
/// linked-name demand: the tree's own package bytes — the same members
/// the default install serves into the content-addressed store when
/// package resolution demands the name — so a manifest-free resolution
/// needs no store row to serve the same content, and a run that imports
/// no linked name never copies or validates them.
fn default_std_members() -> Arc<[Member]> {
    members_of(ds_stdlib::STD_PACKAGE_NAME, &ds_stdlib::std_package())
        .expect("the default @std bundle frames its source members")
        .into()
}

/// The manifest-free run's implicit `@std` identity (the bare-specifier
/// switch): one row, the bundle's composed member identity — the same
/// ascending-path fold a store-resolved declaration records — so the
/// cache keys and the dep-list writer fold what a declaring graph's
/// `[deps]` row folds and an artifact the merged reading wrote never
/// serves.
pub(crate) fn implicit_std_identities() -> BTreeMap<String, Hash128> {
    BTreeMap::from([(
        ds_stdlib::STD_PACKAGE_NAME.to_owned(),
        ds_stdlib::STD_MEMBER_IDENTITY,
    )])
}

/// The bare script's implicit graph (the bare-specifier switch): a
/// manifest-free run resolves the reserved `@std` package ahead of its
/// own compile — the dep implicit, the same discipline a manifest's
/// `[deps]` row buys — so the script session composes the @std bodied
/// members back beside the shrunk core (the bare load-bearing migrated
/// names keep resolving and lowering) while its `@std` imports bind
/// members through the linked surface; a package compile over the same
/// graph registers the shrunk core, where a bare use of a migrated name
/// stays unknown. The bundle's members ride in-process at the generated
/// member identity, built on the first linked-name demand; a store root
/// never enters (a script runs with no cache at all).
pub(crate) fn implicit_std_graph(error_format: ErrorFormat) -> Graph {
    Graph {
        members: MemberSets::ImplicitStd(OnceLock::new()),
        identities: BTreeMap::from([(
            ds_stdlib::STD_PACKAGE_NAME.to_owned(),
            ds_stdlib::STD_MEMBER_IDENTITY,
        )]),
        versions: BTreeMap::from([(
            ds_stdlib::STD_PACKAGE_NAME.to_owned(),
            ds_stdlib::STD_PACKAGE_VERSION.to_owned(),
        )]),
        artifacts: BTreeMap::new(),
        all_artifacts: BTreeMap::new(),
        path_dirs: Vec::new(),
        // The implicit graph never lands an artifact install (its
        // artifact table is empty, so the bound-module walk reads no
        // store path), and Store::open touches nothing: the row rides
        // for the field the resolution path fills, rooted at the
        // process's cache root when one exists and never consulted
        // otherwise.
        store: ds_pkg::store::cache_root()
            .map_or_else(|| Store::open(Path::new("")), |root| Store::open(&root)),
        no_ambient: false,
        error_format,
        linked: RefCell::new(BTreeMap::new()),
        in_progress: RefCell::new(BTreeSet::new()),
    }
}

/// The bundle's source members (the reserved manifest member aside), in
/// ascending path order: one package serves one module composed of
/// every member file, so an empty package refuses — the module has
/// no trees to serve — and each member must read as UTF-8 text.
fn members_of(name: &str, bundle: &Package) -> Result<Vec<Member>> {
    let mut members = Vec::new();
    for (path, bytes) in bundle.members() {
        if path == ds_pkg::MANIFEST_MEMBER {
            continue;
        }
        let text = std::str::from_utf8(bytes)
            .with_context(|| format!("member `{path}` of `{name}` is not UTF-8"))?;
        members.push(Member {
            path: path.clone(),
            text: text.to_owned(),
        });
    }
    if members.is_empty() {
        bail!("package `{name}` carries no source member");
    }
    Ok(members)
}

/// Every .ds source below one root the member grammar admits, in walk
/// order — the ds-pkg member walk (the same walk a path dep's directory
/// package reads), delegating so a root's walked files and a dep's
/// bundle share one walk policy.
///
/// # Errors
///
/// An unreadable root or directory entry.
pub(crate) fn walk_sources(root: &Path) -> Result<Vec<PathBuf>> {
    ds_pkg::walk_sources(root).map_err(|error| anyhow!("{error}"))
}

/// The member files one `ds info` or `ds doc` target carries: the file
/// target itself, or every .ds source below a directory target in
/// ascending path order — the same walk `ds save` collects, so both
/// verbs read one member set off the worktree. The walk admits a .ds
/// link whose target sits inside the root, so two walked paths can name
/// one file: the aliased member joins once, and the rendered surface is
/// the package's own, never the walk's spelling echo.
///
/// # Errors
///
/// A missing target and a root holding no .ds source.
pub(crate) fn member_files(target: &Path) -> Result<Vec<PathBuf>> {
    if target.is_file() {
        return Ok(vec![target.to_path_buf()]);
    }
    anyhow::ensure!(target.exists(), "{} does not exist", target.display());
    let mut members = walk_sources(target)?;
    if members.is_empty() {
        bail!("{} holds no .ds source member", target.display());
    }
    members.sort();
    // The identity is the canonical file: two spellings of one file
    // (a link and its target, `.`-relieved paths) fold to one key, the
    // walk's own link discipline spelled the same way. A path that
    // refuses to resolve keeps its own spelling, its render never
    // silently dropping a walked member.
    let mut unique: Vec<PathBuf> = Vec::with_capacity(members.len());
    let mut keys: Vec<PathBuf> = Vec::with_capacity(members.len());
    for path in members {
        let key = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if keys.iter().any(|kept| kept == &key) {
            continue;
        }
        keys.push(key);
        unique.push(path);
    }
    Ok(unique)
}

/// The package root a directory target names: the `ds.pkg` inside
/// declares the package — the one resolution the run path's
/// manifest-beside rule composes and `ds bind` reads.
///
/// # Errors
///
/// A missing directory and a directory holding no ds.pkg.
pub(crate) fn package_root(path: &Path) -> Result<PathBuf> {
    anyhow::ensure!(path.exists(), "{} does not exist", path.display());
    anyhow::ensure!(
        path.join(MANIFEST_FILE).is_file(),
        "{} holds no ds.pkg; a directory target names a package root",
        path.display()
    );
    Ok(path.to_path_buf())
}

/// The entry file of one package root: `main.ds` beside the manifest,
/// the member the verbs compose first (the namespace's own statements
/// fold there, its declarations hang beside it as linked members).
///
/// # Errors
///
/// A root holding no main.ds.
pub(crate) fn root_entry(root: &Path) -> Result<PathBuf> {
    let entry = root.join(ENTRY_FILE);
    anyhow::ensure!(
        entry.is_file(),
        "{} holds no {}; a package root's entry rides beside its ds.pkg",
        root.display(),
        ENTRY_FILE
    );
    Ok(entry)
}

/// The member files one `ds check` root target carries: the entry first
/// (the member the run composes first), then every walked member beside
/// it in ascending path order — the same member set the package run and
/// `ds save` compose, one namespace.
///
/// # Errors
///
/// Every refusal [`walk_sources`] reports, and a root holding no
/// member beside its entry.
pub(crate) fn root_member_files(root: &Path, entry: &Path) -> Result<Vec<PathBuf>> {
    let mut members = vec![entry.to_path_buf()];
    for walked in walk_sources(root)? {
        if walked != entry {
            members.push(walked);
        }
    }
    members[1..].sort();
    Ok(members)
}

/// Every diagnostic of one refusal rendered into the error the CLI
/// prints: each diagnostic in the selected rendering concatenated — the
/// fold `ds info` and `ds doc` share over a target whose member refuses
/// to parse.
pub(crate) fn rendered_refusal(
    diags: &[Diagnostic],
    files: &Files,
    format: ErrorFormat,
) -> anyhow::Error {
    let text = diags
        .iter()
        .map(|diag| report::diagnostic_string(format, diag, files))
        .collect::<String>();
    anyhow::Error::new(report::RenderedRefusal::new(text))
}

/// The members one package-root entry carries (one package, one
/// namespace): a manifest-free entry stays the single member the
/// script rule always compiled — the manifest-free run path over the
/// implicit `@std` graph never sees a sibling — while a manifest beside
/// the entry composes the entry member and every sibling `walk_sources`
/// admits below the entry's directory, the same member set `ds save`
/// bundles and a dep-side compile serves. The entry member rides first
/// (its display path keeps the invoked spelling); the siblings follow in
/// ascending bundle-relative path order, each member's path the
/// bundle-relative spelling so the identity fold records the same
/// member set whatever path spelling invoked the entry.
///
/// # Errors
///
/// An unreadable entry, an unreadable root or sibling member, and a
/// sibling that is not UTF-8 text.
pub(crate) fn root_members(entry: &Path) -> Result<Vec<Member>> {
    let text = fs::read_to_string(entry).with_context(|| format!("reading {}", entry.display()))?;
    let path = entry
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let mut members = vec![Member { path, text }];
    if manifest_beside(entry).is_none() {
        return Ok(members);
    }
    let root = entry
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut siblings = Vec::new();
    for walked in walk_sources(root)? {
        let relative = walked
            .strip_prefix(root)
            .expect("the walk started at the root");
        let path = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if path == members[0].path {
            continue;
        }
        let text =
            fs::read_to_string(&walked).with_context(|| format!("reading {}", walked.display()))?;
        siblings.push(Member { path, text });
    }
    siblings.sort_by(|left, right| left.path.cmp(&right.path));
    members.append(&mut siblings);
    Ok(members)
}

/// The members one `ds test` entry composes: the test file as the script
/// entry beside the package's own members — the walk never lists
/// `tests/` — so the test reads the package's declarations in the one
/// namespace while every sibling test stays an independent entry.
/// A manifest-free root composes the test file alone, the bare-script
/// shape. The entry rides first; the walked members follow in ascending
/// bundle-relative path order, the identity fold deterministic.
///
/// # Errors
///
/// An unreadable test file, root, or member, and a member that is not
/// UTF-8 text.
pub(crate) fn test_members(root: &Path, test: &Path) -> Result<Vec<Member>> {
    let entry_text =
        fs::read_to_string(test).with_context(|| format!("reading {}", test.display()))?;
    let mut members = vec![Member {
        path: relative_path(root, test),
        text: entry_text,
    }];
    if !root.join(MANIFEST_FILE).is_file() {
        return Ok(members);
    }
    let mut walked = Vec::new();
    for member_file in walk_sources(root)? {
        let path = relative_path(root, &member_file);
        let member_text = fs::read_to_string(&member_file)
            .with_context(|| format!("reading {}", member_file.display()))?;
        walked.push(Member {
            path,
            text: member_text,
        });
    }
    walked.sort_by(|left, right| left.path.cmp(&right.path));
    members.append(&mut walked);
    Ok(members)
}

/// The `/`-separated path below the root, the bundle-relative spelling
/// the identity fold and the dep-side renderings record.
pub(crate) fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Reads and parses one manifest, rendering its DS4014 drift diagnostics
/// to stderr the way the source pipeline renders its own.
///
/// # Errors
///
/// An unreadable manifest, and the drift diagnostics the parse reports.
pub(crate) fn read_manifest(path: &Path, error_format: ErrorFormat) -> Result<Manifest> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut files = Files::new();
    let id = files.add_source(path.display().to_string(), &text);
    match Manifest::parse(&text, id) {
        Ok(manifest) => Ok(manifest),
        Err(diags) => {
            report::emit_diagnostics(error_format, &diags, &files);
            bail!(
                "the manifest does not parse ({} diagnostic(s))",
                diags.len()
            )
        },
    }
}

/// The diagnostics one resolution refusal reports: the classes the
/// error-code table documents mint their codes — a cross-package cycle
/// its DS4005, a refused path dep its DS4006 — the taxonomy's own
/// message riding verbatim, no span existing at the graph grain. The
/// classes with no code stay plain text.
fn refusal_diagnostics(error: &ResolveError) -> Vec<Diagnostic> {
    match error {
        ResolveError::Cycle { cycle } => vec![Diagnostic::error(
            ErrorCode::CrossPackageCycle,
            format!("cross-package dependency cycle: {}", cycle.join(" -> ")),
        )],
        ResolveError::PathRefused { name, dir, message } => vec![Diagnostic::error(
            ErrorCode::MissingDependency,
            format!("`{name}` at {}: {message}", dir.display()),
        )],
        _ => Vec::new(),
    }
}

/// The refusal for a resolution the installed store cannot finish: the
/// taxonomy's own message plus where the fill comes from — `ds save` or
/// a registry behind `$DS_REGISTRY` (a local index root or a git remote
/// URL). A registry that answered carries its own taxonomy in the
/// message, and a hard refusal (an index whose served bytes fail
/// verification, a remote the git client cannot clone) names its own
/// specifics already. A class the error-code table documents renders
/// through the diagnostic writer in the selected format, its code
/// attached.
fn refuse(error: &ResolveError, remote: bool, error_format: ErrorFormat) -> anyhow::Error {
    let diags = refusal_diagnostics(error);
    if !diags.is_empty() {
        let files = Files::new();
        return rendered_refusal(&diags, &files, error_format);
    }
    match error {
        ResolveError::MissingPackage { .. } | ResolveError::UnsatisfiableBound { .. }
            if !remote =>
        {
            anyhow!(
                "{error}; nothing fetches remotely — `ds save` installs the package into the \
                 store, or set $DS_REGISTRY to a registry index root or a git remote URL"
            )
        },
        _ => anyhow!("{error}"),
    }
}

/// One resolution demand with the reserved `@std` name answered by the
/// default install ahead of the store-backed provider: the toolchain's
/// own package owns the name, so neither an installed row nor a
/// registry's row can ever serve under it. Every other name falls to
/// the provider unchanged.
fn default_std_or<F>(
    store: &Store,
    provider: &mut StoreProvider<'_, F>,
    name: &str,
    ver: &Version,
    pin: Hash128,
) -> Fetched
where
    F: FnMut(&str, &Version) -> ds_pkg::Remote,
{
    if name == ds_stdlib::STD_PACKAGE_NAME {
        return default_std(store, ver);
    }
    provider.fetch(name, ver, pin)
}

/// The default `@std` install answering one `(name, version)` demand:
/// the tree's package serves exactly its own version (a demand above it
/// is the honest unsatisfiable bound naming what the tree offers) and
/// installs into the content-addressed store before it serves, so the
/// ordinary bundle validation, identity flow, and repeat-demand caching
/// all hold over the toolchain's bytes.
fn default_std(store: &Store, ver: &Version) -> Fetched {
    let package = ds_stdlib::std_package();
    let Ok(manifest) = package.manifest(FileId::new(0)) else {
        return Fetched::Refused(
            "the default @std bundle does not parse its own manifest member".to_owned(),
        );
    };
    if &manifest.version != ver {
        return Fetched::Unoffered {
            best: Some(manifest.version),
        };
    }
    let Ok(member_identity) = package.member_identity() else {
        return Fetched::Refused(
            "the default @std bundle does not fold its member identity".to_owned(),
        );
    };
    match store.install(&package) {
        Ok(content_hash) => Fetched::Found(ProvidedPackage {
            manifest,
            content_hash,
            member_identity,
            bundle: package,
        }),
        Err(error) => Fetched::Refused(format!(
            "the default @std package does not install into the store: {error}"
        )),
    }
}

/// One path demand answered from the directory: the reserved `@std`
/// name never takes the shape (the toolchain's own package owns the
/// name whatever a directory claims), every other name reading through
/// the provider's directory fetch — the source of truth the store only
/// caches beside.
fn path_demand(store: &Store, name: &str, dir: &Path) -> Fetched {
    if name == ds_stdlib::STD_PACKAGE_NAME {
        return Fetched::Refused(format!(
            "`{name}` is the reserved standard-library package name; the toolchain's own package \
             owns it and a path dep cannot take it"
        ));
    }
    fetch_path(store, dir)
}

/// One graph artifact's install: the store answers an installed identity
/// first — a validated library is never fetched again — a miss falls to
/// the registry's content-addressed artifact storage when one is
/// configured, and the fetched bytes install under the pin before they
/// serve. A missing artifact refuses the run before any compile: the
/// declared externs have no library behind them until the bytes land.
///
/// # Errors
///
/// A store read or write the platform refuses, and the missing-artifact
/// refusal naming the artifact, its pin, and where a fill comes from.
fn ensure_artifact(
    store: &Store,
    registry: Option<&ds_pkg::RegistryClient>,
    name: &str,
    artifact: &ds_pkg::ArtifactBound,
) -> Result<()> {
    match store.load_artifact(artifact.hash) {
        Ok(Some(_)) => return Ok(()),
        Ok(None) => {},
        Err(error) => return Err(anyhow!("{error}")),
    }
    let demand = format!(
        "artifact `{name}` {} for {} (blake3:{}) is not installed",
        artifact.ver, artifact.target, artifact.hash
    );
    match registry {
        None => bail!(
            "{demand}; nothing fetches it — set $DS_REGISTRY to a registry whose artifact storage \
             serves the library by its content hash"
        ),
        Some(registry) => match registry.fetch_artifact(artifact.hash) {
            ds_pkg::ArtifactFetch::Found(bytes) => store
                .install_artifact(artifact.hash, &bytes)
                .map_err(|error| anyhow!("{error}")),
            ds_pkg::ArtifactFetch::Absent => {
                bail!("{demand}; the registry holds no library under that identity")
            },
            ds_pkg::ArtifactFetch::Refused(message) => bail!("{demand}; {message}"),
        },
    }
}

impl Graph {
    /// The link-name identities the dep-list writer records: each
    /// resolved name at the transitive bundle identity of the module the
    /// walk serves for it (the reserved `@std` row at the ambient
    /// bundle's member identity).
    pub(crate) fn identities(&self) -> &BTreeMap<String, Hash128> {
        &self.identities
    }

    /// Every directory a resolved path dep read from: the transitive
    /// path closure in ascending order — the watch roots a dev loop
    /// adds beside the package tree.
    pub(crate) fn path_dirs(&self) -> &[PathBuf] {
        &self.path_dirs
    }

    /// The graph's folded native artifacts, name-keyed: each declared
    /// library's bound (version, target, content pin) over the artifact
    /// identity the run already installed — the `ds bind` face reads
    /// these and the source-level extern consumption seam will address
    /// them.
    pub(crate) fn artifacts(&self) -> &BTreeMap<String, ds_pkg::ArtifactBound> {
        &self.artifacts
    }

    /// The graph's declared artifacts over every target, name-keyed: the
    /// whole-table fold `ds bind --all` reports.
    pub(crate) fn all_artifacts(&self) -> &BTreeMap<String, ds_pkg::ArtifactModel> {
        &self.all_artifacts
    }

    /// The graph's native-artifact pins the cache keys fold: each
    /// declared library's name over the content identity the run
    /// installed — the artifact map reduced to the pairs the keys fold.
    pub(crate) fn artifact_pins(&self) -> BTreeMap<String, Hash128> {
        artifact_pins_of(&self.artifacts)
    }

    /// The memoized linked packages' compiled modules, in name order:
    /// each demanded name at its recorded identity with its module — the
    /// shared compiled-dep tier a build fills without a walk, since the
    /// compile demanded every imported package's surfaces and the memo
    /// holds exactly the demand set the walk would raise.
    pub(crate) fn linked_modules(&self) -> Vec<(String, Hash128, Module)> {
        self.linked
            .borrow()
            .iter()
            .map(|(name, package)| (name.clone(), self.identities[name], package.module.clone()))
            .collect()
    }

    /// The graph's bindable artifacts: each resolved `[artifacts]`
    /// library whose bytes load and enumerate installs under its manifest
    /// name — the native module a bound extern's pool constant addresses
    /// — beside the loads that refused, each with its reason. A library
    /// nothing binds never installs and the run proceeds; a module whose
    /// pool addresses a refused load gets the honest unresolved-callee
    /// refusal, the recorded reason naming the cause.
    pub(crate) fn bound_modules(&self) -> BoundLoads {
        let mut modules = Vec::new();
        let mut refused = Vec::new();
        for (name, artifact) in &self.artifacts {
            let path = self.store.artifact_path(artifact.hash);
            let bound = (|| {
                // the bytes validate by their own hash before the host
                // loader maps them
                let bytes = self
                    .store
                    .load_artifact(artifact.hash)
                    .map_err(|error| anyhow!("{error}"))?
                    .with_context(|| {
                        format!("artifact `{name}` {} is not installed", artifact.ver)
                    })?;
                let library = ds_ffi::Library::open(&path).map_err(|error| {
                    anyhow!(
                        "{error}; the artifact declares the target `{}`, and a library built for \
                         another triple is among the refusals (the host triple is `{}`)",
                        artifact.target,
                        ds_pkg::cfg_host_triple()
                    )
                })?;
                ds_vm::BoundModule::bind(library, &bytes)
                    .with_context(|| format!("artifact `{name}` does not bind"))
            })();
            match bound {
                Ok(module) => modules.push((name.clone(), module)),
                Err(error) => refused.push((name.clone(), format!("{error:#}"))),
            }
        }
        (modules, refused)
    }

    /// Installs the graph's bindable artifacts into a VM registry —
    /// the run path's own step, ahead of the module installs whose pool
    /// validation resolves a bound extern's constant against the bound
    /// tables exactly like a platform's served ops. Answers the loads
    /// that refused, each artifact with its reason.
    pub(crate) fn install_bound(
        &self,
        registry: &mut ds_vm::ModuleRegistry,
    ) -> Vec<(String, String)> {
        let (modules, refused) = self.bound_modules();
        for (name, module) in modules {
            registry.install_bound(&name, module);
        }
        refused
    }

    /// Whether the graph resolved the reserved `@std` package: the
    /// library-boundary un-merge's per-graph ambient shape — a declaring
    /// graph compiles over the shrunk ambient core (the migrated members
    /// bind through the linked surface), every other registration the
    /// merged ambient.
    pub(crate) fn declares_std(&self) -> bool {
        self.members.declares_std()
    }

    /// One linked package's compiled module and exports, memoized by
    /// link name: the package's members compose one module under the link
    /// name at the recorded identity, its own imports validating and
    /// binding against this same graph, dependencies first. A name the
    /// graph never resolved answers `None`. `dep_dsi` is the
    /// linked-member `.dsi` tier the compile persists beside its dsmod
    /// when the script-mode run path asked for it.
    ///
    /// # Errors
    ///
    /// Every pipeline failure the package's compile reports, the
    /// validation refusal of its recorded imports, and the cycle refusal
    /// of a source import that re-links a package already compiling.
    fn linked(
        &self,
        name: &str,
        dep_dsi: Option<&crate::run_cache::RunCache>,
    ) -> Result<Option<Arc<LinkedPackage>>> {
        if let Some(package) = self.linked.borrow().get(name) {
            return Ok(Some(Arc::clone(package)));
        }
        let Some(members) = self.members.of(name) else {
            return Ok(None);
        };
        // The in-progress guard: compiling this package walks its own
        // imports' surfaces through the same `linked`, so a name
        // re-entered here closes a source-import cycle and refuses
        // instead of recursing without bound.
        if !self.in_progress.borrow_mut().insert(name.to_owned()) {
            bail!(
                "cross-package import cycle: `{name}` source-imports itself, directly or through \
                 other linked packages"
            );
        }
        let outcome = self.compile(name, members, dep_dsi);
        self.in_progress.borrow_mut().remove(name);
        let compiled = outcome?;
        let package = Arc::new(LinkedPackage {
            module: compiled.lowered.into_module(),
            members: Arc::clone(members),
            exports: compiled.exports,
            impls: compiled.impls,
            inherent: compiled.inherent,
        });
        self.linked
            .borrow_mut()
            .insert(name.to_owned(), Arc::clone(&package));
        Ok(Some(package))
    }

    /// One linked package's compile, the guarded body of [`Graph::linked`]:
    /// every fallible step runs inside, so the guard comes off on the
    /// failure path too and a refusal never pins a name as compiling.
    ///
    /// # Errors
    ///
    /// Every pipeline failure the package's compile reports, and the
    /// validation refusal of its recorded imports.
    fn compile(
        &self,
        name: &str,
        members: &[Member],
        dep_dsi: Option<&crate::run_cache::RunCache>,
    ) -> Result<CompiledSource> {
        // the module header carries the identity the consumer's row pins:
        // a non-`@std` dep's transitive bundle identity, so a module built
        // against another transitive world has another header and no cache
        // entry answers both
        let identity = self.identities[name];
        let sources: Vec<(String, String)> = members
            .iter()
            .map(|member| (member.path.clone(), member.text.clone()))
            .collect();
        let compiled = source::compile_linked(
            name,
            &sources,
            identity,
            EntryKind::Package,
            false,
            self.no_ambient,
            &self.identities,
            Some(self),
            None,
            dep_dsi,
            self.error_format,
            source::BundleAfter::Drop,
        )?;
        validate_links(name, compiled.lowered.module().deps(), &self.identities)?;
        Ok(compiled)
    }

    /// One load-walk demand. A graph that resolved the `@std` package
    /// serves its compiled module through the ordinary linked path;
    /// otherwise `@std` serves the checked-in ambient artifact — the
    /// merged-ambient reading's demands, the identity the writer records
    /// for the ambient. Any other name serves its linked package's
    /// module, compiled in process under the link name, its own recorded
    /// imports validated against the same graph. A demand nothing
    /// resolves answers `None`, the walk's provider miss. `dep_dsi` is
    /// the linked-member `.dsi` tier the compile persists beside its
    /// dsmod; `None` (the dev watch round) writes the module alone.
    ///
    /// # Errors
    ///
    /// Every pipeline failure the package's compile reports, and the
    /// validation refusal of its recorded imports.
    pub(crate) fn serve(
        &self,
        name: &str,
        dep_dsi: Option<&crate::run_cache::RunCache>,
    ) -> Result<Option<Module>> {
        if name == crate::ambient_dsmod::AMBIENT_MODULE_NAME && !self.declares_std() {
            // The walk serves the same once-per-process park the splice
            // serves (the identity-validated resident), cloning its own
            // module out — a drifted artifact refuses here with the same
            // miss the splice's callers fall back from.
            let module = crate::ambient_dsmod::resident()
                .context("the checked-in ambient artifact does not verify")?;
            return Ok(Some((*module).clone()));
        }
        // A declaring graph's `@std` demand at the bundle's member
        // identity — the row the dep-list writer records — serves the
        // checked-in bundle dsmod ahead of the linked compile, the cold
        // dep fill's fresh analyze-and-lower cut to a validating decode.
        // A drifted artifact refuses here with the same miss the compile
        // would answer; the walk's own checks judge the served bytes.
        if name == ds_stdlib::STD_PACKAGE_NAME
            && self.declares_std()
            && self.identities.get(name) == Some(&ds_stdlib::STD_MEMBER_IDENTITY)
        {
            let module = crate::std_dsmod::resident()
                .context("the checked-in @std bundle artifact does not verify")?;
            // the dep `.dsi` tier back-fills from the checked-in prefix:
            // the artifact's bytes are the fresh compile's own write (the
            // drift gate pins them equal), so the walk's back-fill
            // re-lands a lost prefix without the compile it used to pay.
            // Every failure inside is silent, the cache discipline's way.
            if let Some(tier) = dep_dsi
                && !tier.dep_dsi_serves(name, ds_stdlib::STD_MEMBER_IDENTITY)
                && let Some(path) = tier.dep_dsi_path(name, ds_stdlib::STD_MEMBER_IDENTITY)
            {
                crate::run_cache::write_atomic(&path, ds_stdlib::std_dsi_bytes());
                // the back-fill lands in a counted tier, so it rides the
                // tally like any store: unnoted, the ~120 KiB write would
                // sit outside the budget until some later crossing sweep
                // recounted the store
                tier.note_write(&path);
                // the back-fill lands in a counted tier, so it rides the
                // tally like any store: unnoted, the ~120 KiB write would
                // sit outside the budget until some later crossing sweep
                // recounted the store
            }
            return Ok(Some((*module).clone()));
        }
        Ok(self
            .linked(name, dep_dsi)?
            .map(|package| package.module.clone()))
    }

    /// The import surfaces one compile's trees bind through: one
    /// [`ImportSurface`] per import declaration the graph serves, keyed
    /// by the declaration's span. `@std` follows the ambient `shape` the
    /// compile registers: the shrunk core binds its selections through
    /// the linked surface (the declarations the core lacks), every
    /// merged registration keeps the merged-ambient reading (its
    /// selections validate against the compile unit's merged namespace,
    /// the ambient's own behavior, and the `@std/<module>` segment must
    /// name a public module of the reserved package). A linked package's
    /// import serves the named members' exported entries with the link
    /// position a call lowering addresses — the positions the dep-list
    /// writer records, so both derive from the same first-occurrence
    /// walk. A `pub import` re-export's origin package joins the same
    /// walk after the source's own names, so a transitive entry's FuncRef
    /// addresses the origin's dep slot, and every re-exporter on the
    /// selected chain joins beside it, so the chain's own impl rows
    /// ride under their own dep slots; the recorded order rides the
    /// graph for the dep-list writer to reuse. An import nothing links
    /// gains no entry and stays declarative.
    pub(crate) fn surfaces(
        &self,
        files: &mut dyn ds_diag::LinkFiles,
        asts: &[Arc<ds_parse::Ast>],
        ambient_files: usize,
        shape: ds_stdlib::AmbientShape,
        dep_dsi: Option<&crate::run_cache::RunCache>,
    ) -> Result<ImportGraph> {
        let mut imports = ImportGraph::new();
        // The first-occurrence link positions: exactly the dep-list
        // writer's walk, so a linked entry's position names the dep slot
        // its FuncRef addresses. The order vector mirrors the map's
        // insertion sequence — the walk the graph records below.
        let mut positions: HashMap<String, u32> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        for ast in &asts[ambient_files..] {
            for block in &ast.blocks {
                for item in &block.items {
                    let ItemKind::Import(import) = &item.kind else {
                        continue;
                    };
                    if !source::import_held(import) {
                        continue;
                    }
                    let name = source::import_link_name(import);
                    if !positions.contains_key(&name) {
                        let next =
                            u32::try_from(positions.len()).expect("link position count fits u32");
                        positions.insert(name.clone(), next);
                        order.push(name);
                    }
                }
            }
        }
        for ast in &asts[ambient_files..] {
            for block in &ast.blocks {
                for item in &block.items {
                    let ItemKind::Import(import) = &item.kind else {
                        continue;
                    };
                    if !source::import_held(import) {
                        continue;
                    }
                    let surface = self.surface_of(
                        files,
                        import,
                        &mut positions,
                        &mut order,
                        ambient_files,
                        shape,
                        dep_dsi,
                    )?;
                    imports.add(import.span, surface);
                }
            }
        }
        // the run's bound artifacts join the graph: each resolved
        // `[artifacts]` library a walked source's extern binds enumerates
        // into the fold in export order — the table a bound extern's
        // declaration validates against and the VM install binds below.
        // An artifact nothing binds enumerates nothing: a library the
        // host never loads costs the compile its export read never; an
        // artifact a bind names reads its installed library's export
        // table from this store, so a locally-absent artifact refuses
        // the compile here
        let mut binds = BTreeSet::new();
        for ast in &asts[ambient_files..] {
            for block in &ast.blocks {
                for item in &block.items {
                    if let ItemKind::ExternFn(f) = &item.kind
                        && let Some(bind) = &f.bind
                    {
                        binds.insert(bind.name.clone());
                    }
                }
            }
        }
        // a consumed linked extern's call lowers in this compile against
        // the declaring package's own pinned library: the surface entry's
        // stored signature carries the bind target, so the dep-declared
        // artifact enumerates here beside the walked sources' own binds
        for name in imports.bind_names() {
            binds.insert(name.to_owned());
        }
        for name in binds {
            let Some(artifact) = self.artifacts.get(&name) else {
                continue;
            };
            let bytes = self
                .store
                .load_artifact(artifact.hash)
                .map_err(|error| anyhow!("{error}"))?
                .with_context(|| format!("artifact `{name}` {} is not installed", artifact.ver))?;
            let symbols = ds_ffi::enumerate(&bytes)
                .with_context(|| format!("artifact `{name}`'s export tables refuse to read"))?;
            imports.add_artifact(&name, symbols);
        }
        imports.set_link_order(order);
        Ok(imports)
    }

    /// One import declaration's surface: a compile registering the shrunk
    /// core over a graph that resolved the `@std` package serves its
    /// linked members (the ambient core member plus the migrated members'
    /// own source — the declarations the shrunk ambient lacks, binding
    /// through the linked surface), otherwise `@std` keeps the
    /// merged-ambient reading (the compile unit's ambient namespace
    /// serves, no graph link), and every other name serves its linked
    /// package's selected members — no entry-shaped [`ImportSurface`] for
    /// an import nothing serves, the `NoSuchMember` variant the linked
    /// package that lacks the named member, so the refusal names the
    /// selector. A re-exported entry
    /// (`pub import` upstream) binds its ORIGIN package's position —
    /// assigned here in first-occurrence order after the source's own
    /// names — so the call lowering addresses the module whose table
    /// holds the body, and each re-exporter on the selected entry's
    /// chain folds its own impl and inherent rows under its own
    /// position, so a dispatch over the re-exported declarations
    /// serves the chain's rows like the origin's.
    #[allow(clippy::too_many_lines)]
    fn surface_of(
        &self,
        files: &mut dyn ds_diag::LinkFiles,
        import: &ds_parse::ImportDecl,
        positions: &mut HashMap<String, u32>,
        order: &mut Vec<String>,
        ambient_files: usize,
        shape: ds_stdlib::AmbientShape,
        dep_dsi: Option<&crate::run_cache::RunCache>,
    ) -> Result<ImportSurface> {
        let name = source::import_link_name(import);
        // The merged registration binds the compile's own names, so a
        // selection there validates against that namespace: linking the
        // reserved package off a graph that resolved it would demand the
        // shrunk core the compile never registers and refuse every
        // `@std/<member>` spelling. The module segment still names a
        // public module of the reserved package, so an unknown segment
        // refuses at the import.
        let std_linked = shape == ds_stdlib::AmbientShape::Core && self.declares_std();
        if name == ds_stdlib::STD_PACKAGE_NAME && !std_linked {
            if ambient_files == 0 {
                return Ok(ImportSurface::NoSuchMember {
                    member: "std".into(),
                });
            }
            if let Some(segment) = ds_stdlib::std_module_segment(import)
                && ds_stdlib::std_module(segment).is_none()
            {
                return Ok(ImportSurface::NoSuchModule {
                    module: segment.to_owned(),
                });
            }
            return Ok(ImportSurface::Merged {
                member: FileId::new(0),
            });
        }
        let Some(position) = positions.get(&name).copied() else {
            return Ok(ImportSurface::NoSuchMember { member: name });
        };
        // The member selector: the at-sigil path's segments after the
        // link stem name member files; a bare path links whole. The
        // reserved package spells its public modules: the segment
        // translates through the module table to the bundle member
        // carrying the declarations, so the selection grain is that
        // member's exports. A segment the table does not carry is the
        // linked package's missing member, named as spelled.
        let selector = if import.path.at_sign && import.path.segments.len() > 1 {
            Some(&import.path.segments[1])
        } else {
            None
        };
        let std_pkg = name == ds_stdlib::STD_PACKAGE_NAME;
        let std_member = match (std_pkg, selector) {
            (true, Some(segment)) => match ds_stdlib::std_module(segment.name.as_str()) {
                Some(module) => Some(module.file),
                None => {
                    return Ok(ImportSurface::NoSuchMember {
                        member: segment.name.clone(),
                    });
                },
            },
            _ => None,
        };
        let Some(package) = self.linked(&name, dep_dsi)? else {
            return Ok(ImportSurface::NoSuchMember { member: name });
        };
        let mut rebase: HashMap<FileId, FileId> = HashMap::new();
        // The selected members' bundle-relative paths to their dep-side
        // file ids: the template rows' declaring file names the
        // dep compile's own registry, matched back through the path
        // the row spells (the entry member's display is the invoking
        // path, so the match is by suffix).
        let mut member_files: HashMap<&str, FileId> = HashMap::new();
        // The members the selector names: one file's stem, or the whole
        // package when the path links it whole. The package compiles one
        // module either way; the selector narrows the validation grain.
        // Registration order inside the package compile: the ambient
        // first, then each member in the same order — the `@std` package
        // the exception, its member compiled with no ambient ahead of it
        // — so member `at` registered at `at + package_ambient_files`.
        let package_ambient_files = source::package_ambient_files(self.no_ambient, &name);
        let mut selected = false;
        for (at, member) in package.members.iter().enumerate() {
            let stem = member
                .path
                .rsplit_once('.')
                .map_or(member.path.as_str(), |(stem, _)| stem);
            let names_member = match std_member {
                Some(file) => member.path == file,
                None => selector.is_none_or(|selector| stem == selector.name),
            };
            if names_member {
                selected = true;
                let old = FileId::new(
                    u32::try_from(at + package_ambient_files).expect("file count fits u32"),
                );
                let display = format!("@{}/{}", name.trim_start_matches('@'), member.path);
                let new = files.link_source(&display, &member.text);
                rebase.insert(old, new);
                member_files.insert(member.path.as_str(), old);
            }
        }
        if let (false, Some(member)) = (selected, selector) {
            return Ok(ImportSurface::NoSuchMember {
                member: member.name.clone(),
            });
        }
        // The registered members' exports compose the surface: an export
        // whose defining span names a member the selector skipped never
        // enters (a selector's grain; a re-export's defining span IS the
        // `pub import` row's, so it names the member the same way). A
        // re-exported export links its origin package's position — one
        // this walk assigns in first-occurrence order, the position the
        // entry's FuncRef addresses — while a direct member links the
        // imported package itself. The linked module's tag-table rows
        // ride beside them — the shared tag mapping's identity, seeded
        // into the consuming compile's own table at lowering.
        let mut entries = Vec::new();
        // The chain packages whose own rows the impl fold below serves,
        // in first-occurrence order: every origin the selected exports
        // named and every re-exporter on its chain. An origin none of
        // the selected exports names stays out, so a selector's narrow
        // grain keeps the unselected members' impl rows out too.
        let mut row_sources: Vec<String> = Vec::new();
        for export in &package.exports {
            let old = export.decl_span.file;
            if !rebase.contains_key(&old) {
                continue;
            }
            let origin = export.origin.clone();
            let link = if let Some(link) = origin.as_deref().and_then(|name| positions.get(name)) {
                *link
            } else if let Some(name) = origin.as_deref() {
                let link = u32::try_from(positions.len()).expect("link position count fits u32");
                positions.insert(name.to_owned(), link);
                order.push(name.to_owned());
                link
            } else {
                position
            };
            entries.push(ForeignEntry {
                name: export.name.clone(),
                vis: export.vis,
                kind: match export.kind {
                    ExportKind::Fn => ForeignKind::Fn,
                    ExportKind::Binding => ForeignKind::Binding,
                    ExportKind::Type => ForeignKind::Type,
                },
                generic: export.generic,
                defaulted: export.defaulted,
                decl_span: rebase_span(export.decl_span, &rebase),
                sig: export.sig.as_ref().map(|sig| rebase_sig(sig, &rebase)),
                row: export.row,
                caps: export.caps,
                value: export.value.clone(),
                ty: export.ty.as_ref().map(|fact| match &**fact {
                    // a trait's member rows carry written signatures, so
                    // the rebase walks them like the fn rows' own
                    ds_check::TypeFact::Trait(trait_fact) => {
                        let members = trait_fact
                            .members
                            .iter()
                            .map(|member| ds_check::import::TraitMemberFact {
                                name: member.name.clone(),
                                span: rebase_span(member.span, &rebase),
                                sig: rebase_sig(&member.sig, &rebase),
                                default_func: member.default_func,
                            })
                            .collect();
                        Arc::new(ds_check::TypeFact::Trait(ds_check::import::TraitFact {
                            members,
                            sealed: trait_fact.sealed,
                            supers: trait_fact.supers.clone(),
                        }))
                    },
                    _ => Arc::clone(fact),
                }),
                link,
                origin: origin.clone(),
                via: origin.as_deref().map(|_| position),
                func: export.func,
                std: std_pkg,
            });
            if let Some(origin) = origin.as_deref()
                && !row_sources.iter().any(|seen| seen == origin)
            {
                row_sources.push(origin.to_owned());
            }
            // The re-export chain's intermediate packages — each hop
            // the direct re-exporter the entry's origin composed over —
            // join the fold under their own link positions, so the dep
            // list carries them and their rows dispatch. The walk reads
            // each hop's own export of the same name for the next hop,
            // so exactly the chain the selected export named folds; a
            // hop already holding a link position (its own import row,
            // or an origin the entry pass positioned) adds no new
            // position — its rows ride that position's own surface —
            // but the walk still drills through it so the deeper hops
            // fold here.
            if let Some(origin) = origin.as_deref()
                && export.via.is_some()
            {
                let mut walked: Vec<String> = Vec::new();
                let mut hop = export.via.clone();
                while let Some(hop_name) = hop.as_deref()
                    && hop_name != origin
                    && hop_name != name
                    && !walked.iter().any(|seen| seen == hop_name)
                {
                    walked.push(hop_name.to_owned());
                    if !positions.contains_key(hop_name) {
                        let link =
                            u32::try_from(positions.len()).expect("link position count fits u32");
                        positions.insert(hop_name.to_owned(), link);
                        order.push(hop_name.to_owned());
                        row_sources.push(hop_name.to_owned());
                    }
                    let Some(hop_package) = self.linked(hop_name, dep_dsi)? else {
                        break;
                    };
                    let Some(next) = hop_package
                        .exports
                        .iter()
                        .find(|candidate| candidate.name == export.name)
                    else {
                        break;
                    };
                    if next.origin.as_deref() != Some(origin) {
                        break;
                    }
                    hop.clone_from(&next.via);
                }
            }
        }
        // The impl rows ride the surface beside the entries: each
        // member body's index addresses THIS package's module, so the
        // row's link position is the imported package's own — the
        // spans rebased like the entries'
        let pkg = self
            .versions
            .get(&name)
            .map_or_else(|| name.clone(), |version| format!("{name}@{version}"));
        let mut impls: Vec<ds_check::import::ImplFact> = package
            .impls
            .iter()
            .map(|fact| ds_check::import::ImplFact {
                trait_name: fact.trait_name.clone(),
                name: fact.name.clone(),
                head: fact.head.clone(),
                trait_args: fact.trait_args.clone(),
                members: fact.members.clone(),
                span: rebase_span(fact.span, &rebase),
                link: position,
                pkg: pkg.clone(),
                exercised: fact.exercised,
                ambient_trait: fact.ambient_trait,
            })
            .collect();
        // The inherent rows ride the surface beside the entries the
        // same way: each member body's index addresses THIS package's
        // module, so the row's link position is the imported package's
        // own — the spans rebased like the entries'
        let mut inherent: Vec<ds_check::import::InherentFact> = package
            .inherent
            .iter()
            .map(|fact| ds_check::import::InherentFact {
                target: fact.target.clone(),
                members: fact
                    .members
                    .iter()
                    .map(|member| ds_check::import::InherentMemberFact {
                        name: member.name.clone(),
                        span: rebase_span(member.span, &rebase),
                        sig: rebase_sig(&member.sig, &rebase),
                        func: member.func,
                    })
                    .collect(),
                span: rebase_span(fact.span, &rebase),
                link: position,
                pkg: pkg.clone(),
            })
            .collect();
        // The selected re-export chains' own rows fold beside the
        // direct package's: a consumer importing only a re-exporter
        // sees the re-exported trait and head through the entries above
        // but none of the chain's own impl rows, and every dispatch
        // over them refuses DS2013. Each chain package — every origin
        // the selected exports named and every re-exporter between it
        // and the imported package, in first-occurrence order — folds
        // its own impl and inherent lists with ITS OWN link position
        // (the one its entries and rows address) and its own
        // `name@version` stamp: the folded row is still its package's
        // row, so the link layering and the fact dedup see the
        // declaring package, never the importer. Each package's
        // members register under the same display rule so the folded
        // spans render, and the first-occurrence collection keeps a
        // surface that reaches one package through two re-export rows
        // folding once.
        for source in &row_sources {
            let source = source.as_str();
            if source == name {
                continue;
            }
            let Some(source_package) = self.linked(source, dep_dsi)? else {
                continue;
            };
            let source_ambient = source::package_ambient_files(self.no_ambient, source);
            let mut source_rebase: HashMap<FileId, FileId> = HashMap::new();
            for (at, member) in source_package.members.iter().enumerate() {
                let old =
                    FileId::new(u32::try_from(at + source_ambient).expect("file count fits u32"));
                let display = format!("@{}/{}", source.trim_start_matches('@'), member.path);
                let new = files.link_source(&display, &member.text);
                source_rebase.insert(old, new);
            }
            // The entry pass above assigned every chain package its
            // link position at the export that first named it.
            let link = positions
                .get(source)
                .copied()
                .expect("the entry pass assigned the chain package's link");
            let source_pkg = self.versions.get(source).map_or_else(
                || source.to_owned(),
                |version| format!("{source}@{version}"),
            );
            impls.extend(
                source_package
                    .impls
                    .iter()
                    .map(|fact| ds_check::import::ImplFact {
                        trait_name: fact.trait_name.clone(),
                        name: fact.name.clone(),
                        head: fact.head.clone(),
                        trait_args: fact.trait_args.clone(),
                        members: fact.members.clone(),
                        span: rebase_span(fact.span, &source_rebase),
                        link,
                        pkg: source_pkg.clone(),
                        exercised: fact.exercised,
                        ambient_trait: fact.ambient_trait,
                    }),
            );
            inherent.extend(source_package.inherent.iter().map(|fact| {
                ds_check::import::InherentFact {
                    target: fact.target.clone(),
                    members: fact
                        .members
                        .iter()
                        .map(|member| ds_check::import::InherentMemberFact {
                            name: member.name.clone(),
                            span: rebase_span(member.span, &source_rebase),
                            sig: rebase_sig(&member.sig, &source_rebase),
                            func: member.func,
                        })
                        .collect(),
                    span: rebase_span(fact.span, &source_rebase),
                    link,
                    pkg: source_pkg.clone(),
                }
            }));
        }
        // The linked members' generic bodies' template rows: only a
        // member this walk registered rides (its row's declaring file
        // names one of the selected member files, the registration the
        // rebase map keys). A row naming another file — the ambient the
        // package's own compile composed in front of its members —
        // skips here: the consuming compile composes its own ambient
        // with its own def ids, and replaying the foreign compile's
        // rows would register those bodies twice. The surviving rows
        // rebase onto the consumer's own file ids, so the decoded
        // tree's and bundle's spans address this compile's registry.
        let mut templates = Vec::new();
        for row in package.module.templates() {
            // The reserved `@std` package's first member is the ambient
            // itself (its member compiled with no ambient ahead of it):
            // the consuming std-declared compile registers its own
            // ambient ahead of the linked members, so the ambient
            // member's rows name bodies this compile already owns —
            // replaying them would register the foreign compile's body
            // beside the consumer's own ambient declaration, and the
            // decode refuses one name two defs answer (`timeout` the
            // fn beside the ambient's own) ambiguous.
            if std_pkg && row.file.ends_with(ds_stdlib::AMBIENT_FILE) {
                continue;
            }
            // the longest member path the row's file name ends with:
            // one member's suffix never outruns a longer sibling's
            let matched = member_files
                .iter()
                .filter(|(path, _)| row.file.ends_with(*path))
                .max_by_key(|(path, _)| path.len())
                .map(|(_, id)| *id);
            let Some(old) = matched else {
                continue;
            };
            let Some(&new) = rebase.get(&old) else {
                continue;
            };
            templates.push(ds_check::import::TemplateRow {
                template: ds_mod::Template {
                    name: row.name.clone(),
                    file: files.link_name(new).to_owned(),
                    tree: row.tree.clone(),
                    records: row.records.clone(),
                },
                files: std::rc::Rc::new(rebase.clone()),
            });
        }
        let tags = package.module.tags().to_vec();
        Ok(ImportSurface::Linked(MemberSurface {
            entries,
            tags,
            impls,
            inherent,
            templates,
        }))
    }
}

/// Compiles one package-shaped root over `members`, its walked member
/// set (one package, one namespace) — the set [`root_members`] composes,
/// passed through by a caller that already walked it for its cache key,
/// so a run never reads the member files twice. A manifest-free root
/// stays the single member the script rule always compiled, while a
/// manifest beside the entry composes the entry member and every
/// sibling into one compile unit — the same member walk a dep-side
/// compile rides — under the composed member identity the caches key
/// on. The module name keeps the script rule (the file stem), the
/// first member's display path keeps the invoked entry spelling, and
/// the writer records the graph's identities for the imports the whole
/// member set declares, the recorded list validating against the
/// graph. `script` parses the root's first member as a script —
/// top-level statements folding into the synthesized `main`, the
/// manifest-free run path's rule over the implicit `@std` graph —
/// while a manifest-declared root keeps the member grammar (the test
/// composition folds under its own kind through [`compile_test`]).
/// `prefix_cache` is the caller's prefix tier, keyed on the same dep
/// identities; `None` runs uncached.
///
/// # Errors
///
/// Every pipeline failure [`crate::source::compile`] reports, and the
/// validation refusal of the recorded imports.
pub(crate) fn compile_root(
    file: &Path,
    members: &[Member],
    graph: &Graph,
    script: bool,
    prefix_cache: Option<&crate::dsi_cache::PrefixCache>,
    dep_dsi: Option<&crate::run_cache::RunCache>,
) -> Result<CompiledSource> {
    let name = source::script_module_name(file)?;
    let identity = member_identity(members);
    let sources = entry_sources(file, members);
    let compiled = source::compile_linked(
        &name,
        &sources,
        identity,
        if script { EntryKind::Script } else { EntryKind::Package },
        true,
        graph.no_ambient,
        graph.identities(),
        Some(graph),
        prefix_cache,
        dep_dsi,
        graph.error_format,
        source::BundleAfter::Keep,
    )?;
    validate_links(&name, compiled.lowered.module().deps(), graph.identities())?;
    Ok(compiled)
}

/// The entry member keeps the invoked path as its display; every
/// sibling registers under its bundle-relative path, the spelling a
/// dep-side compile renders the same member under.
fn entry_sources(file: &Path, members: &[Member]) -> Vec<(String, String)> {
    members
        .iter()
        .enumerate()
        .map(|(at, member)| {
            (
                if at == 0 { file.display().to_string() } else { member.path.clone() },
                member.text.clone(),
            )
        })
        .collect()
}

/// The compile one `ds test` entry rides: the composed members (the
/// package's own beside the test entry) through the same package
/// compile a run takes, and the same link validation. The entry parses
/// under the test kind — its fold names the synthesized binder
/// `$test_main`, outside the written namespace, so the package's own
/// `fn main` composes beside it without a collision and the re-entry
/// resolves that binder. The caller
/// serves and stores the compiled module around this call; the
/// compile itself persists no prefix or dep `.dsi` tier, whose
/// readers key the package shape a session-shaped test compile never
/// serves.
///
/// # Errors
///
/// Every refusal the package compile and the link validation report.
pub(crate) fn compile_test(
    file: &Path,
    members: &[Member],
    graph: &Graph,
) -> Result<CompiledSource> {
    let name = source::script_module_name(file)?;
    let identity = member_identity(members);
    let compiled = source::compile_linked(
        &name,
        &entry_sources(file, members),
        identity,
        EntryKind::TestScript,
        true,
        graph.no_ambient,
        graph.identities(),
        Some(graph),
        None,
        None,
        graph.error_format,
        source::BundleAfter::Keep,
    )?;
    validate_links(&name, compiled.lowered.module().deps(), graph.identities())?;
    Ok(compiled)
}

/// The recorded imports of one compiled package module validate against
/// the resolved graph: every linked name is the module itself (a
/// self-named entry stays local), the ambient, or a package the graph
/// resolved. Anything else — an undeclared package, a bare path the
/// manifest never names — refuses; resolution demands only what
/// `[deps]` declares.
///
/// # Errors
///
/// The first linked name that resolves nowhere in the graph.
pub(crate) fn validate_links(
    module: &str,
    deps: &[ds_mod::Dep],
    identities: &BTreeMap<String, Hash128>,
) -> Result<()> {
    for dep in deps {
        if dep.name == module
            || dep.name == crate::ambient_dsmod::AMBIENT_MODULE_NAME
            || identities.contains_key(&dep.name)
        {
            continue;
        }
        bail!(
            "import `{}` links no package the manifest graph resolves; declare it under [deps] in \
             ds.pkg",
            dep.name
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        sync::{Arc, OnceLock},
    };

    use ds_mod::Hash128;

    use super::{GraphKeys, Member, identities_of, member_identity};
    use crate::report::ErrorFormat;

    /// The package tests' one staged store root: `$DS_CACHE` is
    /// process-global, and the resolution front reads it, so the tests that
    /// stage it share this private root instead of overwriting a sibling's
    /// root mid-window (a plain `cargo test` runs them in one process).
    /// The first caller publishes it once; the rest reuse it.
    fn staged_cache() -> &'static Path {
        static ROOT: OnceLock<PathBuf> = OnceLock::new();
        ROOT.get_or_init(|| {
            let root = std::env::temp_dir()
                .join(format!("ds-cli-package-tests-cache-{}", std::process::id()));
            std::fs::create_dir_all(&root).expect("the private cache root creates");
            // Safety: this is the one write, from the thread that minted
            // the root; every later caller reads the published value.
            unsafe {
                std::env::set_var("DS_CACHE", &root);
                std::env::remove_var("DS_REGISTRY");
            }
            root
        })
    }

    /// The walk's `@std` demand at the bundle's member identity serves
    /// the embedded module ahead of the linked compile: the module's
    /// header names the demand's own `(name, identity)` and the graph's
    /// compile memo stays empty — nothing compiled.
    #[test]
    fn the_std_demand_serves_the_embedded_module_ahead_of_the_compile() {
        let graph = super::implicit_std_graph(ErrorFormat::Human);
        let served = graph
            .serve(ds_stdlib::STD_PACKAGE_NAME, None)
            .expect("the walk demand resolves")
            .expect("the embedded bundle module serves");
        assert_eq!(served.name(), ds_stdlib::STD_PACKAGE_NAME);
        assert_eq!(served.source_hash(), ds_stdlib::STD_MEMBER_IDENTITY);
        assert!(
            graph.linked_modules().is_empty(),
            "the embedded serve answers ahead of the linked compile"
        );
    }

    fn member(path: &str, text: &str) -> Member {
        Member {
            path: path.to_owned(),
            text: text.to_owned(),
        }
    }

    /// The composed identity is the ascending-path fold: byte-stable
    /// across member order, moved by a path or text edit, and a single
    /// member keeps the landed single-source identity, its text hash.
    #[test]
    fn the_multi_member_identity_is_the_ascending_path_fold() {
        let a = member("a.ds", "one");
        let b = member("b.ds", "two");
        let composed = member_identity(&[b.clone(), a.clone()]);
        assert_eq!(
            composed,
            member_identity(&[a.clone(), b.clone()]),
            "the fold is order-independent"
        );
        assert_ne!(
            composed,
            member_identity(&[a.clone(), member("b.ds", "two ")])
        );
        assert_ne!(
            composed,
            member_identity(&[member("a.ds", "one"), member("c.ds", "two")])
        );
        assert_eq!(
            member_identity(&[member("only.ds", "text")]),
            Hash128::compute(b"text")
        );
    }

    /// The light key entry answers the heavy graph's own folds over a
    /// two-package tree — the dep installed in the store, the root
    /// manifest pinning it — so the identities and pins the cache keys
    /// fold are the same values either entry computes, and the dep's row
    /// lands its transitive bundle identity: the very hash the root's pin
    /// names, never its own members' fold.
    #[test]
    fn the_light_key_entry_answers_the_heavy_graph_folds() {
        let work =
            std::env::temp_dir().join(format!("ds-cli-package-light-{}", std::process::id()));
        let cache = staged_cache();
        let root = work.join("root");
        std::fs::create_dir_all(&root).expect("the package root creates");
        let dep_manifest_text = "name = \"@dep\"\nversion = \"1.0.0\"\n";
        let manifest = ds_pkg::Manifest::parse(dep_manifest_text, ds_diag::FileId::new(0))
            .expect("the fixture manifest parses");
        let member = "pub fn base() -> int {\n21\n}\n";
        let sibling = "pub fn extra() -> int {\n1\n}\n";
        let bundle = ds_pkg::Package::new(&manifest, [
            ("dep.ds".to_owned(), member.as_bytes().to_vec()),
            ("extra.ds".to_owned(), sibling.as_bytes().to_vec()),
        ])
        .expect("the fixture bundle builds");
        let hash = ds_pkg::Store::open(cache)
            .install(&bundle)
            .expect("the dep installs");
        std::fs::write(
            root.join(super::MANIFEST_FILE),
            format!(
                "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@dep = {{ ver = \"1.0.0\", hash = \
                 \"blake3:{hash}\" }}\n"
            ),
        )
        .expect("the root manifest writes");
        std::fs::write(
            root.join("main.ds"),
            "import @dep (base)\n\nfn main() -> int {\n21\n}\n",
        )
        .expect("the entry writes");
        let entry = root.join("main.ds");
        let heavy = super::open(&entry, false, ErrorFormat::Human)
            .expect("the heavy entry resolves")
            .expect("the root carries a manifest");
        let light = super::resolve_identities(&entry, ErrorFormat::Human)
            .expect("the light entry resolves")
            .expect("the root carries a manifest");
        std::fs::remove_dir_all(&work).expect("the work dir removes");
        assert_eq!(
            light.identities,
            *heavy.identities(),
            "one fold, two entries"
        );
        assert_eq!(
            light.artifact_pins,
            heavy.artifact_pins(),
            "one pin fold, two entries"
        );
        let dep = light.identities.get("@dep").expect("the dep resolved");
        assert_eq!(
            *dep, hash,
            "the row records the dep's transitive bundle identity"
        );
        assert_ne!(
            *dep,
            ds_pkg::member_identity([
                ("dep.ds", member.as_bytes()),
                ("extra.ds", sibling.as_bytes()),
            ])
            .expect("the fixture members fold"),
            "the member fold is not the row's identity"
        );
    }

    /// The provider memo's key equality reads each resolved dep's
    /// directory: a path dep moved to another directory re-addresses
    /// every surface it serves, so two resolutions whose key maps agree
    /// still differ when their directories do.
    #[test]
    fn graph_keys_compare_each_deps_directory() {
        let here = path_keys("here");
        let there = path_keys("there");
        assert_ne!(here, there, "a moved path dep answers other member paths");
        assert_eq!(here, path_keys("here"), "one resolution, one key");
    }

    /// One fabricated resolution over a single path dep read below
    /// `tag`: the tag is the only variation between two calls.
    fn path_keys(tag: &str) -> GraphKeys {
        let root = ds_pkg::Manifest::parse(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@lib]\npath = \"../lib\"\n",
            ds_diag::FileId::new(0),
        )
        .expect("the root manifest parses");
        let dep = ds_pkg::Manifest::parse(
            "name = \"@lib\"\nversion = \"1.0.0\"\n",
            ds_diag::FileId::new(0),
        )
        .expect("the dep manifest parses");
        let provided = ds_pkg::ProvidedPackage {
            manifest: dep.clone(),
            content_hash: Hash128::compute(b"lib content"),
            member_identity: Hash128::compute(b"lib members"),
            bundle: ds_pkg::Package::new(&dep, [(
                "lib.ds".to_owned(),
                b"pub fn pick() -> int {\n1\n}\n".to_vec(),
            )])
            .expect("the dep bundle builds"),
        };
        let declaring = std::env::temp_dir().join(tag).join("app");
        let resolved = ds_pkg::resolve(&root, &declaring, |_, demand| match demand {
            ds_pkg::Demand::Path { .. } => ds_pkg::Fetched::Found(provided.clone()),
            ds_pkg::Demand::Registry { .. } => {
                unreachable!("the graph declares one path dep")
            },
        })
        .expect("the fabricated graph resolves");
        GraphKeys {
            identities: identities_of(&resolved),
            artifact_pins: BTreeMap::new(),
            resolved: Arc::new(resolved),
        }
    }

    /// The resolution fingerprint keys the consumed inputs' content: a
    /// manifest-free entry answers `None`, a root's fingerprint stands
    /// while the inputs hold unchanged, and it moves with a manifest
    /// edit (the dep repin) and with a path dep's source edit — nested
    /// path edges included, never an mtime.
    #[test]
    fn the_fingerprint_moves_with_the_consumed_inputs() {
        let work =
            std::env::temp_dir().join(format!("ds-cli-package-fingerprint-{}", std::process::id()));
        let root = work.join("root");
        let lib = root.join("lib");
        std::fs::create_dir_all(&lib).expect("the package dirs create");
        std::fs::write(
            lib.join(super::MANIFEST_FILE),
            "name = \"@lib\"\nversion = \"1.0.0\"\n",
        )
        .expect("the dep manifest writes");
        std::fs::write(lib.join("lib.ds"), "pub fn one() -> int {\n1\n}\n")
            .expect("the dep member writes");
        let root_manifest = "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@lib]\npath = \"lib\"\n";
        std::fs::write(root.join(super::MANIFEST_FILE), root_manifest)
            .expect("the root manifest writes");
        std::fs::write(root.join("main.ds"), "fn main() -> int {\n1\n}\n")
            .expect("the entry writes");
        let free = std::env::temp_dir().join(format!(
            "ds-cli-package-fingerprint-free-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&free).expect("the plain dir creates");
        let entry = root.join("main.ds");
        assert_eq!(
            super::resolution_fingerprint(&free.join("main.ds")),
            None,
            "a manifest-free entry answers nothing"
        );
        let before = super::resolution_fingerprint(&entry).expect("the root carries a manifest");
        assert_eq!(
            super::resolution_fingerprint(&entry),
            Some(before),
            "the unchanged inputs fold the same fingerprint"
        );
        std::fs::write(
            root.join(super::MANIFEST_FILE),
            "name = \"app\"\nversion = \"0.2.0\"\n\n[deps.@lib]\npath = \"lib\"\n",
        )
        .expect("the repinned manifest writes");
        let repinned = super::resolution_fingerprint(&entry).expect("the root carries a manifest");
        assert_ne!(repinned, before, "the manifest edit moves the fingerprint");
        std::fs::write(lib.join("lib.ds"), "pub fn one() -> int {\n2\n}\n")
            .expect("the dep member rewrites");
        let edited = super::resolution_fingerprint(&entry).expect("the root carries a manifest");
        assert_ne!(
            edited, repinned,
            "the path dep's source edit moves the fingerprint"
        );
        std::fs::remove_dir_all(&work).expect("the work dir removes");
        std::fs::remove_dir_all(&free).expect("the free dir removes");
    }

    /// The replay's serving agreement: the same
    /// generic body — replayed from a linked package's template row and
    /// declared locally — writes byte-identical instance records over
    /// the consumer's own shapes, and the ambient splice installs the
    /// same prefix in front of both (the replay composes after the
    /// splice, never shifting it).
    #[test]
    fn a_replayed_generic_matches_the_own_declaration_s_instance_bytes() {
        let work =
            std::env::temp_dir().join(format!("ds-cli-package-replay-{}", std::process::id()));
        // the compile path resolves its store from `$DS_CACHE`
        let _cache = staged_cache();
        let pick = "pub fn pick[t] (x: t, y: t) -> t {\nx\n}\n";
        let body = concat!(
            "fn main() -> int {\n",
            "  const n = pick(20, 3)\n",
            "  const xs = pick([4, 5], [1])\n",
            "  if n == 20 && xs == [4, 5] {\n",
            "    1\n",
            "  } else {\n",
            "    0\n",
            "  }\n",
            "}\n",
        );
        // the linked shape: the producer exports pick, the consumer
        // imports it and re-instantiates over its own shapes
        let producer_dir = work.join("gen");
        std::fs::create_dir_all(&producer_dir).expect("the producer root creates");
        std::fs::write(
            producer_dir.join("ds.pkg"),
            "name = \"@gen\"\nversion = \"1.0.0\"\n",
        )
        .expect("the producer manifest writes");
        std::fs::write(producer_dir.join("pick.ds"), pick).expect("the producer member writes");
        let app = work.join("app");
        std::fs::create_dir_all(&app).expect("the consumer root creates");
        std::fs::write(
            app.join("ds.pkg"),
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@gen]\npath = \"../gen\"\n",
        )
        .expect("the consumer manifest writes");
        std::fs::write(
            app.join("main.ds"),
            format!("import @gen/pick (pick)\n\n{body}"),
        )
        .expect("the consumer entry writes");
        // the own-package shape: the same body with pick declared
        // locally, the fresh baseline the replay must byte-match
        let own = work.join("own");
        std::fs::create_dir_all(&own).expect("the own root creates");
        std::fs::write(own.join("ds.pkg"), "name = \"app\"\nversion = \"0.1.0\"\n")
            .expect("the own manifest writes");
        std::fs::write(own.join("main.ds"), format!("{pick}\n{body}"))
            .expect("the own entry writes");
        let compile = |entry: &Path| {
            let graph = super::open(entry, false, ErrorFormat::Human)
                .expect("the entry resolves")
                .expect("the root carries a manifest");
            let members = super::root_members(entry).expect("the root's members walk");
            super::compile_root(entry, &members, &graph, false, None, None)
                .expect("the package compiles and lowers")
        };
        let replayed = compile(&app.join("main.ds"));
        let local = compile(&own.join("main.ds"));
        std::fs::remove_dir_all(&work).expect("the work dir removes");
        let instances = |compiled: &super::CompiledSource| {
            compiled
                .lowered
                .module()
                .functions()
                .iter()
                .filter(|function| function.name().starts_with("pick@"))
                .cloned()
                .collect::<Vec<_>>()
        };
        let replayed_instances = instances(&replayed);
        let local_instances = instances(&local);
        assert_eq!(
            replayed_instances.len(),
            2,
            "both entering shapes re-instantiate through the replay"
        );
        assert_eq!(
            local_instances.len(),
            2,
            "the own declaration lowers both shapes"
        );
        assert_eq!(
            replayed_instances, local_instances,
            "the replayed instances are the own declaration's records"
        );
        assert_eq!(
            replayed.lowered.spliced(),
            local.lowered.spliced(),
            "the replay leaves the ambient splice unchanged"
        );
        assert_eq!(
            replayed.lowered.spliced(),
            crate::ambient_dsmod::serve()
                .expect("the artifact serves")
                .functions
                .len(),
            "the splice serves in front of the replay, never falling back"
        );
    }

    /// The fingerprint memo's agreement: an unchanged path-dep tree
    /// answers the memoed hash across calls, an edit to a dep member
    /// moves the fingerprint, and restoring the member's bytes re-lands
    /// the original hash — the content-driven identity the memo serves
    /// without re-reading the tree.
    #[test]
    fn a_path_dep_edit_moves_the_fingerprint_and_an_unchanged_tree_stands_on_the_memo() {
        let work =
            std::env::temp_dir().join(format!("ds-cli-package-print-{}", std::process::id()));
        std::fs::create_dir_all(work.join("app")).expect("the app root creates");
        std::fs::create_dir_all(work.join("dep")).expect("the dep root creates");
        std::fs::write(
            work.join("dep").join(super::MANIFEST_FILE),
            "name = \"@dep\"\nversion = \"1.0.0\"\n",
        )
        .expect("the dep manifest writes");
        let original = "pub fn pick(n: int) -> int {\n  n\n}\n";
        std::fs::write(work.join("dep").join("lib.ds"), original).expect("the dep member writes");
        std::fs::write(
            work.join("app").join(super::MANIFEST_FILE),
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@dep]\npath = \"../dep\"\n",
        )
        .expect("the app manifest writes");
        std::fs::write(
            work.join("app").join("main.ds"),
            "import @dep (pick)\n\nfn main() -> int {\n  pick(1)\n}\n",
        )
        .expect("the entry writes");
        let entry = work.join("app").join("main.ds");
        let first = super::resolution_fingerprint(&entry).expect("the fingerprint folds");
        let second = super::resolution_fingerprint(&entry).expect("the fingerprint folds");
        assert_eq!(first, second, "the unchanged tree answers the memoed hash");

        // a longer dep body moves the stats signature and the fingerprint
        std::fs::write(
            work.join("dep").join("lib.ds"),
            "pub fn pick(n: int) -> int {\n  n + 1\n}\n",
        )
        .expect("the dep member edits");
        let edited = super::resolution_fingerprint(&entry).expect("the fingerprint folds");
        assert_ne!(first, edited, "the dep edit moved the fingerprint");

        // restoring the bytes re-lands the original hash through the memo
        std::fs::write(work.join("dep").join("lib.ds"), original).expect("the dep member restores");
        let restored = super::resolution_fingerprint(&entry).expect("the fingerprint folds");
        assert_eq!(
            first, restored,
            "the restored content re-folds the original hash"
        );

        std::fs::remove_dir_all(&work).expect("the work dir removes");
    }
}
