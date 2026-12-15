//! The `ds dev` subcommand: the hot-reload dev loop.
//!
//! One .ds source compiles through one query database and drives on one
//! VM; a poller watches the file, and every changed round recompiles
//! through the memoized queries (block-grain renewal keeps the untouched
//! `##` blocks' facts valid), installs the new module version into the
//! two-slot table, and re-enters the entry fiber. A parked frame keeps
//! executing its own version's code — the swap redirects its next
//! fully-qualified call through the current slot — and the install-time
//! sweep retires a version's row once no live frame or parked fiber
//! names it.
//!
//! The entry suspends to the host where the host chooses: the hot
//! loop's drives arm the VM's suspension request before every entry,
//! so a loop-driving entry parks at each taken backward branch — no
//! language spelling exists — and a parked frame re-enters on EVERY
//! poll round, so the poll interval is also the parked entry's tick
//! rate — a loop-driving entry keeps running while the host watches —
//! and a changed round swaps the module before the tick, so the
//! frame's next fully-qualified call lands in the new version. A drive
//! busy past one poll interval (a compute-bound stretch, a blocking
//! world call, a hosted native loop) observes a reload at its next
//! park; a never-looping entry observes it only at completion, where
//! the next changed round restarts it. The single-shot round (`--hot`
//! off) arms no suspension request: its one drive runs the entry to
//! completion exactly as a plain run's does, the answer echo and the
//! exit code reading the completed drive. A refused round (diagnostics,
//! a lowering, staging, or install refusal) keeps the installed
//! version: the entry re-enters and the old code keeps running. Every
//! changed watch, installed or refused, reconciles the gate at its end:
//! the read raced the writer, and a save through a handle its writer
//! keeps open signals no close, so no later window is owed the bytes
//! written after the read.
//!
//! A `ds.pkg` beside the target turns the loop over a package root: the
//! watched bytes compose every member below the root (the entry among
//! them) and the manifest, every changed round re-resolving the manifest
//! graph and recompiling the root through the same compile `ds run`
//! drives — the root's whole member set composing one namespace, so
//! a sibling member's edit reloads like the entry's own — the swap
//! installing through the deps-first load walk — an
//! already-installed dep validates at its recorded identity and skips,
//! so only the root's slot moves. A registry-pinned dep's members stay
//! outside the watch — the store serves content-addressed bytes, so a
//! pinned dep's source edit reaches the session only as `ds save` plus
//! a repin (resolution serves the pinned identity whatever else the
//! store holds) — while a directory-shaped dep entry (`[deps.<name>]`
//! with `path`) joins the watch directly: the resolved path dep
//! directories watch with the package tree's own discipline (recursive,
//! dynamically grown), their members and manifests compose into the
//! watched bytes, and a dep source edit re-resolves from source and
//! hot-swaps the moved identity with no repin. Either way a moved dep
//! identity recomputes the graph
//! honestly: every resolved name the session's registry already holds
//! at another identity hot-swaps under its own name BEFORE the walk
//! loads the root — the same two-slot semantics the root's own rounds
//! ride, so the swap re-checks refuse a staged word or a live call
//! site whose named identity the incoming table moves or drops, and a
//! frame still running the retiring version keeps it until its next
//! fully-qualified call — after which the walk validates the moved
//! link against the swapped slot and only the root's slot moves. A
//! dep name the registry never held installs through the walk as
//! ever. One module's dep list linking one name at two hashes stays
//! refused (the walk's link-table rule; same-name multi-hash
//! coexistence stays refused). `--args` carries the verbatim
//! process arguments the program reads through `args()`, staged once
//! on the session VM, so a restart reads exactly what a fresh run of
//! the same version would.
//!
//! The watch reads the watched bytes against the last loaded ones at
//! every tick (`--poll-ms`, default 100ms): on Linux an inotify edge
//! signal gates the read — a window that saw no event reads nothing —
//! while the tick itself keeps the round cadence (the parked entry's
//! drive rate and the merge window that folds a multi-file edit into
//! one round), and every other platform (or a refused watcher) keeps
//! the poll twin reading each window; changes land when the next
//! window's read sees different bytes either way. `--hot` off runs the
//! one round and exits; on, the loop ends when the host's shutdown door
//! fires: the armed door translates SIGINT/SIGTERM into the drive's
//! shutdown cut, observed at the parked entry's next window (the tick
//! the loop already runs) or at a completed round's boundary, and the
//! host answers the die split's exit code (128+signum on the unixes,
//! the console-event row on Windows). The session's drop then runs the
//! process surface's sink kill-and-reap — the dev-served program's own
//! spawned children die with the session, never orphaned behind a
//! default disposition.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

use anyhow::{Result, anyhow};
use clap::Args;
use ds_diag::{Diagnostic, FileId, render};
use ds_lower::lower_with_comptime;
use ds_mod::Hash128;
use ds_query::{
    Analyzed, BlockIndex, Db, DefId, LinearityCheck, PackageEffects, PackageId, PackageLinearity,
    ParseFile, PlatformCheck, Resolve, TypeOf,
};
use ds_vm::{
    FiberId, FiberState, FrameAnswer, IoDrive, Trap, Value, Vm,
    native::{PLATFORM_NONE, PLATFORM_PARSE_ERR, PLATFORM_UTF8_ERR, is_io_class, is_net_class},
};

use crate::{
    package, repl, run, scheduler::SchedulerArgs, shutdown::ShutdownWatch, source, watch::FsWatch,
};

/// The `ds dev` surface: one .ds source, one entry, the watch loop.
#[derive(Debug, Args)]
pub struct DevArgs {
    /// Path to the .ds source file
    file: PathBuf,
    /// Entry function to drive
    #[arg(long, default_value = "main")]
    entry: String,
    /// Watch the source and hot-swap reloaded versions; without it the
    /// entry runs once and the command exits
    #[arg(long)]
    hot: bool,
    /// Compile without the stdlib ambient package member
    #[arg(long)]
    no_ambient: bool,
    /// The watch poll interval, in milliseconds
    #[arg(long, default_value_t = 100)]
    poll_ms: u64,
    /// String arguments the dev-served program reads through `args()`
    /// (the CLI process surface), staged verbatim on the session VM —
    /// every word after `--args` joins the program's argv, so stage
    /// `--args` last
    #[arg(long, num_args = 0.., value_name = "STRING", allow_hyphen_values = true)]
    args: Vec<String>,
    #[command(flatten)]
    scheduler: SchedulerArgs,
}

/// What the loop watches and how a changed round recompiles: a bare
/// script keeps its query database over the ambient plus the watched
/// file, a package root keeps its manifest path and recompiles through
/// the run path's package compile.
enum Watch {
    /// The query database and the watched file's id inside it.
    Script { db: Box<Db>, file: FileId },
    /// A package root: the manifest beside the watched entry member,
    /// re-resolved from the target's directory every changed round.
    Package,
}

/// The dev loop: the watch target, the persistent VM, and the entry
/// fiber's state. One session spans every reload round; the module
/// installs over its own retiring version under the same name, so the
/// two-slot swap redirects calls and the version table owns each
/// round's survival. Four bools stand: the session's two standing
/// asks (`hot`, `no_ambient`) beside the two per-round outcome bits
/// (`clean`, `failed`), each its own fact.
#[allow(clippy::struct_excessive_bools)]
struct DevSession {
    watch: Watch,
    /// The watched target's path.
    path: PathBuf,
    /// The last watched bytes a round loaded: the poll gate, so an
    /// unchanged watch costs one read and a refused round reports once
    /// per distinct content — the target alone for a script, every
    /// member plus the manifest composed for a package root. `None`
    /// until the first load — an empty source is a load too, not
    /// "never loaded".
    loaded: Option<String>,
    /// The manifest beside the target when the loop watches a package
    /// root, `None` for a bare script: the tree plus this manifest
    /// compose the watched bytes.
    manifest: Option<PathBuf>,
    /// A change the reconcile read found that no round has loaded yet
    /// (an edit landing inside the signal-creation gap, its inotify
    /// event spent before any watch existed): the next loop window
    /// consumes it through the ordinary round — never an extra
    /// out-of-cadence drive, which would advance a parked frame a tick
    /// the merge window owes the edit.
    pending: Option<String>,
    /// The read refusal last reported (the watched path beside its
    /// reason): a watched path that stays unreadable reads every window,
    /// and one note per window would bury the session's own output. `None`
    /// while the reads succeed.
    miss: Option<String>,
    name: String,
    entry: String,
    no_ambient: bool,
    vm: Vm,
    fiber: Option<FiberId>,
    /// Every directory a resolved path dep read from (the transitive
    /// closure, ascending) — the watch roots the package rounds grow
    /// beside the package tree, and the watched-bytes composition folds
    /// so a dep source edit drives the same reload round an entry edit
    /// does. Empty until the first package round resolves.
    path_dirs: Vec<PathBuf>,
    /// Bumped whenever a round moved the path dep directory set: the
    /// loop's cue to rebuild the signal over the new roots.
    dir_epoch: u64,
    /// The installed version's entry verdicts, from the round that
    /// installed it: the answer echo's classification (a declared unit
    /// answer spells `()`, never the zero word an int answer prints).
    verdicts: crate::verdict::EntryVerdicts,
    /// Whether the last reload installed a version.
    clean: bool,
    /// Whether the last drive ended trapped or on an unhandled world
    /// failure — the single-shot mode's exit code.
    failed: bool,
    /// Whether the drives arm the VM's suspension request: the hot
    /// loop's windows own the cadence (a loop-driving entry parks at
    /// each taken backward branch and re-enters next window), while the
    /// single-shot round arms nothing and drives to completion like a
    /// plain run's.
    hot: bool,
    /// The registry client every package round resolves through: born
    /// once at the session's birth, so a git registry's snapshot clone
    /// lands once for the session's lifetime instead of once per reload
    /// round. A registry row that moved after the clone reaches the
    /// session only as `ds save` plus a repin — and a pin still
    /// re-verifies by its own hash whatever client serves it, so no
    /// wrong content can serve.
    registry: Option<ds_pkg::RegistryClient>,
}

impl DevSession {
    /// The session over one watched target: a script keeps its query
    /// database seeded with the first text (the ambient registered
    /// first), a package root keeps no database — its rounds re-resolve
    /// the manifest beside the target — and both drive on a fresh VM
    /// with the default platform.
    fn new(args: &DevArgs, manifest: Option<PathBuf>, name: &str, initial: &str) -> Self {
        let watch = if manifest.is_some() {
            Watch::Package
        } else {
            let mut db = if args.no_ambient {
                Db::new()
            } else {
                Db::with_declared_rows(source::session_rows().clone())
                    .with_world_caps(ds_stdlib::world_caps().clone())
            };
            if !args.no_ambient {
                let _ambient = db.add_file(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE);
                // the die provision rides the dev session beside the
                // ambient
                let _host = db.add_file(source::HOST_FILE, source::HOST_SOURCE);
            }
            // The watched script's reading is the one its own run
            // takes — the same manifest-beside signal the run path and
            // the check verb key — so the session's diagnostics and its
            // installed module answer the entry reading a bare file is.
            let name = args.file.to_string_lossy().into_owned();
            let file = if package::reads_as_script(&args.file) {
                db.add_entry_file(name, initial)
            } else {
                db.add_file(name, initial)
            };
            Watch::Script {
                db: Box::new(db),
                file,
            }
        };
        let mut vm = repl::fresh_vm(&args.scheduler);
        // the process arguments stage once: every round's installed
        // version reads the same `args()` answer
        vm.set_argv(args.args.clone());
        Self {
            watch,
            path: args.file.clone(),
            loaded: None,
            manifest,
            pending: None,
            miss: None,
            name: name.to_owned(),
            entry: args.entry.clone(),
            no_ambient: args.no_ambient,
            vm,
            fiber: None,
            path_dirs: Vec::new(),
            dir_epoch: 0,
            verdicts: crate::verdict::EntryVerdicts::new(),
            clean: false,
            failed: false,
            hot: args.hot,
            registry: ds_pkg::RegistryClient::from_env(),
        }
    }

    /// One poll round: a changed watch recompiles and installs (or
    /// reports the refusal and keeps the installed version), and the
    /// entry always re-enters — a parked frame continues on its own
    /// version's code with its next fully-qualified call resolving
    /// through the swapped slot, and a completed or interrupted frame
    /// restarts fresh on the current version once a clean round exists
    /// to restart on. The poll interval is therefore also the parked
    /// entry's tick rate: the program advances one park per round
    /// whether or not the watch changed, so a loop-driving entry keeps
    /// running while the host watches. The single-shot round (no
    /// `--hot`) runs once: its drive arms no suspension request, so a
    /// loop-driving entry runs its whole loop inside the one drive and
    /// the command answers on the drive's outcome. A package root's
    /// watch composes every member below the root plus the resolved
    /// path deps' members and manifests, so a sibling or dep-source
    /// edit is a change.
    /// `budget` bounds a world-parked drive's reactor wait (the hot
    /// loop's windows own the cadence; the single-shot round keeps the
    /// blocking wait a plain run's drive holds): a park hands the
    /// window back, and the next window pumps the wait. A changed
    /// watch ends by reconciling the gate over bytes that moved while
    /// it compiled, installed or refused alike.
    fn round(&mut self, watched: Option<&str>, budget: Option<Duration>) -> Result<()> {
        let mut installed = false;
        if let Some(watched) = watched.filter(|watched| self.loaded.as_deref() != Some(watched)) {
            // a refusal keeps the bytes it read as the gate: a genuinely
            // broken file reports once per distinct content
            self.loaded = Some(watched.to_owned());
            if let Some(()) = self.reload(watched)? {
                self.clean = true;
                installed = true;
            } else {
                self.clean = false;
            }
            // the read raced the writer: bytes written after it through
            // a handle its writer keeps open signal nothing
            self.reconcile();
        }
        match self.fiber {
            Some(fiber) => match self.vm.fiber_state(fiber) {
                Some(FiberState::Ready | FiberState::Suspended | FiberState::Preempted) => {
                    self.drive(fiber, budget);
                },
                // a world-parked entry (its own park or a child's): the
                // wait owns its wake, never an entry switch — the window
                // pumps the seam and the watch keeps its cadence beside
                // the parked op
                Some(FiberState::WorldParked) => self.pump(fiber, budget),
                _ if installed => {
                    if let Some(fiber) = self.spawn_entry() {
                        self.fiber = Some(fiber);
                        self.drive(fiber, budget);
                    }
                },
                _ => {},
            },
            _ if installed => {
                if let Some(fiber) = self.spawn_entry() {
                    self.fiber = Some(fiber);
                    self.drive(fiber, budget);
                }
            },
            _ => {},
        }
        Ok(())
    }

    /// One changed round's recompile over whichever target the loop
    /// watches, answering `Some(())` when it installs and `None` when it
    /// refuses. The borrows stay on disjoint fields: the watch's
    /// database on one hand, the VM on the other.
    fn reload(&mut self, watched: &str) -> Result<Option<()>> {
        // a changed round's entry verdicts ride the install out: the answer
        // echo classifies through the same round that installed the
        // version, so a refused round keeps the installed version's own
        let installed = match &mut self.watch {
            Watch::Script { db, file } => Self::reload_script(
                db,
                *file,
                watched,
                &self.name,
                self.no_ambient,
                &mut self.vm,
            )?,
            Watch::Package => {
                let Some((dirs, verdicts)) = Self::reload_package(
                    &self.path,
                    self.no_ambient,
                    &mut self.vm,
                    self.registry.as_ref(),
                ) else {
                    return Ok(None);
                };
                if dirs != self.path_dirs {
                    self.path_dirs = dirs;
                    self.dir_epoch += 1;
                }
                Some(verdicts)
            },
        };
        let Some(verdicts) = installed else {
            return Ok(None);
        };
        self.verdicts = verdicts;
        Ok(Some(()))
    }

    /// One changed script round: recompiles through the memoized
    /// queries and installs the lowered module over its own retiring
    /// version. Answers `None` when the round refuses — diagnostics
    /// printed, the installed version untouched.
    fn reload_script(
        db: &mut Db,
        file: FileId,
        text: &str,
        name: &str,
        no_ambient: bool,
        vm: &mut Vm,
    ) -> Result<Option<crate::verdict::EntryVerdicts>> {
        db.set_file_content(file, text)?;
        let reports = Self::check(db, file)?;
        if !reports.is_empty() {
            Self::report(db, &reports);
            return Ok(None);
        }
        let analyzed = repl::query(db.get::<Analyzed>(PackageId::new(0)), "analyzed")?.analyzed;
        let effects = repl::query(
            db.get::<PackageEffects>(PackageId::new(0)),
            "package effects",
        )?
        .effects;
        // The round's gate already paid the affine walk (the check pass
        // reads it per block), so lowering consumes its rows instead of
        // the backstop re-walking the whole package — the same facts seam
        // the run path drives.
        let linear = repl::query(
            db.get::<PackageLinearity>(PackageId::new(0)),
            "package linearity",
        )?
        .rows();
        let hash = Hash128::compute(text.as_bytes());
        let comptime = match ds_comptime::evaluate(name, hash, &analyzed.asts, &analyzed, &effects)
        {
            Ok(values) => values,
            Err(diags) => {
                Self::report(db, &diags);
                return Ok(None);
            },
        };
        let lowered = match lower_with_comptime(
            name,
            hash,
            &analyzed.asts,
            &analyzed,
            Some(&linear),
            &comptime,
        ) {
            Ok(lowered) => lowered,
            Err(error) => {
                let error =
                    source::lower_error(db.files(), &error, crate::report::ErrorFormat::Human);
                eprintln!("dev: {error:#}");
                return Ok(None);
            },
        };
        // the session's member band, the layout classify bands over: the
        // ambient first (a plain member beside it), then the watched file
        let ambient_files = usize::from(!no_ambient);
        let verdicts =
            crate::verdict::classify(&analyzed, ambient_files, ambient_files + 1, &lowered);
        if let Err(error) = vm.install_dsmod(lowered.into_module()) {
            eprintln!("dev: installing the reload refused: {error:?}");
            return Ok(None);
        }
        Ok(Some(verdicts))
    }

    /// One changed package-root round: the manifest graph re-resolves
    /// and the root recompiles through the same compile `ds run`
    /// drives, the swap installing through the deps-first walk (an
    /// already-installed dep validates at its recorded identity and
    /// skips, so only the root's slot moves). A dep whose recorded
    /// identity moved since the session installed it hot-swaps under
    /// its own name before the walk — a non-`@std` dep's identity is its
    /// transitive bundle identity, so a repin anywhere below moves the
    /// dependent's identity too and the swap rebuilds it against the new
    /// world — the same two-slot swap semantics the root rides, the
    /// re-checks refusing a staged word or a live call site whose named
    /// identity the incoming table moves or drops — so the walk validates
    /// the moved link against the swapped slot; a dep that finished
    /// swapping stays swapped when a later step refuses, exactly the
    /// walk's own partial-install rule.
    /// The compile is cold every round, the package run's own rule.
    /// Answers `Some` with the graph's resolved path dep directories
    /// (empty for a pin-only graph) when the round installs, and `None`
    /// when it refuses — reported, the installed version untouched.
    fn reload_package(
        path: &Path,
        no_ambient: bool,
        vm: &mut Vm,
        registry: Option<&ds_pkg::RegistryClient>,
    ) -> Option<(Vec<PathBuf>, crate::verdict::EntryVerdicts)> {
        let graph = match package::open_with_registry(
            path,
            no_ambient,
            crate::report::ErrorFormat::Human,
            registry,
        ) {
            Ok(Some(graph)) => graph,
            Ok(None) => {
                eprintln!(
                    "dev: the manifest beside {} is gone; still watching",
                    path.display()
                );
                return None;
            },
            Err(error) => {
                eprintln!("dev: {error:#}");
                return None;
            },
        };
        // the reload's graph binds its artifacts into the session's VM
        // ahead of the compile and the walk: the same install the
        // run path performs, so a bound extern dev-sessions like it runs.
        // A load that refused leaves the artifact uninstalled and a
        // binding module answers the standard install refusal per round
        let (modules, _) = graph.bound_modules();
        for (name, module) in modules {
            vm.install_bound(&name, module);
        }
        let members = match package::root_members(path) {
            Ok(members) => members,
            Err(error) => {
                eprintln!("dev: {error:#}");
                return None;
            },
        };
        let compiled = match package::compile_root(path, &members, &graph, false, None, None) {
            Ok(compiled) => compiled,
            Err(error) => {
                eprintln!("dev: {error:#}");
                return None;
            },
        };
        // A dep whose resolved identity moved since the session installed
        // it (a manifest edit pinning new content) hot-swaps under its own
        // name before the walk loads the root: the two-slot swap runs the
        // same re-checks the root's own rounds run — a staged word or a
        // live call site whose named identity the incoming table moves or
        // drops refuses, the installed versions keep running — and a
        // frame still on the retiring version keeps it until its next
        // fully-qualified call. A name the registry never held (or holds
        // at this identity already) skips: the walk below installs or
        // validates it as ever, so only a moved identity swaps here.
        for (name, identity) in graph.identities() {
            let moved = match vm.installed_content_hash(name) {
                Some(recorded) => recorded != *identity,
                None => false,
            };
            if !moved {
                continue;
            }
            let module = match graph.serve(name, None) {
                Ok(Some(module)) => module,
                // identities hold resolved names, so a miss here names a
                // graph the walk would refuse anyway
                Ok(None) => {
                    eprintln!("dev: nothing serves the moved dep `{name}`");
                    return None;
                },
                Err(error) => {
                    eprintln!("dev: {error:#}");
                    return None;
                },
            };
            if let Err(error) = vm.install_dsmod(module) {
                eprintln!("dev: swapping the moved dep `{name}` refused: {error:?}");
                return None;
            }
        }
        let verdicts = compiled.verdicts;
        // a member that fails to compile refuses through the walk's
        // provider miss, so its failure rides the stash out of the
        // provider closure
        let failed = RefCell::new(None);
        let walk = vm.load(compiled.lowered.into_module(), |dep, _| {
            match graph.serve(dep, None) {
                Ok(module) => module,
                Err(error) => {
                    *failed.borrow_mut() = Some(error);
                    None
                },
            }
        });
        if let Some(error) = failed.into_inner() {
            eprintln!("dev: {error:#}");
            return None;
        }
        if let Err(error) = walk {
            eprintln!("dev: installing the reload refused: {error:?}");
            return None;
        }
        Some((graph.path_dirs().to_vec(), verdicts))
    }

    /// The memoized query pass over the watched file (the same surface
    /// `ds check` drives), reporting only what addresses it: parse,
    /// resolve, the per-block typed and linearity stories, the
    /// platform check, and the pooled-body refusal.
    fn check(db: &mut Db, file: FileId) -> Result<Vec<Diagnostic>> {
        let mut reports = Vec::new();
        let parse = repl::query(db.get::<ParseFile>(file), "parse")?;
        reports.extend(parse.diagnostics.iter().cloned());
        if let Some(ast) = &parse.ast {
            reports.extend(ds_stdlib::std_module_refusals(std::slice::from_ref(ast)));
        }
        let resolved = repl::query(db.get::<Resolve>(PackageId::new(0)), "resolve")?;
        reports.extend(
            resolved
                .diags
                .iter()
                .filter(|diag| repl::touches(diag, file))
                .cloned(),
        );
        let index = repl::query(db.get::<BlockIndex>(file), "block index")?;
        for block in index.blocks.iter() {
            let Ok(def) = DefId::from_block(block.id) else {
                reports.push(repl::block_key_overflow(block));
                continue;
            };
            let typed = repl::query(db.get::<TypeOf>(def), "type_of")?;
            reports.extend(
                typed
                    .diags
                    .iter()
                    .filter(|diag| repl::touches(diag, file))
                    .cloned(),
            );
            let linear = repl::query(db.get::<LinearityCheck>(def), "linearity_check")?;
            reports.extend(
                linear
                    .diags
                    .iter()
                    .filter(|diag| repl::touches(diag, file))
                    .cloned(),
            );
        }
        let platform = repl::query(db.get::<PlatformCheck>(PackageId::new(0)), "platform_check")?;
        reports.extend(
            platform
                .diags
                .iter()
                .filter(|diag| repl::touches(diag, file))
                .cloned(),
        );
        let analyzed = repl::query(db.get::<Analyzed>(PackageId::new(0)), "analyzed")?;
        reports.extend(
            ds_check::check_pooled_bodies(&analyzed.analyzed, db.declared_rows())
                .into_iter()
                .filter(|diag| repl::touches(diag, file)),
        );
        reports.extend(
            ds_check::check_cancel_placement(&analyzed.analyzed)
                .into_iter()
                .filter(|diag| repl::touches(diag, file)),
        );
        reports.sort_by_key(repl::focus);
        Ok(reports)
    }

    fn report(db: &Db, reports: &[Diagnostic]) {
        for diag in reports {
            eprintln!("{}", render::human(diag, db.files()));
        }
    }

    /// Spawns the entry fiber: resolves through the current slot, so a
    /// restart runs the version this reload installed. The entry binds no
    /// parameters — the program reads `args()` off the process surface.
    fn spawn_entry(&mut self) -> Option<FiberId> {
        match self.vm.spawn_fiber(&self.name, &self.entry, &[]) {
            Ok(fiber) => Some(fiber),
            Err(trap) => {
                eprintln!("dev: {}", run::trap_error(&self.vm, &trap));
                self.failed = true;
                None
            },
        }
    }

    /// Drives the fiber to its next host-observable suspension: under
    /// `--hot` the drive arms the VM's suspension request first, so a
    /// loop-driving entry parks at its next taken backward branch and
    /// the host-resumed continuation behaves exactly as a plain run's
    /// would; without it no request stands and the drive runs the entry
    /// to completion as a plain run's does. A completed
    /// entry reports its answer; a trapped drive reports and then releases
    /// the fiber — the report's backtrace reads the kept frames first,
    /// and the release fires their deinit hooks once, drains the claims,
    /// and returns the pool slot, so nothing of the dead drive pins its
    /// version's row past the two-slot bound. A world park registers its
    /// wait and — when it does not resolve inside `budget` — hands the
    /// window back, the next round pumping the wait.
    fn drive(&mut self, fiber: FiberId, budget: Option<Duration>) {
        if self.hot {
            self.vm.request_suspend(fiber);
        }
        let driven = self
            .vm
            .resume_fiber_io(fiber, Value::Tag(PLATFORM_NONE), budget);
        self.finish(fiber, driven);
    }

    /// One window's pump of the world-parked entry: the wait stands — no
    /// entry switch, a WorldParked fiber is the scheduler's alone — and
    /// the armed suspension request keeps the cadence (the entry's
    /// post-wake continuation parks at its next backward branch), while
    /// `budget` bounds the reactor wait, so the watch keeps its cadence
    /// beside the parked op and the peer's late arrival wakes the entry
    /// exactly under `ds run`'s executor. The state is only reachable
    /// between hot windows — the single-shot drive's blocking wait
    /// resolves its parks inline — so the arming below is `--hot`'s
    /// alone.
    fn pump(&mut self, fiber: FiberId, budget: Option<Duration>) {
        if self.hot {
            self.vm.request_suspend(fiber);
        }
        let pumped = self.vm.pump_io(fiber, budget);
        self.finish(fiber, pumped);
    }

    /// One drive or pump's outcome: a completed entry reports its answer;
    /// a trapped drive reports and then releases the fiber — the report's
    /// backtrace reads the kept frames first, and the release fires their
    /// deinit hooks once, drains the claims, and returns the pool slot,
    /// so nothing of the dead drive pins its version's row past the
    /// two-slot bound; a world park hands the window back, the next
    /// round pumping the wait.
    fn finish(&mut self, fiber: FiberId, driven: Result<IoDrive, Trap>) {
        match driven {
            Ok(IoDrive::Answer(answer)) => {
                if self.vm.fiber_state(fiber) == Some(FiberState::Dead) {
                    self.report_answer(&answer);
                }
            },
            Ok(IoDrive::Parked) => {},
            Err(Trap::Shutdown) => {
                // the host's shutdown door cut the drive: no report
                // stands — the loop answers the door's own exit code —
                // and the interrupted root releases (the sentinel's cut
                // already fired the deinit hooks, so the release is the
                // run face's idempotent no-op)
                if self.vm.release_interrupted(fiber) {
                    self.fiber = None;
                }
            },
            Err(trap) => {
                eprintln!("dev: {}", run::trap_error(&self.vm, &trap));
                self.failed = true;
                // the trapped entry releases here: the release refuses a
                // fiber still resumable (a child trapped while this entry
                // parked — the next poll keeps driving it), so only the
                // entry the drive ended on trapped goes
                if self.vm.release_interrupted(fiber) {
                    self.fiber = None;
                }
            },
        }
    }

    /// Reports a completed entry's answer on stdout: the failure tags
    /// and the checked read's `none` member ride the span's head word,
    /// the rest prints per word, the entry's answer echo included (the
    /// watch loop is an interactive face like the REPL); an unhandled
    /// world failure is a dev note on stderr (the loop keeps watching).
    fn report_answer(&mut self, answer: &FrameAnswer) {
        match answer.as_slice() {
            [Value::Tag(tag), ..] if is_io_class(*tag) => {
                eprintln!("dev: the entry halted on an unhandled io failure");
                run::print_error_trace(&self.vm);
                self.failed = true;
            },
            [Value::Tag(tag), ..] if is_net_class(*tag) => {
                eprintln!("dev: the entry halted on an unhandled net failure");
                run::print_error_trace(&self.vm);
                self.failed = true;
            },
            [Value::Tag(tag), ..] if *tag == PLATFORM_PARSE_ERR => {
                eprintln!("dev: the entry halted on an unhandled parse failure");
                run::print_error_trace(&self.vm);
                self.failed = true;
            },
            [Value::Tag(tag), ..] if *tag == PLATFORM_UTF8_ERR => {
                eprintln!("dev: the entry halted on an unhandled utf8 failure");
                run::print_error_trace(&self.vm);
                self.failed = true;
            },
            [Value::Tag(tag), ..] if *tag == PLATFORM_NONE => println!("none"),
            words => {
                // the declared unit answer rides the inert zero word: the
                // echo spells the unit, never the zero an int answer prints
                if matches!(
                    self.verdicts.get(&self.entry),
                    Some(crate::verdict::EntryVerdict::Unit)
                ) {
                    println!("()");
                } else {
                    for value in words {
                        run::print_value(&self.vm, &self.name, value);
                    }
                }
            },
        }
    }

    /// The signal over the session's whole watch set: the script file's
    /// parent directory (the file's name the filter) for a script
    /// target, the package tree plus every resolved path dep directory
    /// for a package root — one watch set, the tree growth discipline
    /// inside each root.
    fn signal(&self) -> FsWatch {
        let Some(manifest) = &self.manifest else {
            return FsWatch::script(&self.path);
        };
        let mut roots = vec![watch_root(manifest)];
        roots.extend(self.path_dirs.iter().cloned());
        FsWatch::trees(&roots)
    }

    /// One poll's read of the watched set: the same composed read the
    /// first read takes, the resolved path dep directories included. An
    /// editor's atomic replace can leave a transient miss, so a read
    /// failure reports and answers `None` — the previous version keeps
    /// running and the next poll retries. The note prints once per
    /// distinct miss: a watched directory that leaves the filesystem
    /// reads every window, and a note per window would bury the
    /// session's own output at the poll rate.
    fn poll_watched(&mut self) -> Option<String> {
        match collect_watched(&self.path, self.manifest.as_deref(), &self.path_dirs) {
            Ok(parts) => {
                self.miss = None;
                Some(parts)
            },
            Err(miss) => {
                let note = format!("{} ({})", miss.path().display(), miss.reason());
                if self.miss.as_deref() != Some(&note) {
                    eprintln!("dev: reading {note}; still watching");
                    self.miss = Some(note);
                }
                None
            },
        }
    }

    /// Reconciles the watch gate over the current watched set: one fresh
    /// read whose difference from the loaded bytes rides the pending slot
    /// into the next window's ordinary reload. Three call sites: a changed
    /// watch (its read raced the writer) and each watch's creation (the
    /// session's birth and the dir-epoch rebuild — an edit landing inside
    /// a signal-creation gap spends its event on the retiring watch,
    /// dropped unread at the swap, before any replacement watch exists).
    /// A blindly re-set baseline could swallow an edit
    /// that arrived after the gate's last load, and a reload run directly
    /// here would drive a parked frame a tick the merge window owes the
    /// edit — the pending slot spends neither, while a genuinely broken
    /// file reconciles equal and reports once. A failed read keeps the
    /// old gate: the next window retries.
    fn reconcile(&mut self) {
        if let Some(fresh) = self.poll_watched()
            && self.loaded.as_deref() != Some(&fresh)
        {
            self.pending = Some(fresh);
        }
    }
}

/// One watched read's refusal: the watched path it happened at (a
/// member walk names its root, a dep manifest its directory) beside the
/// raw error — the first read frames it as a context chain, a poll as
/// the still-watching note.
enum WatchedMiss {
    /// A member walk refused over its root.
    Walk { root: PathBuf, error: anyhow::Error },
    /// One watched file's read refused, the path the report names.
    Read { path: PathBuf, error: anyhow::Error },
}

impl WatchedMiss {
    /// A single watched read's refusal.
    fn read(path: &Path, error: std::io::Error) -> Self {
        Self::Read {
            path: path.to_path_buf(),
            error: anyhow::Error::new(error),
        }
    }

    /// A member walk's refusal over its root.
    fn walk(root: &Path, error: anyhow::Error) -> Self {
        Self::Walk {
            root: root.to_path_buf(),
            error,
        }
    }

    /// The path the refusal's report names: the walked root for a
    /// member walk, the read file for a read.
    fn path(&self) -> &Path {
        match self {
            Self::Walk { root, .. } => root,
            Self::Read { path, .. } => path,
        }
    }

    /// The raw refusal's own text (a read's OS message, a walk's own
    /// report), the text both framings carry.
    fn reason(&self) -> String {
        match self {
            Self::Walk { error, .. } | Self::Read { error, .. } => format!("{error}"),
        }
    }
}

/// The watched set's composed read, the one traversal both the first
/// read and every poll ride: the script target's set is the file alone;
/// a package root's is the tree's members then the manifest, then per
/// resolved path dep directory its members then its manifest — the
/// composed order the gate string fixes, so an edit anywhere in the set
/// is one change. A refusal names the watched path it happened at and
/// carries the raw error; the callers frame it their own way.
fn collect_watched(
    path: &Path,
    manifest: Option<&Path>,
    dirs: &[PathBuf],
) -> Result<String, WatchedMiss> {
    let Some(manifest) = manifest else {
        return std::fs::read_to_string(path).map_err(|error| WatchedMiss::read(path, error));
    };
    let root = watch_root(manifest);
    let mut parts = Vec::new();
    for member in package::walk_sources(&root).map_err(|error| WatchedMiss::walk(&root, error))? {
        parts.push(
            std::fs::read_to_string(&member).map_err(|error| WatchedMiss::read(&member, error))?,
        );
    }
    parts.push(
        std::fs::read_to_string(manifest).map_err(|error| WatchedMiss::read(manifest, error))?,
    );
    for dir in dirs {
        for member in package::walk_sources(dir).map_err(|error| WatchedMiss::walk(dir, error))? {
            parts.push(
                std::fs::read_to_string(&member)
                    .map_err(|error| WatchedMiss::read(&member, error))?,
            );
        }
        // the dep directory's own manifest rides its members; its refusal
        // names the directory, the root every note of this walk names
        parts.push(
            std::fs::read_to_string(dir.join(package::MANIFEST_FILE))
                .map_err(|error| WatchedMiss::read(dir, error))?,
        );
    }
    Ok(parts.join("\0"))
}

/// The watched bytes' first read: the target alone for a script, every
/// member below the root plus the manifest for a package root — the
/// poll gate compares the composed string, so any member edit or a
/// manifest edit is one change. A refusal is a context chain over the
/// one read that failed (a member walk keeps its own report).
fn read_watched(path: &Path, manifest: Option<&Path>) -> Result<String> {
    collect_watched(path, manifest, &[]).map_err(|miss| match miss {
        WatchedMiss::Walk { error, .. } => error,
        WatchedMiss::Read { path, error } => error.context(format!("reading {}", path.display())),
    })
}

/// The package root a manifest sits in: the manifest's own directory
/// (`.` when it sits in the working directory), the tree the member
/// watch walks.
fn watch_root(manifest: &Path) -> PathBuf {
    manifest
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Runs the dev loop: the first round compiles and drives, then `--hot`
/// polls the watched bytes and reloads every changed round; without it
/// the one round answers the exit code. A `ds.pkg` beside the target
/// turns the loop over the package root it names.
pub fn dev(args: &DevArgs) -> Result<ExitCode> {
    let path = &args.file;
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("ds") => {},
        _ => {
            return Err(anyhow!(
                "`ds dev` drives .ds sources; `{}` is not one",
                path.display()
            ));
        },
    }
    // The host's shutdown door: installed before the session stands
    // and armed on its VM once it does — a signal cut ends the loop
    // with the die split's exit code and the session's drop running the
    // process surface's kill-and-reap, the run face's teardown contract
    // carried over the dev-served program's own children
    let signals = ShutdownWatch::install()?;
    let manifest = package::manifest_beside(path);
    let name = source::script_module_name(path)?;
    let initial = read_watched(path, manifest.as_deref())?;
    let poll = Duration::from_millis(args.poll_ms);
    // The hot loop's rounds bound a world-parked drive's reactor wait at
    // the window cadence: the watch keeps its ticks beside a parked net
    // op, the next window pumping the wait. The single-shot round keeps
    // the blocking wait a plain run's drive holds — and arms no
    // suspension request, so its one drive answers only at completion.
    let budget = args.hot.then_some(poll);
    let mut session = DevSession::new(args, manifest, &name, &initial);
    signals.arm(&mut session.vm)?;
    session.round(Some(&initial), budget)?;
    // the door cut the first round (the single-shot drive's own shape):
    // the host's exit code overrides the round's outcome, the run
    // face's override order
    if let Some(code) = signals.exit_code() {
        return Ok(code);
    }
    if !args.hot {
        let code =
            if session.clean && !session.failed { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        return Ok(code);
    }
    // the signal over the whole watch set — the package tree plus every
    // resolved path dep directory (the first resolution grew the set), or
    // the script file alone — then one reconcile read: the read lands
    // after the watch exists, and a difference from the loaded bytes
    // rides the pending slot into the next window's ordinary round (an
    // edit landing inside the gap would else hide inside a blindly
    // re-baselined gate, its event already spent and its bytes never
    // compiled), an agreement costing nothing beside the reload's own
    let mut signal = session.signal();
    session.reconcile();
    loop {
        // the signal gates only the read: the tick keeps driving the
        // parked entry whether or not anything changed, and a pending
        // reconcile change loads through the same round cadence
        let watched = if let Some(pending) = session.pending.take() {
            Some(pending)
        } else if signal.wait(poll) {
            session.poll_watched()
        } else {
            None
        };
        let epoch = session.dir_epoch;
        session.round(watched.as_deref(), budget)?;
        // a round that moved the path dep set (a manifest edit declaring
        // or undeclaring a path dep) rebuilds the signal over the new
        // roots, and one reconcile read lands after it: the fresh watch
        // queues nothing for bytes that moved before it existed, so
        // without this read the rebuild would rely on some other round's
        // read having already seen them — keeping the rebuild
        // self-sufficient, the session's birth rule
        if session.dir_epoch != epoch {
            signal = session.signal();
            session.reconcile();
        }
        // the door: a signal standing answers its exit code — the unix
        // die split's 128+signum, the console-event row on windows —
        // and the session drops at the return, the VM's sink killing
        // and reaping the served program's still-running children
        if let Some(code) = signals.exit_code() {
            return Ok(code);
        }
    }
}
