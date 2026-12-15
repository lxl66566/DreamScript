//! The `ds test` subcommand: one package root's `tests/` tree, each .ds
//! file below it an independent script entry composed with the package's
//! own members (the member walk never lists `tests/`), run in ascending
//! name order through one fresh `ds test --run-one` child per test. A
//! test's name is its `/`-separated path relative to `tests/`, so a
//! nested entry is named under the directories holding it. A test
//! passes when its run exits 0 — a trap report, a refused compile, a
//! deliberate nonzero `exit(code)`, or a run wedged past the per-test
//! budget fails it with its output shown under a fence — the trailing
//! summary line closes the run, and the exit is 0 when all passed and 1
//! otherwise. `--filter <substring>` keeps the discovered names holding
//! the substring; a filter selecting none of them refuses, since the
//! empty selection would read as a green run or an empty listing. A root
//! without `tests/` answers a bare `no tests`, exit 0; a `tests` path of
//! any other shape (a file, a link resolving nowhere) refuses instead,
//! since the same clean line would hide the tree mistake. The root argument is required — a verb
//! that names no target has nothing to test, and it refuses with the usage diagnostic rather
//! than answering over an implicit cwd (the convention every
//! target-taking subcommand serves; `ds check`'s files and `ds info`'s
//! target the same). The hidden `--run-one` re-entry runs the script path
//! it is given and never re-checks `tests/` membership, so the runner's
//! children alone drive it and a path outside `tests/` runs there too.
//! Each re-entry consults the script-mode caches
//! under the same keys a `ds run` of the same graph composes — the
//! root artifact keyed on the composed member identity beside the
//! graph's dep identities and artifact pins, the walk's dep-member
//! artifacts keyed on each member's link name and content — so a warm
//! package's tests compose from disk and only the changed inputs
//! recompile. `--no-cache` turns both tiers off. The conformance
//! gate's per-file `// items:` stage grammar stays the richer opt-in
//! format for checked expectations; this surface keeps the exit-code
//! contract only.

use std::{
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use clap::Args;

use crate::{
    package, run,
    run_cache::{AmbientMode, CacheKeys, RunCache},
    scheduler::SchedulerArgs,
    shutdown::ShutdownWatch,
};

/// The per-test budget, the house nextest slow bound: one wedged test
/// dies named instead of hanging the whole run behind it.
const TEST_BUDGET: Duration = Duration::from_secs(60);

/// The budget's env override, in whole seconds, the test-pin seam: a
/// harness turns the budget down so a wedged-test pin stays fast.
/// Unreadable or nonpositive spellings fall back to the default.
const TEST_BUDGET_ENV: &str = "DS_TEST_TIMEOUT_SECS";

/// The poll tick while a re-entry child runs.
const TEST_POLL: Duration = Duration::from_millis(50);

/// The runner's per-test budget: the env override when it names a
/// positive whole number of seconds, the house slow bound otherwise.
fn test_budget() -> Duration {
    std::env::var(TEST_BUDGET_ENV)
        .ok()
        .and_then(|spelling| spelling.parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .map_or(TEST_BUDGET, Duration::from_secs)
}

/// The `ds test` surface: one package root directory, discovery and
/// listing flags, the cache bypass, the shared scheduler asks (the
/// per-test re-entry's install), and the runner's own one-test
/// re-entry.
#[derive(Debug, Args)]
pub struct TestArgs {
    /// Package root directory holding the `tests/` scripts (required:
    /// the verb tests the root it is given, never an implicit cwd)
    root: PathBuf,
    /// Print the discovered tests, run nothing
    #[arg(long)]
    list: bool,
    /// Run only the discovered tests whose name (the path below `tests/`)
    /// holds this substring; a filter matching none of them refuses
    #[arg(long, value_name = "SUBSTRING")]
    filter: Option<String>,
    /// Run the tests without consulting the script-mode caches (the
    /// dsmod artifact and the dep members)
    #[arg(long)]
    no_cache: bool,
    /// Run exactly this one test file against the root's package (the
    /// runner spawns one per discovered test; not a hand surface, and the
    /// path is not re-checked against `tests/`)
    #[arg(long, hide = true)]
    run_one: Option<PathBuf>,
    #[command(flatten)]
    scheduler: SchedulerArgs,
    /// The target triple whose artifact rows the tests select,
    /// overriding the host triple (the `DS_TARGET` spelling)
    #[arg(long, value_name = "TRIPLE")]
    target: Option<String>,
}

/// One discovered test: the source file and its name, the `/`-separated
/// path relative to the root's `tests/` directory (the name `--filter`
/// matches and every printed line carries).
struct TestCase {
    path: PathBuf,
    name: String,
}

/// One failed test's captured record: the streams shown under the
/// fence, and whether the budget killed the run.
struct Failure {
    name: String,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    timed_out: bool,
}

/// Runs the root's tests.
///
/// # Errors
///
/// A root that is not a directory, an unreadable or unrepresentable
/// `tests/` tree, a filter selecting no discovered test, a failed spawn,
/// and the re-entry's compile and run refusals.
pub fn test(args: &TestArgs) -> Result<ExitCode> {
    package::apply_target_override(args.target.as_deref());
    if let Some(one) = &args.run_one {
        return run_one(&args.root, one, args.no_cache, &args.scheduler);
    }
    if !args.root.is_dir() {
        bail!(
            "`{}` is not a directory; ds test runs a package root's tests/ scripts",
            args.root.display()
        );
    }
    let tests = select(discover(&args.root)?, args.filter.as_deref())?;
    if args.list {
        for test in &tests {
            println!("{}", test.name);
        }
        return Ok(ExitCode::SUCCESS);
    }
    if tests.is_empty() {
        println!("no tests");
        return Ok(ExitCode::SUCCESS);
    }
    let exe = std::env::current_exe().context("resolving the ds binary")?;
    let root = args
        .root
        .canonicalize()
        .with_context(|| format!("resolving {}", args.root.display()))?;
    // the runner's own shutdown door: no VM stands to arm a drive, but
    // the door's event still answers the poll loop — the running
    // re-entry's group dies with it and the host's exit code rides out
    let signals = ShutdownWatch::install()?;
    let budget = test_budget();
    let mut failed = 0usize;
    let mut failures: Vec<Failure> = Vec::new();
    // the door cut the run mid-test: the host's own exit code, read off
    // the door once at the cut
    let mut door: Option<ExitCode> = None;
    for test in &tests {
        let name = &test.name;
        let file = test
            .path
            .canonicalize()
            .with_context(|| format!("resolving {}", test.path.display()))?;
        let started = Instant::now();
        let mut command = Command::new(&exe);
        command
            .arg("test")
            .arg(&root)
            .arg("--run-one")
            .arg(&file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if args.no_cache {
            command.arg("--no-cache");
        }
        if args.scheduler.threadpool_bridge {
            command.arg("--threadpool-bridge");
        }
        if args.scheduler.multithread_executor {
            command.arg("--multithread-executor");
        }
        if args.scheduler.par {
            command.arg("--par");
        }
        if args.scheduler.tier2 {
            command.arg("--tier2");
        }
        let (out, timed_out, cut) = run_under_budget(&mut command, budget, &signals)
            .with_context(|| format!("running {name}"))?;
        let elapsed = started.elapsed();
        let passed = !timed_out && out.status.success();
        if !passed {
            failed += 1;
            failures.push(Failure {
                name: name.clone(),
                stdout: out.stdout,
                stderr: out.stderr,
                timed_out,
            });
        }
        let (verdict, timing) = if cut.is_some() {
            ("FAILED", "interrupted".to_owned())
        } else if timed_out {
            ("FAILED", format!("timed out after {}s", budget.as_secs()))
        } else if out.status.success() {
            ("ok", format!("{:.3}s", elapsed.as_secs_f64()))
        } else {
            ("FAILED", format!("{:.3}s", elapsed.as_secs_f64()))
        };
        println!("test {name} ... {verdict} ({timing})");
        // the door: the run stops answering tests here, the cut test's
        // captured output still showing under its fence, the host's own
        // exit code the run's whole answer
        if let Some(code) = cut {
            door = Some(code);
            break;
        }
    }
    for failure in &failures {
        println!("---- {} ----", failure.name);
        if failure.timed_out {
            println!(
                "the run exceeded the {}s per-test budget and was killed",
                budget.as_secs()
            );
        }
        print_captured(&failure.stdout);
        print_captured(&failure.stderr);
    }
    // the door cut: no summary stands in for the tests never run
    if let Some(code) = door {
        return Ok(code);
    }
    let passed = tests.len() - failed;
    println!(
        "test result: {}. {passed} passed; {failed} failed; {} total",
        if failed == 0 { "ok" } else { "failed" },
        tests.len()
    );
    if failed == 0 { Ok(ExitCode::SUCCESS) } else { Ok(ExitCode::FAILURE) }
}

/// One re-entry run under a wall-clock budget: the child's pipes drain
/// on their own threads, so a chatty child never wedges on a full pipe
/// the way a plain poll loop would; the child that exits inside the
/// budget answers with its collected output, and the child that
/// doesn't is killed — group-and-tree, per host — with `timed out` set
/// (one wedged test dies named instead of hanging the whole run behind
/// it, and the process-surface children it spawned die with it: SIGKILL
/// runs no VM drop the sink's kill-and-reap could answer). The door
/// check rides the same loop: a signal standing kills the group the
/// same way, and the read-off code rides out as the run's answer.
fn run_under_budget(
    command: &mut Command,
    budget: Duration,
    signals: &ShutdownWatch,
) -> Result<(Output, bool, Option<ExitCode>)> {
    let mut child = spawn_reentry(command).context("spawning the runner")?;
    let stdout = child
        .stdout
        .take()
        .context("the runner's stdout is piped")?;
    let stderr = child
        .stderr
        .take()
        .context("the runner's stderr is piped")?;
    // the drain threads answer the collected streams; neither can fail
    let stdout = thread::spawn(move || drain(stdout));
    let stderr = thread::spawn(move || drain(stderr));
    let started = Instant::now();
    let mut timed_out = false;
    let mut cut = None;
    loop {
        match child.try_wait().context("waiting on the runner")? {
            Some(_) => break,
            None if started.elapsed() >= budget => {
                timed_out = true;
                kill_reentry(&mut child);
                break;
            },
            None => {
                // the door: the host's own event cuts the run, the
                // running re-entry's group dying with it — the read
                // consumes the event, so the code rides out of here
                if let Some(code) = signals.exit_code() {
                    cut = Some(code);
                    kill_reentry(&mut child);
                    break;
                }
                thread::sleep(TEST_POLL);
            },
        }
    }
    let mut output = child
        .wait_with_output()
        .context("collecting the runner's output")?;
    output.stdout = stdout.join().unwrap_or_default();
    output.stderr = stderr.join().unwrap_or_default();
    Ok((output, timed_out, cut))
}

/// Spawns the re-entry, per host: the unixes seat it in its own process
/// group — the group the budget's and the door's kills then name —
/// while the other hosts spawn as ever, the windows kill carrying the
/// tree by its own spelling.
#[cfg(unix)]
fn spawn_reentry(command: &mut Command) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt as _;
    command.process_group(0).spawn()
}

#[cfg(not(unix))]
fn spawn_reentry(command: &mut Command) -> std::io::Result<Child> {
    command.spawn()
}

/// The re-entry's kill, per host. Unix: SIGKILL the re-entry's process
/// group — the children it spawned through the process surface stand in
/// the same group, so the kill reaps the tree (a double-fork or setsid
/// grandchild escapes the group, the residual every host shares) — and
/// the direct kill stands behind the group one. Windows: taskkill's
/// tree walk is the tree spelling, TerminateProcess the fallback when
/// taskkill refuses or is absent — the re-entry alone then, the
/// documented residual.
#[cfg(unix)]
fn kill_reentry(child: &mut Child) {
    unsafe extern "C" {
        fn killpg(pgrp: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // process_group(0) birthed the re-entry as its own group's leader,
    // so its pid IS the group id; the try_wait poll just saw it running
    let pgid = i32::try_from(child.id()).unwrap_or(-1);
    if pgid > 0 {
        // SAFETY: the group id is the spawned child's own
        unsafe { killpg(pgid, SIGKILL) };
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(windows)]
fn kill_reentry(child: &mut Child) {
    let pid = child.id().to_string();
    let tree = Command::new("taskkill")
        .args(["/PID", &pid, "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .output();
    if !tree.is_ok_and(|out| out.status.success()) {
        // taskkill absent or refusing: the re-entry alone, the
        // documented residual
        let _ = child.kill();
    }
    let _ = child.wait();
}

#[cfg(not(any(unix, windows)))]
fn kill_reentry(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// One piped stream drained to its end, partial output kept: the bytes
/// a killed child flushed still show under the failure's fence.
fn drain<R: Read>(mut pipe: R) -> Vec<u8> {
    let mut buffered = Vec::new();
    let _ = pipe.read_to_end(&mut buffered);
    buffered
}

/// One test's run: the root's package graph (a manifest root resolves
/// exactly like `ds run` beside it, a manifest-free root the implicit
/// `@std` graph), the composed members, the script-mode caches over the
/// keys a package run of the graph composes — the root artifact keyed
/// on the test compile's own ambient shape (a script session composes
/// the merged reading), the dep and shared folds keyed on the package
/// composition every linked member's compile takes, so a warm package
/// run's dep artifacts serve the tests and a test's fill serves the
/// runs — then the cached artifact or the fresh compile through the
/// deps-first walk. All output prints live; the exit code is the
/// test's whole verdict. The file is the script the run compiles as
/// given: `tests/` membership is the runner's discovery, never
/// re-validated here.
///
/// # Errors
///
/// An unreadable root, test file, or member, and every compile and run
/// refusal the composed run reports.
fn run_one(
    root: &Path,
    file: &Path,
    no_cache: bool,
    scheduler: &SchedulerArgs,
) -> Result<ExitCode> {
    let graph = match package::open_root(root, false, crate::report::ErrorFormat::Human)? {
        Some(graph) => graph,
        None => package::implicit_std_graph(crate::report::ErrorFormat::Human),
    };
    let pins = graph.artifact_pins();
    let cache = RunCache::discover_linked(!no_cache, &CacheKeys {
        identities: graph.identities(),
        artifacts: &pins,
        ambient: AmbientMode::Session,
    });
    let members = package::test_members(root, file)?;
    if let Some((module, verdicts)) = cache.lookup_root(file, &members) {
        return run::run_test_entry(module, verdicts, &graph, &cache, scheduler);
    }
    let compiled = package::compile_test(file, &members, &graph)?;
    let sidecar = crate::verdict::encode(&compiled.verdicts);
    cache.store(file, compiled.lowered.module(), &sidecar);
    let verdicts = compiled.verdicts;
    run::run_test_entry(
        compiled.lowered.into_module(),
        verdicts,
        &graph,
        &cache,
        scheduler,
    )
}

/// The root's test cases, ascending name order — the run's deterministic
/// order. The walk is the package member walk's policy applied to the
/// `tests/` tree: real subdirectories recurse, a directory link never
/// expands, and a `.ds` link joins only when it resolves to a file inside
/// the tree. Every walked entry that could never be a test refuses
/// instead of being skipped silently: a non-`.ds` entry (a compiled
/// `.dsmod` or any data file is not a source entry) and a directory
/// holding nothing. A root with no `tests` entry answers the empty
/// selection (`no tests`); a `tests` path of any other shape refuses,
/// since the bare clean line would hide the tree mistake.
///
/// # Errors
///
/// Every refusal [`walk_tests`] reports.
fn discover(root: &Path) -> Result<Vec<TestCase>> {
    let dir = root.join("tests");
    match fs::symlink_metadata(&dir) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("reading {}", dir.display())),
        Ok(_) => {},
    }
    if !dir.is_dir() {
        bail!(
            "`{}` is not a directory; ds test runs the .ds entries below a package root's `tests/`",
            dir.display()
        );
    }
    let inside = dir
        .canonicalize()
        .with_context(|| format!("resolving {}", dir.display()))?;
    let mut paths = Vec::new();
    walk_tests(&dir, &inside, &mut paths)?;
    let mut tests: Vec<TestCase> = paths
        .into_iter()
        .map(|path| {
            let name = package::relative_path(&dir, &path);
            TestCase { path, name }
        })
        .collect();
    tests.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(tests)
}

/// The root's test entry paths in the run's name order — the discovery's
/// files, the format verb's root target walking the same set.
///
/// # Errors
///
/// Every refusal [`discover`] reports.
pub(crate) fn test_paths(root: &Path) -> Result<Vec<PathBuf>> {
    Ok(discover(root)?.into_iter().map(|test| test.path).collect())
}

/// Collects the `.ds` entries below one `tests/` directory, the walk
/// policy above: a real subdirectory recurses, and a link never expands
/// (a `.ds` link joins only when it resolves to a file inside the tree,
/// and any other link is a non-source entry). A dot-prefixed name is the
/// author's tooling debris at every depth, so it is no entry at all. A
/// directory holding no entry refuses — an author's misplaced tree is
/// never a silent skip.
fn walk_tests(dir: &Path, inside: &Path, paths: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("reading {}", dir.display()))?;
    if entries.is_empty() {
        bail!(
            "`{}` holds no test; an empty directory below `tests/` can never run",
            dir.display()
        );
    }
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        // A dot-prefixed name is the author's tooling debris (a browser's
        // `.DS_Store`, an editor swap), not a test tree mistake: the
        // package member walk skips it at every depth, so this walk
        // admits the same entries.
        if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'))
        {
            continue;
        }
        let file_type = entry
            .file_type()
            .with_context(|| format!("reading {}", path.display()))?;
        if file_type.is_dir() {
            walk_tests(&path, inside, paths)?;
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("ds") {
            // A directory link never expands, and its refusal names the
            // directory it resolves to instead of the source shape.
            if fs::metadata(&path).is_ok_and(|meta| meta.is_dir()) {
                bail!(
                    "`{}` is a directory, not a test script; a `tests/` directory link never \
                     expands, so it can never run",
                    path.display()
                );
            }
            bail!(
                "`{}` is not a `.ds` script; a `tests/` entry runs only as DreamScript source (a \
                 `.dsmod` is a compiled artifact, never a test)",
                path.display()
            );
        }
        if file_type.is_symlink()
            && !path
                .canonicalize()
                .is_ok_and(|target| target.is_file() && target.strip_prefix(inside).is_ok())
        {
            bail!(
                "`{}` is a `.ds` link resolving outside `tests/`; the test walk admits only a \
                 link to a source file inside it",
                path.display()
            );
        }
        paths.push(path);
    }
    Ok(())
}

/// The run's selection: the discovered cases whose name holds the filter
/// substring, every case when no filter stands. A filter selecting none
/// of a non-empty discovery refuses, since an empty selection would read
/// as a green run or an empty listing; a root with no `tests/` entry
/// keeps its bare `no tests` answer whatever the filter spells.
fn select(tests: Vec<TestCase>, filter: Option<&str>) -> Result<Vec<TestCase>> {
    let Some(filter) = filter else {
        return Ok(tests);
    };
    let discovered = tests.len();
    let selected: Vec<TestCase> = tests
        .into_iter()
        .filter(|test| test.name.contains(filter))
        .collect();
    if selected.is_empty() && discovered > 0 {
        bail!("`--filter {filter}` matches none of the {discovered} discovered test(s)");
    }
    Ok(selected)
}

/// One captured stream under a failure's fence, verbatim, the missing
/// trailing newline restored.
fn print_captured(bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let text = String::from_utf8_lossy(bytes);
    if text.ends_with('\n') {
        print!("{text}");
    } else {
        println!("{text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A child that outlives any test budget, per host: `sleep` on the
    /// unixes, a `ping` delay on windows (no cmd builtin is spawnable
    /// directly).
    #[cfg(unix)]
    fn slow_command() -> Command {
        let mut command = Command::new("sleep");
        command.arg("30");
        command
    }

    #[cfg(windows)]
    fn slow_command() -> Command {
        let mut command = Command::new("ping");
        command.args(["-n", "30", "127.0.0.1"]);
        command
    }

    /// A child that answers at once, per host.
    #[cfg(unix)]
    fn fast_command() -> Command {
        let mut command = Command::new("echo");
        command.arg("done");
        command
    }

    #[cfg(windows)]
    fn fast_command() -> Command {
        let mut command = Command::new("ping");
        command.args(["-n", "1", "127.0.0.1"]);
        command
    }

    /// The door the direct run_under_budget calls read: no test here
    /// sends a signal, the watch answering None at every poll.
    fn watch() -> ShutdownWatch {
        ShutdownWatch::install().expect("the shutdown watch installs")
    }

    #[test]
    fn a_wedged_child_dies_marked_timed_out() {
        let mut slow = slow_command();
        slow.stdout(Stdio::piped()).stderr(Stdio::piped());
        let (out, timed_out, cut) =
            run_under_budget(&mut slow, Duration::from_millis(150), &watch())
                .expect("the slow child runs");
        assert!(timed_out, "the child past the budget is killed");
        assert!(cut.is_none(), "no signal stands in the test's own process");
        assert!(!out.status.success(), "a killed child never reads success");
    }

    #[test]
    fn a_fast_child_answers_untimed_whole() {
        let mut fast = fast_command();
        fast.stdout(Stdio::piped()).stderr(Stdio::piped());
        let (out, timed_out, cut) = run_under_budget(&mut fast, Duration::from_secs(30), &watch())
            .expect("the fast child runs");
        assert!(!timed_out, "a child inside the budget is never killed");
        assert!(cut.is_none(), "no signal stands in the test's own process");
        assert!(out.status.success(), "the fast child exits clean");
        assert!(!out.stdout.is_empty(), "the collected output arrives");
    }
}
