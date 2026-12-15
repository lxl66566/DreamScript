//! The script-mode dsmod caches behind `ds run <file.ds>`: the CLI-owned
//! key folds, the cache-hit paths, and the temp-plus-rename writes, over
//! the `$DS_CACHE` root ds-pkg resolves (the one authority the package
//! store shares). Four artifact families share the root: the package
//! root's own module, each linked dep member's compiled module, and the
//! same member's checked prefix — its `.dsi`, written beside the dsmod
//! under the same key so `ds info` and the LSP hover serve the surface a
//! run of the same graph cached, and re-written by a warm walk when the
//! prefix beside a served dsmod does not serve — the dep families keyed on the member's
//! own link name and transitive bundle identity over the same graph fold,
//! so a warm package run serves the walk's dep demands from disk and
//! compiles nothing in-process; and the shared dep tier over the graph-free fold, the compiled
//! module any walk naming the member's own demand consumes, a bare built package artifact's links
//! among them.
//! None of the caches ever fails a run: a root that cannot resolve, an artifact that cannot be read
//! or validated, and a write that cannot land all silently fall back to the in-process
//! source pipeline. The disk tiers share one byte budget (`DS_CACHE_LIMIT`) and evict their
//! oldest entries when a write crosses it.

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use ds_mod::{
    FORMAT_VERSION, Hash128, LoadError, Module, TargetClass, cache_path, read_file_expecting,
};

/// The segment below `$DS_CACHE/ir` holding script artifacts. The source
/// pipeline emits portable bytecode-class modules, so the segment names
/// the class, and the tier's load door reads every artifact here expecting
/// that class; a tier that emits target-specific code takes its own
/// triple segment without disturbing this one.
const TARGET_SEGMENT: &str = "bytecode";

/// Set to any non-empty value for one lookup-decision line per run on
/// stderr: `hit`, `miss`, `bypassed`, or `off`.
const DEBUG_ENV: &str = "DS_RUN_CACHE_DEBUG";

/// The default byte budget over the cache's own entry files. `DS_CACHE_LIMIT`
/// overrides it (a byte count, or `<n>M`/`<n>G` naming MiB/GiB).
const CACHE_BUDGET: u64 = 512 * 1024 * 1024;

/// `DS_CACHE_LIMIT`: the total byte budget the write path enforces. An
/// absent, empty, or malformed value keeps [`CACHE_BUDGET`].
const CACHE_LIMIT_ENV: &str = "DS_CACHE_LIMIT";

/// Files written this recently stay: another process may still be holding
/// one. Two seconds covers a writer's temp-plus-rename window without
/// pinning a store over budget for a run's lifetime.
const CACHE_GRACE: Duration = Duration::from_secs(2);

/// The root-relative segments the cache owns. The package store's `pkg`
/// segment sits under the same root and is never counted or removed.
const CACHE_SEGMENTS: [&str; 2] = ["ir", "dsi"];

/// The file kinds one entry is: a compiled module, its verdict sidecar,
/// and a checked prefix beside it (or the prefix tier's lone `.dsi`).
const ENTRY_EXTENSIONS: [&str; 3] = ["dsmod", "dsi", "verdict"];

/// The temp-file prefix the persist path writes under: a kill between
/// create and persist strands one beside its target carrying no counted
/// extension, so no entry counts or evicts it and the sweep pass names
/// the stale ones by this spelling instead.
const TEMP_PREFIX: &str = ".tmp";

/// The process's running byte tally per cache root, so a write decides
/// whether the store crossed the budget without walking it every time.
/// The first write to a root seeds the tally with one walk; a sweep reseeds
/// it with what remains.
static CACHE_BYTES: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

/// Bounds the cache after one write: the tiers' write paths call this once
/// per entry they land. A tally under the budget returns without a walk; the
/// first write to a root and any crossing sweep the owned segments
/// oldest-first down to the budget. `just_written` names the entry the
/// caller just landed, which the sweep never removes.
pub(crate) fn note_store_write(root: &Path, just_written: &Path) {
    note_into_tally(&CACHE_BYTES, root, just_written, cache_budget());
}

/// The tally update one write lands, over the lock the caller names:
/// the production path passes the process's own [`CACHE_BYTES`], and a
/// test drills the poison recovery over its own instance so a planted
/// poison never rides the process-wide lock into a parallel test. The
/// note counts the whole entry the write lands in -- the named artifact
/// plus the verdict sidecar beside it when one exists -- so the tally's
/// unit is the sweep's entry and no counted-tier write rides uncounted
/// between sweeps. Recovered, never skipped: the tally is a plain count
/// map and every crossing sweep reseeds it from a fresh walk, so a
/// panic under the lock can leave at worst a stale count, while an
/// early return here would leave accounting and eviction silently off
/// for the rest of the process. `PoisonError::into_inner` is the
/// workspace's recovery style for a poisoned lock.
fn note_into_tally(
    tally_lock: &Mutex<BTreeMap<PathBuf, u64>>,
    root: &Path,
    just_written: &Path,
    budget: u64,
) {
    let written = entry_bytes(just_written);
    let mut tally = tally_lock.lock().unwrap_or_else(PoisonError::into_inner);
    match tally.get(root).copied() {
        Some(used) if used.saturating_add(written) <= budget => {
            tally.insert(root.to_path_buf(), used.saturating_add(written));
        },
        _ => {
            let used = sweep_store(root, Some(just_written), budget, CACHE_GRACE);
            tally.insert(root.to_path_buf(), used);
        },
    }
}

/// One cached artifact entry: every file sharing a directory and a key stem
/// (a dsmod, its verdict sidecar, and the `.dsi` beside it), so an eviction
/// never leaves half an entry behind.
struct CacheEntry {
    key: (PathBuf, OsString),
    files: Vec<(PathBuf, u64)>,
    bytes: u64,
    modified: SystemTime,
    /// A file this young may belong to another process's write or read.
    fresh: bool,
}

/// Sweeps the owned segments down to `budget`, oldest entry first, and
/// answers the bytes left. Entries outside the owned segments and files
/// inside them that are not cached artifacts are never touched -- a
/// fresh entry, the one being written, and a live writer's temp are
/// skipped; a stale write-temp remnant is the one unnamed file the
/// sweep deletes, since no budget crossing would ever evict it.
fn sweep_store(root: &Path, just_written: Option<&Path>, budget: u64, grace: Duration) -> u64 {
    let now = SystemTime::now();
    let mut entries = collect_entries(root, now, grace);
    remove_orphaned_temps(root, now, grace);
    let mut used = entries.iter().map(|entry| entry.bytes).sum::<u64>();
    if used <= budget {
        return used;
    }
    let skip = just_written.and_then(entry_key);
    entries.sort_by_key(|entry| entry.modified);
    for entry in entries {
        if used <= budget {
            break;
        }
        if entry.fresh || skip.as_ref().is_some_and(|key| key == &entry.key) {
            continue;
        }
        let mut removed = 0;
        for (file, bytes) in &entry.files {
            if std::fs::remove_file(file).is_ok() {
                removed += bytes;
            }
        }
        used = used.saturating_sub(removed);
    }
    used
}

/// Deletes the write-temp remnants stranded under the owned segments: a
/// kill between create and persist leaves a temp file that carries no
/// counted extension, so no entry ever counts or evicts it and it
/// accumulates outside the budget forever. A remnant younger than the
/// grace may be a live writer's temp and stays, the same window the
/// entry sweep reads.
fn remove_orphaned_temps(root: &Path, now: SystemTime, grace: Duration) {
    let mut dirs: Vec<PathBuf> = CACHE_SEGMENTS
        .iter()
        .map(|segment| root.join(segment))
        .filter(|dir| std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.file_type().is_dir()))
        .collect();
    while let Some(dir) = dirs.pop() {
        let Ok(rows) = std::fs::read_dir(&dir) else {
            continue;
        };
        for row in rows.flatten() {
            let path = row.path();
            let Ok(kind) = row.file_type() else {
                continue;
            };
            if kind.is_dir() {
                dirs.push(path);
                continue;
            }
            if !kind.is_file() || !row.file_name().to_string_lossy().starts_with(TEMP_PREFIX) {
                continue;
            }
            let fresh = row
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .is_none_or(|modified| {
                    now.duration_since(modified).map_or(true, |age| age < grace)
                });
            if !fresh {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Collects every cache entry under the owned segments, grouped by
/// directory and key stem. Symlinked directories are not followed, so a
/// sweep cannot leave the cache root.
fn collect_entries(root: &Path, now: SystemTime, grace: Duration) -> Vec<CacheEntry> {
    let mut entries: BTreeMap<(PathBuf, OsString), CacheEntry> = BTreeMap::new();
    let mut dirs: Vec<PathBuf> = CACHE_SEGMENTS
        .iter()
        .map(|segment| root.join(segment))
        .filter(|dir| std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.file_type().is_dir()))
        .collect();
    while let Some(dir) = dirs.pop() {
        let Ok(rows) = std::fs::read_dir(&dir) else {
            continue;
        };
        for row in rows.flatten() {
            let path = row.path();
            let Ok(kind) = row.file_type() else {
                continue;
            };
            if kind.is_dir() {
                dirs.push(path);
                continue;
            }
            if !kind.is_file()
                || !ENTRY_EXTENSIONS
                    .iter()
                    .any(|ext| path.extension().is_some_and(|found| found == *ext))
            {
                continue;
            }
            let Some(key) = entry_key(&path) else {
                continue;
            };
            let Ok(meta) = row.metadata() else {
                continue;
            };
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let fresh = now.duration_since(modified).map_or(true, |age| age < grace);
            let entry = entries.entry(key.clone()).or_insert_with(|| CacheEntry {
                key,
                files: Vec::new(),
                bytes: 0,
                modified,
                fresh: false,
            });
            entry.files.push((path, meta.len()));
            entry.bytes = entry.bytes.saturating_add(meta.len());
            entry.modified = entry.modified.max(modified);
            entry.fresh |= fresh;
        }
    }
    entries.into_values().collect()
}

/// One artifact's entry key: its directory and its extension-free stem.
fn entry_key(path: &Path) -> Option<(PathBuf, OsString)> {
    let stem = path.file_stem()?.to_os_string();
    if stem.is_empty() {
        return None;
    }
    Some((path.parent()?.to_path_buf(), stem))
}

/// The byte budget the write path enforces.
fn cache_budget() -> u64 {
    let value = std::env::var_os(CACHE_LIMIT_ENV);
    cache_budget_from(value.as_deref())
}

/// [`cache_budget`] over a caller-supplied value, so the parser and the
/// default are testable without writing the process environment.
fn cache_budget_from(value: Option<&OsStr>) -> u64 {
    value
        .and_then(OsStr::to_str)
        .and_then(parse_cache_limit)
        .unwrap_or(CACHE_BUDGET)
}

/// Parses one `DS_CACHE_LIMIT` spelling: a byte count, or a count with an
/// `M`/`G` suffix naming MiB/GiB. `None` for an empty, malformed, or
/// overflowing value.
fn parse_cache_limit(text: &str) -> Option<u64> {
    let text = text.trim();
    let (number, factor) = match text.as_bytes().last().copied() {
        Some(b'M' | b'm') => (&text[..text.len() - 1], 1024 * 1024),
        Some(b'G' | b'g') => (&text[..text.len() - 1], 1024 * 1024 * 1024),
        _ => (text, 1),
    };
    if number.is_empty() {
        return None;
    }
    number.parse::<u64>().ok()?.checked_mul(factor)
}

/// Loads one cache artifact through [`read_file_expecting`], the
/// safe `fs::read` plus validating reader over the copied bytes, expecting
/// the [`TargetClass::Bytecode`] class this tier's `bytecode` segment names:
/// a foreign-class artifact under the segment is a refused read, so a miss
/// like any other, never a serve. A debug run prints the load stage's wall
/// time on stderr so the bench can split it from the install.
fn read_artifact(path: &Path) -> Result<Module, LoadError> {
    let started = std::time::Instant::now();
    let module = read_file_expecting(path, &TargetClass::Bytecode)?;
    if std::env::var_os(DEBUG_ENV).is_some_and(|value| !value.is_empty()) {
        eprintln!(
            "ds artifact load: {} ns {}",
            started.elapsed().as_nanos(),
            path.display()
        );
    }
    Ok(module)
}

/// The fold's domain tag, bumped when the folded component set changes:
/// old artifacts must never answer a new fold. Bumped to v3 when the
/// folded dep identity became the transitive bundle identity, to v4
/// when the host target words joined the fold — two hosts whose
/// conditional imports differ compose different bytecode, so every
/// entry an earlier fold keyed answers no lookup — and to v5 when the
/// entry's recorded display path joined the fold: the artifact's span
/// records carry the invocation spelling, so an entry an earlier fold
/// keyed served one directory's file name in another's backtrace.
const KEY_DOMAIN: &[u8] = b"ds-run-cache-v5";

/// The dep-member fold's domain tag: a linked package's compiled module
/// is its own artifact family, never the root's — the root compile and
/// a dep compile of the same name and content answer different modules
/// (the entry session's host member and the root's entry folding ride
/// the root compile alone), so the two folds share components but never
/// a domain. The member's identity is its transitive bundle identity, so
/// a repin anywhere below re-keys every dependent's artifact here.
/// Bumped to v4 when the host target words joined the fold, for the
/// same reason the root fold bumped: the conditional imports a dep
/// compile answers move its link table with the host.
const DEP_KEY_DOMAIN: &[u8] = b"ds-dep-cache-v4";

/// The shared dep fold's domain tag: the graph-free compiled-dep tier a
/// bare built artifact's walk consumes. The graph-keyed dep fold pins
/// every consuming graph's identities beside the member's own, so its
/// artifacts answer that graph's warm re-runs alone; this tier folds
/// only what the dep module's own bytes commit to, so any walk naming
/// the member's `(name, identity)` demand consumes it — a built package
/// artifact's links among them. The dep folds share components but
/// never a domain, and neither answers the other's file. Bumped to v2
/// with the dep identity's move to the transitive bundle identity: two
/// worlds compiled against different transitive content once shared a
/// key here, and the first-compiled world served both. Bumped to v3
/// when the host target words joined the fold, for the same reason the
/// root fold bumped: the walk naming the demand runs on the host the
/// bytecode must load on.
const SHARED_DEP_KEY_DOMAIN: &[u8] = b"ds-dep-shared-v3";

/// The artifact-pin list's marker inside a fold: the dep list and the
/// artifact list share the name-then-hash pair framing, so the marker
/// keeps one list's tail from splicing into the other's head.
pub(crate) const ARTIFACT_LIST_TAG: &[u8] = b"ds-artifact-pins-v1";

/// The build identity folded into the key: build.rs digests the source
/// trees of every workspace crate the source pipeline runs through plus
/// the workspace lock, so any rebuild whose bytecode output can differ
/// re-keys — another worktree, a rebuilt lowerer, an A/B pair never
/// share artifacts through a shared cache root. A packaged build
/// without those sibling sources falls back to the package version,
/// which at least follows releases.
pub(crate) const BUILD_ID: &str =
    if env!("DS_BUILD_ID").is_empty() { env!("CARGO_PKG_VERSION") } else { env!("DS_BUILD_ID") };

/// The ambient identity a cache key folds over one graph's identities:
/// the shrunk core's hash when the graph resolved the reserved `@std`
/// package and the compile is package-shaped (the un-merge's ambient
/// shape — those compiles register the core alone), and the merged
/// source's hash otherwise — every entry session composes the merged
/// source, `script` following the same rule the compile's ambient
/// registration picks. The deps map and the session shape alone decide,
/// so every discover path derives the same identity.
pub(crate) fn ambient_identity(identities: &BTreeMap<String, Hash128>, script: bool) -> Hash128 {
    let std_declared = identities.contains_key(ds_stdlib::STD_PACKAGE_NAME);
    Hash128::compute(
        if std_declared && !script {
            ds_stdlib::AMBIENT_CORE_SOURCE
        } else {
            ds_stdlib::AMBIENT_SOURCE
        }
        .as_bytes(),
    )
}

/// The ambient composition one cache key folds: the entry session
/// picks the merged registration or the shrunk core, and
/// `--no-ambient` folds the reading's zero marker instead — the pair of
/// flags (`no_ambient`, `script`) every caller used to hold is really
/// this one mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AmbientMode {
    /// `--no-ambient`: the key folds the zero marker, never agreeing
    /// with an ambient-shaped fold over the same resolution. `script`
    /// names the entry's reading: its top-level statements fold into a
    /// synthesized `main`, while a package root keeps the member
    /// grammar and its `main` contract, and the two readings lower
    /// different bytecode over one source text.
    NoAmbient { script: bool },
    /// An entry script session: the merged ambient registers (the
    /// session composes `@std`'s bodied members back).
    Session,
    /// A package-shaped compile: the shrunk core registers.
    Package,
}

impl AmbientMode {
    /// The mode a caller's `(no_ambient, script)` flags pick — the one
    /// place the two flags translate.
    pub(crate) fn of(no_ambient: bool, script: bool) -> Self {
        if no_ambient {
            Self::NoAmbient { script }
        } else if script {
            Self::Session
        } else {
            Self::Package
        }
    }

    /// The ambient component this mode's compile folds into its key.
    pub(crate) fn folded(self, identities: &BTreeMap<String, Hash128>) -> AmbientFold {
        match self {
            Self::NoAmbient { script: true } => AmbientFold::NoAmbientScript,
            Self::NoAmbient { script: false } => AmbientFold::NoAmbientPackage,
            Self::Session => AmbientFold::Registered(ambient_identity(identities, true)),
            Self::Package => AmbientFold::Registered(ambient_identity(identities, false)),
        }
    }
}

/// The marker bytes an ambient component writes: a compile that
/// registers no ambient folds the script reading's zero marker — the
/// byte every ambient-free artifact was already keyed on — and a marker
/// of its own for the package reading.
const AMBIENT_NO_AMBIENT_SCRIPT: u8 = 0;
const AMBIENT_REGISTERED: u8 = 1;
const AMBIENT_NO_AMBIENT_PACKAGE: u8 = 2;

/// The ambient component one key fold writes: the composition's identity
/// when the compile registers one, and otherwise the `--no-ambient`
/// marker its reading picks. A linked member's compile is package-shaped
/// under every session shape, so it folds [`Self::NoAmbientPackage`]
/// rather than the entry's own reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AmbientFold {
    /// The script reading: the zero marker, the one an ambient-free
    /// script artifact has always keyed, so a warm script entry still
    /// serves.
    NoAmbientScript,
    /// The package reading — the member grammar and its `main`
    /// contract: a package root, anything a linked member compiled.
    NoAmbientPackage,
    /// A registered composition's identity.
    Registered(Hash128),
}

impl AmbientFold {
    /// Writes the component's bytes: the marker, then the composition's
    /// identity when one registered.
    pub(crate) fn fold(self, hasher: &mut blake3::Hasher) {
        match self {
            Self::Registered(identity) => {
                hasher.update(&[AMBIENT_REGISTERED]);
                hasher.update(identity.as_bytes());
            },
            Self::NoAmbientScript => {
                hasher.update(&[AMBIENT_NO_AMBIENT_SCRIPT]);
            },
            Self::NoAmbientPackage => {
                hasher.update(&[AMBIENT_NO_AMBIENT_PACKAGE]);
            },
        }
    }
}

/// One linked cache lookup's key inputs, the shape both folds share:
/// the resolved graph's dep identities and native-artifact pins beside
/// the ambient composition the entry session picks. Every
/// `discover_linked` path takes one, so a new pipeline input widens
/// this shape once instead of every caller's argument list.
pub(crate) struct CacheKeys<'a> {
    /// Each resolved dep's recorded identity (the empty list for a
    /// plain script).
    pub(crate) identities: &'a BTreeMap<String, Hash128>,
    /// Each declared native artifact's content pin (the empty list for
    /// a plain script).
    pub(crate) artifacts: &'a BTreeMap<String, Hash128>,
    /// The ambient composition the key folds, beside the reading the
    /// entry compiled.
    pub(crate) ambient: AmbientMode,
}

/// One run's cache handle: the resolved root (absent when the run is
/// uncached), the ambient component the root key folds, the ambient
/// component the dep and shared folds key, the resolved graph's dep
/// identities (the empty list for a plain script), and its native
/// artifact pins (the empty list for a plain script).
pub(crate) struct RunCache {
    root: Option<PathBuf>,
    ambient: AmbientFold,
    dep_ambient: AmbientFold,
    deps: BTreeMap<String, Hash128>,
    artifacts: BTreeMap<String, Hash128>,
    debug: bool,
}

impl RunCache {
    /// Resolves the cache for one plain-script run: no dep identity
    /// beyond the folded components — every name but the ambient
    /// records the zero marker — so the key folds the empty dep list.
    pub(crate) fn discover(enabled: bool, no_ambient: bool) -> Self {
        let empty = BTreeMap::new();
        Self::discover_linked(enabled, &CacheKeys {
            identities: &empty,
            artifacts: &empty,
            ambient: AmbientMode::of(no_ambient, true),
        })
    }

    /// Resolves the cache for one bare built artifact's walk: the
    /// shared dep tier only — no graph identities, no artifact pins, the
    /// ambient identity the artifact's own `@std` dep row derives, read
    /// the same way every graph handle's dep folds read it, so the tier
    /// one world fills is the tier the same world's walk consumes. The
    /// walk's dep demands fold nothing but what the dep modules' own
    /// bytes commit to, so any package run's or build's fill serves.
    pub(crate) fn discover_shared(enabled: bool, ambient: Option<Hash128>) -> Self {
        // an artifact recording no ambient row is the ambient-free
        // build, whose members compiled package-shaped
        let dep_ambient = match ambient {
            Some(identity) => AmbientFold::Registered(identity),
            None => AmbientFold::NoAmbientPackage,
        };
        let debug = std::env::var_os(DEBUG_ENV).is_some_and(|value| !value.is_empty());
        let cache = Self {
            root: enabled.then(ds_pkg::store::cache_root).flatten(),
            ambient: dep_ambient,
            dep_ambient,
            deps: BTreeMap::new(),
            artifacts: BTreeMap::new(),
            debug,
        };
        if cache.debug && cache.root.is_none() {
            eprintln!("ds run cache: off");
        }
        cache
    }

    /// Whether the handle reads and writes at all (the off switch and a
    /// resolvable cache root both hold): a bare artifact walk without it
    /// has no serve at all, and its miss names that.
    pub(crate) fn enabled(&self) -> bool {
        self.root.is_some()
    }

    /// Resolves the cache for one package run. `enabled` is the
    /// `--no-cache` off switch; `keys` are the linked lookup's key
    /// inputs — the resolved graph's dep identities (a non-`@std` dep's
    /// transitive bundle identity, the reserved row's member identity),
    /// which the source text alone does not determine, so the key folds
    /// them and a dep whose resolved content, or any content below it,
    /// changed is another key; the resolved graph's native-artifact
    /// pins, each artifact's name over the content hash of the library
    /// the resolution installed — a bound constant addresses an export
    /// by the installed library's enumeration index, so a repinned
    /// library is another key and a warm module never serves bytecode
    /// that addresses the old library's exports; and the ambient
    /// composition the entry session picks (the ambient's impl bodies
    /// lower into the script module, so the ambient text is a bytecode
    /// input — a package compile over a graph that resolved `@std`
    /// lowers the shrunk core, an entry script session the session
    /// composition).
    pub(crate) fn discover_linked(enabled: bool, keys: &CacheKeys) -> Self {
        let ambient = keys.ambient.folded(keys.identities);
        // the dep and shared folds key the compile that produces the
        // dep artifacts, and a linked member's compile is always
        // package-shaped (`Graph::compile` pins `script` false), so its
        // ambient component follows the package reading no matter which
        // reading or session shape the entry picked: a `ds test`
        // session and a package run over one graph key — and so share —
        // every linked member's artifact, and the shared tier the run
        // and the build fill is the tier a bare artifact's walk derives.
        let dep_ambient = match keys.ambient {
            AmbientMode::NoAmbient { .. } => AmbientFold::NoAmbientPackage,
            AmbientMode::Session | AmbientMode::Package => {
                AmbientFold::Registered(ambient_identity(keys.identities, false))
            },
        };
        let debug = std::env::var_os(DEBUG_ENV).is_some_and(|value| !value.is_empty());
        let cache = Self {
            root: enabled.then(ds_pkg::store::cache_root).flatten(),
            ambient,
            dep_ambient,
            deps: keys.identities.clone(),
            artifacts: keys.artifacts.clone(),
            debug,
        };
        if cache.debug && cache.root.is_none() {
            eprintln!("ds run cache: off");
        }
        cache
    }

    /// The cached artifact for this source beside its sidecar's decoded
    /// verdicts; `None` is the miss every caller falls back from. An unreadable
    /// source and an unreadable, stale, or corrupt artifact are all
    /// misses — never errors — and so is an artifact whose sidecar went
    /// missing or does not decode: the two land together or not at all.
    pub(crate) fn lookup(&self, file: &Path) -> Option<(Module, crate::verdict::EntryVerdicts)> {
        let root = self.root.as_ref()?;
        // a source that cannot be read is a miss; the compile path reports it
        let source = std::fs::read_to_string(file).ok()?;
        let name = module_stem(file)?;
        self.lookup_at(
            root,
            &name,
            &entry_display(file),
            Hash128::compute(source.as_bytes()),
        )
    }

    /// The cached artifact for one package root's composed member set:
    /// the key folds the root's member identity — the same
    /// ascending-path fold a dep-side identity records — so a sibling
    /// member's edit is another key and a warm artifact never serves the
    /// old member set. A one-member root folds its lone member's text
    /// hash, the key the plain-script lookup always answered, so the fix
    /// lands no cache churn there. `None` is the miss every caller falls
    /// back from, exactly `lookup`'s refusals.
    pub(crate) fn lookup_root(
        &self,
        file: &Path,
        members: &[crate::package::Member],
    ) -> Option<(Module, crate::verdict::EntryVerdicts)> {
        let root = self.root.as_ref()?;
        let name = module_stem(file)?;
        let identity = crate::package::member_identity(members);
        self.lookup_at(root, &name, &entry_display(file), identity)
    }

    /// One cached artifact's keyed read for `(name, display, identity)`
    /// beside its verdict sidecar: the fold already keys on all three, so
    /// the header check pins the artifact honestly against the demand, and
    /// the sidecar's decode against the served module's own tags pins it
    /// the same way — bytes the compile never recorded are the corruption
    /// every other artifact shape answers with a miss, never a serve.
    fn lookup_at(
        &self,
        root: &Path,
        name: &str,
        display: &str,
        identity: Hash128,
    ) -> Option<(Module, crate::verdict::EntryVerdicts)> {
        let artifact = cache_path(root, TARGET_SEGMENT, self.key(name, display, identity));
        let Ok(module) = read_artifact(&artifact) else {
            return self.miss(Family::Run, &artifact);
        };
        if module.source_hash() != identity || module.name() != name {
            return self.miss(Family::Run, &artifact);
        }
        let Some(sidecar) = read_verdict_sidecar(&artifact) else {
            return self.miss(Family::Run, &artifact);
        };
        // the fold's inputs determine the sidecar's bytes, so a sidecar
        // that does not decode against the served module's tags is
        // corruption — truncation, bit rot, a lost rename — and serving
        // it would answer a run with verdicts the compile never
        // recorded (a failure rendered as data, an int answer exiting
        // 0). The miss sends the caller's compile here, and the store
        // rewrites the pair.
        let Some(verdicts) = crate::verdict::decode(&sidecar, module.tags()) else {
            return self.miss(Family::Run, &artifact);
        };
        self.report(Family::Run, "hit", &artifact);
        Some((module, verdicts))
    }

    /// Writes one successfully compiled module under the key its own
    /// compile read, its verdict sidecar beside it: `file` is the entry
    /// whose display path the module's span records carry. Every failure is
    /// silent — the run already succeeded.
    pub(crate) fn store(&self, file: &Path, module: &Module, verdicts: &[u8]) {
        let Some(root) = &self.root else {
            return;
        };
        let name = module.name();
        let hash = module.source_hash();
        let artifact = cache_path(
            root,
            TARGET_SEGMENT,
            self.key(name, &entry_display(file), hash),
        );
        if artifact_validates(&artifact, name, hash)
            && read_verdict_sidecar(&artifact).is_some_and(|bytes| bytes == verdicts)
        {
            return;
        }
        write_atomic(&artifact, &ds_mod::write(module));
        write_atomic(&verdict_path(&artifact), verdicts);
        note_store_write(root, &artifact);
    }

    /// The cached compiled module for one linked dep member, when the
    /// graph resolved the name and the load walk demands exactly the
    /// content the graph pinned: `None` is the miss every caller falls
    /// back from. A name the graph never resolved (the ambient's merged
    /// reading, a zero-marker link) is no lookup — the ordinary serve
    /// answers those. A served module's header carries the transitive
    /// bundle identity the demand names — the module compiled against
    /// any other transitive world has another header — so the header
    /// check pins the artifact to the demand's own world and never to a
    /// member fold two worlds can share.
    pub(crate) fn lookup_dep(&self, name: &str, linked: Hash128) -> Option<Module> {
        let root = self.root.as_ref()?;
        if self.deps.get(name) != Some(&linked) {
            return None;
        }
        let artifact = cache_path(root, TARGET_SEGMENT, self.dep_key(name, linked));
        let Ok(module) = read_artifact(&artifact) else {
            return self.miss(Family::Dep, &artifact);
        };
        if module.name() != name || module.source_hash() != linked {
            return self.miss(Family::Dep, &artifact);
        }
        self.report(Family::Dep, "hit", &artifact);
        Some(module)
    }

    /// Writes one linked dep member's compiled module under the key
    /// `lookup_dep` reads: the module the walk just installed for this
    /// name at the identity the graph pinned. Every failure is silent —
    /// the run already succeeded.
    pub(crate) fn store_dep(&self, name: &str, linked: Hash128, module: &Module) {
        let Some(root) = &self.root else {
            return;
        };
        if self.deps.get(name) != Some(&linked)
            || module.name() != name
            || module.source_hash() != linked
        {
            return;
        }
        let artifact = cache_path(root, TARGET_SEGMENT, self.dep_key(name, linked));
        if artifact_validates(&artifact, name, linked) {
            return;
        }
        write_atomic(&artifact, &ds_mod::write(module));
        note_store_write(root, &artifact);
    }

    /// The compiled module one linked dep member's graph-free tier holds
    /// for the demanded `(name, identity)`: the artifact any walk
    /// consumes — a built package artifact's bare walk among them — under
    /// the same header revalidation `lookup_dep` applies, so a served
    /// module is exactly the `(name, source hash)` the demand names and
    /// the loader's own link checks judge everything beyond it. `None`
    /// is the miss every caller falls back from.
    pub(crate) fn lookup_shared_dep(&self, name: &str, linked: Hash128) -> Option<Module> {
        let root = self.root.as_ref()?;
        let artifact = cache_path(root, TARGET_SEGMENT, self.shared_dep_key(name, linked));
        let Ok(module) = read_artifact(&artifact) else {
            return self.miss(Family::Shared, &artifact);
        };
        if module.name() != name || module.source_hash() != linked {
            return self.miss(Family::Shared, &artifact);
        }
        self.report(Family::Shared, "hit", &artifact);
        Some(module)
    }

    /// Writes one linked dep member's compiled module under the key
    /// `lookup_shared_dep` reads, beside the graph-keyed artifact
    /// `store_dep` writes: the same module twice, one per fold, so a
    /// package run's cold compile serves both its own graph's warm
    /// re-runs and any bare built artifact's walk. Every failure is
    /// silent — the run already succeeded.
    pub(crate) fn store_shared_dep(&self, name: &str, linked: Hash128, module: &Module) {
        let Some(root) = &self.root else {
            return;
        };
        if module.name() != name || module.source_hash() != linked {
            return;
        }
        let artifact = cache_path(root, TARGET_SEGMENT, self.shared_dep_key(name, linked));
        if artifact_validates(&artifact, name, linked) {
            return;
        }
        write_atomic(&artifact, &ds_mod::write(module));
        note_store_write(root, &artifact);
    }

    /// The cached `.dsi` beside one linked dep member's dsmod: the same
    /// dep fold key with the artifact extension, so the member's checked
    /// prefix — the surface `ds info` and the LSP hover serve — lands
    /// beside its module. `None` when the cache is off.
    pub(crate) fn dep_dsi_path(&self, name: &str, linked: Hash128) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        Some(cache_path(root, TARGET_SEGMENT, self.dep_key(name, linked)).with_extension("dsi"))
    }

    /// The dep `.dsi` tier's presence check for one linked member: the
    /// artifact beside its cached dsmod exists and its 16-byte source-hash
    /// header names the demand's identity. The header alone is the
    /// question — the prefix is content-addressed, so only the framing can
    /// disagree — and decoding the payload here cost one full postcard
    /// decode per dep per warm walk. The write once rode the dsmod-writing
    /// compile alone, so a prefix lost beside a warm dsmod (a deleted
    /// artifact, a write that failed silently) was never re-written — the warm
    /// walk compiled nothing. The check is the observable the walk's
    /// back-fill reads: `false` names the one compile that re-writes the
    /// prefix, after which every warm walk pays this check alone.
    ///
    /// A bit-rotten artifact behind a matching header answers `true` here
    /// and is a miss at every reader, which falls back to the fresh
    /// compute — one extra compile of that dep, never a wrong serve. The
    /// store's own skip keeps the full decode, so the next compile of that
    /// dep replaces the rotten bytes.
    pub(crate) fn dep_dsi_serves(&self, name: &str, linked: Hash128) -> bool {
        if self.deps.get(name) != Some(&linked) {
            return false;
        }
        self.dep_dsi_path(name, linked).is_some_and(|artifact| {
            std::fs::read(&artifact).is_ok_and(|bytes| ds_dsi::header_serves(&bytes, linked))
        })
    }

    /// Persists one linked dep member's checked prefix beside its cached
    /// dsmod, under the same key: the fresh declaration-phase snapshot
    /// (a second declare pass, the same shape the prefix tier's own
    /// store pays once per changed source), the solved method rows, and
    /// the compile's own effect rows, headed by the member's identity —
    /// the same hash the dsmod beside it validates against. A
    /// `--no-ambient` compile persists the same way under the zero
    /// marker its dep key folds. Every failure is silent — the
    /// run already succeeded.
    pub(crate) fn store_dep_dsi(
        &self,
        name: &str,
        identity: Hash128,
        analyzed: &ds_check::Analyzed,
        effects: &ds_check::Effects,
        declared: &ds_check::DeclaredRows,
        world: &ds_check::WorldCaps,
    ) {
        let Some(root) = self.root.as_ref() else {
            return;
        };
        if self.deps.get(name) != Some(&identity) {
            return;
        }
        let Some(artifact) = self.dep_dsi_path(name, identity) else {
            return;
        };
        // content addressing makes an artifact that already decodes
        // against this identity the exact bytes this write would
        // produce, so an existing one skips the extraction entirely; the
        // full decode is deliberate here — it is the repair seam the
        // presence probe's header-only answer cannot be, so a bit-rotten
        // artifact behind a matching header is replaced by the first
        // compile of its dep
        if std::fs::read(&artifact)
            .is_ok_and(|bytes| ds_dsi::decode_prefix(&bytes, identity).is_ok())
        {
            return;
        }
        let (snapshot, snapshot_diags) = ds_check::decls::build(
            &analyzed.package,
            &analyzed.asts[..],
            &analyzed.resolutions[..],
        );
        if !snapshot_diags.is_empty() {
            return;
        }
        let method_rows = ds_check::effects::solved_method_rows(
            &analyzed.asts[..],
            &analyzed.package,
            &analyzed.resolutions[..],
            declared,
            world,
        );
        let payload = ds_dsi::extract(&snapshot, analyzed, effects, &method_rows);
        write_atomic(&artifact, &ds_dsi::artifact_bytes(identity, &payload));
        note_store_write(root, &artifact);
    }

    /// Notes one write this tier landed outside its own store methods --
    /// the checked-in `@std` prefix back-fill is the one -- so a counted
    /// tier holds no unnoted write. Silent when the cache is off, the
    /// store methods' own discipline.
    pub(crate) fn note_write(&self, artifact: &Path) {
        if let Some(root) = &self.root {
            note_store_write(root, artifact);
        }
    }

    /// The blake3-128 fold over every input that changes the produced
    /// bytecode for one source text, each component framed so none can
    /// prefix another:
    /// - the domain tag above;
    /// - the module name: the file stem lands in the artifact header;
    /// - the compile's content identity: a plain script's or one-member root's source hash, a
    ///   multi-member root's composed member fold, so a sibling edit is another key;
    /// - the ambient component (see [`AmbientFold`]): the registered composition's identity when
    ///   the compile lowers one, otherwise the marker its reading picks — the script reading folds
    ///   the entry's top-level statements into a synthesized `main` and the package reading keeps
    ///   the member grammar and demands the root's own `main`, so the two readings never share a
    ///   key;
    /// - each resolved dep's link name and recorded identity in ascending name order: a non-`@std`
    ///   dep's transitive bundle identity (its own manifest's dep pins included) and the reserved
    ///   row's member identity. The source text alone does not determine them, so a dep whose
    ///   resolved content — or any content below it — changed is another key and never serves an
    ///   artifact linked against the old world. A plain script folds the empty list — its recorded
    ///   dep hashes are pure functions of the components above (the ambient's for `@std`, the zero
    ///   marker otherwise);
    /// - each resolved native artifact's name and content hash in ascending name order, over the
    ///   list's own marker: a bound constant addresses an export by the installed library's
    ///   enumeration index, so a repinned library (a moved `[artifacts]` hash under one name) is
    ///   another key and a warm module never serves bytecode that addresses the old library's
    ///   exports;
    /// - the entry's display path: the compile records it in the artifact's span records — a trap's
    ///   backtrace and every rendered span name it — so two same-stem sources of one text in
    ///   different directories never serve each other's file names;
    /// - the dsmod format version: the reader refuses foreign versions anyway, and folding it
    ///   re-keys instead of paying the refused read;
    /// - the build identity: a build-time digest of the compiler crates' source trees (the package
    ///   version alone in packaged builds), so two builds whose bytecode output can differ never
    ///   share an artifact;
    /// - the host target's os and arch words: the compiler's own target, the same words the
    ///   conditional imports answer, so a host whose import set differs composes different bytecode
    ///   and never serves or answers another host's artifact.
    fn key(&self, module_name: &str, display: &str, source_hash: Hash128) -> Hash128 {
        self.fold(
            KEY_DOMAIN,
            module_name,
            Some(display),
            source_hash,
            self.ambient,
        )
    }

    /// The dep-member fold: the same component set over its own domain
    /// tag, keyed on the member's link name and its transitive bundle
    /// identity. The ambient the fold keys is the dep compile's own
    /// composition — a linked member compiles package-shaped under
    /// every session shape, so a `ds test` session and a package run
    /// over one graph key the member alike and each serves the other's
    /// artifacts from disk. The graph identities and artifact pins ride the fold like
    /// the root's: a dep module's own dep list pins the content its
    /// imports linked at, so any dep's moved identity is another key for
    /// every member, and a moved artifact pin re-keys the member the same
    /// way — an artifact linked against a transitive dep's old content
    /// never serves a new resolution. The fold carries no display path:
    /// a linked member's compile records its bundle-relative member
    /// paths, and a dep's identity is the content hash over its bundle,
    /// those paths included.
    fn dep_key(&self, name: &str, identity: Hash128) -> Hash128 {
        self.fold(DEP_KEY_DOMAIN, name, None, identity, self.dep_ambient)
    }

    /// The shared dep-member fold: the member's link name and transitive
    /// bundle identity over the dep composition's ambient identity, the
    /// format version, and the build identity — the components the dep
    /// module's own bytes commit to, never the consuming graph's. The
    /// ambient rides the package reading a linked member's compile always
    /// composes, the same reading a bare artifact walk derives off the
    /// artifact's own `@std` row, so the tier one world's run or build
    /// fills is the tier the same world's walk consumes. The dep module's own link
    /// table pins its transitive content and the walk's install-time
    /// checks judge it, so the tier never dresses one world's module as
    /// another: two transitive worlds land two keys, and a demand no key
    /// answers is a miss whose refusal names the fill.
    fn shared_dep_key(&self, name: &str, identity: Hash128) -> Hash128 {
        fold_components(
            SHARED_DEP_KEY_DOMAIN,
            name,
            None,
            identity,
            self.dep_ambient,
            &BTreeMap::new(),
            &BTreeMap::new(),
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
    }

    /// One domain-tagged blake3-128 fold over the shared component set
    /// (see `key`'s component list), the caller picking the ambient
    /// component the tier keys: the entry's for the root fold, the dep
    /// compile's own for the dep fold.
    fn fold(
        &self,
        domain: &[u8],
        module_name: &str,
        display: Option<&str>,
        source_hash: Hash128,
        ambient: AmbientFold,
    ) -> Hash128 {
        fold_components(
            domain,
            module_name,
            display,
            source_hash,
            ambient,
            &self.deps,
            &self.artifacts,
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
    }

    /// Reports one lookup decision on stderr when the debug switch is
    /// set: the observable that proves which path a run took without
    /// timing it. The family names the artifact tier the decision is
    /// about — a dep tier's `hit` is the proof a warm run served the
    /// dep members from disk instead of compiling them, since the
    /// module bytes cannot prove it (a fresh compile answers the same
    /// bytes).
    fn report(&self, family: Family, state: &str, artifact: &Path) {
        if self.debug {
            eprintln!("{}: {state} {}", family.prefix(), artifact.display());
        }
    }

    fn miss<T>(&self, family: Family, artifact: &Path) -> Option<T> {
        self.report(family, "miss", artifact);
        None
    }
}

/// Which cache family one debug line names: the root fold's module
/// tier, a linked dep member's graph-keyed artifact, or the shared
/// graph-free dep tier — the two artifact families share the
/// root, and the line tells them apart.
enum Family {
    Run,
    Dep,
    /// The graph-free compiled-dep tier a bare built artifact's walk
    /// consumes.
    Shared,
}

impl Family {
    /// The debug line's family prefix.
    fn prefix(self) -> &'static str {
        match self {
            Family::Run => "ds run cache",
            Family::Dep => "ds dep cache",
            Family::Shared => "ds dep shared cache",
        }
    }
}

/// Folds one length-prefixed UTF-8 component so adjacent
/// variable-length components cannot splice.
pub(crate) fn fold_str(hasher: &mut blake3::Hasher, text: &str) {
    hasher.update(&(text.len() as u64).to_le_bytes());
    hasher.update(text.as_bytes());
}

/// The host-target component one key fold appends: the compiler
/// target's os and arch words, framed like any string component. A
/// compile's conditional imports answer these very words, so the
/// bytecode and the front-end tables move with the host and the key
/// moves with them — two hosts sharing one `$DS_CACHE` never serve
/// each other's artifacts.
pub(crate) fn fold_host(hasher: &mut blake3::Hasher, os: &str, arch: &str) {
    fold_str(hasher, os);
    fold_str(hasher, arch);
}

/// One domain-tagged blake3-128 fold over every input that changes the
/// produced bytecode for one source text: the module name, the entry's
/// display path where the artifact records one (the root and prefix tiers;
/// a dep member's compile records bundle-relative paths its identity
/// already folds), the content identity, the ambient component (the
/// registered composition's identity or the reading's marker), the
/// caller's dep identities and artifact pins (the
/// graph fold's extra components; the shared dep fold passes both maps
/// empty), the dsmod format version, the build identity, and the host target
/// words. The host words ride as inputs so a fold's divergence across
/// triples is testable where the fold is defined; every production caller
/// passes the compiler's own target.
// One parameter per key component, so every fold reads its own input's name.
#[allow(clippy::too_many_arguments)]
fn fold_components(
    domain: &[u8],
    module_name: &str,
    display: Option<&str>,
    source_hash: Hash128,
    ambient: AmbientFold,
    deps: &BTreeMap<String, Hash128>,
    artifacts: &BTreeMap<String, Hash128>,
    host_os: &str,
    host_arch: &str,
) -> Hash128 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    fold_str(&mut hasher, module_name);
    if let Some(display) = display {
        fold_str(&mut hasher, display);
    }
    hasher.update(source_hash.as_bytes());
    ambient.fold(&mut hasher);
    // the dep identities the resolved graph pinned, each name framed
    // around its hash so no two pairs splice; a plain script folds the
    // empty list (see `key`'s doc)
    hasher.update(&(deps.len() as u64).to_le_bytes());
    for (name, content) in deps {
        fold_str(&mut hasher, name);
        hasher.update(content.as_bytes());
    }
    // the resolved graph's artifact pins, each name framed around its
    // hash over the list's own marker (a plain script folds the empty
    // list; see `key`'s doc)
    hasher.update(ARTIFACT_LIST_TAG);
    hasher.update(&(artifacts.len() as u64).to_le_bytes());
    for (name, hash) in artifacts {
        fold_str(&mut hasher, name);
        hasher.update(hash.as_bytes());
    }
    hasher.update(&[FORMAT_VERSION]);
    fold_str(&mut hasher, BUILD_ID);
    fold_host(&mut hasher, host_os, host_arch);
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest.as_bytes()[..16]);
    Hash128::new(bytes)
}

/// Whether the artifact already under `path` validates as the module
/// `(name, hash)` names: content addressing makes an artifact that
/// passes this check the exact bytes the write would produce, so an
/// existing one is the write and the store skips it.
fn artifact_validates(path: &Path, name: &str, hash: Hash128) -> bool {
    read_artifact(path).is_ok_and(|module| module.name() == name && module.source_hash() == hash)
}

/// The bytes one landed write occupies in its counted tier: the named
/// file plus the verdict sidecar beside it when one exists, the whole
/// entry the write lands in.
fn entry_bytes(artifact: &Path) -> u64 {
    let sidecar = verdict_path(artifact);
    file_bytes(artifact).saturating_add(file_bytes(&sidecar))
}

/// One file's byte length, `0` when the stat fails.
fn file_bytes(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |meta| meta.len())
}

/// The verdict sidecar's path: the artifact's own name with the verdict
/// extension, so the two share the keyed directory entry.
fn verdict_path(artifact: &Path) -> PathBuf {
    let mut path = artifact.to_path_buf();
    path.set_extension("verdict");
    path
}

/// The verdict sidecar beside one artifact, `None` when absent.
fn read_verdict_sidecar(artifact: &Path) -> Option<Vec<u8>> {
    std::fs::read(verdict_path(artifact)).ok()
}

/// Lands one artifact's bytes under its content-addressed path with
/// the temp-plus-rename discipline every `$DS_CACHE` writer shares
/// (this helper and the prefix cache's `.dsi` store both ride it):
/// concurrent writers race to byte-identical content and a reader
/// never sees a partial file. The rename replaces an existing target,
/// so a lost race and a repair over a corrupt artifact both land the
/// identical bytes.
/// Every failure is silent — the caller's run already succeeded.
pub(crate) fn write_atomic(artifact: &Path, bytes: &[u8]) {
    let Some(dir) = artifact.parent() else {
        return;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let Ok(mut temp) = tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .tempfile_in(dir)
    else {
        return;
    };
    if temp.write_all(bytes).is_err() {
        return;
    }
    let _ = temp.persist(artifact);
}

/// The module name the source path derives (the file stem, lossily) —
/// the same derivation the compile path records; a path with no stem is
/// a miss (the compile path reports it).
fn module_stem(path: &Path) -> Option<String> {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.is_empty())
}

/// The entry's display path: the string the compile registers the entry
/// source under, so the artifact's span records carry exactly this spelling
/// and the key folds it. `Path::display` is the compile path's own
/// rendering, so the two can never disagree.
pub(crate) fn entry_display(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        ffi::OsStr,
        fs,
        path::{Path, PathBuf},
        sync::Mutex,
        time::{Duration, SystemTime},
    };

    use ds_mod::Hash128;

    use super::{
        AmbientFold, AmbientMode, BUILD_ID, CACHE_BUDGET, CACHE_BYTES, CacheKeys, RunCache,
        cache_budget_from, note_into_tally, note_store_write, parse_cache_limit, sweep_store,
    };

    /// One written cache file under a synthetic store, stamped with the
    /// mtime the eviction order reads.
    fn write_cache_file(
        root: &Path,
        relative: &str,
        bytes: usize,
        modified: SystemTime,
    ) -> PathBuf {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().expect("a cache file has a parent"))
            .expect("the cache segment creates");
        fs::write(&path, vec![0u8; bytes]).expect("the cache file writes");
        let file = fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("the cache file opens");
        file.set_times(fs::FileTimes::new().set_modified(modified))
            .expect("the cache file mtime stamps");
        path
    }

    /// Every file under `root` with the given extension.
    fn cache_artifacts(root: &Path, extension: &str) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut dirs = vec![root.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            let Ok(rows) = fs::read_dir(&dir) else {
                continue;
            };
            for row in rows.flatten() {
                let path = row.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|ext| ext == extension) {
                    found.push(path);
                }
            }
        }
        found
    }

    #[test]
    fn the_build_identity_is_present() {
        assert_ne!(BUILD_ID, "");
    }

    /// The dep-identity fold re-keys: one dep's changed content moves
    /// the key, the link name frames its hash (no two pairs splice),
    /// and a plain script keeps the empty-list fold its recorded hashes
    /// (pure functions of the folded components) already determine.
    #[test]
    fn the_dep_identity_fold_rekeys() {
        let source = Hash128::compute(b"fn main() -> () { }");
        let plain = RunCache::discover(false, false);
        let at = |identity: &[u8]| {
            RunCache::discover_linked(false, &CacheKeys {
                identities: &BTreeMap::from([("@lib".to_owned(), Hash128::compute(identity))]),
                artifacts: &BTreeMap::new(),
                ambient: AmbientMode::Package,
            })
        };
        assert_ne!(
            at(b"one").key("app", "app.ds", source),
            at(b"two").key("app", "app.ds", source),
            "a dep's changed content is another key"
        );
        assert_ne!(
            plain.key("app", "app.ds", source),
            at(b"one").key("app", "app.ds", source),
            "a resolved identity never serves a plain script's key"
        );
        let named = RunCache::discover_linked(false, &CacheKeys {
            identities: &BTreeMap::from([
                ("@a".to_owned(), Hash128::compute(b"one")),
                ("@b".to_owned(), Hash128::compute(b"two")),
            ]),
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::Package,
        });
        let swapped = RunCache::discover_linked(false, &CacheKeys {
            identities: &BTreeMap::from([
                ("@a".to_owned(), Hash128::compute(b"two")),
                ("@b".to_owned(), Hash128::compute(b"one")),
            ]),
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::Package,
        });
        assert_ne!(
            named.key("app", "app.ds", source),
            swapped.key("app", "app.ds", source),
            "the link name frames its hash"
        );
    }

    /// The ambient shape re-keys over a std-declaring graph: an entry
    /// script session composes the merged ambient (its bodies lower
    /// into its module) while a package compile lowers the shrunk
    /// core, so two compiles of the same members over the same
    /// resolution never share a key — an artifact the merged reading
    /// wrote never serves the core reading.
    #[test]
    fn the_ambient_shape_rekeys_over_a_std_declaring_graph() {
        let source = Hash128::compute(b"fn main() -> () { }");
        let identities = BTreeMap::from([("@std".to_owned(), Hash128::compute(b"bundle"))]);
        let session = RunCache::discover_linked(false, &CacheKeys {
            identities: &identities,
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::Session,
        });
        let package = RunCache::discover_linked(false, &CacheKeys {
            identities: &identities,
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::Package,
        });
        assert_ne!(
            session.key("app", "app.ds", source),
            package.key("app", "app.ds", source),
            "the ambient composition is a bytecode input the key folds"
        );
    }

    /// The no-ambient marker re-keys both folds: a `--no-ambient`
    /// package root's and dep-member keys (the dsmod and the `.dsi`
    /// beside it) never agree with the ambient-shaped fold over the same
    /// resolution, so a warm artifact of one shape never serves the
    /// other's compile.
    #[test]
    fn the_no_ambient_marker_rekeys_both_folds() {
        let source = Hash128::compute(b"fn main() -> () { }");
        let member = Hash128::compute(b"pub fn twice(n: int) -> int { 2 * n }");
        let deps = BTreeMap::from([("@lib".to_owned(), Hash128::compute(b"one"))]);
        let ambient = RunCache::discover_linked(false, &CacheKeys {
            identities: &deps,
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::Package,
        });
        let bare = RunCache::discover_linked(false, &CacheKeys {
            identities: &deps,
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::NoAmbient { script: false },
        });
        assert_ne!(
            ambient.key("app", "app.ds", source),
            bare.key("app", "app.ds", source),
            "the root fold re-keys on the ambient's absence"
        );
        assert_ne!(
            ambient.dep_key("@lib", member),
            bare.dep_key("@lib", member),
            "the dep fold re-keys on the ambient's absence"
        );
    }

    /// The reading re-keys the root fold without the ambient: the script
    /// reading folds the file's top-level statements into a synthesized
    /// `main`, the package reading keeps the member grammar and demands
    /// the root's own `main`, so one source text compiles to two modules
    /// and the two readings never share a key. A linked member compiles
    /// package-shaped under either reading.
    #[test]
    fn the_no_ambient_reading_rekeys_the_root_fold() {
        let source = Hash128::compute(b"const k = 1");
        let member = Hash128::compute(b"pub fn twice(n: int) -> int { 2 * n }");
        let at = |script: bool| {
            RunCache::discover_linked(false, &CacheKeys {
                identities: &BTreeMap::new(),
                artifacts: &BTreeMap::new(),
                ambient: AmbientMode::NoAmbient { script },
            })
        };
        assert_ne!(
            at(true).key("app", "app.ds", source),
            at(false).key("app", "app.ds", source),
            "the reading is a bytecode input the key folds"
        );
        assert_eq!(
            at(true).dep_key("@lib", member),
            at(false).dep_key("@lib", member),
            "a linked member compiles package-shaped under either reading"
        );
        // the ambient-free plain-script handle keys the script reading
        assert_eq!(
            RunCache::discover(false, true).key("app", "app.ds", source),
            at(true).key("app", "app.ds", source),
            "the ambient-free script path keys the script reading"
        );
    }

    /// The ambient component's bytes decide which artifacts a warm run
    /// serves, so each shape keeps its own: the script reading folds the
    /// zero marker byte alone — the byte ambient-free script artifacts
    /// were already keyed on — and a registered composition folds its
    /// marker then the identity.
    #[test]
    fn the_ambient_component_bytes_stay_the_warm_cache() {
        let bytes = |component: AmbientFold| {
            let mut hasher = blake3::Hasher::new();
            component.fold(&mut hasher);
            *hasher.finalize().as_bytes()
        };
        assert_eq!(
            bytes(AmbientFold::NoAmbientScript),
            *blake3::hash(&[0u8]).as_bytes(),
            "the script reading keeps the zero marker"
        );
        let identity = Hash128::compute(b"ambient");
        let mut expected = blake3::Hasher::new();
        expected.update(&[1]);
        expected.update(identity.as_bytes());
        assert_eq!(
            bytes(AmbientFold::Registered(identity)),
            *expected.finalize().as_bytes(),
            "a registered composition keeps the marker then its identity"
        );
        assert_ne!(
            bytes(AmbientFold::NoAmbientPackage),
            bytes(AmbientFold::NoAmbientScript),
            "the package reading takes a marker of its own"
        );
    }

    /// The dep-member fold re-keys on the member's own identity and on
    /// every graph identity, and its domain never collides with the
    /// root fold — a root artifact and a dep artifact of the same name
    /// and content are different modules (the entry session's host
    /// member rides the root compile alone), so the domains must keep
    /// them apart.
    #[test]
    fn the_dep_member_fold_rekeys_and_stays_its_own_domain() {
        let member = Hash128::compute(b"pub fn twice(n: int) -> int { 2 * n }");
        let at = |identity: &[u8]| {
            RunCache::discover_linked(false, &CacheKeys {
                identities: &BTreeMap::from([("@deep".to_owned(), Hash128::compute(identity))]),
                artifacts: &BTreeMap::new(),
                ambient: AmbientMode::Package,
            })
        };
        assert_ne!(
            at(b"one").dep_key("@lib", member),
            at(b"two").dep_key("@lib", member),
            "a graph dep's moved identity re-keys the member fold"
        );
        let other_member = Hash128::compute(b"pub fn twice(n: int) -> int { 3 * n }");
        assert_ne!(
            at(b"one").dep_key("@lib", member),
            at(b"one").dep_key("@lib", other_member),
            "the member's own content identity re-keys"
        );
        assert_ne!(
            at(b"one").dep_key("@lib", member),
            at(b"one").key("@lib", "lib.ds", member),
            "the dep fold never answers the root fold's domain"
        );
    }

    /// The shared dep fold is graph-free: the member's own identity and
    /// the ambient identity re-key it, the consuming graph's dep
    /// identities and artifact pins do not, and its domain never
    /// collides with the graph-keyed dep fold — the property a bare
    /// built artifact's walk stands on, since any graph's fill must
    /// serve it and a served artifact must never answer a foreign
    /// member identity. The member identity here is the transitive
    /// bundle identity, so two worlds never share one entry.
    #[test]
    fn the_shared_dep_fold_is_graph_free() {
        let member = Hash128::compute(b"pub fn twice(n: int) -> int { 2 * n }");
        let shared =
            |identity: &[u8]| RunCache::discover_shared(false, Some(Hash128::compute(identity)));
        assert_ne!(
            shared(b"core").shared_dep_key("@lib", member),
            shared(b"session").shared_dep_key("@lib", member),
            "the ambient identity re-keys the shared fold"
        );
        assert_ne!(
            shared(b"core").shared_dep_key("@lib", member),
            shared(b"core").shared_dep_key("@lib", Hash128::compute(b"other")),
            "the member's own identity re-keys the shared fold"
        );
        // the graphed handle's ambient is the merged identity (a graph
        // with no `@std` declared, the package shape), so the graph-free
        // twin carries the same one — the assertion below isolates the
        // graph's own components, the ambient never the mover
        let bare = RunCache::discover_shared(
            false,
            Some(super::ambient_identity(
                &BTreeMap::from([
                    ("@deep".to_owned(), Hash128::compute(b"one")),
                    ("@other".to_owned(), Hash128::compute(b"two")),
                ]),
                false,
            )),
        );
        let graphed = RunCache::discover_linked(false, &CacheKeys {
            identities: &BTreeMap::from([
                ("@deep".to_owned(), Hash128::compute(b"one")),
                ("@other".to_owned(), Hash128::compute(b"two")),
            ]),
            artifacts: &BTreeMap::from([("math".to_owned(), Hash128::compute(b"pin"))]),
            ambient: AmbientMode::Package,
        });
        assert_eq!(
            bare.shared_dep_key("@lib", member),
            graphed.shared_dep_key("@lib", member),
            "the consuming graph's components never move the shared key"
        );
        assert_ne!(
            bare.shared_dep_key("@lib", member),
            graphed.dep_key("@lib", member),
            "the shared fold never answers the graph-keyed dep fold's domain"
        );
    }

    /// The artifact-pin fold re-keys: a moved pin moves the key (a bound
    /// constant addresses an export by the installed library's
    /// enumeration index, so a repinned library must never serve the
    /// module compiled against the old one), the pin's name frames its
    /// hash, and the dep-member fold re-keys alike.
    #[test]
    fn the_artifact_pin_fold_rekeys() {
        let source = Hash128::compute(b"fn main() -> () { }");
        let plain = RunCache::discover(false, false);
        let pinned = |hash: &[u8]| {
            RunCache::discover_linked(false, &CacheKeys {
                identities: &BTreeMap::new(),
                artifacts: &BTreeMap::from([("math".to_owned(), Hash128::compute(hash))]),
                ambient: AmbientMode::Package,
            })
        };
        assert_ne!(
            pinned(b"one").key("app", "app.ds", source),
            pinned(b"two").key("app", "app.ds", source),
            "a moved pin is another key"
        );
        assert_ne!(
            plain.key("app", "app.ds", source),
            pinned(b"one").key("app", "app.ds", source),
            "a pinned graph never serves a plain script's key"
        );
        assert_ne!(
            pinned(b"one").dep_key("@lib", source),
            pinned(b"two").dep_key("@lib", source),
            "a moved pin re-keys the dep-member fold"
        );
        let both = RunCache::discover_linked(false, &CacheKeys {
            identities: &BTreeMap::new(),
            artifacts: &BTreeMap::from([
                ("aa".to_owned(), Hash128::compute(b"one")),
                ("bb".to_owned(), Hash128::compute(b"two")),
            ]),
            ambient: AmbientMode::Package,
        });
        let swapped = RunCache::discover_linked(false, &CacheKeys {
            identities: &BTreeMap::new(),
            artifacts: &BTreeMap::from([
                ("aa".to_owned(), Hash128::compute(b"two")),
                ("bb".to_owned(), Hash128::compute(b"one")),
            ]),
            ambient: AmbientMode::Package,
        });
        assert_ne!(
            both.key("app", "app.ds", source),
            swapped.key("app", "app.ds", source),
            "the pin's name frames its hash"
        );
    }

    /// The host target words re-key every fold: two hosts whose
    /// conditional imports differ compose different bytecode over one
    /// source, so a fold keyed over one target's words never answers
    /// another target's lookup. The fold's inputs are tested directly —
    /// the compiler's own target rides every production call, and no
    /// test spawns a real cross-host pair.
    #[test]
    fn the_host_target_words_rekey_every_fold() {
        let source = Hash128::compute(b"fn main() -> () { }");
        let member = Hash128::compute(b"pub fn twice(n: int) -> int { 2 * n }");
        let ambient = AmbientFold::Registered(Hash128::compute(b"ambient"));
        let at = |os: &'static str, arch: &'static str| {
            super::fold_components(
                super::KEY_DOMAIN,
                "app",
                Some("app.ds"),
                source,
                ambient,
                &BTreeMap::new(),
                &BTreeMap::new(),
                os,
                arch,
            )
        };
        assert_ne!(
            at("windows", "x86_64"),
            at("linux", "x86_64"),
            "the os word re-keys the root fold"
        );
        assert_ne!(
            at("windows", "x86_64"),
            at("windows", "aarch64"),
            "the arch word re-keys the root fold"
        );
        let deps = BTreeMap::from([("@lib".to_owned(), Hash128::compute(b"one"))]);
        let graphed = |os: &'static str, arch: &'static str| {
            super::fold_components(
                super::DEP_KEY_DOMAIN,
                "@lib",
                None,
                member,
                ambient,
                &deps,
                &BTreeMap::new(),
                os,
                arch,
            )
        };
        assert_ne!(
            graphed("windows", "x86_64"),
            graphed("linux", "x86_64"),
            "the host words re-key the dep fold"
        );
        let shared = |os: &'static str, arch: &'static str| {
            super::fold_components(
                super::SHARED_DEP_KEY_DOMAIN,
                "@lib",
                None,
                member,
                ambient,
                &BTreeMap::new(),
                &BTreeMap::new(),
                os,
                arch,
            )
        };
        assert_ne!(
            shared("windows", "x86_64"),
            shared("linux", "x86_64"),
            "the host words re-key the shared dep fold"
        );
    }

    /// The entry's recorded display path re-keys the root fold: the compile
    /// registers the entry source under its invocation spelling and the
    /// artifact's span records carry that string, so two byte-identical
    /// sources of one stem in different directories are different modules and
    /// never serve each other's file names. The dep and shared folds carry no
    /// display: a linked member's compile records its bundle-relative paths,
    /// which a dep identity already folds.
    #[test]
    fn the_entry_display_rekeys_the_root_fold() {
        let source = Hash128::compute(b"fn main() -> () { }");
        let cache = RunCache::discover(false, false);
        assert_ne!(
            cache.key("app", "/one/app.ds", source),
            cache.key("app", "/two/app.ds", source),
            "the recorded entry path is an artifact input the key folds"
        );
        assert_eq!(
            cache.key("app", "/one/app.ds", source),
            cache.key("app", "/one/app.ds", source),
            "one spelling keys one entry"
        );
    }

    /// The dep and shared folds key the dep compile's own composition,
    /// never the entry session's ambient shape: a linked member compiles
    /// package-shaped under every session, so a `ds test` session
    /// (script) and a package run over one std-declaring graph share
    /// every dep key — run then test serves the members from disk — and
    /// the shared tier the test session fills is the tier a bare
    /// artifact walk derives off its own `@std` row. The root fold keeps
    /// the entry's own shape: a test session composes the merged
    /// ambient and a package run the shrunk core, different modules.
    #[test]
    fn the_dep_folds_key_the_dep_composition_not_the_entry_session() {
        let source = Hash128::compute(b"fn main() -> () { }");
        let member = Hash128::compute(b"pub fn twice(n: int) -> int { 2 * n }");
        let identities = BTreeMap::from([
            ("@std".to_owned(), Hash128::compute(b"bundle")),
            ("@lib".to_owned(), Hash128::compute(b"one")),
        ]);
        let session = RunCache::discover_linked(false, &CacheKeys {
            identities: &identities,
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::Session,
        });
        let package = RunCache::discover_linked(false, &CacheKeys {
            identities: &identities,
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::Package,
        });
        assert_ne!(
            session.key("app", "app.ds", source),
            package.key("app", "app.ds", source),
            "the root fold keeps the entry session's own ambient shape"
        );
        assert_eq!(
            session.dep_key("@lib", member),
            package.dep_key("@lib", member),
            "the dep fold keys the package composition under both session shapes"
        );
        assert_eq!(
            session.shared_dep_key("@lib", member),
            package.shared_dep_key("@lib", member),
            "the shared fold keys the package composition under both session shapes"
        );
        // the session's shared key is the one a bare artifact walk
        // derives for the same world: the `@std` row names the bundle
        // identity, so the walk reads the shrunk core the dep compile
        // composed
        let bare = RunCache::discover_shared(
            false,
            Some(Hash128::compute(ds_stdlib::AMBIENT_CORE_SOURCE.as_bytes())),
        );
        assert_eq!(
            session.shared_dep_key("@lib", member),
            bare.shared_dep_key("@lib", member),
            "the shared tier the session fills is the tier the bare walk consumes"
        );
        // the no-ambient marker keeps both dep folds apart from every
        // ambient-shaped fold
        let no_ambient = RunCache::discover_linked(false, &CacheKeys {
            identities: &identities,
            artifacts: &BTreeMap::new(),
            ambient: AmbientMode::NoAmbient { script: false },
        });
        assert_ne!(
            session.dep_key("@lib", member),
            no_ambient.dep_key("@lib", member),
            "the no-ambient marker re-keys the dep fold"
        );
        assert_ne!(
            session.shared_dep_key("@lib", member),
            no_ambient.shared_dep_key("@lib", member),
            "the no-ambient marker re-keys the shared fold"
        );
    }

    /// The budget evicts oldest-first until the owned entry bytes fit, an
    /// entry's sidecar leaves with its module, and neither the package
    /// store nor a stray root file is ever counted or touched.
    #[test]
    fn the_store_evicts_oldest_entries_down_to_the_budget() {
        let store = tempfile::tempdir().expect("the synthetic store creates");
        let root = store.path();
        let old = SystemTime::now() - Duration::from_secs(60);
        let first = write_cache_file(root, "ir/bytecode/aaaa.dsmod", 100, old);
        let first_sidecar = write_cache_file(root, "ir/bytecode/aaaa.verdict", 40, old);
        let second = write_cache_file(
            root,
            "ir/bytecode/bbbb.dsmod",
            100,
            old + Duration::from_secs(1),
        );
        let third = write_cache_file(
            root,
            "ir/bytecode/cccc.dsmod",
            100,
            old + Duration::from_secs(2),
        );
        let prefix = write_cache_file(root, "dsi/dddd.dsi", 100, old + Duration::from_secs(3));
        let package = write_cache_file(root, "pkg/keep.pkg", 500, old);
        let stray = write_cache_file(root, "stray.bin", 500, old);

        let left = sweep_store(root, Some(&third), 250, Duration::ZERO);
        assert_eq!(left, 200, "the store lands at the budget");
        assert!(!first.exists(), "the oldest module evicts");
        assert!(
            !first_sidecar.exists(),
            "an evicted entry takes its sidecar"
        );
        assert!(!second.exists(), "the next-oldest module evicts");
        assert!(third.exists(), "the newer module stays");
        assert!(
            prefix.exists(),
            "the prefix tier counts toward the same budget"
        );
        assert!(package.exists(), "the package store is never swept");
        assert!(
            stray.exists(),
            "a file outside the owned segments is never touched"
        );
    }

    /// The grace window protects an entry whose mtime is recent, and the
    /// entry being written is skipped even with an old mtime.
    #[test]
    fn the_grace_window_protects_a_just_written_entry() {
        let store = tempfile::tempdir().expect("the synthetic store creates");
        let root = store.path();
        let old = SystemTime::now() - Duration::from_secs(60);
        let stale = write_cache_file(root, "ir/bytecode/aaaa.dsmod", 100, old);
        let fresh = write_cache_file(root, "ir/bytecode/bbbb.dsmod", 100, SystemTime::now());
        let writing = write_cache_file(
            root,
            "ir/bytecode/cccc.dsmod",
            100,
            old + Duration::from_secs(1),
        );

        let left = sweep_store(root, Some(&writing), 0, Duration::from_secs(60));
        assert_eq!(left, 200, "the fresh and the written entry stay");
        assert!(!stale.exists(), "the old entry still evicts");
        assert!(fresh.exists(), "the grace window keeps a fresh entry");
        assert!(writing.exists(), "the entry being written is never evicted");
    }

    /// A note counts the whole entry the write lands in: the named
    /// artifact plus the verdict sidecar beside it, so a sidecar can
    /// never ride uncounted while its dsmod sits inside the tally.
    #[test]
    fn a_note_counts_the_sidecar_beside_its_artifact() {
        let store = tempfile::tempdir().expect("the synthetic store creates");
        let root = store.path();
        let artifact = write_cache_file(root, "ir/bytecode/side.dsmod", 100, SystemTime::now());
        write_cache_file(root, "ir/bytecode/side.verdict", 40, SystemTime::now());
        note_store_write(root, &artifact);
        let seeded = CACHE_BYTES
            .lock()
            .expect("the tally locks")
            .get(root)
            .copied();
        assert_eq!(seeded, Some(140), "the first write seeds the whole entry");
        let other = write_cache_file(root, "ir/bytecode/more.dsmod", 60, SystemTime::now());
        write_cache_file(root, "ir/bytecode/more.verdict", 30, SystemTime::now());
        note_store_write(root, &other);
        let grown = CACHE_BYTES
            .lock()
            .expect("the tally locks")
            .get(root)
            .copied();
        assert_eq!(
            grown,
            Some(230),
            "the second note adds its entry's sidecar too"
        );
        CACHE_BYTES.lock().expect("the tally locks").remove(root);
    }

    /// A crash-orphaned write temp carries no counted extension, so no
    /// entry counts or evicts it: the sweep pass deletes the stale
    /// remnant, a fresh one being a live writer's and staying.
    #[test]
    fn a_sweep_deletes_orphaned_temp_remnants() {
        let store = tempfile::tempdir().expect("the synthetic store creates");
        let root = store.path();
        let old = SystemTime::now() - Duration::from_secs(120);
        let orphan = write_cache_file(root, "ir/bytecode/.tmpstrand1", 500, old);
        let live = write_cache_file(root, "ir/bytecode/.tmpstrand2", 500, SystemTime::now());
        let entry = write_cache_file(root, "ir/bytecode/keep.dsmod", 100, old);

        let left = sweep_store(root, None, CACHE_BUDGET, Duration::from_secs(60));
        assert_eq!(left, 100, "the temp remnants ride no entry's count");
        assert!(!orphan.exists(), "the stale temp remnant is swept");
        assert!(
            live.exists(),
            "a fresh temp may be a live writer's and stays"
        );
        assert!(
            entry.exists(),
            "the under-budget sweep keeps the counted entry"
        );
    }

    /// A poisoned tally lock leaves accounting active: the note
    /// recovers the guard and still counts, the plain count map
    /// surviving a panic under the lock with at worst a stale count.
    /// The drill runs over the test's own tally instance, so the poison
    /// it plants never rides the process-wide lock into a parallel
    /// test's read.
    #[test]
    fn a_poisoned_tally_lock_still_accounts() {
        let store = tempfile::tempdir().expect("the synthetic store creates");
        let root = store.path();
        // the poison has no setter: a real panic while holding the guard
        // plants it, caught so the test survives its own crash -- the
        // guard is the panicking frame's local, so the unwind drops it
        // into the poisoned state
        let tally = Mutex::new(BTreeMap::new());
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = tally.lock().expect("the tally locks");
            panic!("the panic that poisons the tally lock");
        }));
        assert!(
            tally.is_poisoned(),
            "the caught panic poisoned the tally lock"
        );
        let artifact = write_cache_file(root, "ir/bytecode/hardened.dsmod", 100, SystemTime::now());
        note_into_tally(&tally, root, &artifact, CACHE_BUDGET);
        // the recovered lock stays poisoned by flag -- every later note
        // recovers it the same way -- so the read mirrors the recovery
        let used = tally
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(root)
            .copied();
        assert_eq!(used, Some(100), "a poisoned lock recovers and still counts");
    }

    /// `DS_CACHE_LIMIT` parses as bytes or MiB/GiB and falls back to the
    /// default on an absent, empty, or malformed value.
    #[test]
    fn the_limit_override_parses_and_applies() {
        assert_eq!(cache_budget_from(None), CACHE_BUDGET);
        assert_eq!(cache_budget_from(Some(OsStr::new("4096"))), 4096);
        assert_eq!(cache_budget_from(Some(OsStr::new(" 2M "))), 2 * 1024 * 1024);
        assert_eq!(
            cache_budget_from(Some(OsStr::new("3g"))),
            3 * 1024 * 1024 * 1024
        );
        assert_eq!(cache_budget_from(Some(OsStr::new("0"))), 0);
        assert_eq!(cache_budget_from(Some(OsStr::new(""))), CACHE_BUDGET);
        assert_eq!(cache_budget_from(Some(OsStr::new("nope"))), CACHE_BUDGET);
        assert_eq!(parse_cache_limit("1.5M"), None);
        assert_eq!(parse_cache_limit("M"), None);
        assert_eq!(parse_cache_limit(&u64::MAX.to_string()), Some(u64::MAX));
        assert_eq!(parse_cache_limit(&format!("{}G", u64::MAX)), None);
    }

    /// A cache handle the off switch resolves owns no root, so its write
    /// paths cannot sweep a store at all.
    #[test]
    fn the_no_cache_path_leaves_the_store_untouched() {
        let cache = RunCache::discover(false, false);
        assert!(!cache.enabled());
        assert!(cache.root.is_none());
    }

    /// A hit survives an eviction pass: the newest prefix stays, the
    /// unrelated oldest entry evicts, and the same compile still serves
    /// its persisted bytes.
    #[test]
    fn a_warm_hit_survives_an_eviction_pass() {
        const SOURCE: &str = "fn main() -> () {\n  println(\"warm as toast\")\n}\n";
        let store = tempfile::tempdir().expect("the synthetic store creates");
        let root = store.path();
        let sources = tempfile::tempdir().expect("the source directory creates");
        let path = sources.path().join("warm.ds");
        fs::write(&path, SOURCE).expect("the source writes");
        let cache =
            crate::dsi_cache::PrefixCache::discover_at(true, false, Some(root.to_path_buf()));
        let cold = crate::source::compile(
            &path,
            false,
            Some(&cache),
            crate::report::ErrorFormat::Human,
            crate::source::BundleAfter::Drop,
        )
        .expect("the cold compile succeeds");
        let prefixes = cache_artifacts(root, "dsi");
        assert_eq!(prefixes.len(), 1, "the cold compile persists one prefix");
        let warm_artifact = prefixes[0].clone();
        let old = SystemTime::now() - Duration::from_secs(60);
        let stale = write_cache_file(root, "dsi/old.dsi", 200, old);
        let total = fs::metadata(&warm_artifact)
            .expect("the warm artifact stats")
            .len()
            + fs::metadata(&stale)
                .expect("the stale artifact stats")
                .len();
        let left = sweep_store(root, None, total - 1, Duration::ZERO);
        assert!(!stale.exists(), "the unrelated oldest entry evicts");
        assert!(warm_artifact.exists(), "the newest prefix stays");
        assert!(left < total, "the sweep lands under the budget");

        let warm = crate::source::compile(
            &path,
            false,
            Some(&cache),
            crate::report::ErrorFormat::Human,
            crate::source::BundleAfter::Drop,
        )
        .expect("the warm compile succeeds");
        assert_eq!(
            ds_mod::write(warm.lowered.module()),
            ds_mod::write(cold.lowered.module()),
            "the warm compile still serves the persisted prefix"
        );
    }
}
