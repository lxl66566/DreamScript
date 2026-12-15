//! The `ds dev --hot` loop through the `ds` binary: one session pins
//! the hot-swap semantics end to end — a yielding entry parks between
//! iterations, a changed file recompiles and swaps, and the parked
//! frame's next fully-qualified call resolves through the swapped
//! slot, so the dev run's stdout stays byte-identical to a fresh `ds
//! run` of the updated source; a refused reload keeps the installed
//! version running; a completed entry restarts on the next change. A
//! staged lambda's name keys by its mint ordinal inside `main`, so a
//! reorder re-keys the staged word by name plus layout — a
//! content-preserving move and an edit riding the move alike install
//! and the drive runs the moved function's body — while a reload that
//! drops the function still refuses.

use std::{
    fmt::Write as _,
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use ds_diag::FileId;
use ds_mod::Hash128;
use ds_pkg::{Manifest, Package};

/// One expected line's ceiling: the fresh ambient compile of the first
/// round and each reload round's recompile run inside it — a package dev
/// session's reload recompile included — so the bound carries headroom
/// for a machine under a parallel suite's compile load.
const WAIT: Duration = Duration::from_secs(90);

/// Writes the source atomically (a sibling temp file renamed over the
/// target), so a dev child's window re-read never lands inside a direct
/// write's truncate-to-write gap under load.
fn swap_source(
    path: impl AsRef<std::path::Path>,
    contents: impl AsRef<[u8]>,
) -> std::io::Result<()> {
    let path = path.as_ref();
    let mut swap = path.as_os_str().to_os_string();
    swap.push("~");
    let swap = std::path::PathBuf::from(swap);
    std::fs::write(&swap, contents)?;
    std::fs::rename(&swap, path)
}

/// A torn save: the watched file truncated and then the completed text
/// written through the one handle the test keeps open, so the close that
/// would signal the completed bytes never comes inside the test — the
/// session learns them only from the read it runs after the refused
/// reload. `swap_source` cannot express this: its rename's event always
/// wakes a later window.
struct TornSave {
    file: std::fs::File,
}

impl TornSave {
    /// Truncates the target and holds the only handle.
    fn truncate(path: &std::path::Path) -> Self {
        Self {
            file: std::fs::File::create(path).expect("the torn save opens"),
        }
    }

    /// Writes the completed text: a plain file write is unbuffered, so
    /// the session's next read sees it, and the open handle keeps the
    /// write event-less for the whole test.
    fn complete(&mut self, contents: impl AsRef<[u8]>) {
        self.file
            .write_all(contents.as_ref())
            .expect("the completed save writes");
    }
}

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command
}

/// The dev loop child with both pipes draining through reader threads.
struct Dev {
    child: Child,
    stdout: mpsc::Receiver<String>,
    stderr: mpsc::Receiver<String>,
    /// Every program stdout line received, in order: the byte-identity
    /// compare reads the whole history, not the unconsumed tail.
    log: std::cell::RefCell<Vec<String>>,
}

impl Dev {
    fn spawn(path: &std::path::Path, poll_ms: u64) -> Self {
        let mut command = ds();
        command.arg("dev").arg(path);
        Self::launch(command, poll_ms, &[])
    }

    /// The dev child over a command the test already shaped (a package
    /// root's store env): the watch flags ride along as with every
    /// spawn, and `staged` rides last — `--args` stages verbatim with
    /// `allow_hyphen_values`, so every word after it joins the
    /// program's argv and the session's own flags must precede it.
    fn launch(mut command: Command, poll_ms: u64, staged: &[&str]) -> Self {
        let mut child = command
            .arg("--hot")
            .arg("--poll-ms")
            .arg(poll_ms.to_string())
            .args(staged.iter())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the dev loop spawns");
        let stdout = reader(child.stdout.take().expect("stdout pipes"));
        let stderr = reader(child.stderr.take().expect("stderr pipes"));
        Self {
            child,
            stdout,
            stderr,
            log: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// The session log folded with the first `skip` lines dropped and
    /// the trailing answer echo dropped after them: the watch door
    /// prints the entry's answer after the program's own output, and
    /// the default `ds run` face answers silent, so the differentials
    /// compare the program prints alone. A trailing echo is the entry's
    /// own answer: the unit word spelled `()`, or the fixture entries'
    /// declared int answering 0.
    fn without_answer_echo(&self, skip: usize) -> String {
        let logged = self.log.borrow();
        let lines: &[String] = match logged.last() {
            Some(line) if line == "()" || line == "0" => &logged[..logged.len() - 1],
            _ => &logged[..],
        };
        let mut text = String::new();
        for line in &lines[skip.min(lines.len())..] {
            text.push_str(line);
            text.push('\n');
        }
        text
    }

    /// The next program stdout line, failing the test on the timeout.
    fn line(&self) -> String {
        let line = self.stdout.recv_timeout(WAIT).unwrap_or_else(|_| {
            let mut err = String::new();
            while let Ok(line) = self.stderr.try_recv() {
                err.push_str(&line);
                err.push('\n');
            }
            panic!(
                "no stdout line within {WAIT:?}; stdout so far:\n{}\nstderr so far:\n{err}",
                self.collected()
            )
        });
        self.log.borrow_mut().push(line.clone());
        line
    }

    /// The next dev stderr line, failing the test on the timeout.
    fn err(&self) -> String {
        self.stderr
            .recv_timeout(WAIT)
            .unwrap_or_else(|_| panic!("no stderr line within {WAIT:?}"))
    }

    /// Everything the reader threads collected so far, in order.
    fn collected(&self) -> String {
        let mut text = String::new();
        while let Ok(line) = self.stdout.try_recv() {
            text.push_str(&line);
            text.push('\n');
        }
        text
    }

    fn kill(&mut self) {
        self.child.kill().expect("the dev loop dies");
        self.child.wait().expect("the dev loop reaps");
    }
}

impl Drop for Dev {
    fn drop(&mut self) {
        // a failed assertion between spawn and kill never leaks the child
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One pipe line channel: a detached reader thread, so the assertions
/// never block on a quiet pipe.
fn reader(pipe: impl std::io::Read + Send + 'static) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(pipe).lines() {
            match line {
                Ok(line) => {
                    if tx.send(line).is_err() {
                        return;
                    }
                },
                Err(_) => return,
            }
        }
    });
    rx
}

/// The dev-loop program body: `work` is the only difference between the
/// versions, so a fresh run of the updated source prints exactly what
/// the swapped run prints — the parked frame's next `work` call
/// resolves through the current slot. The entry parks at the while
/// loop's back edge through the host's suspension request; no language
/// spelling exists.
fn program(work: &str, bound: usize) -> String {
    let mut text = String::new();
    text.push_str("fn main() {\n");
    text.push_str("  var i = 0\n");
    text.push_str("  while i < ");
    text.push_str(&bound.to_string());
    text.push_str(" {\n");
    text.push_str("    println(\"${work(i)}\")\n");
    text.push_str("    i = i + 1\n");
    text.push_str("  }\n");
    text.push_str("}\n\n");
    text.push_str("fn work(n: int) -> int {\n");
    text.push_str("  ");
    text.push_str(work);
    text.push_str("\n}\n");
    text
}

#[test]
fn a_hot_swap_retires_the_old_frame_at_its_next_qualified_call() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let v1 = program("return n * 2", 3);
    let v2 = program("return n * 10", 3);
    swap_source(&prog, &v1).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 100);
    assert_eq!(dev.line(), "0", "the first round runs v1's work");
    swap_source(&prog, &v2).expect("the swap writes");
    assert_eq!(dev.line(), "10", "the parked frame's next call runs v2");
    assert_eq!(dev.line(), "20", "the rest of the run is v2's code");
    let answer = dev.line();
    assert_eq!(
        answer, "()",
        "the completed entry answers the unit word, spelled"
    );
    dev.kill();

    // the differential: the swapped run printed exactly what a fresh
    // `ds run` of the updated source prints, byte for byte
    let fresh_source = dir.path().join("fresh.ds");
    swap_source(&fresh_source, &v2).expect("the fresh source writes");
    let fresh = ds()
        .arg("run")
        .arg("--print-result")
        .arg(&fresh_source)
        .output()
        .expect("the fresh run completes");
    assert!(fresh.status.success(), "{:?}", fresh.stderr);
    assert_eq!(
        dev.without_answer_echo(0),
        String::from_utf8_lossy(&fresh.stdout).into_owned(),
        "the hot-swapped run is byte-identical to the fresh run"
    );
}

#[test]
fn a_refused_reload_keeps_the_installed_version_running() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let v1 = program("return n", 4);
    let v2 = program("return n * 10", 4);
    swap_source(&prog, v1).expect("the source writes");
    // the wide poll keeps the round boundaries apart: each write lands
    // well inside one tick window, so the iteration counts stay fixed
    let mut dev = Dev::spawn(&prog, 500);
    assert_eq!(dev.line(), "0", "the first round runs v1's work");
    // a broken file refuses the reload, but the parked frame re-enters:
    // the installed version keeps running
    swap_source(&prog, "fn broken {\n").expect("the broken source writes");
    assert_eq!(
        dev.line(),
        "1",
        "the refused round resumes the entry on the installed version"
    );
    let diagnostic = dev.err();
    assert!(
        diagnostic.contains("DS"),
        "the refused round reports the diagnostic: {diagnostic}"
    );
    swap_source(&prog, v2).expect("the swap writes");
    assert_eq!(dev.line(), "20", "the next round swaps to v2");
    assert_eq!(dev.line(), "30");
    dev.kill();
}

/// A source whose check pass dominates a reload: `decls` declarations
/// ahead of `entry`'s text. Its truncation at a declaration boundary is
/// a valid file with no entry — the "no lowerable main entry" refusal —
/// and refusing it costs a whole check pass, the window a completed save
/// must land inside.
fn wide_source(decls: usize, entry: &str) -> String {
    let mut text = String::with_capacity(entry.len() + decls * 40);
    for n in 0..decls {
        writeln!(text, "fn f{n}(n: int) -> int {{\n  return n\n}}\n")
            .expect("the declaration writes");
    }
    text.push_str(entry);
    text
}

/// A torn save's completed edit loads through the refused reload's
/// reconcile read: the gate was re-baselined to the truncated bytes it
/// read and never compiled, so a save completing inside it — here
/// through the handle the test keeps open, no close event ever naming
/// the completed bytes — has no later window to wake and would never
/// load. The window boundaries stay driven: a consumed tick line
/// settles the reload whose drive printed it, that reload's own watch
/// window then reads within one poll of the line, so the completed write
/// follows one poll plus a margin, and the truncated source's check pass
/// holds the reload open long enough for the reconcile to see it (a
/// wall-clock margin the refusal's own ~1s compile backs, not a race the
/// outcome hangs on). A genuinely broken file reconciles equal instead
/// and reports once.
#[test]
fn a_torn_saves_completed_edit_loads_after_a_refused_round() {
    const POLL: u64 = 100;
    // the refusal of the truncated prefix takes a check pass over these
    const DECLS: usize = 3000;
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let torn = wide_source(DECLS, "");
    let completed = wide_source(DECLS, &program("return n + 2000", 100_000));
    swap_source(&prog, program("return n + 1000", 100_000)).expect("the source writes");
    let mut dev = Dev::spawn(&prog, POLL);
    assert_eq!(
        dev.line(),
        "1000",
        "the first round runs the installed work"
    );
    assert_eq!(
        dev.line(),
        "1001",
        "the next tick settles the window boundary"
    );
    // the torn save: the reload reads a valid prefix with no entry and
    // refuses, its check pass holding it open
    swap_source(&prog, &torn).expect("the torn source writes");
    thread::sleep(Duration::from_millis(POLL + 30));
    // the completed text through the open handle, event-less
    let mut save = TornSave::truncate(&prog);
    save.complete(&completed);
    // the next window loads it: the completed work answers 2000+, the
    // installed one 1000+
    let mut loaded = false;
    for _ in 0..40 {
        if dev.line().parse::<i64>().unwrap_or_default() >= 2000 {
            loaded = true;
            break;
        }
    }
    assert!(loaded, "the completed save rides the next window");
    let diagnostic = dev.err();
    assert!(
        diagnostic.contains("no lowerable `main` entry"),
        "the torn reload refuses the truncated prefix: {diagnostic}"
    );
    dev.kill();
}

/// The refused watch's own case inside a *successful* one: the reload
/// read the watched bytes while the writer still held the file, so the
/// completed save carries no close event, and the gate keeps the bytes
/// that reload compiled — no later window is owed the completed ones.
/// The widened source holds the compile open across the write, so only
/// the reconcile read the reload ends on can load it. The settled tick
/// line before the swap bounds the reload's start (one poll later), so
/// the write arrives inside the compile rather than in a race with the
/// read, and the loop's own lines prove the contested source installed
/// before the completed one arrives.
#[test]
fn an_event_less_save_inside_a_clean_round_loads_too() {
    const POLL: u64 = 100;
    // the reload's own compile holds the window the completed write needs
    const DECLS: usize = 6000;
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let first = wide_source(DECLS, &program("return n + 1000", 100_000));
    let contested = wide_source(DECLS, &program("return n + 2000", 100_000));
    let completed = wide_source(DECLS, &program("return n + 3000", 100_000));
    swap_source(&prog, &first).expect("the source writes");
    let mut dev = Dev::spawn(&prog, POLL);
    assert_eq!(
        dev.line(),
        "1000",
        "the first round runs the installed work"
    );
    assert_eq!(
        dev.line(),
        "1001",
        "the next tick settles the window boundary"
    );
    // the swap wakes the next window, whose read takes the contested
    // source and whose reload compiles it
    swap_source(&prog, &contested).expect("the contested source writes");
    thread::sleep(Duration::from_millis(POLL + 400));
    // the completed text through the open handle, event-less
    let mut save = TornSave::truncate(&prog);
    save.complete(&completed);
    // the contested source installs; the completed one loads after it,
    // so both families print in that order
    let mut contested_ran = false;
    let mut loaded = false;
    for _ in 0..80 {
        let answer = dev.line().parse::<i64>().unwrap_or_default();
        if answer >= 3000 {
            loaded = true;
            break;
        }
        contested_ran |= answer >= 2000;
    }
    assert!(
        contested_ran,
        "the contested source installed: the completed write arrived inside its compile"
    );
    assert!(
        loaded,
        "the event-less completed save loads through the round's reconcile read"
    );
    dev.kill();
}

/// A watched directory that leaves the filesystem keeps the session alive
/// and reports its refusal once: the kernel drops the watch with the
/// directory (the gone latch), so every window reads and every window
/// misses until the path returns — a note per window would bury the
/// program's own output at the poll rate. The count is window-bounded
/// rather than a race: 20 consumed tick lines are 20 windows, and the
/// fixed count is the one note the first unreadable window printed.
#[test]
fn a_deleted_directory_reports_its_miss_once() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    swap_source(&prog, program("return n", 100_000)).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 50);
    assert_eq!(dev.line(), "0", "the first round runs the installed work");
    assert_eq!(dev.line(), "1", "the next tick settles the window boundary");
    // the watched directory leaves: the signal drops the watch and every
    // window reads the missing set while the installed version drives
    std::fs::remove_dir_all(dir.path()).expect("the watched tree deletes");
    for _ in 0..20 {
        dev.line();
    }
    let notes = std::iter::from_fn(|| dev.stderr.try_recv().ok()).count();
    assert!(
        notes == 1,
        "the unreadable watched tree reports once, not per window: {notes} notes"
    );
    dev.kill();
}

#[test]
fn a_completed_entry_restarts_on_the_next_change() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    swap_source(&prog, "fn main() {\n  println(\"boot\")\n}\n").expect("the source writes");
    let mut dev = Dev::spawn(&prog, 100);
    assert_eq!(dev.line(), "boot");
    assert_eq!(
        dev.line(),
        "()",
        "the completed entry answers the unit word"
    );
    swap_source(&prog, "fn main() {\n  println(\"boot2\")\n}\n").expect("the change writes");
    assert_eq!(dev.line(), "boot2", "the next change restarts the entry");
    assert_eq!(dev.line(), "()");
    dev.kill();
}

/// An editor's atomic replace reaches the session like an in-place
/// edit: the swap file renames over the source (the inode moves), and
/// the next round reloads the replaced bytes — the Linux signal's
/// directory-level watch behind the same merge window the poll twin's
/// read composes, one behavior either way.
#[test]
fn an_atomic_replace_hot_swaps_like_an_edit() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    swap_source(&prog, program("return n * 2", 3)).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 100);
    assert_eq!(dev.line(), "0", "the first round runs v1's work");
    let swap = dir.path().join("prog.ds~");
    swap_source(&swap, program("return n * 10", 3)).expect("the swap source writes");
    std::fs::rename(&swap, &prog).expect("the atomic replace lands");
    assert_eq!(dev.line(), "10", "the replaced bytes reload mid-run");
    assert_eq!(dev.line(), "20", "the rest of the run is the replaced code");
    let answer = dev.line();
    assert_eq!(answer, "()", "the completed entry answers the unit word");
    dev.kill();
}

/// The dev-loop program staging a callable word across parks: `inc` is a
/// fn-typed value held in the parked frame, so every reload round runs
/// the re-check over its staged word. The lambda's table name keys by
/// its mint ordinal inside `main` (`main$0` for the first synthesized
/// child), so a reload that reorders the table keeps the name and the
/// name-plus-layout judge re-keys the word onto the moved function —
/// an edit riding the move rides the re-key; a dropped function
/// refuses.
fn staged_program(body: &str, bound: usize) -> String {
    let mut text = String::new();
    text.push_str("fn main() {\n");
    text.push_str("  const inc = (x: int) => ");
    text.push_str(body);
    text.push('\n');
    text.push_str("  var i = 0\n");
    text.push_str("  while i < ");
    text.push_str(&bound.to_string());
    text.push_str(" {\n");
    text.push_str("    println(\"${inc(i)}\")\n");
    text.push_str("    i = i + 1\n");
    text.push_str("  }\n");
    text.push_str("}\n");
    text
}

/// The reordering prefix the staged-lambda fixtures prepend: a fresh
/// `pad` ahead of the entry shifts the whole table, so the staged
/// lambda's keyed position moves while its mint-ordinal name stays.
const PAD: &str = "fn pad(n: int) -> int {\n  return 999\n}\n";

/// A reload whose reorder carries a body edit re-keys and runs the new
/// body: the fresh `pad` ahead of the entry shifts the table, but the
/// staged lambda's mint-ordinal name replays, so the name-plus-layout
/// judge finds the moved function and the staged word re-keys onto its
/// edited body (`x * 2` to `x * 10`) — the ordinary body edit a kept
/// named fn takes, the interrupted run continuing on the new body. A
/// reload that drops the staged function still refuses (the pin two
/// fixtures down).
#[test]
fn a_reordering_reload_rekeys_the_staged_word_and_runs_the_edited_body() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let v1 = staged_program("x * 2", 4);
    // the reordering source: a fresh `pad` ahead of the entry shifts the
    // whole table AND the body edit rides the move
    let v2 = format!("{PAD}{}", staged_program("x * 10", 4));
    swap_source(&prog, &v1).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 500);
    assert_eq!(dev.line(), "0", "the first round runs v1's inc");
    swap_source(&prog, &v2).expect("the reordering swap writes");
    assert_eq!(
        dev.line(),
        "10",
        "the re-keyed staged word runs the moved function's edited body mid-loop (1 * 10)"
    );
    assert_eq!(dev.line(), "20", "the loop continues on v2's body (2 * 10)");
    assert_eq!(dev.line(), "30", "the loop finishes on v2's body (3 * 10)");
    assert_eq!(
        dev.line(),
        "()",
        "the completed entry answers the unit word"
    );
    dev.kill();
}

/// A reload that drops the staged word's function (the lambda leaves the
/// source) refuses the swap with a structured diagnostic and keeps the
/// installed version running.
#[test]
fn a_reload_dropping_the_staged_function_refuses_and_keeps_running() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let v1 = staged_program("x * 2", 4);
    let v2 = "fn main() {\n  var i = 0\n  while i < 4 {\n    println(\"${i * 10}\")\n    i = i + \
              1\n  }\n}\n"
        .to_owned();
    swap_source(&prog, &v1).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 500);
    assert_eq!(dev.line(), "0", "the first round runs v1's inc");
    swap_source(&prog, &v2).expect("the dropping swap writes");
    assert_eq!(
        dev.line(),
        "2",
        "the refused swap keeps the installed version running (1 * 2)"
    );
    let diagnostic = dev.err();
    assert!(
        diagnostic.contains("StagedFnMisroute"),
        "the refused swap reports the structured refusal: {diagnostic}"
    );
    assert_eq!(
        dev.line(),
        "4",
        "the installed version keeps running (2 * 2)"
    );
    dev.kill();
}

/// A reorder that preserves the staged lambda's content re-keys and the
/// drive keeps running byte-identical: the fresh `pad` shifts the table,
/// the lambda's mint-ordinal name replays, and the name-plus-layout
/// judge re-keys the word onto the moved function — the swap installs
/// with no refusal, and the whole dev session's stdout is byte-identical
/// to a fresh `ds run` of the reordered source.
#[test]
fn a_content_preserving_reorder_rekeys_the_staged_lambda() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let v1 = staged_program("x * 2", 4);
    let v2 = format!("{PAD}{}", staged_program("x * 2", 4));
    swap_source(&prog, &v1).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 500);
    assert_eq!(dev.line(), "0", "the first round runs v1's inc");
    swap_source(&prog, &v2).expect("the content-preserving reorder writes");
    assert_eq!(
        dev.line(),
        "2",
        "the re-keyed staged word keeps running x * 2"
    );
    assert_eq!(dev.line(), "4");
    assert_eq!(dev.line(), "6");
    assert_eq!(
        dev.line(),
        "()",
        "the completed entry answers the unit word"
    );
    dev.kill();

    // the differential: the swapped run printed exactly what a fresh
    // `ds run` of the reordered source prints, byte for byte
    let fresh_source = dir.path().join("fresh.ds");
    swap_source(&fresh_source, &v2).expect("the fresh source writes");
    let fresh = ds()
        .arg("run")
        .arg("--print-result")
        .arg(&fresh_source)
        .output()
        .expect("the fresh run completes");
    assert!(fresh.status.success(), "{:?}", fresh.stderr);
    assert_eq!(
        dev.without_answer_echo(0),
        String::from_utf8_lossy(&fresh.stdout).into_owned(),
        "the re-keyed run is byte-identical to the fresh run"
    );
}

/// The content-preserving reorder really installed: the follow-up edit
/// at the lambda's moved position lands, proving the reordered version
/// is the installed one (a refused reorder would have left v1 current,
/// and the follow-up — a moved name whose body also changed — would
/// refuse in turn, printing the old body's answer).
#[test]
fn a_rekeyed_reorder_takes_so_the_follow_up_edit_lands() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let v1 = staged_program("x * 2", 8);
    let v2 = format!("{PAD}{}", staged_program("x * 2", 8));
    let v3 = format!("{PAD}{}", staged_program("x * 10", 8));
    swap_source(&prog, &v1).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 500);
    assert_eq!(dev.line(), "0", "the first round runs v1's inc");
    swap_source(&prog, &v2).expect("the content-preserving reorder writes");
    assert_eq!(dev.line(), "2");
    assert_eq!(dev.line(), "4");
    assert_eq!(dev.line(), "6");
    // the follow-up edits the lambda's body at its moved position: it
    // installs only over the reordered version, and the next reload
    // answers 4 * 10 — 8 (4 * 2 on the kept v1) is the refused-swap
    // world the re-key rules out
    swap_source(&prog, &v3).expect("the follow-up edit writes");
    assert_eq!(
        dev.line(),
        "40",
        "the follow-up lands on the reordered version and runs x * 10"
    );
    assert_eq!(dev.line(), "50", "the loop continues on v3's body");
    dev.kill();
}

/// The dev-loop program whose entry traps mid-drive holding a
/// deinit-carrying value: `work` binds its local `res` before the
/// division by zero strikes, so the trapped drive's kept frames carry
/// the claim — and the release after the report fires it exactly once
/// (the drain door the REPL's rollback drives), the session keeps
/// watching, and the fixed reload restarts the entry fresh.
#[test]
fn a_trapped_entry_releases_and_the_fixed_reload_restarts_it() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let header =
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n\n";
    let body = |work: &str| {
        format!(
            "{header}fn work(n: int) -> int {{\n  const r = res {{ id: n }}\n  return \
             {work}\n}}\n\nfn main() {{\n  var i = 0\n  while i < 3 {{\n    \
             println(\"${{work(i)}}\")\n    i = i + 1\n  }}\n}}\n"
        )
    };
    let v1 = body("10 / (n - 1)");
    let v2 = body("n * 2");
    swap_source(&prog, &v1).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 100);
    assert_eq!(dev.line(), "dying 0", "the first iteration's own exit drop");
    assert_eq!(dev.line(), "-10", "work(0) answers 10 / -1");
    // the second iteration traps mid-drive: the report lands on stderr,
    // and the release fires the trapped frames' deinit exactly once —
    // never at a frame pop, the frame never popped
    let report = dev.err();
    assert!(
        report.contains("division by zero"),
        "the trapped drive reports: {report}"
    );
    assert_eq!(
        dev.line(),
        "dying 1",
        "the release fires the trapped entry's kept value once"
    );
    // the session keeps watching: the fixed reload restarts the entry
    // fresh, and the whole restart prints what a fresh run would
    swap_source(&prog, &v2).expect("the fix writes");
    for expected in ["dying 0", "0", "dying 1", "2", "dying 2", "4", "()"] {
        assert_eq!(dev.line(), expected);
    }
    dev.kill();
}

/// The dev-loop program whose entry traps inside a nursery block between
/// the spawn and the join: the spawned child is never entered, so the
/// release after the report fires the owner's kept value exactly once and
/// releases the never-entered child cold — no child line ever prints for
/// the trapping round (the release never enters a child), the child's
/// pool slot and the nursery's slot return, and the fixed reload's
/// restart prints exactly what a fresh run of the fixed source prints.
#[test]
fn a_trapped_entrys_abandoned_nursery_releases_with_the_entry() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let header =
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n\n";
    let body = |boom: &str| {
        format!(
            "{header}fn boom(n: int) -> int {{\n  return {boom}\n}}\n\nfn work(n: int) -> int \
             {{\n  const r = res {{ id: n }}\n  var out = 0\n  nursery {{\n    spawn {{ \
             println(\"child ${{n}}\") }}\n    out = boom(n)\n  }}\n  return out\n}}\n\nfn main() \
             -> () {{\n  var i = 0\n  while i < 3 {{\n    println(\"${{work(i)}}\")\n    i = i + \
             1\n  }}\n}}\n"
        )
    };
    let v1 = body("10 / (n - 1)");
    let v2 = body("n * 2");
    swap_source(&prog, &v1).expect("the source writes");
    let mut dev = Dev::spawn(&prog, 100);
    // the first round lands: the block joins its child, the value dies at
    // the exit, work answers 10 / -1
    assert_eq!(
        dev.line(),
        "child 0",
        "the first round's join drives the child"
    );
    assert_eq!(dev.line(), "dying 0", "the landed round's own exit drop");
    assert_eq!(dev.line(), "-10");
    // the second round traps between the spawn and the join: the report
    // lands on stderr, the release fires the kept frames' deinit exactly
    // once, and the never-entered child releases cold — its line never
    // prints
    let report = dev.err();
    assert!(
        report.contains("division by zero"),
        "the trapped drive reports: {report}"
    );
    assert_eq!(
        dev.line(),
        "dying 1",
        "the release fires the trapped owner's kept value once"
    );
    // the session keeps watching: the fixed reload restarts the entry
    // fresh, every round now joining its child, and the whole restart
    // prints what a fresh run would
    swap_source(&prog, &v2).expect("the fix writes");
    for expected in [
        "child 0", "dying 0", "0", "child 1", "dying 1", "2", "child 2", "dying 2", "4", "()",
    ] {
        assert_eq!(dev.line(), expected);
    }
    dev.kill();

    // the differential: the restart's output is byte-identical to a fresh
    // `ds run` of the fixed source (the release's own "dying 1" line is
    // the dev door's, not a round's)
    let fresh = ds()
        .arg("run")
        .arg("--print-result")
        .arg(&prog)
        .output()
        .expect("the fresh run completes");
    assert!(fresh.status.success(), "{:?}", fresh.stderr);
    let tail = dev.without_answer_echo(4);
    assert_eq!(
        tail,
        String::from_utf8_lossy(&fresh.stdout).into_owned(),
        "the reloaded restart prints what the fresh run prints"
    );
}

/// An empty source is a load like any other: the single-shot round
/// reports its own diagnostic (no lowerable main entry, exactly a
/// whitespace-only file) instead of silently exiting.
#[test]
fn an_empty_source_reports_its_own_diagnostic() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let empty = dir.path().join("empty.ds");
    swap_source(&empty, "").expect("the empty source writes");
    let out = ds()
        .arg("dev")
        .arg(&empty)
        .output()
        .expect("the dev round completes");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, [] as [u8; 0]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("dev: no lowerable `main` entry in the package"),
        "stderr: {stderr}"
    );
}

/// The process arguments reach the entry through `args()` on every
/// version: the first round runs the argv the session staged, and after
/// the entry completes, a changed round restarts it reading the same
/// argv — the reload's restart prints exactly what a fresh `ds run` of
/// the updated source prints.
#[test]
fn an_argv_entry_survives_a_reload_reading_the_process_arguments() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("prog.ds");
    let v1 = "fn main() -> int {\n  const n = args().get(0).ok((w: string) => w).err((_: none) => \
              \"0\").parse_int().err((_: parse_err) => 0)\n  println(\"got ${n}\")\n  return n * \
              2\n}\n";
    let v2 = "fn main() -> int {\n  const n = args().get(0).ok((w: string) => w).err((_: none) => \
              \"0\").parse_int().err((_: parse_err) => 0)\n  println(\"got ${n}\")\n  return n * \
              10\n}\n";
    swap_source(&prog, v1).expect("the source writes");
    let mut command = ds();
    command.arg("dev").arg(&prog);
    let mut dev = Dev::launch(command, 100, &["--args", "21"]);
    assert_eq!(dev.line(), "got 21", "the first round reads --args");
    assert_eq!(dev.line(), "42", "the completed entry answers n * 2");
    swap_source(&prog, v2).expect("the change writes");
    assert_eq!(
        dev.line(),
        "got 21",
        "the restarted entry reads the same process arguments"
    );
    assert_eq!(dev.line(), "210", "the new version answers n * 10");
    dev.kill();

    // the differential: the restart's output is byte-identical to a
    // fresh `ds run --args` of the updated source
    let fresh = ds()
        .arg("run")
        .arg("--print-result")
        .arg(&prog)
        .arg("--args")
        .arg("21")
        .output()
        .expect("the fresh run completes");
    assert_eq!(
        fresh.status.code(),
        Some(210),
        "the fresh run answers its verdict: {:?}",
        fresh.stderr
    );
    let tail = dev.without_answer_echo(2);
    assert_eq!(
        tail,
        String::from_utf8_lossy(&fresh.stdout).into_owned(),
        "the reloaded restart prints what the fresh run prints"
    );
}

/// The dep package the package-root session links: one member whose
/// `twice` the root's `work` calls through the resolved graph.
const LIB_MEMBER: &str = "pub fn twice(n: int) -> int {\n  return n * 2\n}\n";

fn lib_manifest() -> String {
    "name = \"@lib\"\nversion = \"1.2.0\"\n".to_owned()
}

fn root_manifest(lib: Hash128) -> String {
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.2.0\", hash = \
         \"blake3:{lib}\" }}\n"
    )
}

/// The root program the package-root session drives: `work` is the
/// same-module helper whose fully-qualified call redirects through the
/// swapped slot, `twice` the linked dep the walk installs, and `main` a
/// zero-parameter entry reading its `n` off the process arguments
/// (`args()`), the same argv on every version.
fn root_program(work: &str, main_tail: bool) -> String {
    let mut text = String::new();
    text.push_str("import @lib/helper (twice)\n\n");
    text.push_str("fn work(n: int) -> int {\n  ");
    text.push_str(work);
    text.push_str("\n}\n\n");
    text.push_str("fn main() -> int {\n");
    text.push_str(
        "  const n = args().get(0).ok((w: string) => w).err((_: none) => \
         \"0\").parse_int().err((_: parse_err) => 0)\n",
    );
    if main_tail {
        text.push_str("  println(\"${work(n)}\")\n  return n\n");
    } else {
        text.push_str(
            "  var i = 0\n  while i < 3 {\n    println(\"${work(n)}\")\n    i = i + 1\n  }\n  \
             return 0\n",
        );
    }
    text.push_str("}\n");
    text
}

/// The package-root dev session: the watched pair is the entry member
/// and the manifest beside it, the linked dep serving from the test
/// store through the deps-first walk. A member edit swaps mid-run (the
/// parked frame's next `work` call resolves through the current slot),
/// a refused round keeps the installed version running, and the
/// completed entry's restart reads the same argv on the new version.
#[test]
fn a_package_root_dev_session_hot_swaps_on_a_member_edit() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let cache = dir.path().join("store");
    let lib = dir.path().join("lib");
    std::fs::create_dir_all(&lib).expect("the lib dir creates");
    swap_source(lib.join("ds.pkg"), lib_manifest()).expect("the manifest writes");
    swap_source(lib.join("helper.ds"), LIB_MEMBER).expect("the member writes");
    let lib_id = {
        let manifest =
            Manifest::parse(&lib_manifest(), FileId::new(0)).expect("fixture manifest parses");
        let bundle = Package::new(&manifest, [(
            "helper.ds".to_owned(),
            LIB_MEMBER.as_bytes().to_vec(),
        )])
        .expect("fixture bundle builds");
        bundle.content_hash().expect("the fixture hashes")
    };
    let mut save = ds();
    save.env("DS_CACHE", &cache).env_remove("DS_REGISTRY");
    let save = save.arg("save").arg(&lib).output().expect("ds save runs");
    assert!(
        save.status.success(),
        "ds save exits 0 (stderr: {})",
        String::from_utf8_lossy(&save.stderr)
    );

    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).expect("the root dir creates");
    swap_source(root.join("ds.pkg"), root_manifest(lib_id)).expect("the manifest writes");
    let entry = root.join("app.ds");
    let v1 = root_program("return twice(n)", false);
    let v2 = root_program("return twice(n) + 1", false);
    let v3 = root_program("return twice(n)", true);
    swap_source(&entry, &v1).expect("the source writes");

    let mut command = ds();
    command
        .env("DS_CACHE", &cache)
        .env_remove("DS_REGISTRY")
        .arg("dev")
        .arg(&entry);
    let mut dev = Dev::launch(command, 500, &["--args", "21"]);
    assert_eq!(
        dev.line(),
        "42",
        "the first round links @lib and runs work(21)"
    );
    // a broken member refuses the reload; the installed version keeps
    // running through the walk's already-installed deps
    swap_source(&entry, "fn broken {\n").expect("the broken source writes");
    assert_eq!(
        dev.line(),
        "42",
        "the refused round resumes the entry on the installed version"
    );
    let diagnostic = dev.err();
    assert!(
        diagnostic.contains("DS"),
        "the refused round reports the diagnostic: {diagnostic}"
    );
    // the member edit swaps: the parked frame's next `work` call runs the
    // new body over the same linked `twice`
    swap_source(&entry, &v2).expect("the swap writes");
    assert_eq!(
        dev.line(),
        "43",
        "the parked frame's next call runs v2's work"
    );
    assert_eq!(
        dev.line(),
        "0",
        "the completed entry answers its declared int"
    );
    // the completed entry restarts on the next change, reading argv
    swap_source(&entry, &v3).expect("the restart writes");
    assert_eq!(
        dev.line(),
        "42",
        "the restart reads the same argv and runs v3's work"
    );
    assert_eq!(dev.line(), "21", "the restarted entry answers n");
    dev.kill();
}

/// Whether the system git serves the registry fixtures.
fn registry_git_present() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// One `git -C dir` invocation, refusing with git's own stderr.
fn registry_git(dir: &std::path::Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The `file://` spelling of one local path (three slashes on both
/// platforms).
fn registry_file_url(path: &std::path::Path) -> String {
    #[cfg(unix)]
    {
        format!("file://{}", path.display())
    }
    #[cfg(windows)]
    {
        format!("file:///{}", path.display().to_string().replace('\\', "/"))
    }
}

/// The dep members the session's registry offers, one per version: the
/// v2 helper answers thrice, so the output after the repin discriminates
/// the served version.
const REGISTRY_MEMBER_V1: &str = "pub fn twice(n: int) -> int {\n  return n * 2\n}\n";
const REGISTRY_MEMBER_V2: &str = "pub fn twice(n: int) -> int {\n  return n * 3\n}\n";

/// One bare registry repository offering `@lib` at 1.0.0 and 1.1.0
/// (rows ascending, the row file's rule), answering the `file://` URL
/// the client clones. The temp root outlives the caller's use of the
/// URL; the bundles land content-addressed, each version's identity
/// answered beside it.
fn registry_with_two_versions(work: &std::path::Path) -> (String, Hash128, Hash128) {
    let tree = work.join("tree");
    std::fs::create_dir_all(tree.join("index")).expect("the index segment creates");
    std::fs::create_dir_all(tree.join("pkg")).expect("the storage creates");
    let mut ids = Vec::new();
    for (version, member) in [("1.0.0", REGISTRY_MEMBER_V1), ("1.1.0", REGISTRY_MEMBER_V2)] {
        let manifest_text = format!("name = \"@lib\"\nversion = \"{version}\"\n");
        let manifest =
            Manifest::parse(&manifest_text, FileId::new(0)).expect("fixture manifest parses");
        let bundle = Package::new(&manifest, [(
            "helper.ds".to_owned(),
            member.as_bytes().to_vec(),
        )])
        .expect("fixture bundle builds");
        let id = bundle.content_hash().expect("the fixture hashes");
        let row = tree.join("index").join("@lib");
        let rows =
            std::fs::read_to_string(&row).unwrap_or_default() + &format!("{version} blake3:{id}\n");
        std::fs::write(&row, rows).expect("the row writes");
        std::fs::write(
            tree.join("pkg").join(format!("{id}.pkg")),
            bundle.to_bytes().expect("the fixture frames"),
        )
        .expect("the bundle writes");
        ids.push(id);
    }
    registry_git(&tree, &["init", "--quiet"]);
    registry_git(&tree, &["add", "."]);
    registry_git(&tree, &[
        "-c",
        "user.name=ds",
        "-c",
        "user.email=ds@localhost",
        "commit",
        "--quiet",
        "--message",
        "registry",
    ]);
    let bare = work.join("registry.git");
    let output = Command::new("git")
        .arg("clone")
        .arg("--quiet")
        .arg("--bare")
        .arg(&tree)
        .arg(&bare)
        .output()
        .expect("the bare clone runs");
    assert!(
        output.status.success(),
        "the bare clone failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    (registry_file_url(&bare), ids[0], ids[1])
}

/// The dev session holds one registry client for its lifetime: the
/// first round clones the remote once, and a reload round that demands
/// a version the store never held still serves through the session's
/// snapshot after the remote itself is gone — a per-round client would
/// re-clone and refuse. The repinned dep's bytes re-verify by their own
/// hash, so the moved version installs honestly.
#[test]
fn a_dev_reload_serves_through_the_session_s_registry_client() {
    if !registry_git_present() {
        eprintln!("skipping: the system git is absent");
        return;
    }
    let dir = tempfile::tempdir().expect("a temp dir");
    let cache = dir.path().join("store");
    let (url, id_v1, id_v2) = registry_with_two_versions(dir.path());

    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).expect("the root dir creates");
    let root_manifest = |id: Hash128, ver: &str| {
        format!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"{ver}\", hash = \
             \"blake3:{id}\" }}\n"
        )
    };
    let entry = root.join("app.ds");
    let program = "import @lib/helper (twice)\n\nfn main() -> int {\n  \
                   println(\"${twice(21)}\")\n  return 0\n}\n";
    swap_source(root.join("ds.pkg"), root_manifest(id_v1, "1.0.0")).expect("the manifest writes");
    swap_source(&entry, program).expect("the source writes");

    let mut command = ds();
    command
        .env("DS_CACHE", &cache)
        .env("DS_REGISTRY", &url)
        .arg("dev")
        .arg(&entry);
    let mut dev = Dev::launch(command, 500, &[]);
    assert_eq!(
        dev.line(),
        "42",
        "the first round fetches @lib 1.0.0 over the registry and runs it"
    );

    // the remote itself disappears: only the session's snapshot can
    // serve a version the store does not hold
    std::fs::remove_dir_all(dir.path().join("registry.git"))
        .expect("the remote repository removes");

    // a repin to 1.1.0 re-resolves the graph: the store misses the
    // version, and the session's client answers from its snapshot
    swap_source(root.join("ds.pkg"), root_manifest(id_v2, "1.1.0")).expect("the repin writes");
    let mut served = String::new();
    for _ in 0..4 {
        served = dev.line();
        if served == "63" {
            break;
        }
    }
    assert_eq!(
        served, "63",
        "the reload round serves the repinned version through the session's client"
    );
    dev.kill();
}

/// The package-root watch sees a sibling member's edit: the watched
/// bytes compose every member below the root, so an edit to a helper
/// member (a `pub` member the entry calls across files) reloads
/// exactly like the entry's own and the parked frame's next
/// cross-member call answers the new body through the swapped slot. A
/// broken sibling refuses the round under the sibling's own member
/// path, the installed version keeping running.
#[test]
fn a_package_root_sibling_edit_hot_reloads() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).expect("the root dir creates");
    swap_source(root.join("ds.pkg"), "name = \"app\"\nversion = \"0.1.0\"\n")
        .expect("the manifest writes");
    let work_member = |body: &str| format!("pub fn work(n: int) -> int {{\n  return {body}\n}}\n");
    swap_source(root.join("work.ds"), work_member("n * 2")).expect("the sibling member writes");
    let entry = root.join("app.ds");
    swap_source(
        &entry,
        "fn main() -> int {\n  const n = args().get(0).ok((w: string) => w).err((_: none) => \
         \"0\").parse_int().err((_: parse_err) => 0)\n  var i = 0\n  while i < 10 {\n    \
         println(\"${work(n)}\")\n    i = i + 1\n  }\n  return 0\n}\n",
    )
    .expect("the source writes");

    let mut command = ds();
    command
        .env("DS_CACHE", dir.path().join("cache"))
        .env_remove("DS_REGISTRY")
        .arg("dev")
        .arg(&entry);
    let mut dev = Dev::launch(command, 500, &["--args", "21"]);
    assert_eq!(
        dev.line(),
        "42",
        "the first round composes the sibling and runs work(21)"
    );
    // the sibling edit swaps: the parked frame's next `work` call runs
    // the new body out of the sibling member
    swap_source(root.join("work.ds"), work_member("n * 3")).expect("the sibling edit writes");
    assert_eq!(
        dev.line(),
        "63",
        "the parked frame's next call runs the sibling's new body"
    );
    // a broken sibling refuses the round naming the sibling member;
    // the installed version keeps running
    swap_source(root.join("work.ds"), "fn broken {\n").expect("the broken sibling writes");
    assert_eq!(
        dev.line(),
        "63",
        "the refused round resumes the entry on the installed version"
    );
    let mut found = String::new();
    for _ in 0..4 {
        found = dev.err();
        if found.contains("--> work.ds") {
            break;
        }
    }
    assert!(
        found.contains("--> work.ds"),
        "the refused round names the sibling member: {found}"
    );
    dev.kill();
}

/// One dep member body at a parameterized edit: the multi-package watch
/// repins `twice`'s body while keeping the name and table position, so
/// the moved dep's swap keeps every live cross-module site (the swap
/// re-check's name judge).
fn lib_member(body: &str) -> String {
    format!("pub fn twice(n: int) -> int {{\n  return {body}\n}}\n")
}

/// The repin round's dep save: writes the lib manifest and member,
/// installs the bundle into the test store through `ds save`, and
/// answers the bundle identity the root's manifest pins (the dep's
/// member identity — what the VM dep list records — is the graph's own
/// business).
fn save_lib(
    dir: &std::path::Path,
    cache: &std::path::Path,
    manifest: &str,
    member: &str,
) -> Hash128 {
    swap_source(dir.join("ds.pkg"), manifest).expect("the manifest writes");
    swap_source(dir.join("helper.ds"), member).expect("the member writes");
    let parsed = Manifest::parse(manifest, FileId::new(0)).expect("fixture manifest parses");
    let bundle = Package::new(&parsed, [(
        "helper.ds".to_owned(),
        member.as_bytes().to_vec(),
    )])
    .expect("fixture bundle builds");
    let identity = bundle.content_hash().expect("the fixture hashes");
    let mut save = ds();
    save.env("DS_CACHE", cache).env_remove("DS_REGISTRY");
    let save = save.arg("save").arg(dir).output().expect("ds save runs");
    assert!(
        save.status.success(),
        "ds save exits 0 (stderr: {})",
        String::from_utf8_lossy(&save.stderr)
    );
    identity
}

/// The root manifest pinning one dep content: `ver` is the dep's own
/// version at the pinned identity.
fn pin_manifest(ver: &str, lib: Hash128) -> String {
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"{ver}\", hash = \
         \"blake3:{lib}\" }}\n"
    )
}

/// The entry the multi-package sessions drive: the loop calls the linked
/// `twice` directly, so every parked round's next call crosses the dep's
/// slot and a dep swap lands mid-drive.
fn dep_program(bound: usize) -> String {
    format!(
        "import @lib/helper (twice)\n\nfn main() -> int {{\n  var i = 0\n  while i < {bound} {{\n    \
         println(\"${{twice(i)}}\")\n    i = i + 1\n  }}\n  return 0\n}}\n"
    )
}

/// One multi-package session's tree, the temp dir's lifetime included:
/// the lib dir with v1 saved and the root dir pinning it.
struct MultiPackage {
    /// The tree's owner, kept alive for the session's paths (`_`-named:
    /// its drop is the load-bearing part, never a read).
    _dir: tempfile::TempDir,
    cache: std::path::PathBuf,
    lib: std::path::PathBuf,
    root: std::path::PathBuf,
    entry: std::path::PathBuf,
}

/// Builds the tree and saves the dep's first content, answering the
/// scaffolding with the temp dir kept alive for the session.
fn multi_package(v1_member: &str) -> MultiPackage {
    let dir = tempfile::tempdir().expect("a temp dir");
    let cache = dir.path().join("store");
    let lib = dir.path().join("lib");
    std::fs::create_dir_all(&lib).expect("the lib dir creates");
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).expect("the root dir creates");
    let entry = root.join("app.ds");
    let v1 = save_lib(&lib, &cache, &lib_manifest(), v1_member);
    swap_source(root.join("ds.pkg"), pin_manifest("1.2.0", v1)).expect("the manifest writes");
    MultiPackage {
        _dir: dir,
        cache,
        lib,
        root,
        entry,
    }
}

/// A manifest edit pinning new dep content moves the linked dep's
/// identity, and the round recomputes the graph honestly: the moved
/// dep hot-swaps under its own name through the same two-slot semantics
/// the root rides (the member edit keeps `twice`'s name and table
/// position, so the swap re-checks pass), and the parked frame's next
/// cross-module call resolves through the swapped slot — the drive
/// keeps running on the new dep code without a restart, and the
/// post-swap tail is byte-identical to a fresh `ds run` of the repinned
/// tree.
#[test]
fn a_repinned_dep_swaps_alongside_the_root() {
    let fix = multi_package(&lib_member("n * 2"));
    swap_source(&fix.entry, dep_program(6)).expect("the source writes");
    let mut command = ds();
    command
        .env("DS_CACHE", &fix.cache)
        .env_remove("DS_REGISTRY")
        .arg("dev")
        .arg(&fix.entry);
    let mut dev = Dev::launch(command, 500, &[]);
    assert_eq!(
        dev.line(),
        "0",
        "the first round links @lib and runs twice(0)"
    );
    assert_eq!(
        dev.line(),
        "2",
        "the parked frame's next call runs v1's twice"
    );
    // the dep edit ships a version bump and a repin: `ds save` installs
    // the new content and the root manifest pins it
    let v2 = save_lib(
        &fix.lib,
        &fix.cache,
        "name = \"@lib\"\nversion = \"1.3.0\"\n",
        &lib_member("n * 10"),
    );
    swap_source(fix.root.join("ds.pkg"), pin_manifest("1.3.0", v2)).expect("the repin writes");
    assert_eq!(
        dev.line(),
        "20",
        "the moved dep swaps and the parked frame's next call runs the new body"
    );
    assert_eq!(dev.line(), "30");
    assert_eq!(dev.line(), "40");
    assert_eq!(dev.line(), "50");
    assert_eq!(
        dev.line(),
        "0",
        "the completed entry answers its declared int"
    );
    dev.kill();

    // the differential: the post-swap tail is byte-identical to a
    // fresh `ds run` of the repinned tree — the plain face, the answer
    // silent beside the program's own prints
    let fresh = ds()
        .env("DS_CACHE", &fix.cache)
        .env_remove("DS_REGISTRY")
        .arg("run")
        .arg(&fix.entry)
        .output()
        .expect("the fresh run completes");
    assert!(fresh.status.success(), "{:?}", fresh.stderr);
    let tail = dev.without_answer_echo(2);
    let fresh_tail = String::from_utf8_lossy(&fresh.stdout)
        .lines()
        .skip(2)
        .fold(String::new(), |text, line| text + line + "\n");
    assert_eq!(
        tail, fresh_tail,
        "the swapped drive's tail prints what the fresh run prints"
    );
}

/// A moved dep whose incoming table drops the name a live frame's call
/// site targets refuses the swap: the root member and the dep rename
/// land in one round (the consumer updated to the renamed API, so the
/// root's compile succeeds against the new surface), but the parked
/// frame still runs the old root code whose cross-module site names the
/// old `twice` — the swap re-check refuses (`PoolRefMisroute`), the
/// installed versions keep running, and the next repin that restores
/// the name lands the swap through the kept name (the re-check's own
/// judge), so the drive picks the new dep code up at its next call.
#[test]
fn a_dep_swap_refusing_over_a_live_call_site_keeps_running() {
    let fix = multi_package(&lib_member("n * 2"));
    swap_source(&fix.entry, dep_program(6)).expect("the source writes");
    let mut command = ds();
    command
        .env("DS_CACHE", &fix.cache)
        .env_remove("DS_REGISTRY")
        .arg("dev")
        .arg(&fix.entry);
    let mut dev = Dev::launch(command, 500, &[]);
    assert_eq!(
        dev.line(),
        "0",
        "the first round links @lib and runs twice(0)"
    );
    assert_eq!(
        dev.line(),
        "2",
        "the parked frame's next call runs v1's twice"
    );
    // the rename round: the dep renames `twice` away and the root
    // consumer follows, so the round compiles clean against the new
    // surface — the refusal is the swap re-check's alone, naming the
    // live old frame's site
    let v2 = save_lib(
        &fix.lib,
        &fix.cache,
        "name = \"@lib\"\nversion = \"1.3.0\"\n",
        "pub fn double(n: int) -> int {\n  return n * 10\n}\n",
    );
    swap_source(fix.root.join("ds.pkg"), pin_manifest("1.3.0", v2)).expect("the repin writes");
    swap_source(
        &fix.entry,
        "import @lib/helper (double)\n\nfn main() -> int {\n  var i = 0\n  while i < 6 {\n    \
         println(\"${double(i)}\")\n    i = i + 1\n  }\n  return 0\n}\n",
    )
    .expect("the consumer update writes");
    assert_eq!(
        dev.line(),
        "4",
        "the refused swap keeps the installed versions running (2 * 2)"
    );
    let diagnostic = dev.err();
    assert!(
        diagnostic.contains("swapping the moved dep `@lib` refused"),
        "the refusal names the moved dep: {diagnostic}"
    );
    assert!(
        diagnostic.contains("PoolRefMisroute"),
        "the refusal is the swap re-check's structured one: {diagnostic}"
    );
    // the recovery repin restores the old name and the root member with
    // it: the live site's kept name passes the re-check, the swap lands,
    // and the parked frame's next call runs the new body through the
    // swapped slot (i resumes at 3)
    let v3 = save_lib(
        &fix.lib,
        &fix.cache,
        "name = \"@lib\"\nversion = \"1.4.0\"\n",
        &lib_member("n * 10"),
    );
    swap_source(fix.root.join("ds.pkg"), pin_manifest("1.4.0", v3)).expect("the recovery writes");
    swap_source(&fix.entry, dep_program(6)).expect("the member restores");
    assert_eq!(
        dev.line(),
        "30",
        "the restored name lands the swap and the parked frame runs the new body"
    );
    assert_eq!(dev.line(), "40");
    assert_eq!(dev.line(), "50");
    assert_eq!(
        dev.line(),
        "0",
        "the completed entry answers its declared int"
    );
    dev.kill();
}

/// A directory-shaped dep's source edit drives the same reload round an
/// entry edit does: the watch set grows over the resolved path dep's
/// directory (the tree discipline inside it), the watched bytes compose
/// the dep's members and manifest beside the root's own, and the
/// re-resolution reads the dep from source — its identity moved, so the
/// moved dep hot-swaps under its own name through the two-slot
/// semantics with no repin, the manifest bytes never changing.
#[test]
fn a_path_dep_source_edit_hot_reloads_without_a_repin() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let cache = dir.path().join("store");
    let lib = dir.path().join("lib");
    std::fs::create_dir_all(&lib).expect("the lib dir creates");
    swap_source(lib.join("ds.pkg"), "name = \"@lib\"\nversion = \"1.2.0\"\n")
        .expect("the manifest writes");
    swap_source(lib.join("helper.ds"), lib_member("n * 2")).expect("the member writes");
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).expect("the root dir creates");
    swap_source(
        root.join("ds.pkg"),
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@lib]\npath = \"../lib\"\n",
    )
    .expect("the manifest writes");
    let entry = root.join("app.ds");
    swap_source(&entry, dep_program(6)).expect("the source writes");
    let mut command = ds();
    command
        .env("DS_CACHE", &cache)
        .env_remove("DS_REGISTRY")
        .arg("dev")
        .arg(&entry);
    let mut dev = Dev::launch(command, 500, &[]);
    assert_eq!(
        dev.line(),
        "0",
        "the first round links @lib from source and runs twice(0)"
    );
    assert_eq!(
        dev.line(),
        "2",
        "the parked frame's next call runs the source-read twice"
    );
    // the dep source edit alone: no ds save, no manifest repin — the
    // directory is the source of truth the round re-reads
    swap_source(lib.join("helper.ds"), lib_member("n * 10")).expect("the dep edit writes");
    assert_eq!(
        dev.line(),
        "20",
        "the moved dep swaps and the parked frame's next call runs the new body"
    );
    assert_eq!(dev.line(), "30");
    assert_eq!(dev.line(), "40");
    assert_eq!(dev.line(), "50");
    assert_eq!(
        dev.line(),
        "0",
        "the completed entry answers its declared int"
    );
    dev.kill();

    // and the same tree's plain run links the edited dep from source
    // with no repin: the fresh run prints the new body throughout
    let fresh = ds()
        .env("DS_CACHE", &cache)
        .env_remove("DS_REGISTRY")
        .arg("run")
        .arg(&entry)
        .output()
        .expect("the fresh run completes");
    assert!(fresh.status.success(), "{:?}", fresh.stderr);
    assert_eq!(
        String::from_utf8_lossy(&fresh.stdout).into_owned(),
        "0\n10\n20\n30\n40\n50\n",
        "the fresh run serves the edited dep source"
    );
}

/// A world-parked entry wakes at a watch window's pump: the entry's
/// accept parks (the dev session's VM installs the platform's reactor,
/// the `ds run` precedent) and the drive hands the window back, the
/// watch keeps its cadence beside the parked op — a refused reload
/// round reports while the accept stands — and the peer's late
/// connection wakes the entry, its answer crossing exactly the echo
/// round under `ds run`. The shape is the linux driver's own; a host
/// without one keeps the blocking accept twin.
#[cfg(target_os = "linux")]
#[test]
fn a_parked_accept_wakes_at_the_watch_windows_pump() {
    use std::net::TcpStream;

    /// A port with nothing bound on it: bind, note, drop.
    fn free_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        listener.local_addr().expect("bound address").port()
    }

    let dir = tempfile::tempdir().expect("a temp dir");
    let prog = dir.path().join("parked_accept.ds");
    for _ in 0..8 {
        let port = free_port();
        let source = format!(
            "fn main() {{\n  const l = net_listen(\"127.0.0.1\", {port})\n  match l {{\n    \
             timeout => println(\"bind failed\")\n    refused => println(\"bind failed\")\n    \
             addr_in_use => println(\"bind failed\")\n    reset => println(\"bind failed\")\n    \
             net_other {{ msg }} => println(\"bind failed\")\n    l => {{\n      \
             println(\"listening\")\n      const c = accept(l)\n      match c {{\n        timeout \
             => println(\"accept failed\")\n        refused => println(\"accept failed\")\n        \
             addr_in_use => println(\"accept failed\")\n        reset => println(\"accept \
             failed\")\n        net_other {{ msg }} => println(\"accept failed\")\n        _ => \
             println(\"accepted\")\n      }}\n    }}\n  }}\n}}\n"
        );
        swap_source(&prog, &source).expect("the source writes");
        let mut dev = Dev::spawn(&prog, 50);
        let listening = dev.line();
        if listening != "listening" {
            // a stolen port answers the bind's failure arm before the
            // park: re-pick
            assert!(
                listening.contains("bind failed"),
                "the first round prints or halts: {listening}"
            );
            dev.kill();
            continue;
        }
        // the entry parks on the accept; the watch keeps its cadence — a
        // refused reload round reports while the accept stands
        swap_source(&prog, "fn broken {\n").expect("the broken source writes");
        let diagnostic = dev.err();
        assert!(
            diagnostic.contains("DS"),
            "the refused round reports beside the parked accept: {diagnostic}"
        );
        let peer = TcpStream::connect(("127.0.0.1", port)).expect("the peer dials");
        assert_eq!(dev.line(), "accepted", "the window's pump wakes the accept");
        assert_eq!(
            dev.line(),
            "()",
            "the completed entry answers the unit word"
        );
        // the accepted connection owns its deinit at scope exit: a clean
        // close the dropped session proves
        drop(peer);
        dev.kill();
        return;
    }
    panic!("no free loopback port answered the bind");
}

/// An edit racing the round that declares a path dep still loads: the
/// declaring round re-resolves the graph, the watch set grows over the
/// dep directory (whose bytes join the composed read, so the gate
/// moves and the round's reconcile rides the growth into a pending
/// round), and the dep edit landing anywhere inside that round's
/// window — its own read through the rebuild and the pending round's
/// read alike — lands in the fresh compose the next reconcile reads.
/// The discriminator is the dep member the parked entry calls: the
/// edit lands while the entry parks on its accept, and the peer dials
/// only after the reload settled, so the wake's continuation calls
/// through the swapped slot and answers the edited body.
#[cfg(target_os = "linux")]
#[test]
fn a_dep_edit_inside_the_signal_rebuild_gap_still_loads() {
    use std::net::TcpStream;

    /// A port with nothing bound on it: bind, note, drop.
    fn free_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        listener.local_addr().expect("bound address").port()
    }

    for _ in 0..8 {
        let dir = tempfile::tempdir().expect("a temp dir");
        let cache = dir.path().join("store");
        let lib = dir.path().join("lib");
        std::fs::create_dir_all(&lib).expect("the lib dir creates");
        swap_source(lib.join("ds.pkg"), "name = \"@lib\"\nversion = \"1.2.0\"\n")
            .expect("the manifest writes");
        swap_source(lib.join("helper.ds"), lib_member("n * 2")).expect("the member writes");
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).expect("the root dir creates");
        swap_source(root.join("ds.pkg"), "name = \"app\"\nversion = \"0.1.0\"\n")
            .expect("the manifest writes");
        let entry = root.join("app.ds");
        // the entry imports the dep from the start, so the first round
        // refuses (no dep row yet) and the declaring round is the one
        // that grows the watch set; the accept parks the entry while
        // the edit lands, holding the gate-to-rebuild window open
        let port = free_port();
        let program = format!(
            "import @lib/helper (twice)\n\nfn main() -> int {{\n  println(\"linked\")\n  const l \
             = net_listen(\"127.0.0.1\", {port})\n  match l {{\n    timeout => \
             println(\"bind failed\")\n    refused => println(\"bind failed\")\n    addr_in_use => \
             println(\"bind failed\")\n    reset => println(\"bind failed\")\n    net_other {{ msg }} \
             => println(\"bind failed\")\n    l => {{\n      const c = accept(l)\n      match c \
             {{\n        timeout => println(\"accept failed\")\n        refused => \
             println(\"accept failed\")\n        addr_in_use => println(\"accept failed\")\n        \
             reset => println(\"accept failed\")\n        net_other {{ msg }} => \
             println(\"accept failed\")\n        _ => println(\"${{twice(21)}}\")\n      }}\n    }}\n  }}\n  \
             return 0\n}}\n"
        );
        swap_source(&entry, &program).expect("the source writes");

        let mut command = ds();
        command
            .env("DS_CACHE", &cache)
            .env_remove("DS_REGISTRY")
            .arg("dev")
            .arg(&entry);
        let mut dev = Dev::launch(command, 500, &[]);
        // the first round refuses the undeclared dep: the loop watches
        // and the declaring edit is the next change
        let diagnostic = dev.err();
        assert!(
            diagnostic.contains("@lib"),
            "the first round refuses the undeclared dep: {diagnostic}"
        );
        swap_source(
            root.join("ds.pkg"),
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@lib]\npath = \"../lib\"\n",
        )
        .expect("the declaring edit writes");
        assert_eq!(
            dev.line(),
            "linked",
            "the declaring round links the dep and spawns the entry"
        );
        // the edit lands inside the rebuild window: the drive holds it
        // on the accept park (one poll's reactor wait), the test
        // writes within that bound
        swap_source(lib.join("helper.ds"), lib_member("n * 10")).expect("the dep edit writes");
        // a stolen port answers the bind's failure arm at once, while a
        // bound listener stays quiet (the park owns stdout until the
        // dial): the two-second window tells the shapes apart without
        // touching the park
        match dev.stdout.recv_timeout(Duration::from_secs(2)) {
            Ok(line) if line == "bind failed" => {
                dev.kill();
                continue;
            },
            Ok(line) => panic!("unexpected stdout line beside the park: {line}"),
            Err(mpsc::RecvTimeoutError::Timeout) => {},
            Err(error) => panic!("the dev child died beside the park: {error:?}"),
        }
        // the peer dials past the window: the rebuild and its reconcile
        // read have run, so the wake's continuation calls through
        // whatever slot the loop holds by then
        thread::sleep(Duration::from_millis(800));
        let peer = TcpStream::connect(("127.0.0.1", port)).expect("the peer dials");
        assert_eq!(
            dev.line(),
            "210",
            "the edit inside the rebuild gap loads: the moved dep swaps before the call"
        );
        drop(peer);
        dev.kill();
        return;
    }
    panic!("no free loopback port answered the bind");
}

/// The dev session's shutdown door, end to end on the Linux host (the
/// signalfd door, the kill extern, and the 128+signum die split live
/// only there): a session serving a program that spawned a sleeper
/// through the process surface dies on SIGINT with the host's own exit
/// code, and the session's drop runs the process surface's
/// kill-and-reap — the sleeper never survives as an orphan. The
/// sleeper's pid rides a marker file the child itself writes at birth
/// (`echo $$`), the honest observable; every wait is bounded, no fixed
/// port, no sleep-dependent ordering — the marker's birth is the
/// spawn's own signal, and a pending signal cuts whatever window the
/// loop stands in.
#[cfg(target_os = "linux")]
mod shutdown_door {
    use std::{
        fs,
        process::{Child, ExitStatus, Stdio},
        thread,
        time::Duration,
    };

    use super::{Dev, WAIT, ds};

    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    const SIGINT: i32 = 2;

    /// Kill-on-drop guard: a failed assertion between spawn and the
    /// bounded exit never leaks the process.
    struct Guard {
        child: Child,
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// The sleeper the served program spawns: a shell script beside
    /// the watched source (written by the test, so the ds string holds
    /// no `$` — the interpolation hole grammar would refuse one), its
    /// pid riding the marker file at birth, then `exec sleep` keeping
    /// the same pid alive long past every bound here.
    fn sleeper_script(dir: &std::path::Path, marker: &std::path::Path) -> String {
        let script = dir.join("sleeper.sh");
        fs::write(
            &script,
            format!("echo $$ > {}\nexec sleep 120\n", marker.display()),
        )
        .expect("the sleeper script writes");
        script.to_string_lossy().replace('\\', "/")
    }

    /// The hot-loop serving program: one sleeper spawned through the
    /// process surface, then the entry parked forever at the spin
    /// loop's back edge — the kill, not the script, bounds the session.
    fn hot_program(script: &str) -> String {
        format!(
            "fn main() -> () {{\n  const p = proc_spawn(\"sh\", [\"{script}\"])\n  if p is io_err \
             {{\n    return\n  }}\n  var i = 0\n  while i < 1000000000 {{\n    i = i + 1\n  \
             }}\n}}\n",
        )
    }

    /// The single-shot serving program: the same spawn, then the entry
    /// parked on the sleeper's wait — the blocking drive a plain run's
    /// holds, no suspension rounds to observe the door through.
    fn parked_program(script: &str) -> String {
        format!(
            "fn main() -> () {{\n  const p = proc_spawn(\"sh\", [\"{script}\"])\n  if p is io_err \
             {{\n    return\n  }}\n  if wait(p) is int {{\n    exit(0)\n  }}\n}}\n",
        )
    }

    /// Polls until the marker file a spawned child wrote at birth
    /// exists, answering the pid it recorded.
    fn spawned_pid(marker: &std::path::Path) -> i32 {
        let deadline = std::time::Instant::now() + WAIT;
        while std::time::Instant::now() < deadline {
            if let Ok(text) = fs::read_to_string(marker)
                && let Ok(pid) = text.trim().parse::<i32>()
            {
                return pid;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("the served program never spawned its sleeper");
    }

    /// Polls until the pid's /proc entry is gone: the reap's honest
    /// observable (the kill-and-reap took the entry down whole — no
    /// zombie stands behind it).
    fn reaped(pid: i32) -> bool {
        let entry = format!("/proc/{pid}");
        let deadline = std::time::Instant::now() + WAIT;
        while std::time::Instant::now() < deadline {
            if !std::path::Path::new(&entry).exists() {
                return true;
            }
            thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// The child's exit status behind a wall bound: a poll loop, the
    /// bound failing the test (the guard's kill answers the leak)
    /// instead of hanging.
    fn exit_within(child: &mut Child) -> ExitStatus {
        let deadline = std::time::Instant::now() + WAIT;
        loop {
            if let Some(status) = child.try_wait().expect("the dev child's wait reads") {
                return status;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the dev child never exited within {WAIT:?}"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// SIGINT cuts the hot session: the door answers 128+signum (a
    /// default-disposition kill would carry no exit code at all), and
    /// the session's drop reaps the served program's spawned sleeper.
    #[test]
    fn a_sigint_cuts_the_hot_session_and_reaps_the_served_programs_children() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let marker = dir.path().join("sleeper.pid");
        let script = sleeper_script(dir.path(), &marker);
        let prog = dir.path().join("prog.ds");
        fs::write(&prog, hot_program(&script)).expect("the source writes");
        let mut dev = Dev::spawn(&prog, 100);
        // the marker's birth is the child's own signal: the served
        // program spawned it and the session stands mid-loop
        let pid = spawned_pid(&marker);
        // SAFETY: the pid belongs to the spawned dev loop alone
        let _ = unsafe { kill(i32::try_from(dev.child.id()).expect("a pid"), SIGINT) };
        let status = exit_within(&mut dev.child);
        assert_eq!(status.code(), Some(130), "the door answers 128+signum");
        assert!(
            reaped(pid),
            "the sleeper died with the session, never orphaned"
        );
    }

    /// SIGINT cuts the single-shot session at its blocking drive (the
    /// run face's own shape): the same door, the same reap.
    #[test]
    fn a_sigint_cuts_the_single_shot_session_at_its_blocking_drive() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let marker = dir.path().join("sleeper.pid");
        let script = sleeper_script(dir.path(), &marker);
        let prog = dir.path().join("prog.ds");
        fs::write(&prog, parked_program(&script)).expect("the source writes");
        let mut dev = Guard {
            child: ds()
                .arg("dev")
                .arg(&prog)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("the dev run spawns"),
        };
        let pid = spawned_pid(&marker);
        // SAFETY: the pid belongs to the spawned dev run alone
        let _ = unsafe { kill(i32::try_from(dev.child.id()).expect("a pid"), SIGINT) };
        let status = exit_within(&mut dev.child);
        assert_eq!(status.code(), Some(130), "the door answers 128+signum");
        assert!(
            reaped(pid),
            "the sleeper died with the session, never orphaned"
        );
    }
}
