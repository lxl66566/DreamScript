//! The `ds run` subcommand: execute one module — a validated dsmod file
//! read from bytes, or a .ds source compiled in-process through the source
//! pipeline (parse, check, lower, install), with the script-mode dsmod
//! cache consulted before that pipeline — resolving one entry function
//! and printing its answer only under the `--print-result` switch. A
//! package root directory runs its entry the same way: the `ds.pkg`
//! inside declares the package, the `main.ds` beside it the entry. A .ds
//! source with a `ds.pkg` beside it runs
//! as a package: the manifest resolves over the store, the deps-first
//! walk installs the linked graph before the root, and the same
//! script-mode caches — the dsmod artifact, the checked-prefix `.dsi`,
//! and the dep-member dsmod artifacts, each linked package's own
//! compiled module keyed on its transitive bundle identity — serve the
//! root and the walk's dep demands across runs under keys that fold the
//! root's own member identity and the graph's dep identities. A built package
//! artifact — the dsmod `ds build` wrote over a manifest root — runs
//! the same way: its dep table is the resolution record, so the module
//! installs through the same deps-first walk, every linked demand
//! served from the shared compiled-dep tier the package runs and
//! builds fill, and nothing recompiles.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Error, Result, anyhow};
use clap::Args;
use ds_diag::{Files, human};
use ds_mod::{Hash128, Module, ReadError, read};
use ds_vm::{
    ArenaMisuse, ArenaPackError, BacktraceFrame, ConstKind, FIBER_ROOT, FramePc,
    LoadError as VmLoadError, MissedRange, ModuleBuildError, ModuleRegistry, ReentrancyDoor,
    ReplEntry, StagedSite, StagedUnion, StaleReferenceCause, Trap, Value, Vm,
    abi::{DecodeError, InstDecodeError, RcDecodeError, SlideError, SlotType},
    native::{PLATFORM_NONE, PLATFORM_PARSE_ERR, PLATFORM_UTF8_ERR, is_io_class, is_net_class},
    platform::Platform,
};

use crate::{
    ambient_dsmod, package,
    report::CompileArgs,
    run_cache::{AmbientMode, CacheKeys, RunCache},
    scheduler::SchedulerArgs,
    shutdown::ShutdownWatch,
    source,
    verdict::{EntryVerdict, EntryVerdicts},
};

/// The CLI is the platform provider: every run installs the
/// default `std` platform handler (console, fsys, net, time) into its
/// registry, and the console-only `embed` handler beside it under its
/// own name, so a source declaring `platform "embed"` runs against
/// the bare face — every world op beyond print/println refusing at
/// install as an unprovided op. Every native table and the platform go
/// in before the module: this must precede [`Vm::install_dsmod`], whose
/// pool FuncRefs resolve against the installed tables at install time,
/// so a world call site in the module would fail as an unprovided or
/// unresolved op otherwise (`Vm::new` installs the builtin core only,
/// and too late for this path regardless).
fn provide_platform(registry: &mut ModuleRegistry) {
    registry.install_platform(Platform::std());
    registry.install_platform(Platform::embed());
}

/// The `ds run` surface: one module or source file, one entry name, and
/// the string arguments the program reads through `args()`.
#[derive(Debug, Args)]
pub struct RunArgs {
    /// Path to the .dsmod module file, the .ds source file, or the
    /// package root whose main.ds entry runs
    file: PathBuf,
    /// Entry function to execute
    #[arg(long, default_value = "main")]
    entry: String,
    /// String arguments the running program reads through `args()` (the
    /// CLI process surface), staged verbatim — every word after `--args`
    /// joins the program's argv, so stage `--args` last
    #[arg(long, num_args = 0.., value_name = "STRING", allow_hyphen_values = true)]
    args: Vec<String>,
    /// Compile without the stdlib ambient package member (source files only)
    #[arg(long)]
    no_ambient: bool,
    /// Run without consulting the script-mode caches (the dsmod
    /// artifact, the checked-prefix `.dsi`, and the dep tiers a package
    /// run or a built artifact's walk serves from)
    #[arg(long)]
    no_cache: bool,
    /// Print a non-unit entry answer after a clean run (a unit answer
    /// prints nothing either way)
    #[arg(long)]
    print_result: bool,
    #[command(flatten)]
    scheduler: SchedulerArgs,
    #[command(flatten)]
    pub(crate) format: CompileArgs,
    /// The target triple whose artifact rows the run selects, overriding
    /// the host triple (the `DS_TARGET` spelling)
    #[arg(long, value_name = "TRIPLE")]
    target: Option<String>,
}

/// Runs one module: the dsmod path reads and installs; the source path
/// compiles in-process first. Both then resolve one entry and run it.
/// The host owns the exit code (the CLI process surface): a clean
/// completion exits 0, a trap or an unhandled
/// failure 1, and an `exit(code)` call answers its deliberate status.
pub fn run(args: &RunArgs) -> Result<ExitCode> {
    package::apply_target_override(args.target.as_deref());
    // The host's shutdown door, armed
    // before any other thread can spawn: the signals block on this
    // thread first — mask inheritance carries the block to every
    // thread the run later spawns (the fork-join workers, the
    // resolver helper), so no thread can receive the default
    // disposition — and the drive observes the event through the
    // door the platform's shape arms below.
    let signals = ShutdownWatch::install()?;
    let file = run_target(&args.file)?;
    let mut prepared = match source_or_module(&file)? {
        FileKind::Dsmod => read_dsmod(args)?,
        FileKind::Source => run_source(args, &file)?,
    };
    // the process arguments stage on the VM once, the `args()` op
    // reading them verbatim whatever the entry
    prepared.vm.set_argv(args.args.clone());
    // The scheduler asks install in the doors' one order (the executor
    // opt-in arming the nursery drives beside the io scheduler door);
    // this host pumps the executor between its own waits, a shape the
    // REPL and dev hosts share (the prompt's reads, the watch windows).
    args.scheduler.install(&mut prepared.vm);
    // the platform's own shutdown door: Linux's signalfd registers as
    // the reactor's own interest, every other host's helper flips the
    // blocking drive's stop flag
    signals.arm(&mut prepared.vm)?;
    resolve_and_run(&mut prepared, &args.entry, &signals, args.print_result)
}

/// The `ds test` re-entry's drive: one test module — the package's
/// members composed beside the test file, served from the script cache
/// or freshly compiled — installs through the same deps-first walk
/// as a package run over the caller's cache handle (the walk's
/// dep-member artifacts serve warm and store what compiles), then the
/// run tail as ever: empty argv, the re-entry's scheduler asks through
/// the shared install, the shutdown door, the test entry — the fold's
/// synthesized `$test_main` binder, outside the composed namespace, or
/// the test file's own written `main` when it folded nothing.
///
/// # Errors
///
/// Every refusal the install walk and the drive report.
pub(crate) fn run_test_entry(
    module: Module,
    verdicts: EntryVerdicts,
    graph: &package::Graph,
    cache: &RunCache,
    scheduler: &SchedulerArgs,
) -> Result<ExitCode> {
    let signals = ShutdownWatch::install()?;
    let name = module.name().to_owned();
    let function_count = module.functions().len();
    // the walk persists no dep `.dsi`: the test fold keys over the
    // script session's ambient shape, so the prefix tier's readers
    // (whose probes fold the package shape) would never serve those files
    let vm = install_package_root(module, graph, cache, None, &name, function_count, scheduler)?;
    let mut prepared = PreparedRun { vm, name, verdicts };
    prepared.vm.set_argv(Vec::new());
    // the re-entry's asks install through the shared path: the
    // executor opt-in arming the nursery drives beside the io
    // scheduler door (the bridge where the ask stands on a driverless
    // host, the blocking natives the floor)
    scheduler.install(&mut prepared.vm);
    signals.arm(&mut prepared.vm)?;
    // The test entry is the fold's synthesized `$test_main` when the
    // test folded statements; a test file that only declares its own
    // `fn main` folds nothing, so the written entry is the run's root
    // (the composed package's own `main` would have collided at check
    // time, so no stale module can answer here).
    let entry = if prepared
        .vm
        .registry()
        .resolve(&prepared.name, ds_parse::TEST_ENTRY_MAIN)
        .is_some()
    {
        ds_parse::TEST_ENTRY_MAIN
    } else {
        "main"
    };
    resolve_and_run(&mut prepared, entry, &signals, false)
}

/// The extension as UTF-8, when it is.
fn ds_std_ext(ext: &std::ffi::OsStr) -> Option<&str> {
    ext.to_str()
}

/// The run target's source path: a file stands as itself (the run/build
/// rule), a directory names a package root and runs its entry — the
/// `ds.pkg` inside declares the package, the `main.ds` beside it is the
/// entry the package path composes. The shared resolution the other
/// root-taking verbs read.
///
/// # Errors
///
/// Every refusal the root resolution reports.
fn run_target(path: &Path) -> Result<PathBuf> {
    if path.is_dir() {
        let root = package::package_root(path)?;
        return package::root_entry(&root);
    }
    Ok(path.to_path_buf())
}

/// The file kinds `ds run` executes.
enum FileKind {
    /// A compiled dsmod module.
    Dsmod,
    /// A .ds source file, compiled in-process.
    Source,
}

/// The file's kind, by extension.
fn source_or_module(path: &Path) -> Result<FileKind> {
    match path.extension().and_then(ds_std_ext) {
        Some("dsmod") => Ok(FileKind::Dsmod),
        Some("ds") => Ok(FileKind::Source),
        Some(other) => Err(anyhow!(
            "`{}` has extension `{other}`; ds run executes .ds sources and .dsmod modules",
            path.display()
        )),
        None => Err(anyhow!(
            "`{}` has no extension; ds run executes .ds sources and .dsmod modules",
            path.display()
        )),
    }
}

/// One run prepared for execution: the VM holding the installed module
/// and the module's name. The installed registry is the function table's
/// one home, so a run that must name the entry's alternatives reads them
/// there instead of cloning every name up front.
struct PreparedRun {
    vm: Vm,
    name: String,
    /// The per-entry verdicts the compile recorded, keyed by the
    /// callable's name; empty on every path that installs a module
    /// without its own compile (a hand-built or built artifact), where
    /// the raw answer words never classify a declared verdict.
    verdicts: EntryVerdicts,
}

/// The empty verdict map: the dsmod and built-artifact paths install a
/// module with no compile of their own, so no declared return type
/// reaches the drive.
fn no_verdicts() -> EntryVerdicts {
    BTreeMap::new()
}

/// The existing dsmod path: validated read and install. The file is the
/// user's own, outside the cache artifacts' write-once discipline, so the
/// run reads its bytes and validates from those instead of mapping (a
/// mapping's stability contract cannot name a file another process may
/// rewrite under the run). A module with no link table installs alone;
/// one with links is a built package artifact — its dep table is the
/// resolution record — and installs through the same deps-first walk a
/// package run takes.
fn read_dsmod(args: &RunArgs) -> Result<PreparedRun> {
    let bytes = std::fs::read(&args.file)
        .map_err(|error| anyhow!("cannot open module `{}`: {error}", args.file.display()))?;
    let module =
        read(&bytes).map_err(|error| anyhow!("{}", render_read_error(&args.file, &error)))?;
    if module.deps().is_empty() {
        install_module(module, &args.scheduler)
    } else {
        run_linked_artifact(args, module)
    }
}

/// The merged ambient's content identity: the dep-table hash the writer
/// records for the ambient over a graph that never resolved `@std`, the
/// hash the checked-in ambient artifact serves under.
pub(crate) fn merged_ambient_identity() -> Hash128 {
    ds_stdlib::ambient_source_hash()
}

/// The ambient identity a bare artifact's shared-dep folds derive, read
/// off the artifact's own `@std` dep row: the merged ambient's hash
/// names a non-declaring graph (every member compiled over the merged
/// ambient), the `@std` bundle's member identity a declaring graph (the
/// shrunk core), and the row's absence a `--no-ambient` build. An
/// entry-script build records the bundle identity too and derives the
/// core here, a shape no bare walk fills or serves — the clause is
/// package artifacts, and that miss names the fill.
fn bare_ambient_identity(deps: &BTreeMap<String, Hash128>) -> Option<Hash128> {
    match deps.get(ambient_dsmod::AMBIENT_MODULE_NAME) {
        Some(hash) if *hash == merged_ambient_identity() => Some(*hash),
        Some(_) => Some(Hash128::compute(ds_stdlib::AMBIENT_CORE_SOURCE.as_bytes())),
        None => None,
    }
}

/// A built package artifact's run: the dep table is the resolution
/// record (each link's name and the content identity it pins), so the
/// module installs through the same deps-first walk a package run
/// takes, every linked demand served from the shared compiled-dep tier
/// the package runs and builds fill — no manifest re-resolves, no
/// source compiles. The walk's own checks judge every serve: the tier's
/// header revalidation pins the demanded `(name, hash)`, the loader
/// refuses one name at two hashes, and a served module whose own links
/// disagree with the installed content refuses loudly naming both
/// hashes. A bound extern cannot serve here — the `[artifacts]` pins a
/// manifest carries never ride a bare artifact — and the install
/// refuses at the pool validation naming the artifact.
fn run_linked_artifact(args: &RunArgs, module: Module) -> Result<PreparedRun> {
    let deps: BTreeMap<String, Hash128> = module
        .deps()
        .iter()
        .map(|dep| (dep.name.clone(), dep.content_hash))
        .collect();
    let cache = RunCache::discover_shared(!args.no_cache, bare_ambient_identity(&deps));
    let name = module.name().to_owned();
    let function_count = module.functions().len();
    let mut registry = ModuleRegistry::new();
    provide_platform(&mut registry);
    let mut vm = Vm::new(registry);
    args.scheduler.arm_tier2(&mut vm);
    // a demand nothing serves refuses through the stash out of the
    // provider closure, the miss naming the linked hash and the fill
    let failed = std::cell::RefCell::new(None);
    let walk = vm.load(module, |dep, linked| {
        if let Some(served) = cache.lookup_shared_dep(dep, linked) {
            return Some(served);
        }
        match serve_linked_artifact_dep(&cache, dep, linked) {
            Ok(Some(served)) => Some(served),
            Ok(None) => {
                *failed.borrow_mut() = Some(unserved_dep_error(&name, &cache, dep, linked));
                None
            },
            Err(error) => {
                *failed.borrow_mut() = Some(error);
                None
            },
        }
    });
    if let Some(error) = failed.into_inner() {
        return Err(error);
    }
    walk.map_err(|error| install_error(&name, function_count, &error))?;
    Ok(PreparedRun {
        vm,
        name,
        verdicts: no_verdicts(),
    })
}

/// One bare artifact walk demand beyond the shared tier: the checked-in
/// ambient answers the merged-ambient hash exactly, the identity its own
/// bytes commit to, and anything else stays a miss — the walk's own
/// validation, never a nearest match.
fn serve_linked_artifact_dep(
    cache: &RunCache,
    dep: &str,
    linked: Hash128,
) -> Result<Option<Module>> {
    if dep == ambient_dsmod::AMBIENT_MODULE_NAME && linked == merged_ambient_identity() {
        let module =
            ambient_dsmod::resident().context("the checked-in ambient artifact does not verify")?;
        let served = (*module).clone();
        cache.store_shared_dep(dep, linked, &served);
        return Ok(Some(served));
    }
    // A declaring world's `@std` demand carries the bundle's member
    // identity (the dep row the writer records), and the checked-in
    // bundle dsmod answers it exactly — the identity its own bytes
    // commit to, the same validating decode the graphed walk's fill
    // serves through. Anything else stays a miss.
    if dep == ds_stdlib::STD_PACKAGE_NAME && linked == ds_stdlib::STD_MEMBER_IDENTITY {
        let module = crate::std_dsmod::resident()
            .context("the checked-in @std bundle artifact does not verify")?;
        let served = (*module).clone();
        cache.store_shared_dep(dep, linked, &served);
        return Ok(Some(served));
    }
    Ok(None)
}

/// The bare walk's provider-miss refusal: a built artifact runs on the
/// compiled-dep cache alone, so the miss names the linked hash beside
/// where a fill comes from. A drifted ambient link names the hash this
/// toolchain serves instead - that artifact never runs here, and the
/// refusal says so.
fn unserved_dep_error(name: &str, cache: &RunCache, dep: &str, linked: Hash128) -> Error {
    let fill = if dep == ambient_dsmod::AMBIENT_MODULE_NAME && linked != merged_ambient_identity() {
        format!(
            "this toolchain's ambient serves at content hash {}; the artifact never runs on it, \
             so rebuild against this toolchain",
            merged_ambient_identity()
        )
    } else if cache.enabled() {
        "run or build the package beside its manifest once under this toolchain to cache the \
         linked members"
            .to_owned()
    } else {
        "the caches are off (--no-cache), and a built artifact compiles nothing itself".to_owned()
    };
    anyhow!(
        "the artifact `{name}` links `{dep}` at content hash {linked}, and no compiled module \
         serves it; {fill}"
    )
}

/// Installs one finished module into a fresh VM with the default std
/// platform — the dsmod path's rule, and the cache hit path's.
fn install_module(module: Module, scheduler: &SchedulerArgs) -> Result<PreparedRun> {
    let name = module.name().to_owned();
    let function_count = module.functions().len();
    let mut registry = ModuleRegistry::new();
    provide_platform(&mut registry);
    let mut vm = Vm::new(registry);
    scheduler.arm_tier2(&mut vm);
    vm.install_dsmod(module)
        .map_err(|error| install_error(&name, function_count, &error))?;
    Ok(PreparedRun {
        vm,
        name,
        verdicts: no_verdicts(),
    })
}

/// The source path: a package-shaped root (a `ds.pkg` beside the source)
/// takes the package path first; a manifest-free source with the ambient
/// on takes the same path over the implicit `@std` graph (the
/// bare-specifier switch: the default bundle resolves ahead of the
/// compile, so the script session composes the @std bodied members
/// back beside the core — the bare load-bearing migrated names keep
/// resolving — while its `@std` imports bind through the linked
/// surface); everything else
/// is the script-mode dsmod cache first — a servable cached artifact
/// installs without the front end — then the in-process compile exactly
/// as before, caching what a later run of the same inputs can serve.
fn run_source(args: &RunArgs, file: &Path) -> Result<PreparedRun> {
    if let Some(graph) = package::open(file, args.no_ambient, args.format.error_format)? {
        return run_package(args, file, &graph, false);
    }
    if !args.no_ambient {
        return run_package(
            args,
            file,
            &package::implicit_std_graph(args.format.error_format),
            true,
        );
    }
    let cache = RunCache::discover(!args.no_cache, args.no_ambient);
    let prefix = crate::dsi_cache::PrefixCache::discover(!args.no_cache, args.no_ambient);
    if let Some((module, verdicts)) = cache.lookup(file) {
        return run_cached(module, verdicts, &args.scheduler);
    }
    let compiled = source::compile(
        file,
        args.no_ambient,
        Some(&prefix),
        args.format.error_format,
        source::BundleAfter::Keep,
    )?;
    let sidecar = crate::verdict::encode(&compiled.verdicts);
    cache.store(file, compiled.lowered.module(), &sidecar);
    compile_source(compiled, &args.scheduler)
}

/// The package path — a manifest-resolved graph or the bare script's
/// implicit `@std` graph — with `script` parsing the root's first member
/// as a script (top-level statements folding into the synthesized
/// `main`): the script-mode dsmod cache first, keyed on the root's
/// composed member identity beside the resolved graph's dep identities
/// and native-artifact pins — a servable cached artifact installs
/// without the front end — then the compile against the graph and the
/// install through the deps-first walk, caching what a later run of
/// the same member set over the same resolution can serve: the dsmod
/// artifact and the checked prefix alike, both keyed on the root's
/// member fold, the graph's dep identities, and the artifact pins. The
/// artifact's link table records the graph's identities and both keys
/// fold exactly those plus the root's members, so a dep whose resolved
/// content changed, a repinned library, or a sibling member's edit is
/// another key: an artifact or prefix linked against old content never
/// serves a new resolution.
fn run_package(
    args: &RunArgs,
    file: &Path,
    graph: &package::Graph,
    script: bool,
) -> Result<PreparedRun> {
    let pins = graph.artifact_pins();
    let keys = CacheKeys {
        identities: graph.identities(),
        artifacts: &pins,
        ambient: AmbientMode::of(args.no_ambient, script),
    };
    let cache = RunCache::discover_linked(!args.no_cache, &keys);
    // the root's members enter the cache key the way the graph's dep
    // identities do: a manifest root composes every member of its
    // namespace, and the composed fold re-keys on a sibling edit
    let members = package::root_members(file)?;
    if let Some((module, verdicts)) = cache.lookup_root(file, &members) {
        return run_cached_package(module, verdicts, graph, &cache, &args.scheduler);
    }
    // the same dep identities, artifact pins, and ambient shape key the
    // prefix tier: a prefix linked against a dep's old content never
    // serves a new resolution
    let prefix = crate::dsi_cache::PrefixCache::discover_linked(!args.no_cache, &keys);
    let compiled =
        package::compile_root(file, &members, graph, script, Some(&prefix), Some(&cache))?;
    let name = compiled.name.clone();
    let function_count = compiled.lowered.functions().len();
    let sidecar = crate::verdict::encode(&compiled.verdicts);
    cache.store(file, compiled.lowered.module(), &sidecar);
    let vm = install_package_root(
        compiled.lowered.into_module(),
        graph,
        &cache,
        Some(&cache),
        &name,
        function_count,
        &args.scheduler,
    )?;
    Ok(PreparedRun {
        vm,
        name,
        verdicts: compiled.verdicts,
    })
}

/// Installs one package root — compiled or served from the script cache
/// — through the deps-first walk over the resolved graph: `@std` and
/// every linked package serving through the graph, dependencies before
/// their dependent, each recorded link validated against the identity
/// it pins. The walk's dep demands consult the dep-member cache first,
/// so a warm run installs the linked members' own artifacts without
/// compiling them; `dep_dsi` is the checked-prefix tier a cold dep
/// compile persists beside its dsmod, which a warm serve back-fills
/// when the prefix beside the served dsmod does not serve (`Some`
/// from the run paths, whose probes fold the same shape; `None` from
/// a caller whose fold keys no prefix reader would serve).
fn install_package_root(
    module: Module,
    graph: &package::Graph,
    cache: &RunCache,
    dep_dsi: Option<&RunCache>,
    name: &str,
    function_count: usize,
    scheduler: &SchedulerArgs,
) -> Result<Vm> {
    let mut registry = ModuleRegistry::new();
    provide_platform(&mut registry);
    // the graph's bindable artifacts install before the modules: the
    // deps-first walk's pool validation resolves a bound extern's
    // constant against the bound tables, exactly like a platform's
    // served ops — a load that refused leaves the artifact uninstalled
    // and a module binding it answers the recorded reason below
    let refused_binds = graph.install_bound(&mut registry);
    let mut vm = Vm::new(registry);
    scheduler.arm_tier2(&mut vm);
    // a member that fails to compile refuses through the walk's provider
    // miss, so its failure rides the stash out of the provider closure
    let failed = std::cell::RefCell::new(None);
    let walk = vm.load(module, |dep, linked| {
        if let Some(served) = cache.lookup_dep(dep, linked) {
            // A warm module serve leaves the dep `.dsi` tier to its own
            // devices: the write once rode the dsmod-writing compile
            // alone, so a prefix lost beside a serving dsmod was never
            // re-written and the surface readers (`ds info`, the LSP
            // hover) missed forever. One compile through the graph
            // re-writes it here — the member the served dsmod already
            // pins, so the compile answers the same bytes — and the
            // next warm walk pays the file check alone. The compile is
            // the walk's own cold fill, every failure inside silent the
            // cache discipline's way: the run already serves the module.
            if dep_dsi.is_some_and(|tier| !tier.dep_dsi_serves(dep, linked)) {
                let _ = graph.serve(dep, dep_dsi);
            }
            return Some(served);
        }
        match graph.serve(dep, dep_dsi) {
            Ok(Some(served)) => {
                cache.store_dep(dep, linked, &served);
                cache.store_shared_dep(dep, linked, &served);
                Some(served)
            },
            Ok(None) => None,
            Err(error) => {
                *failed.borrow_mut() = Some(error);
                None
            },
        }
    });
    if let Some(error) = failed.into_inner() {
        return Err(error);
    }
    walk.map_err(|error| install_error_bound(name, function_count, &error, &refused_binds))?;
    Ok(vm)
}

/// The walk's install refusal with the refused binds beside it: an
/// unresolved callee naming an artifact whose load refused answers the
/// recorded bind reason (the artifact installed nothing, so its bound
/// extern's pool validation is the first refusal to name it); every
/// other error renders as ever.
fn install_error_bound(
    name: &str,
    function_count: usize,
    error: &VmLoadError,
    refused_binds: &[(String, String)],
) -> Error {
    if let VmLoadError::UnresolvedCallee { module, .. } = error
        && let Some((_, reason)) = refused_binds
            .iter()
            .find(|(artifact, _)| artifact == module)
    {
        return anyhow!(
            "the artifact `{module}` does not bind, so its bound externs refuse the run: {reason}"
        );
    }
    install_error(name, function_count, error)
}

/// The package hit path: install the served artifact through the same
/// deps-first walk as the compile path — its link table pins the
/// identities the key folded.
fn run_cached_package(
    module: Module,
    verdicts: EntryVerdicts,
    graph: &package::Graph,
    cache: &RunCache,
    scheduler: &SchedulerArgs,
) -> Result<PreparedRun> {
    let name = module.name().to_owned();
    let function_count = module.functions().len();
    let vm = install_package_root(
        module,
        graph,
        cache,
        Some(cache),
        &name,
        function_count,
        scheduler,
    )?;
    Ok(PreparedRun { vm, name, verdicts })
}

/// The hit path: install the cached module beside its sidecar's
/// verdicts.
fn run_cached(
    module: Module,
    verdicts: EntryVerdicts,
    scheduler: &SchedulerArgs,
) -> Result<PreparedRun> {
    let name = module.name().to_owned();
    let function_count = module.functions().len();
    let mut registry = ModuleRegistry::new();
    provide_platform(&mut registry);
    let mut vm = Vm::new(registry);
    scheduler.arm_tier2(&mut vm);
    vm.install_dsmod(module)
        .map_err(|error| install_error(&name, function_count, &error))?;
    Ok(PreparedRun { vm, name, verdicts })
}

/// Installs one compiled source.
fn compile_source(
    compiled: source::CompiledSource,
    scheduler: &SchedulerArgs,
) -> Result<PreparedRun> {
    let name = compiled.name.clone();
    let function_count = compiled.lowered.functions().len();
    let verdicts = compiled.verdicts;
    let mut registry = ModuleRegistry::new();
    provide_platform(&mut registry);
    let mut vm = Vm::new(registry);
    scheduler.arm_tier2(&mut vm);
    vm.install_dsmod(compiled.lowered.into_module())
        .map_err(|error| install_error(&name, function_count, &error))?;
    Ok(PreparedRun { vm, name, verdicts })
}

/// Resolves the entry, runs it, and answers the run's outcome — with
/// the host's shutdown event observed, the exit code the host's own
/// per the die split: Unix answers
/// 128+signum, whatever the drive's last outcome was, the event
/// having cut it or raced it.
fn resolve_and_run(
    prepared: &mut PreparedRun,
    entry: &str,
    signals: &ShutdownWatch,
    print_result: bool,
) -> Result<ExitCode> {
    let outcome = resolve_and_drive(prepared, entry, print_result);
    // the host's shutdown event: the
    // exit code is the host's own per the die split — Unix answers
    // 128+signum — whatever the drive's last outcome was, the event
    // having cut it or raced it
    if let Some(code) = signals.exit_code() {
        return Ok(code);
    }
    outcome
}

/// Resolves the entry, runs it, and reports under the answer switch: a
/// platform failure tag (io, net, parse) is a failed run whatever the
/// switch says — the lowered unhandled-failure handler already printed
/// the message. A clean run prints its answer only when the caller
/// passed the switch, and then only a non-unit answer: the unit answer
/// stays silent either way, the `none` member of a checked read prints
/// by name, and the run's whole word span prints one word per line (a
/// tuple or a widened span never truncates to its head). A trapped run reports
/// first — the backtrace reads the kept frames — and then releases the
/// interrupted root, so the kept frames' deinit hooks fire exactly once
/// and their claims drain before the run exits nonzero. The host owns
/// the exit code (the CLI process surface): a clean completion exits 0,
/// a trap or an unhandled failure 1, an `exit(code)` call ends the run
/// with its deliberate status, no report printed, and the shutdown
/// trap carries no report at all — the host's door observed the event
/// and owns the status.
fn resolve_and_drive(
    prepared: &mut PreparedRun,
    entry: &str,
    print_result: bool,
) -> Result<ExitCode> {
    use std::fmt::Write;
    // the error-trace switch is a VM debug switch the boundary
    // report reads: armed, every `?` error leg records the failing
    // frame's position into the fiber's private ring, and an
    // unhandled-failure run prints the chain beside the report
    prepared.vm.set_trace_errors(true);
    if prepared
        .vm
        .registry()
        .resolve(&prepared.name, entry)
        .is_none()
    {
        let candidates = entry_candidates(prepared);
        let mut message = format!("module `{}` has no function `{entry}`", prepared.name);
        // writing into a String cannot fail
        if !candidates.is_empty() {
            let _ = write!(message, " (available: {})", candidates.join(", "));
        }
        if let Some(near) = nearest_spelling(entry, &candidates) {
            let _ = write!(message, "; did you mean `{near}`?");
        }
        return Err(anyhow!("{message}"));
    }
    let verdict = prepared
        .verdicts
        .get(entry)
        .cloned()
        .unwrap_or(EntryVerdict::Data);
    match prepared.vm.run(&prepared.name, entry, &[]) {
        Ok(answer) => match answer.as_slice() {
            // the failure tags and the checked read's `none` member ride
            // the answer's head word
            [Value::Tag(tag), ..] if is_io_class(*tag) => {
                print_error_trace(&prepared.vm);
                Err(anyhow!(
                    "the run halted on an unhandled io failure (the message is on stdout)"
                ))
            },
            [Value::Tag(tag), ..] if is_net_class(*tag) => {
                print_error_trace(&prepared.vm);
                Err(anyhow!(
                    "the run halted on an unhandled net failure (the message is on stdout)"
                ))
            },
            [Value::Tag(tag), ..] if *tag == PLATFORM_PARSE_ERR => {
                print_error_trace(&prepared.vm);
                Err(anyhow!(
                    "the run halted on an unhandled parse failure (the message is on stdout)"
                ))
            },
            [Value::Tag(tag), ..] if *tag == PLATFORM_UTF8_ERR => {
                print_error_trace(&prepared.vm);
                Err(anyhow!(
                    "the run halted on an unhandled utf8 failure (the message is on stdout)"
                ))
            },
            _ => {
                // The declared verdict's arms: a failure member the
                // answer selects renders exactly the folded script entry's own report —
                // the failure line on stdout plus the armed error trace,
                // exit 1 — and a declared int answer is the exit code.
                // Everything else falls through to the answer switch's
                // shared tail below.
                if let EntryVerdict::Failure { tagged, members } = &verdict {
                    let landed = match (tagged, answer.as_slice().first()) {
                        // a wider return's answer carries its head tag
                        // word: the selected member is the one it names
                        (true, Some(Value::Tag(id))) => members
                            .iter()
                            .find(|member| member.id == Some(*id))
                            .cloned(),
                        // a single-member return's answer is the member's
                        // own words (the elided discriminant): the one
                        // declared member is the selected one
                        (false, _) => members.first().cloned(),
                        (true, _) => None,
                    };
                    if let Some(member) = landed {
                        // The declared layout answers where the member's
                        // payload word rides; a member whose line reads one
                        // without a recorded offset refuses loud — reading a
                        // neighbouring member's word would exit 0 silent.
                        if member.needs_payload() && member.payload.is_none() {
                            return Err(anyhow!(
                                "the entry's return layout records no payload word for the `{}` \
                                 failure member",
                                member.label()
                            ));
                        }
                        if let Some(line) =
                            crate::verdict::failure_line(&prepared.vm, answer.as_slice(), &member)
                        {
                            println!("{line}");
                            print_error_trace(&prepared.vm);
                            return Err(anyhow!(
                                "the run halted on an unhandled {} failure (the message is on \
                                 stdout)",
                                member.note()
                            ));
                        }
                    }
                }
                match verdict {
                    EntryVerdict::Int => {
                        if print_result {
                            for value in answer.as_slice() {
                                print_value(&prepared.vm, &prepared.name, value);
                            }
                        }
                        // the declared int answer is the exit code, a
                        // value outside 0..=255 clamping to 255
                        let code = match answer.as_slice() {
                            [Value::I64(code), ..] => u8::try_from(*code).unwrap_or(u8::MAX),
                            _ => u8::MAX,
                        };
                        Ok(ExitCode::from(code))
                    },
                    EntryVerdict::Unit => Ok(ExitCode::SUCCESS),
                    _ => match answer.as_slice() {
                        // The `none` member of a checked read is a plain
                        // result: print its name under the switch, never
                        // the platform reservation's raw id.
                        [Value::Tag(tag), ..] if *tag == PLATFORM_NONE => {
                            if print_result {
                                println!("none");
                            }
                            Ok(ExitCode::SUCCESS)
                        },
                        // the unit answer rides the inert `I64(0)` word
                        // and stays silent whatever the switch says
                        [Value::I64(0)] => Ok(ExitCode::SUCCESS),
                        _ => {
                            if print_result {
                                for value in answer.as_slice() {
                                    print_value(&prepared.vm, &prepared.name, value);
                                }
                            }
                            Ok(ExitCode::SUCCESS)
                        },
                    },
                }
            },
        },
        Err(Trap::Exit { code }) => {
            // the deliberate status: no report, the exit member's own
            // contract — the interrupted root still releases so the
            // kept frames' deinit hooks fire and their claims drain
            prepared.vm.release_interrupted(FIBER_ROOT);
            Ok(ExitCode::from(u8::try_from(code).unwrap_or(u8::MAX)))
        },
        Err(Trap::Shutdown) => {
            // the host's shutdown cut the drive: every parked fiber died
            // with the sentinel and its deinit hooks already ran, so no
            // report stands and the interrupted-root release is the
            // idempotent no-op — the status is the host's own (the
            // resolve_and_run override answers it), never the engine's
            prepared.vm.release_interrupted(FIBER_ROOT);
            Ok(ExitCode::FAILURE)
        },
        Err(Trap::OutputWrite {
            kind: std::io::ErrorKind::BrokenPipe,
        }) => {
            // the Unix filter convention: the reader of the output went
            // away (`ds run x.ds | head`) — an orderly end, never a
            // failure. No report stands (anything written now fails the
            // same way), and the interrupted root still releases so the
            // kept frames' deinit hooks fire and their claims drain
            prepared.vm.release_interrupted(FIBER_ROOT);
            Ok(ExitCode::SUCCESS)
        },
        Err(trap) => {
            let report = trap_error(&prepared.vm, &trap);
            // the trapped root keeps its frames for the report; the
            // release fires their deinit hooks once and drains their
            // claims before the run exits nonzero
            prepared.vm.release_interrupted(FIBER_ROOT);
            Err(report)
        },
    }
}

/// The candidate entry spellings an entry-miss report names: the
/// compile's own recorded callable names when it holds any (the
/// non-ambient top-level callables, spelled as the source declares
/// them), else the installed table's plain names. The table also
/// carries the synthesized spellings no user can write — the impl
/// members' `type#member`, the generic instances' `name@digest`, the
/// staged `$` internals — and a DreamScript identifier is
/// `[A-Za-z_][A-Za-z0-9_]*`, so any name holding `#`, `$`, or `@` is
/// one of those and never a candidate.
fn entry_candidates(prepared: &PreparedRun) -> Vec<String> {
    if !prepared.verdicts.is_empty() {
        return prepared.verdicts.keys().cloned().collect();
    }
    prepared
        .vm
        .registry()
        .current_version(&prepared.name)
        .map(|version| {
            version
                .functions()
                .iter()
                .map(|function| function.name.as_str())
                .filter(|name| !name.contains('#') && !name.contains('$') && !name.contains('@'))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The nearest candidate spelling by edit distance, ties breaking to
/// the lexicographically smallest name; the tolerance matches the
/// resolver's name suggestions (a third of the miss's length, at least
/// one edit).
fn nearest_spelling(name: &str, candidates: &[String]) -> Option<String> {
    let threshold = (name.len() / 3).max(1);
    candidates
        .iter()
        .map(|candidate| (edit_distance(name, candidate), candidate))
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)))
        .filter(|(distance, _)| *distance <= threshold)
        .map(|(_, candidate)| candidate.clone())
}

/// Levenshtein edit distance over bytes; small strings only
/// (identifiers).
fn edit_distance(a: &str, b: &str) -> usize {
    let b_bytes = b.as_bytes();
    let mut previous: Vec<usize> = (0..=b_bytes.len()).collect();
    let mut current = vec![0; b_bytes.len() + 1];
    for (i, a_byte) in a.as_bytes().iter().enumerate() {
        current[0] = i + 1;
        for (j, b_byte) in b_bytes.iter().enumerate() {
            let cost = usize::from(a_byte != b_byte);
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + cost);
        }
        core::mem::swap(&mut previous, &mut current);
    }
    previous[b_bytes.len()]
}

/// Renders a [`ReadError`] as a human diagnostic against the file's bytes.
///
/// ds-diag sources are strings, so bytes map one-for-one to printable ASCII
/// (non-graphic bytes become `.`); the mapping preserves every byte offset,
/// keeping the diagnostic's spans exact over binary content.
fn render_read_error(path: &Path, error: &ReadError) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    let text: String = bytes
        .iter()
        .map(|&b| if b.is_ascii_graphic() || b == b' ' { char::from(b) } else { '.' })
        .collect();
    let mut files = Files::new();
    let file = files.add_source(path.display().to_string(), &text);
    human(&error.diagnostic(file), &files).trim_end().to_owned()
}

/// Why a structurally valid module still cannot be installed: the module
/// itself is consumed by the install, so its name and function count are
/// read beforehand and passed in. The REPL's install failures render
/// through this seam too, so no user face prints the internal Debug.
pub(crate) fn install_error(name: &str, function_count: usize, error: &VmLoadError) -> Error {
    match error {
        VmLoadError::UnresolvedCallee {
            func,
            module: callee,
            index,
        } => {
            if callee.is_empty() || callee == name {
                anyhow!(
                    "function `{func}` references function index {index}, past module `{name}`'s \
                     own table of {function_count} functions"
                )
            } else {
                anyhow!(
                    "module `{callee}` is not installed (function `{func}` calls its function \
                     {index}); install dependencies before their dependents"
                )
            }
        },
        VmLoadError::UnprovidedPlatformOp {
            func,
            platform,
            capability,
            index,
        } => anyhow!(
            "function `{func}` calls world op {index} (`{capability}`), which the platform \
             `{platform}` does not provide; install a platform whose provides list covers it"
        ),
        VmLoadError::DepCycle { cycle } => anyhow!("dependency cycle: {}", cycle.join(" -> ")),
        VmLoadError::ProviderMiss { dep, dependent } => {
            anyhow!("no module for dependency `{dep}` of `{dependent}`: the provider has no answer")
        },
        VmLoadError::HashMismatch {
            dep,
            dependent,
            linked,
            found,
        } => match found {
            Some(found) => anyhow!(
                "dependency `{dep}` of `{dependent}` was linked at content hash {linked} but \
                 resolves to content {found}"
            ),
            None => anyhow!(
                "dependency `{dep}` of `{dependent}` was linked at content hash {linked}, but the \
                 installed version records no content hash to validate the link against"
            ),
        },
        VmLoadError::Build(error) => anyhow!(
            "module `{name}` fails the VM load checks: {}",
            describe_build_error(error)
        ),
        VmLoadError::StagedFnMisroute {
            module,
            index,
            func,
            site,
        } => match func {
            Some(func) => anyhow!(
                "swapping module `{module}` would misroute a staged callable word ({}) keyed to \
                 its function index {index}, which named `{func}` — the incoming table drops that \
                 function; the installed version keeps running",
                describe_staged_site(site)
            ),
            None => anyhow!(
                "swapping module `{module}` would misroute a staged callable word ({}) keyed to \
                 function index {index}, which no longer names any function in the retiring \
                 table; the installed version keeps running",
                describe_staged_site(site)
            ),
        },
        VmLoadError::PoolRefMisroute {
            module,
            pool,
            index,
            func,
        } => match func {
            Some(func) => anyhow!(
                "swapping module `{module}` would misroute a direct call in `{pool}` keyed to its \
                 function index {index}, which named `{func}` — the incoming table moves or drops \
                 that function; the installed version keeps running"
            ),
            None => anyhow!(
                "swapping module `{module}` would misroute a direct call in `{pool}` keyed to \
                 function index {index}, which no longer names any function in the installed \
                 table; the installed version keeps running"
            ),
        },
    }
}

/// One phrase naming where a refused swap's staged callable word waited.
fn describe_staged_site(site: &StagedSite) -> String {
    match site {
        StagedSite::ClosureHeader { fiber } => {
            format!("a closure header on fiber {fiber}'s heap")
        },
        StagedSite::ClosureCapture { fiber } => {
            format!("a closure capture on fiber {fiber}'s heap")
        },
        StagedSite::ListElement { fiber } => format!("a list element on fiber {fiber}'s heap"),
        StagedSite::ArenaElement { fiber } => {
            format!("an arena element on fiber {fiber}'s heap")
        },
        StagedSite::MapWord { fiber } => {
            format!("a map key or value on fiber {fiber}'s heap")
        },
        StagedSite::CellWord { fiber } => {
            format!("an owning container's held word on fiber {fiber}'s heap")
        },
        StagedSite::FrameSlot { fiber } => format!("a frame slot of fiber {fiber}"),
    }
}

/// The frame slot classification's honest name: the report spells the
/// word class in words, never the Debug spelling.
fn slot_words(t: SlotType) -> &'static str {
    match t {
        SlotType::I32 => "an i32 word",
        SlotType::I64 => "an i64 word",
        SlotType::F64 => "a float word",
        SlotType::Bool => "a bool word",
        SlotType::Ref => "a reference word",
        SlotType::Tag => "a tag word",
        SlotType::Fn => "a callable word",
        SlotType::Raw => "a raw word",
    }
}

/// The pool entry kind's honest name.
fn const_words(k: ConstKind) -> &'static str {
    match k {
        ConstKind::I64 => "an i64 constant",
        ConstKind::F64 => "an f64 constant",
        ConstKind::Bool => "a bool constant",
        ConstKind::FuncRef => "a callee entry",
        ConstKind::Str => "a string constant",
        ConstKind::CallsSpan => "a callable-call site shape",
    }
}

/// The decode refusal's cause in words: the uop stream's refusals spell
/// their field facts, the RC major's the two shapes it holds.
fn decode_words(cause: InstDecodeError) -> String {
    match cause {
        InstDecodeError::Uop(cause) => decode_uop_words(cause),
        InstDecodeError::Rc(RcDecodeError::UnknownOpcode { major, minor }) => {
            format!("the opcode byte is not an RC op (major {major}, minor {minor})")
        },
        InstDecodeError::Rc(RcDecodeError::ReservedField) => {
            "an unused field bit is nonzero".to_owned()
        },
    }
}

/// The uop word's decode refusal in words.
fn decode_uop_words(cause: DecodeError) -> String {
    match cause {
        DecodeError::UnknownOpcode { major, minor } => {
            format!("the opcode byte names no assigned pair (major {major}, minor {minor})")
        },
        DecodeError::ReservedField => "an unused field bit is nonzero".to_owned(),
        DecodeError::JumpOutOfRange { .. } => "the jump offset names no instruction".to_owned(),
        DecodeError::FrameSlotsExceedCap { frame_slots } => {
            format!("the frame's {frame_slots} slots exceed the cap")
        },
    }
}

fn describe_build_error(error: &ModuleBuildError) -> String {
    match error {
        ModuleBuildError::DuplicateFunction(name) => format!("duplicate function `{name}`"),
        ModuleBuildError::PoolTooLarge { func, len } => {
            format!("function `{func}`'s pool ({len} entries) exceeds the u16 index space")
        },
        ModuleBuildError::FrameTooWide { func, slots } => {
            format!("function `{func}`'s frame ({slots} slots) exceeds the u8 slot space")
        },
        ModuleBuildError::BodyDecode { func, pc, cause } => {
            format!(
                "word at pc {pc} in `{func}` does not decode ({})",
                decode_words(*cause)
            )
        },
        ModuleBuildError::FuncfMismatch {
            func,
            funcef,
            layout,
        } => {
            format!("FUNCF declares {funcef} slots in `{func}`, its layout declares {layout}")
        },
        ModuleBuildError::PoolIndex { func, kidx } => {
            format!("pool index {kidx} out of range in `{func}`")
        },
        ModuleBuildError::PoolKind {
            func,
            kidx,
            expected,
            found,
        } => {
            format!(
                "pool entry {kidx} in `{func}` is {}, the uop requires {}",
                const_words(*found),
                const_words(*expected)
            )
        },
        ModuleBuildError::ChainIndex { chain, index } => {
            format!("evidence chain {chain} indexes {index} outside its module's tables")
        },
        ModuleBuildError::RetSpanLayout {
            func,
            src,
            span,
            slots,
        } => {
            format!("RETSPAN at slot {src} spans {span} words, past `{func}`'s {slots} slots")
        },
        ModuleBuildError::ArenaRestoreWithoutMark { func, pc, slot } => format!(
            "ARENA_RESTORE at pc {pc} in `{func}` reads slot {slot}, which holds no mark this \
             body wrote"
        ),
    }
}

/// Prints the recorded error chain to stderr beside the boundary's
/// unhandled-error report: one line per `?` error leg the entry fiber
/// took, innermost first, each named through the module's span table.
/// A chain the ring never recorded (no `?` on the path, or a stripped
/// module's unresolvable positions) prints nothing.
pub(crate) fn print_error_trace(vm: &Vm) {
    let frames = vm.error_trace();
    if frames.is_empty() {
        return;
    }
    eprintln!("error trace (innermost first):");
    for frame in frames {
        match &frame.location {
            Some(loc) => {
                eprintln!(
                    "  at {}:{}:{} in {}::{}",
                    loc.file, loc.line, loc.col, frame.module, frame.func
                );
            },
            None => {
                eprintln!("  at pc {} in {}::{}", frame.pc, frame.module, frame.func);
            },
        }
    }
}

/// Prints one answer word to stdout over the answer faces: a string
/// reference prints its text the way interpolation encodes it, a heap
/// container its house face (bytes the byte list, a list its elements, a
/// map its rows — bounded, a very large container eliding with an
/// explicit marker), every other heap reference its object-table index,
/// and a tag word the label the running module's tag table records for
/// its atom — never the raw index, which reads as an int answer.
pub(crate) fn print_value(vm: &Vm, module: &str, value: &Value) {
    println!("{}", crate::render::answer_value(vm, module, value));
}

/// The trap report's frame bound: the innermost window the reader
/// debugs against and the outermost window naming the entry, the
/// middle replaced by one elision line naming the omitted count.
/// Collection stays whole — a debugger's `Vm::backtrace` keeps every
/// frame; only this renderer bounds its output, so a deep-recursion
/// trap cannot bury the run's output under its own frames.
const BACKTRACE_HEAD: usize = 16;
const BACKTRACE_TAIL: usize = 8;

/// One backtrace frame's line in the trap message.
fn write_frame(message: &mut String, frame: &BacktraceFrame) {
    use std::fmt::Write;
    let _ = write!(message, "\n  {}::{} ", frame.module, frame.func);
    match frame.pc {
        // the position the module's pc-to-span table names: file,
        // line, column — the one source channel the renderer
        // reads (a stripped module renders the raw pc)
        FramePc::At(pc) => match &frame.location {
            Some(loc) => {
                let _ = write!(message, "at {}:{}:{}", loc.file, loc.line, loc.col);
            },
            None => {
                let _ = write!(message, "at pc {}", pc.0);
            },
        },
        // a caller parked inside a hosted native call names no
        // bytecode position: the seam, not a sentinel integer
        FramePc::Hosted => {
            let _ = write!(message, "at hosted");
        },
    }
    if frame.elided > 0 {
        let _ = write!(message, " (+{} tail frames elided)", frame.elided);
    }
}

/// Formats a trap plus the backtrace summary the VM kept for it.
pub(crate) fn trap_error(vm: &Vm, trap: &Trap) -> Error {
    use std::fmt::Write;
    // writing into a String cannot fail
    let mut message = format!("trap: {}", describe_trap(trap));
    let frames = vm.backtrace();
    if !frames.is_empty() {
        message.push_str("\nbacktrace (innermost first):");
        if frames.len() > BACKTRACE_HEAD + BACKTRACE_TAIL {
            for frame in &frames[..BACKTRACE_HEAD] {
                write_frame(&mut message, frame);
            }
            let _ = write!(
                message,
                "\n  ... (+{} frames elided)",
                frames.len() - BACKTRACE_HEAD - BACKTRACE_TAIL
            );
            for frame in &frames[frames.len() - BACKTRACE_TAIL..] {
                write_frame(&mut message, frame);
            }
        } else {
            for frame in &frames {
                write_frame(&mut message, frame);
            }
        }
    }
    anyhow!(message)
}

// One arm per Trap variant is the point of the rendering; splitting arms into
// helpers would fragment it.
#[allow(clippy::too_many_lines)]
fn describe_trap(trap: &Trap) -> String {
    match trap {
        Trap::StackOverflow { needed, limit } => {
            format!("stack overflow: entering needs {needed} words, the limit is {limit}")
        },
        Trap::ReentryOverflow { depth, limit } => {
            format!(
                "nested container calls reached {depth} levels of the host's reentry, the limit \
                 is {limit}"
            )
        },
        Trap::IntegerOverflow => "integer overflow".to_owned(),
        Trap::DivideByZero => "division by zero".to_owned(),
        Trap::OversizedShift => "oversized shift".to_owned(),
        Trap::CvtOutOfRange => "float-to-int conversion out of range".to_owned(),
        // the die row of the CLI's halt policy:
        // the message prints through the trap report and the run exits
        // failed, exactly the io|net|utf8 halt rows' contract
        Trap::Die { message } => format!("die: {message}"),
        // the deliberate status (the CLI process surface): the run path
        // intercepts this trap ahead of the report; a host that does
        // not (the dev loop, the REPL) renders the note here
        Trap::Exit { code } => format!("exit: {code}"),
        Trap::UnknownFunction { module, func } => {
            format!("module `{module}` has no function `{func}`")
        },
        Trap::UnknownCallee { module, func } => {
            format!("call into module `{module}` function index {func}, which is not installed")
        },
        Trap::ReplState { entry } => match entry {
            ReplEntry::Start => "a REPL session is already live: a parked session resumes, it \
                                 never starts"
                .to_owned(),
            ReplEntry::Resume => "no live REPL session stands to resume".to_owned(),
            ReplEntry::DropBinding => "no live REPL session holds the binding".to_owned(),
        },
        Trap::UnservedWorldOp { op } => {
            format!("world op {op} is not served by the installed platform")
        },
        Trap::BoundMarshaling { symbol, reason } => {
            format!("the bound extern `{symbol}` refuses at the C-ABI marshaling seam: {reason}")
        },
        Trap::MissingBoundSymbol { artifact, symbol } => format!(
            "the bound extern `{symbol}` addresses an export of artifact `{artifact}` that the \
             platform loader resolves no address for"
        ),
        Trap::BoundDataSymbol { symbol, kind } => format!(
            "the bound extern `{symbol}` addresses an export the object format records as \
             `{kind}`, a data address no call can serve"
        ),
        Trap::UnknownModule { module } => {
            format!("callable word names module id {module}, which is not installed")
        },
        Trap::ArityMismatch { expected, given } => {
            format!("callee expects {expected} argument(s), {given} staged")
        },
        Trap::SlotTypeMismatch {
            slot,
            expected,
            actual,
        } => {
            format!(
                "slot {slot} holds {} where {} is required",
                slot_words(*actual),
                slot_words(*expected)
            )
        },
        Trap::OutOfRange { slot, given, range } => match range {
            MissedRange::CodePoint => format!(
                "slot {slot} holds {given}, which spells no char: a code point lives in the \
                 Unicode scalar range"
            ),
            MissedRange::Byte => {
                format!("slot {slot} holds {given}, which is outside a byte's range (0..=255)")
            },
            MissedRange::TextBytes { len } => format!(
                "slot {slot} holds offset {given}, which names no byte of the {len}-byte text"
            ),
            MissedRange::InsideCodePoint => format!(
                "slot {slot} holds offset {given}, which lands inside a multi-byte code point: \
                 only a code point's first byte begins a char"
            ),
        },
        Trap::UnionSpanShape {
            slot,
            union,
            staged,
        } => match union {
            StagedUnion::CharString => format!(
                "slots {slot} and {} hold {} and {}, which stage neither member of the separator \
                 union `char | string`: the span holds a reference word (the text member) beside \
                 an i64 word (the char member)",
                slot + 1,
                slot_words(staged[0]),
                slot_words(staged[1])
            ),
        },
        Trap::SlotOutOfRange { slot, frame_slots } => {
            format!("uop addresses slot {slot} outside the {frame_slots}-slot frame")
        },
        Trap::CallLayout(error) => match error {
            SlideError::StagingTooSmall { available, needed } => format!(
                "the call's outgoing-argument area holds {available} word(s), the callee's layout \
                 stages {needed}"
            ),
            SlideError::TypeMismatch {
                index,
                staged,
                expected,
            } => {
                format!(
                    "argument {index} is {}, the callee's layout requires {}",
                    slot_words(*staged),
                    slot_words(*expected)
                )
            },
            SlideError::LengthMismatch { src_len, dst_len } => {
                format!("the call-site slide moves {src_len} word(s) into a {dst_len}-word range")
            },
        },
        Trap::UnknownInstance { evidence } => {
            format!("generic evidence word {evidence} names no builtin instance")
        },
        Trap::InvalidPc { pc, code_len } => {
            format!("control left the code stream: pc {pc} of {code_len}")
        },
        Trap::FrameSlotsMismatch { funcef, layout } => {
            format!("FUNCF declares {funcef} slots, the layout declares {layout}")
        },
        Trap::EntryWordMismatch { resolved, expected } => {
            format!("entry descriptor resolved {resolved}, expected {expected}")
        },
        Trap::PoolIndex { kidx } => format!("constant-pool index {kidx} out of range"),
        Trap::PoolKind {
            kidx,
            expected,
            found,
        } => format!(
            "constant-pool entry {kidx} is {}, the uop requires {}",
            const_words(*found),
            const_words(*expected)
        ),
        Trap::BadEncoding { pc, cause } => {
            format!(
                "word at pc {pc} does not decode ({})",
                decode_uop_words(*cause)
            )
        },
        Trap::UnknownObject { obj } => {
            format!("reference {obj} names no heap object")
        },
        Trap::MalformedHookStamp => {
            "a staged hook-fact stamp does not decode (hand-assembled code minted it)".to_owned()
        },
        Trap::RetSpanTooWide { span, caller_area } => format!(
            "span return of {span} words exceeds the caller's {caller_area}-slot argument area"
        ),
        Trap::ElementStride { obj, stride, given } => {
            format!("collection object {obj} holds {stride}-word elements, the call staged {given}")
        },
        Trap::CaptureIndex { obj, idx } => {
            format!("capture store addresses index {idx} past closure object {obj}'s block")
        },
        Trap::ClaimCopy { obj } => format!(
            "owning container {obj} holds a claimed value, which cannot copy through a shared \
             count; move the container (the take at its last use) instead"
        ),
        Trap::ForeignMapKey { obj, key } => format!(
            "map object {obj} refuses a fresh row keyed by a foreign reference word (object {}): \
             the key must live on the map's own heap for any content probe to find it",
            key.id()
        ),
        Trap::ListIndex { obj, index, len } => format!(
            "list object {obj} holds {len} elements; index {index} names none — a subscript read, \
             store, or removal must resolve its place, it carries no miss answer"
        ),
        Trap::ArenaExhausted { field } => match field {
            ArenaPackError::Length => {
                "a string concatenation or arena slice hit the 16 MiB length field limit".to_owned()
            },
            ArenaPackError::Offset => {
                "an arena slice's chunk offset hit the 16 MiB field limit".to_owned()
            },
            ArenaPackError::Chunk => "an arena's chunk index hit the 64 Ki field limit".to_owned(),
        },
        Trap::ArenaHandoff { slot } => {
            format!("an arena temporary reached a count-bearing site at slot {slot}")
        },
        Trap::DeadEvidenceChain { slot } => format!(
            "the dead evidence sentinel at slot {slot}: the entering branch staged no chain for a \
             demand its narrowing can never reach"
        ),
        Trap::ArenaHandle { class } => match class {
            ArenaMisuse::Chunk => {
                "an arena handle names a chunk its arena never grew to".to_owned()
            },
            ArenaMisuse::Range => {
                "an arena handle or rewind target names memory a restore already freed".to_owned()
            },
            ArenaMisuse::BelowFrame => "a rewind target sits below the current frame's entry: the \
                                        enclosing frames' temporaries are live"
                .to_owned(),
        },
        Trap::Utf8Content => "string content reached a text operation as invalid UTF-8".to_owned(),
        Trap::OutputWrite { kind } => format!("output write failed: {kind}"),
        Trap::MetaWordCorrupt { fp } => {
            format!("frame metadata word corrupt at stack index {fp}")
        },
        Trap::ReentrancyRefused { door } => match door {
            ReentrancyDoor::LambdaEnded => "the lambda of a hosted native call (a container body, \
                                            a channel fire's hook, a teardown hook) ended its \
                                            fiber (a halt, a fiber switch whose resumer never \
                                            came back, or a nursery cancel) instead of returning"
                .to_owned(),
            ReentrancyDoor::LambdaHostPark => "the lambda of a hosted native call parked its \
                                               fiber at the host (a yield with no in-language \
                                               resumer); a Rust-side drive cannot suspend"
                .to_owned(),
            ReentrancyDoor::LambdaWorldPark => "the lambda of a hosted native call parked its \
                                                fiber on a world op (a net wait or a sleep opened \
                                                mid-native); a Rust-side drive cannot suspend"
                .to_owned(),
            ReentrancyDoor::HostedRace => "a timer race cannot start under a hosted native call: \
                                           the race parks its caller, which the Rust-side drive \
                                           behind the call cannot answer"
                .to_owned(),
            ReentrancyDoor::TeardownCancel => "a teardown hook's drive observed a cancel request \
                                               aimed at its own fiber; teardown never cuts the \
                                               fiber whose death walk drives the hook"
                .to_owned(),
            ReentrancyDoor::TeardownForkJoin => "a teardown hook called a fork-join combinator; \
                                                 it parks its call site, and a parked hook would \
                                                 strand the teardown pass"
                .to_owned(),
            ReentrancyDoor::TeardownNurserySeam => {
                "a teardown hook called a nursery control seam (a join, an open, a spawn, a \
                 boundary, a cancel); teardown never re-enters the nursery, and a spawn would \
                 strand its child outside every standing drive's child snapshot"
                    .to_owned()
            },
            ReentrancyDoor::InterceptedBody => "an intercepted native's placeholder body ran: \
                                                hand-assembled code bypassed the dispatcher's \
                                                interception"
                .to_owned(),
        },
        Trap::NurseryCancelled { .. } => {
            "a nursery ended by its cancel discipline instead of a clean join: the script's own \
             `cancel` call, or a deadlock inside the nursery nothing could wake; the payload \
             unions out at the boundary, or the trap escaped one"
                .to_owned()
        },
        Trap::NurseryUncontained { .. } => {
            "a nursery child failed with an error outside the boundary's return union".to_owned()
        },
        Trap::TailForkJoin => "a fork-join combinator at a tail dispatch site; the join parks \
                               through the drive, which needs the CALLG site"
            .to_owned(),
        Trap::OutOfFuel => "a budgeted drive ran past its step limit (the comptime fence's cap; a \
                            run drive carries none)"
            .to_owned(),
        Trap::OutOfHeap { words, cap } => format!(
            "a budgeted drive materialized {words} payload words, past its {cap}-word object-heap \
             cap (the comptime fence's bound; a run drive carries none)"
        ),
        Trap::Shutdown => "the host's shutdown event cut the drive (the engine decides nothing; \
                           the host owns the status)"
            .to_owned(),
        Trap::Interrupt => "the host's interrupt event cut the drive (the engine decides nothing; \
                            the host owns the answer)"
            .to_owned(),
        Trap::ChanCapacity { cap } => {
            format!("chan_new refuses a negative bound: {cap}")
        },
        Trap::ChanClosed => "a send landed on a closed channel: chan_close ended the channel, so \
                             no element deposits after it (the closer stops sending first; recv \
                             answers none once the drain empties)"
            .to_owned(),
        Trap::DanglingArenaHandle { index, generation } => {
            format!(
                "an arena handle names slot {index} at generation {generation}, which the arena \
                 never held or already retired (a handle copy taken before the removal)"
            )
        },
        Trap::StaleReference {
            arena,
            slot,
            mint,
            generation,
            cause,
        } => match cause {
            StaleReferenceCause::Reused => format!(
                "a reference to arena {arena} slot {slot} remembers generation {generation} but \
                 was minted against another arena object (identity {mint}): the arena id was \
                 reused"
            ),
            StaleReferenceCause::Retired { current } => format!(
                "a reference to arena {arena} slot {slot} remembers generation {generation}, \
                 which the slot retired (it stands at generation {current})"
            ),
        },
        Trap::ArenaMintExhausted => "the arena identity space is exhausted: this fiber minted \
                                     every arena identity the store hands out; a further arena \
                                     construction would reuse a live arena's identity, so it \
                                     refuses"
            .to_owned(),
        Trap::SchedulerDeadlock => "the IO scheduler found nothing runnable and nothing able to \
                                    wake (every fiber parked on a wait no reactor interest, no \
                                    deadline, and no live fiber answers — a channel every fiber \
                                    waits on is the honest deadlock)"
            .to_owned(),
        Trap::ParkedConstruction => "a container construction routed through the parked drive \
                                     form; a parked fiber's allocation swaps its store into the \
                                     context first (an engine-side caller bug, never a source \
                                     program)"
            .to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use ds_vm::{
        MissedRange, ReentrancyDoor, ReplEntry, StagedUnion, StaleReferenceCause, Trap,
        abi::{SlideError, SlotType},
    };

    use super::{RunCache, describe_trap, serve_linked_artifact_dep};

    /// A bare built artifact's `@std` demand at the bundle's member
    /// identity serves the embedded module — the same validating decode
    /// the graphed walk's fill serves through — and a demand the
    /// artifact's bytes do not name stays a miss.
    #[test]
    fn the_bare_std_demand_serves_the_embedded_bundle_module() {
        let cache = RunCache::discover_shared(false, None);
        let served = serve_linked_artifact_dep(&cache, "@std", ds_stdlib::STD_MEMBER_IDENTITY)
            .expect("the bundle demand resolves")
            .expect("the embedded bundle module serves");
        assert_eq!(served.name(), "@std");
        assert_eq!(served.source_hash(), ds_stdlib::STD_MEMBER_IDENTITY);
        assert!(
            serve_linked_artifact_dep(&cache, "@std", ds_mod::Hash128::new([7; 16]))
                .expect("the drifted demand resolves")
                .is_none(),
            "a demand at another identity stays a miss"
        );
    }

    /// The hosted-reentry bound renders its depth and its limit.
    #[test]
    fn the_reentry_overflow_renders_its_bound() {
        assert_eq!(
            describe_trap(&Trap::ReentryOverflow {
                depth: 41,
                limit: 40
            }),
            "nested container calls reached 41 levels of the host's reentry, the limit is 40"
        );
    }

    /// A malformed hook stamp renders its own name, never an unknown
    /// object id.
    #[test]
    fn a_malformed_hook_stamp_renders_its_own_name() {
        assert_eq!(
            describe_trap(&Trap::MalformedHookStamp),
            "a staged hook-fact stamp does not decode (hand-assembled code minted it)"
        );
    }

    /// The REPL session-state refusals render the state they name, never
    /// an unknown-callee trap over a virtual module.
    #[test]
    fn repl_state_refusals_render_their_own_state() {
        assert_eq!(
            describe_trap(&Trap::ReplState {
                entry: ReplEntry::Start
            }),
            "a REPL session is already live: a parked session resumes, it never starts"
        );
        assert_eq!(
            describe_trap(&Trap::ReplState {
                entry: ReplEntry::Resume
            }),
            "no live REPL session stands to resume"
        );
        assert_eq!(
            describe_trap(&Trap::ReplState {
                entry: ReplEntry::DropBinding
            }),
            "no live REPL session holds the binding"
        );
    }

    /// A stale reference names the arena id, the slot, the remembered
    /// generation and the slot's current one; a reused arena id names the
    /// mint the reference remembered instead.
    #[test]
    fn a_stale_reference_names_its_arena_slot_and_generations() {
        assert_eq!(
            describe_trap(&Trap::StaleReference {
                arena: 3,
                slot: 7,
                mint: 11,
                generation: 4,
                cause: StaleReferenceCause::Retired { current: 5 },
            }),
            "a reference to arena 3 slot 7 remembers generation 4, which the slot retired (it \
             stands at generation 5)"
        );
        assert_eq!(
            describe_trap(&Trap::StaleReference {
                arena: 3,
                slot: 7,
                mint: 11,
                generation: 4,
                cause: StaleReferenceCause::Reused,
            }),
            "a reference to arena 3 slot 7 remembers generation 4 but was minted against another \
             arena object (identity 11): the arena id was reused"
        );
    }

    /// The hosted-lambda doors render the outcome the drive answered:
    /// a fiber that ended, a park at the host, a park on a world op,
    /// and the race seam that cannot start — never one story for all.
    #[test]
    fn hosted_refusals_render_their_own_outcome() {
        assert_eq!(
            describe_trap(&Trap::ReentrancyRefused {
                door: ReentrancyDoor::LambdaEnded
            }),
            "the lambda of a hosted native call (a container body, a channel fire's hook, a \
             teardown hook) ended its fiber (a halt, a fiber switch whose resumer never came \
             back, or a nursery cancel) instead of returning"
        );
        assert_eq!(
            describe_trap(&Trap::ReentrancyRefused {
                door: ReentrancyDoor::LambdaHostPark
            }),
            "the lambda of a hosted native call parked its fiber at the host (a yield with no \
             in-language resumer); a Rust-side drive cannot suspend"
        );
        assert_eq!(
            describe_trap(&Trap::ReentrancyRefused {
                door: ReentrancyDoor::LambdaWorldPark
            }),
            "the lambda of a hosted native call parked its fiber on a world op (a net wait or a \
             sleep opened mid-native); a Rust-side drive cannot suspend"
        );
        assert_eq!(
            describe_trap(&Trap::ReentrancyRefused {
                door: ReentrancyDoor::HostedRace
            }),
            "a timer race cannot start under a hosted native call: the race parks its caller, \
             which the Rust-side drive behind the call cannot answer"
        );
    }

    /// The teardown pass's refusals name the seam the hook reached: the
    /// cancel observation, the fork-join's parked site, and the nursery
    /// control seams.
    #[test]
    fn teardown_refusals_render_their_seam() {
        assert_eq!(
            describe_trap(&Trap::ReentrancyRefused {
                door: ReentrancyDoor::TeardownCancel
            }),
            "a teardown hook's drive observed a cancel request aimed at its own fiber; teardown \
             never cuts the fiber whose death walk drives the hook"
        );
        assert_eq!(
            describe_trap(&Trap::ReentrancyRefused {
                door: ReentrancyDoor::TeardownForkJoin
            }),
            "a teardown hook called a fork-join combinator; it parks its call site, and a parked \
             hook would strand the teardown pass"
        );
        assert_eq!(
            describe_trap(&Trap::ReentrancyRefused {
                door: ReentrancyDoor::TeardownNurserySeam
            }),
            "a teardown hook called a nursery control seam (a join, an open, a spawn, a boundary, \
             a cancel); teardown never re-enters the nursery, and a spawn would strand its child \
             outside every standing drive's child snapshot"
        );
    }

    /// The intercepted body's tripwire names the bypass, and the
    /// call-layout refusal renders the mismatch in words instead of the
    /// SlideError debug.
    #[test]
    fn the_intercepted_body_and_call_layout_render_plain_words() {
        assert_eq!(
            describe_trap(&Trap::ReentrancyRefused {
                door: ReentrancyDoor::InterceptedBody
            }),
            "an intercepted native's placeholder body ran: hand-assembled code bypassed the \
             dispatcher's interception"
        );
        assert_eq!(
            describe_trap(&Trap::CallLayout(SlideError::StagingTooSmall {
                available: 4,
                needed: 6
            })),
            "the call's outgoing-argument area holds 4 word(s), the callee's layout stages 6"
        );
        assert_eq!(
            describe_trap(&Trap::CallLayout(SlideError::TypeMismatch {
                index: 1,
                staged: SlotType::I64,
                expected: SlotType::Ref,
            })),
            "argument 1 is an i64 word, the callee's layout requires a reference word"
        );
        assert_eq!(
            describe_trap(&Trap::CallLayout(SlideError::LengthMismatch {
                src_len: 3,
                dst_len: 4
            })),
            "the call-site slide moves 3 word(s) into a 4-word range"
        );
    }

    /// A word outside an operation's range renders the range it missed
    /// and the word itself, never one kind required where the same kind
    /// stands.
    #[test]
    fn out_of_range_refusals_render_the_range_and_the_word() {
        assert_eq!(
            describe_trap(&Trap::OutOfRange {
                slot: 1,
                given: 2,
                range: MissedRange::InsideCodePoint,
            }),
            "slot 1 holds offset 2, which lands inside a multi-byte code point: only a code \
             point's first byte begins a char"
        );
        assert_eq!(
            describe_trap(&Trap::OutOfRange {
                slot: 1,
                given: 10,
                range: MissedRange::TextBytes { len: 10 },
            }),
            "slot 1 holds offset 10, which names no byte of the 10-byte text"
        );
        assert_eq!(
            describe_trap(&Trap::OutOfRange {
                slot: 0,
                given: 0x0011_0000,
                range: MissedRange::CodePoint,
            }),
            "slot 0 holds 1114112, which spells no char: a code point lives in the Unicode scalar \
             range"
        );
        assert_eq!(
            describe_trap(&Trap::OutOfRange {
                slot: 0,
                given: 256,
                range: MissedRange::Byte,
            }),
            "slot 0 holds 256, which is outside a byte's range (0..=255)"
        );
    }

    /// A union span staged as neither member names the union and the
    /// members' layouts, never one slot's required kind.
    #[test]
    fn a_union_span_refusal_names_the_union_and_its_members() {
        assert_eq!(
            describe_trap(&Trap::UnionSpanShape {
                slot: 2,
                union: StagedUnion::CharString,
                staged: [SlotType::Bool, SlotType::F64],
            }),
            "slots 2 and 3 hold a bool word and a float word, which stage neither member of the \
             separator union `char | string`: the span holds a reference word (the text member) \
             beside an i64 word (the char member)"
        );
    }
}

/// The tier ask's in-process pins: the CLI's own dsmod assembly honors
/// `--tier2` — the armed install carries the lowering and flips the
/// covered pair's descriptors on the verified stencil target (the
/// writer's empty table keeps them interpreted elsewhere, the same
/// availability gate the tier suite reads), the default-off install
/// lowers nothing, and both states answer the tier-1 answer.
#[cfg(test)]
mod tier2_pins {
    use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
    use ds_vm::{
        FrameAnswer, Value,
        abi::{ConstIdx, FrameLayout, SlotType, Tier, uop::Uop},
    };

    use super::install_module;
    use crate::scheduler::SchedulerArgs;

    fn k(idx: u16) -> ConstIdx {
        ConstIdx(idx)
    }

    fn layout(slots: &[SlotType], params: usize, args: usize) -> FrameLayout {
        FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout")
    }

    /// The covered pair: one leaf the writer covers (constants, wrapping
    /// arithmetic, a comparison branch) beside the plain caller over it.
    fn covered_pair() -> Module {
        let leaf = Function::new(
            "leaf",
            layout(
                &[
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::Bool,
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                ],
                2,
                2,
            ),
            vec![Constant::I64(100), Constant::I64(1), Constant::I64(-7)],
            vec![
                Uop::Funcf { frame_slots: 8 },
                Uop::Kimm { dst: 3, kidx: k(0) },
                Uop::WrapMulI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                Uop::WrapAddI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 3,
                },
                Uop::BitXorI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 1,
                },
                Uop::LtI64 {
                    dst: 4,
                    lhs: 2,
                    rhs: 3,
                },
                Uop::JmpifNot {
                    cond: 4,
                    target: 10,
                },
                Uop::Kimm { dst: 5, kidx: k(1) },
                Uop::WrapAddI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 5,
                },
                Uop::Jmp { target: 11 },
                Uop::Kimm { dst: 5, kidx: k(2) },
                Uop::WrapSubI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 5,
                },
                Uop::Ret { src: 2 },
            ],
        )
        .expect("valid function");
        let entry = Function::new(
            "entry",
            layout(&[SlotType::I64; 5], 2, 2),
            vec![Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 0,
            }],
            vec![
                Uop::Funcf { frame_slots: 5 },
                Uop::Mov { dst: 3, src: 0 },
                Uop::Mov { dst: 4, src: 1 },
                Uop::Call {
                    callee: k(0),
                    nargs: 2,
                },
                Uop::Mov { dst: 2, src: 3 },
                Uop::Ret { src: 2 },
            ],
        )
        .expect("valid function");
        Module::new(
            "covered",
            TargetClass::Bytecode,
            Hash128::compute(b"covered"),
        )
        .with_function(leaf)
        .with_function(entry)
    }

    /// The armed assembly through the CLI's own helper: the lowering
    /// rides the installed version, the covered pair flips where the
    /// stencil build verified a target, and the drive answers the
    /// tier-1 answer either way.
    #[test]
    fn the_armed_assembly_flips_the_covered_pair() {
        let mut armed = install_module(covered_pair(), &SchedulerArgs {
            tier2: true,
            ..SchedulerArgs::default()
        })
        .expect("the module installs");
        let version = armed
            .vm
            .registry()
            .current_version("covered")
            .expect("the row is live");
        assert!(
            version.lowering().is_some(),
            "the armed install carries the lowering"
        );
        let flipped = version.functions()[0].entry.tier() == Tier::Compiled;
        assert_eq!(
            flipped,
            ds_jit::word1::available(),
            "the flip tracks the stencil build"
        );
        if flipped {
            assert_eq!(
                version.functions()[1].entry.tier(),
                Tier::Compiled,
                "the caller flips too"
            );
            assert!(
                version.word1(0).is_some(),
                "the leaf's facts row rode the flip"
            );
        } else {
            assert_eq!(
                version.functions()[0].entry.tier(),
                Tier::Interpreted,
                "no stencils, no flip"
            );
            assert_eq!(
                version.functions()[1].entry.tier(),
                Tier::Interpreted,
                "no stencils, no flip"
            );
        }
        assert_eq!(
            armed
                .vm
                .run("covered", "entry", &[Value::I64(3), Value::I64(5)]),
            Ok(FrameAnswer::one(Value::I64(125)))
        );
        assert_eq!(
            armed
                .vm
                .run("covered", "entry", &[Value::I64(-2), Value::I64(9)]),
            Ok(FrameAnswer::one(Value::I64(91)))
        );
    }

    /// The default assembly arms nothing: no lowering, every descriptor
    /// interpreted, the same answer — the shipped binary's behavior
    /// exactly.
    #[test]
    fn the_default_assembly_lowers_nothing() {
        let mut off =
            install_module(covered_pair(), &SchedulerArgs::default()).expect("the module installs");
        let version = off
            .vm
            .registry()
            .current_version("covered")
            .expect("the row is live");
        assert!(
            version.lowering().is_none(),
            "the default install carries no lowering"
        );
        for f in version.functions() {
            assert_eq!(
                f.entry.tier(),
                Tier::Interpreted,
                "the default arms nothing"
            );
        }
        assert_eq!(
            off.vm
                .run("covered", "entry", &[Value::I64(3), Value::I64(5)]),
            Ok(FrameAnswer::one(Value::I64(125)))
        );
    }
}
