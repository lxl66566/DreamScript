//! The REPL through the `ds` binary over piped stdin: one session binds a
//! linear resource, uses it in a later line, observes its deinit, drops
//! and resets it; one session pins the expression print (value, inferred
//! type, effect row); one session pins rejection and recovery (a syntax
//! error, an unknown name, a trap — each leaving the session usable) and
//! the `:` command refusals; one session runs a `#[derive(show)]`
//! declaration and calls the derived member — the check queries run over
//! the derive-expanded trees, so the call clears the check grain and the
//! run lowers through the analyzed query's own expanded trees; the trap
//! sessions pin the rollback's drain (a trapped line's own deinit
//! bindings fire exactly once, a parked binding moved into the trapped
//! call survives) and `:drop`'s refusals (a referenced binding or
//! declaration refuses and leaves the session answerable); one session
//! pins the rollback's line-scoped nursery teardown (a trapping line's
//! abandoned nursery dies with the rollback, so its never-entered
//! child never runs and the next install clears the recycled
//! slots); one session pins the container answers' house faces (a list,
//! a map in entry order, bytes the byte list, a tuple one line over its
//! layout, the parts' quoted strings, and a large container's explicit
//! elision marker) and a typed part's checked face (a char its code
//! point, a unit tag its case); one session pins the
//! lambda-then-declaration order (both
//! orders install: the synthesized lambda's name keys by its mint
//! ordinal, so a declaration shifting the table cannot rename the
//! staged word's function) and the banner's effect-row note; the reading
//! sessions pin the multi-line state (a raw string, a block comment, a
//! line an operator leaves open), the code-free no-op, and end of input
//! inside an open submission; the drop sessions pin the dead text's
//! re-spelling (a dropped binding stops blocking the constructor it
//! named, while a function's row still refuses and says why) and each
//! drop's own deinit; the transcript sessions pin the stream split
//! (answers and replies on stdout, the banner and every failure report
//! on stderr) and the failed rounds' exit status, and every ordering pin
//! reads one merged capture of both streams — the split put the two
//! sides on different pipes, and only a single stream compares an
//! ordering across them. The unix interrupt sessions pin the process's
//! Ctrl-C route by sending the signal itself: a raise inside a
//! submission's compute window abandons that round alone (rolled back a
//! trap's way, answered as no failure), and a raise with nothing
//! computing terminates the process through the signal's default
//! disposition, the way an unhandled Ctrl-C always did.

use std::{env, process::Command};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command
}

/// Runs one piped session and returns the merged transcript plus the
/// exit status. Both streams land in one append-mode file, so every
/// write joins at the shared end in the child's own write order — the
/// single-stream snapshot the ordering pins read, since the transcript
/// split puts diagnostics on stderr and the answers on stdout and two
/// separate captures cannot compare an ordering across them.
fn session(input: &str) -> (String, bool) {
    use std::io::Write as _;
    let dir = support::guarded_dir("ds-repl-session-");
    let path = dir.join("transcript.log");
    let stdout = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .expect("the transcript file opens");
    let stderr = stdout.try_clone().expect("the transcript handle clones");
    let mut child = ds()
        .arg("repl")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::from(stdout))
        .stderr(std::process::Stdio::from(stderr))
        .spawn()
        .expect("the binary spawns");
    child
        .stdin
        .as_mut()
        .expect("stdin pipes")
        .write_all(input.as_bytes())
        .expect("the input writes");
    let status = child.wait().expect("the session drains");
    let out = std::fs::read_to_string(&path).expect("the transcript reads");
    (out, status.success())
}

/// Runs one piped session and returns both streams plus the exit status
/// (the stream-membership assertions' runner).
fn session_streams(input: &str) -> (String, String, bool) {
    use std::io::Write;
    let mut child = ds()
        .arg("repl")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the binary spawns");
    child
        .stdin
        .as_mut()
        .expect("stdin pipes")
        .write_all(input.as_bytes())
        .expect("the input writes");
    let out = child.wait_with_output().expect("the session drains");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.success(),
    )
}

/// Asserts each fragment appears, in order, in the output.
fn in_order(output: &str, fragments: &[&str]) {
    let mut cursor = 0;
    for fragment in fragments {
        let found = output[cursor..]
            .find(fragment)
            .unwrap_or_else(|| panic!("missing `{fragment}` after byte {cursor} in:\n{output}"));
        cursor += found + fragment.len();
    }
}

/// A piped session renders no prompt on either read layer: the pipe's
/// stdout carries the session's own output, never terminal chrome, so a
/// script consuming it reads answers alone.
#[test]
fn a_piped_session_renders_no_prompt() {
    let (out, ok) = session("1 + 1\n{\n2\n}\n");
    assert!(ok, "the session exits cleanly: {out}");
    assert!(!out.contains(">>> "), "no prompt reaches the pipe: {out}");
    assert!(
        !out.contains("... "),
        "no continuation prompt reaches the pipe: {out}"
    );
    in_order(&out, &["2\n: int", "2\n: int"]);
}

/// The transcript splits: stdout carries the session's own output (the
/// answers, the program's prints, the `:`-command replies); stderr the
/// banner and every failure report — a piped consumer reads the answer
/// stream alone, the way `ds check` and `ds run` render theirs.
#[test]
fn the_transcript_splits_answers_from_diagnostics() {
    let (out, err, ok) = session_streams("1 + 1\nnope + 1\n2 + 2\n");
    assert!(!ok, "the rejected line reports in the status: {out}");
    assert!(
        out.contains("2\n: int"),
        "the answer stays on stdout: {out}"
    );
    assert!(
        out.contains("4\n: int"),
        "the next answer stays on stdout: {out}"
    );
    assert!(
        !out.contains("error["),
        "no diagnostic reaches stdout: {out}"
    );
    assert!(
        !out.contains("DreamScript repl"),
        "no banner reaches stdout: {out}"
    );
    assert!(
        err.contains("DreamScript repl"),
        "the banner rides stderr: {err}"
    );
    assert!(
        err.contains("error[DS2004]: unknown name `nope`"),
        "the diagnostic rides stderr: {err}"
    );
    assert!(!err.contains(": int"), "no answer reaches stderr: {err}");
}

/// A piped session reports its rounds' failures in the exit status (the
/// `ds check` rule): a clean session exits 0; a rejected line, a trap, a
/// refused drop, and an unknown command each exit 1.
#[test]
fn a_piped_session_reports_failed_rounds_in_its_status() {
    let (_, ok) = session("1 + 1\n2 + 2\n");
    assert!(ok, "a clean session exits cleanly");
    let (_, ok) = session("1 + 1\nnope + 1\n");
    assert!(!ok, "a rejected line reports in the status");
    let (out, ok) = session("1 / 0\n");
    assert!(!ok, "a trap reports in the status: {out}");
    assert!(
        out.contains("trap: division by zero"),
        "the trap report: {out}"
    );
    let (out, ok) = session("const a = 1\n:drop a\n:drop a\n");
    assert!(!ok, "a refused drop reports in the status: {out}");
    in_order(&out, &["dropped a", "no binding a in the session"]);
    let (out, ok) = session("1 + 1\n:wat\n");
    assert!(!ok, "an unknown command reports in the status: {out}");
    in_order(&out, &["2\n: int", "unknown command :wat"]);
}

/// A submission stays open while a literal is: a raw string spells across
/// lines, so its first line alone is never submitted (which used to report
/// the string as unterminated against the reader's own gap).
#[test]
fn a_multi_line_raw_string_submits_once() {
    let (out, ok) = session("const s = r\"abc\ndef\"\nprintln(s)\n");
    assert!(ok, "the session exits cleanly: {out}");
    assert!(!out.contains("error["), "no diagnostic: {out}");
    in_order(&out, &["s: string", "abc\ndef", ": ()"]);
}

/// A submission of comments and spacing alone carries no statement: it runs
/// nothing, so the next answer still reads the value its own statement
/// computed instead of the slot a desynced resume position left behind.
#[test]
fn a_comment_only_line_leaves_the_session_untouched() {
    let (out, ok) = session("1 + 1\n/* note */\n2 + 2\n");
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &["2\n: int", "4\n: int"]);
    assert!(
        !out.contains(": ()"),
        "the comment line answers no story: {out}"
    );
}

/// End of input inside an unfinished submission drops it: the session ends
/// clean with no diagnostic (the text is not a program, and running it
/// reports the session wrapper's own braces instead of the reader's gap)
/// and one stderr note says it did not run.
#[test]
fn end_of_input_inside_a_submission_exits_clean() {
    let (out, err, ok) = session_streams("const x = (\n");
    assert!(ok, "the session exits cleanly: {out}");
    assert!(!out.contains("error["), "no diagnostic: {out}");
    assert!(!out.contains("repl.ds"), "no source excerpt: {out}");
    assert!(
        err.contains("unfinished submission"),
        "the stderr note names the gap: {err}"
    );
}

#[test]
fn a_declaration_after_a_lambda_installs_and_the_reverse_order_does_too() {
    // The order pin: a statement lambda's staged word keys a synthesized
    // function whose name keys by its mint ordinal inside `main`, and a
    // declaration block inserted ahead of `main` shifts the table index
    // while the ordinal replays — the swap's staged-word re-check finds
    // the same name plus layout at the moved index and re-keys in place,
    // so both orders install and every later line answers on the parked
    // word.
    let (out, ok) =
        session("const add = (a: int, b: int) => a+b\nfn f() -> int { 5 }\nadd(1, 2)\n1 + 1\n");
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &[
        "its effect row",
        "add: fn(int, int) -> int",
        "f: fn() -> int",
        "3\n: int",
        "2\n: int",
    ]);
    assert!(
        !out.contains("installing the session module failed"),
        "the declaration round installs over the parked lambda word: {out}"
    );
    let (out, ok) =
        session("fn f() -> int { 5 }\nconst add = (a: int, b: int) => a+b\nf()\nadd(1, 2)\n");
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &[
        "f: fn() -> int",
        "add: fn(int, int) -> int",
        "5\n: int",
        "3\n: int",
    ]);
    assert!(
        !out.contains("installing the session module failed"),
        "{out}"
    );
}

#[test]
fn session_binds_drops_and_resets_a_linear_resource() {
    // The resumed frame: the binding lives in the parked frame (no deinit
    // at the binding line — the scope never exits between submissions),
    // `:drop` fires the deinit exactly once at the drop, the dropped name
    // is gone, and `:reset` clears the session. A use line keeps its
    // reference, so the drop of a used binding refuses (the later test).
    let (out, ok) = session(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\nconst \
         r = res { id: 7 }\n:drop r\nr\n:reset\n1 + 1\n",
    );
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "DreamScript repl",
        "res declared",
        "r: res\n~ pure",
        "dying 7\ndropped r",
        "error[DS2004]: unknown name `r`",
        "session reset",
        "2\n: int\n~ trap",
    ]);
    assert_eq!(
        out.matches("dying 7").count(),
        1,
        "the deinit fires exactly once, at the drop — never at the binding line, never again \
         after: {out}"
    );
}

#[test]
fn side_effects_run_once_across_submissions() {
    // The pin of the resumed frame: a print in submission 1 prints once
    // across submissions 2..n — prior statements never re-run — and each
    // later submission's own print fires exactly its own once.
    let (out, ok) = session(concat!(
        "println(\"first\")\n",
        "1 + 1\n",
        "const x = 5\n",
        "println(\"second\")\n",
        "x + 1\n",
        "2 + 2\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    assert_eq!(
        out.matches("first").count(),
        1,
        "one print, one firing: {out}"
    );
    assert_eq!(
        out.matches("second").count(),
        1,
        "one print, one firing: {out}"
    );
    in_order(&out, &[
        "first", "2\n: int", "x: int", "second", "6\n: int", "4\n: int",
    ]);
}

#[test]
fn the_session_end_runs_the_surviving_deinits() {
    // The scope exit at end of input: the surviving binding's deinit
    // fires there, the dropped binding's fired exactly once at its drop,
    // and neither fires twice.
    let (out, ok) = session(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"bye ${self.id}\") }\n}\n",
        "const a = res { id: 1 }\n",
        "const b = res { id: 2 }\n",
        ":drop a\n",
        "2 + 2\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &[
        "a: res",
        "b: res",
        "bye 1\ndropped a",
        "4\n: int",
        "bye 2",
    ]);
    assert_eq!(
        out.matches("bye 1").count(),
        1,
        "the drop fires once: {out}"
    );
    assert_eq!(
        out.matches("bye 2").count(),
        1,
        "the scope exit fires once: {out}"
    );
}

#[test]
fn a_trap_leaves_the_live_frame_consistent() {
    // A trapping line never commits and the frame does not advance: the
    // prior binding still reads, the trapped line is gone from the
    // session, and the corrected resubmission runs.
    let (out, ok) = session(concat!("const x = 10\n", "1 / 0\n", "x + 5\n", "6 / 2\n",));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "x: int",
        "trap: division by zero",
        "15\n: int",
        "3\n: int",
    ]);
}

/// The trapped line's own deinit-carrying bindings die their one death at
/// the rollback's drain: a temp the failed statement established and a
/// callee local kept by the interrupted frame both fire their hooks
/// exactly once when the trap releases them (the report prints first),
/// while the parked binding survives untouched and fires only at the
/// session end — nothing fires twice.
#[test]
fn a_trapped_lines_own_deinits_fire_once_at_the_rollback() {
    let (out, ok) = session(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n",
        "fn inner() -> int {\nconst u = res { id: 3 }\n1 / 0\n}\n",
        "const r = res { id: 1 }\n",
        "{\nconst t = res { id: 2 }\n1 / 0\n}\n",
        "inner()\n",
        "r.id\n",
    ));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "r: res",
        "trap: division by zero",
        "dying 2",
        "trap: division by zero",
        "dying 3",
        "1\n: int",
    ]);
    assert_eq!(
        out.matches("dying 1").count(),
        1,
        "the parked binding fires exactly once, at the session end: {out}"
    );
    assert_eq!(
        out.matches("dying 2").count(),
        1,
        "the trapped temp fires exactly once: {out}"
    );
    assert_eq!(
        out.matches("dying 3").count(),
        1,
        "the trapped callee local fires exactly once: {out}"
    );
}

/// A value the parked frame still holds through its binding survives a
/// trapped consuming call: the rollback releases the hand-off count
/// without firing the hook (the value's real death — a later read's
/// line, the session end, or a `:drop` — fires it exactly once).
#[test]
fn a_parked_binding_moved_into_a_trapped_call_survives() {
    let (out, ok) = session(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n",
        "fn boom(x: res) -> int {\nx.id / 0\n}\n",
        "const r = res { id: 5 }\n",
        "boom(r)\n",
        "r.id\n",
    ));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "boom: fn(res) -> int",
        "r: res",
        "trap: division by zero",
        "5\n: int",
        "dying 5",
    ]);
    assert_eq!(
        out.matches("dying 5").count(),
        1,
        "the moved binding fires exactly once, at the session end: {out}"
    );
}

/// A trapped line's abandoned nursery tears down with the rollback: the
/// never-entered child's line never prints (nothing drives it), the
/// trapped block's own binding fires its deinit exactly once at each
/// rollback's drain, and the slots recycle — the retried trap reopens
/// its nursery over the torn slot and tears it down again, and the
/// next round's healthy nursery block joins its child exactly as a
/// fresh line would. The machinery pin (the slot states and the
/// recycling) lives in ds-vm's trapped_nursery_release suite.
#[test]
fn a_trapped_lines_abandoned_nursery_tears_down_at_the_rollback() {
    let (out, ok) = session(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n",
        "const r = res { id: 1 }\n",
        "{\nconst t = res { id: 2 }\nnursery {\nspawn { println(\"never\") }\n1 / 0\n}\n}\n",
        "{\nconst t = res { id: 3 }\nnursery {\nspawn { println(\"never\") }\n1 / 0\n}\n}\n",
        "nursery {\nspawn { println(\"ran\") }\n}\n",
        "r.id\n",
    ));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "r: res",
        "trap: division by zero",
        "dying 2",
        "trap: division by zero",
        "dying 3",
        "ran",
        "1\n: int",
        "dying 1",
    ]);
    assert_eq!(
        out.matches("never").count(),
        0,
        "the never-entered children's lines never run: {out}"
    );
    assert_eq!(
        out.matches("dying 2").count(),
        1,
        "the first trapped block's binding fires exactly once, at its rollback: {out}"
    );
    assert_eq!(
        out.matches("dying 3").count(),
        1,
        "the retried trap's binding fires exactly once, at its own rollback: {out}"
    );
    assert_eq!(
        out.matches("dying 1").count(),
        1,
        "the parked binding fires exactly once, at the session end: {out}"
    );
}

/// `:drop` of a declaration a surviving line still references refuses and
/// leaves the session answerable: the block leaves at once when nothing
/// references it (no frame words exist to release), and the referencing
/// line would otherwise poison every later submission's check.
#[test]
fn a_referenced_declaration_refuses_its_drop_and_the_session_continues() {
    let (out, ok) = session(concat!(
        "fn twice(x: int) -> int { x * 2 }\n",
        "const a = twice(21)\n",
        ":drop twice\n",
        "1 + 1\n",
    ));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "twice: fn(int) -> int",
        "a: int",
        "cannot drop twice: `const a = twice(21)` still references it",
        "2\n: int",
    ]);
    assert!(
        !out.contains("error["),
        "the refused drop reports no diagnostic: {out}"
    );

    // a declaration nothing references leaves the session at once: the
    // statement naming it next is the one that reports
    let (out, ok) = session(concat!(
        "fn f() -> int { 5 }\n",
        ":drop f\n",
        "f(1)\n",
        "1 + 1\n",
    ));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "f: fn() -> int",
        "dropped f",
        "error[DS2004]: unknown name `f`",
        "2\n: int",
    ]);
}

#[test]
fn a_referenced_binding_refuses_its_drop_and_the_session_continues() {
    // A name other lines reference cannot die textually — the referencing
    // line would poison every later submission's check — so the drop
    // names it and stays; an alias's drop renames only (the value lives
    // with its owner, which still reads afterwards).
    let (out, ok) = session(concat!(
        "const a = 21\n",
        "const b = a\n",
        ":drop a\n",
        ":drop b\n",
        "a + 1\n",
    ));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "a: int",
        "b: int",
        "cannot drop a: `const b = a` still references it",
        "b holds no live words of its own (a constant or an alias)\ndropped b",
        "22\n: int",
    ]);
}

/// A drop that empties a line frees the declaration that line named: the
/// dead text is re-spelled to the fresh name the drop leaves behind, so a
/// constructor's block still serves it while the declared name is gone
/// (the report answers `declared` for it and the next use is an unknown
/// name), and the session keeps answering.
#[test]
fn a_dropped_binding_stops_blocking_the_declaration_it_named() {
    let (out, ok) = session(concat!(
        "struct res {\n  id: int\n}\n",
        "const r = res { id: 7 }\n",
        ":drop r\n",
        ":drop res\n",
        "res { id: 1 }\n",
        "1 + 1\n",
    ));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "res declared",
        "r: res",
        "dropped r",
        "dropped res",
        "error[DS2004]: unknown struct `res`",
        "2\n: int",
    ]);
    assert!(
        !out.contains("installing the session module failed"),
        "the renamed block rides the swap's content identity: {out}"
    );
}

/// A function's module row cannot leave while the parked frame holds a
/// call site keyed to it (the swap would misroute that site), so that
/// drop refuses up front and names the constraint instead of leaving the
/// next round to break the session later.
#[test]
fn a_dropped_functions_row_keeps_the_session_answerable() {
    let (out, ok) = session(concat!(
        "fn twice(x: int) -> int { x * 2 }\n",
        "const a = twice(21)\n",
        ":drop a\n",
        ":drop twice\n",
        "1 + 1\n",
    ));
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "a: int",
        "dropped a",
        "cannot drop twice: `const __repl_dropped_1 = twice(21)` still spells it",
        ":reset clears the session",
        "2\n: int",
    ]);
    assert!(
        !out.contains("installing the session module failed"),
        "the refused drop never poisons the next install: {out}"
    );
}

/// Two deinit-carrying bindings dropped in a row fire each hook at its own
/// drop: the `:drop` placement record keys on the statement position and
/// the binder's name, since the first drop's rename shifts every later
/// span and a span-keyed record would lose the second binding's words.
#[test]
fn each_dropped_binding_fires_its_own_deinit() {
    let (out, ok) = session(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n",
        "const a = res { id: 1 }\n",
        "const b = res { id: 2 }\n",
        ":drop a\n",
        ":drop b\n",
        "2 + 2\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &[
        "a: res",
        "b: res",
        "dropped a",
        "dying 2\ndropped b",
        "4\n: int",
    ]);
    assert_eq!(
        out.matches("dying 1").count(),
        1,
        "the first drop's hook fires once: {out}"
    );
    assert_eq!(
        out.matches("dying 2").count(),
        1,
        "the second drop's hook fires once: {out}"
    );
    assert!(
        !out.contains("holds no live words"),
        "both bindings own frame words: {out}"
    );
}

/// A line an operator leaves open keeps reading: its right-hand side is the
/// next line's, so `const x =` itself never refuses to parse.
#[test]
fn an_open_tail_asks_for_the_rest_of_the_line() {
    let (out, ok) = session("const x =\n6 * 7\nx + 1\n");
    assert!(ok, "the session exits cleanly: {out}");
    assert!(!out.contains("error["), "no diagnostic: {out}");
    in_order(&out, &["x: int", "43\n: int"]);

    let (out, ok) = session("1 +\n2\n");
    assert!(ok, "the session exits cleanly: {out}");
    assert!(!out.contains("error["), "no diagnostic: {out}");
    in_order(&out, &["3\n: int"]);
    // a closed statement ends on its own line
    let (out, ok) = session("1 + 1\n2\n");
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &["2\n: int", "2\n: int"]);
}

#[test]
fn expression_prints_value_type_and_effect_row() {
    // The tail expression's value, its inferred type, and its own effect
    // row (the per-span table): int arithmetic traps on overflow, a
    // println line is unit-typed and world-effecting — and the second
    // line's row stays the tail's own `world`, not the session row
    // `trap | world` the earlier statement widens `main` to.
    let (out, ok) = session("1 + 2\nprintln(\"hi\")\n");
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &["3\n: int\n~ trap", "hi\n: ()\n~ world"]);
}

#[test]
fn errors_reject_the_line_and_the_session_recovers() {
    // A syntax error, an unknown name, and a trap each print through the
    // ordinary diagnostic pipeline (or the trap reporter), keep the line
    // out of the session, and the next line runs clean. Unknown `:` words
    // and `:drop` misspellings refuse with a usage line.
    let (out, ok) =
        session("let broken = 5\n1 + 1\nnope + 1\n2 + 2\n1 / 0\n3 + 3\n:wat\n:drop ghost\n:drop\n");
    assert!(!ok, "the session reports its failed rounds: {out}");
    in_order(&out, &[
        "error[DS1001]",
        "2\n: int",
        "error[DS2004]: unknown name `nope`",
        "4\n: int",
        "trap: division by zero",
        "6\n: int",
        "unknown command :wat (commands: :quit, :drop <name>, :reset)",
        "no binding ghost in the session",
        "usage: :drop <name>",
    ]);
}

/// A rolled-back round's diagnostics never replay into the next
/// failing round's report: each failing round's check prints its own
/// diagnostics over its own trial text alone — the rollback restored
/// the session text, and the next report's snippets spell that text,
/// never a line a rollback removed. The committing round between keeps
/// its answer reporting and shifts the next report's addressing with
/// the session it joined.
#[test]
fn a_rolled_back_rounds_diagnostics_stay_out_of_the_next_report() {
    let (out, ok) = session("const t = (1, \"x\")\nt.@\nt.bad\n");
    assert!(!ok, "the failed rounds report in the status: {out}");
    assert_eq!(
        out.matches("error[DS1001]").count(),
        1,
        "the parse refusal prints once, in its own round: {out}"
    );
    assert_eq!(
        out.matches("const __repl_ans = (t.@)").count(),
        1,
        "the removed line's snippet never replays: {out}"
    );
    assert_eq!(
        out.matches("error[DS2001]").count(),
        1,
        "the second round's report carries its own diagnostic: {out}"
    );
    in_order(&out, &[
        "const __repl_ans = (t.@)",
        "error[DS2001]: `(int, string)` has no field `bad`",
        "const __repl_ans = (t.bad)",
    ]);

    // a committing round between the failures: its answer lands and the
    // next failing report addresses the session it joined (line 4)
    let (out, ok) = session("const t = (1, \"x\")\nt.@\n7\nt.bad\n");
    assert!(!ok, "the failed rounds report in the status: {out}");
    assert_eq!(out.matches("error[DS1001]").count(), 1, "{out}");
    assert_eq!(out.matches("error[DS2001]").count(), 1, "{out}");
    in_order(&out, &["7\n: int", "repl.ds:4:23"]);
}

#[test]
fn a_derived_members_call_checks_and_runs_in_a_session() {
    // The member's call clears the expansion-aware check grain and runs
    // through the synthesized impl body, printing the construction
    // spelling of the value.
    let (out, ok) = session(concat!(
        "#[derive(show)] struct point { x: int, y: int }\n",
        "const p = point { x: 1, y: 2 }\n",
        "println(p.show())\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &[
        "point declared",
        "p: point\n~ pure",
        "point { x: 1, y: 2 }\n: ()\n~ world",
    ]);
}

#[test]
fn a_derived_declaration_lowers_through_the_analyzed_query() {
    // A `#[derive(show)]` declaration joins the session as a declaration
    // block and the line still runs: the run path lowers the analyzed
    // bundle's own expanded trees, where the consumed attribute became
    // an ordinary impl item — an attribute reaching the lowering pass
    // unexpanded is the misuse lowering refuses.
    let (out, ok) = session(concat!(
        "#[derive(show)] struct point { x: int, y: int }\n",
        "const p = point { x: 1, y: 2 }\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &["point declared", "p: point\n~ pure"]);
}

/// A multi-word answer prints its whole span: the tuple's construction
/// face over the type's own layout — one line, every part its own,
/// never a head-word truncation.
#[test]
fn a_multi_word_answer_prints_its_whole_span() {
    let (out, ok) = session("(1, true)\n");
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &["(1, true)\n: (int, bool)"]);
}

/// `:drop` renames only the binding-name token: a name that is a
/// substring of the `const`/`var` head (`n` in `const`, `a` in `var`)
/// used to capture the keyword itself and poison every later line.
#[test]
fn drop_renames_the_binding_name_token_only() {
    let (out, ok) = session(concat!(
        "const n = 5\n",
        "var a = 1\n",
        ":drop n\n",
        ":drop a\n",
        "1 + 1\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &[
        "n: int",
        "a: int",
        "dropped n",
        "dropped a",
        "2\n: int",
    ]);
}

/// Runs one program text through `ds run` and answers its stdout: the
/// differential twin of a REPL session's own prints.
fn run_stdout(source: &str) -> String {
    let dir = support::guarded_dir("ds-repl-diff-");
    let path = dir.join("twin.ds");
    std::fs::write(&path, source).expect("the twin source writes");
    let output = ds()
        .arg("run")
        .arg(path.as_os_str())
        .env("DS_CACHE", dir.join("cache").as_os_str())
        .output()
        .expect("the ds binary runs");
    let out = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "the twin runs (stderr: {})",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::remove_file(&path).expect("the twin source removes");
    out
}

/// The program's own print lines: the differential surface.
fn program_lines(out: &str, stems: &[&str]) -> Vec<String> {
    out.lines()
        .filter(|line| stems.iter().any(|stem| line.starts_with(stem)))
        .map(str::to_owned)
        .collect()
}

/// A session holding a deinit-carrying binding accepts its next
/// declaration round: the growing file's deinit entries append right
/// after their own items, so the parked row's drop sites keep naming
/// them at stable indices and the install passes — the program's prints
/// staying byte-identical to a fresh `ds run` of the same text (the
/// twin scopes the binding in a block, the ordinary-mode spelling of
/// the session's own end-scoped death).
#[test]
fn a_deinit_binding_session_accepts_its_next_declaration_round() {
    let (out, ok) = session(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"bye ${self.id}\") }\n}\n",
        "const r = res { id: 1 }\n",
        "fn f(x: int) -> int { x * 2 }\n",
        "println(\"forty:${f(21)}\")\n",
        "println(\"rid:${r.id}\")\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    assert!(
        !out.contains("installing the session module failed"),
        "the declaration round installs over the parked frame: {out}"
    );
    in_order(&out, &[
        "res declared",
        "r: res",
        "f: fn(int) -> int",
        "forty:42",
        "rid:1",
        "bye 1",
    ]);
    let twin = run_stdout(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"bye ${self.id}\") }\n}\n",
        "fn f(x: int) -> int { x * 2 }\n",
        // the twin hardcodes the field read's answer: an ordinary-mode
        // field read of an affine struct is the consuming hand-off, so
        // the session's end-scoped death needs the value unread past
        // its print (the block's scope end standing in for the session
        // end, the `0` tail keeping the println off main's native tail)
        "fn main() {\n{\nconst r = res { id: 1 \
         }\nprintln(\"forty:${f(21)}\")\nprintln(\"rid:1\")\n}\n0\n}\n",
    ));
    assert_eq!(
        program_lines(&out, &["forty:", "rid:", "bye "]),
        program_lines(&twin, &["forty:", "rid:", "bye "]),
        "the session's own prints stay byte-identical to the fresh run"
    );
}

/// A `var` re-assigned in a round fires the replaced value's deinit
/// exactly once at each death and the frame's final content at the
/// session end — the same fired set a fresh `ds run` produces through
/// the ordinary exit drops: the store's re-registration re-establishes
/// the establishment band the old content's drop spent.
#[test]
fn a_reassigned_vars_replaced_value_fires_its_deinit_like_a_fresh_run() {
    let (out, ok) = session(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n",
        "var x = res { id: 1 }\n",
        "x = res { id: 2 }\n",
        "x = res { id: 3 }\n",
        "println(\"keep:${x.id}\")\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    assert_eq!(
        out.matches("dying 1").count(),
        1,
        "the first fires once: {out}"
    );
    assert_eq!(
        out.matches("dying 2").count(),
        1,
        "the second fires once: {out}"
    );
    assert_eq!(
        out.matches("dying 3").count(),
        1,
        "the third fires once: {out}"
    );
    in_order(&out, &["dying 1", "dying 2", "keep:3", "dying 3"]);
    let twin = run_stdout(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n",
        // the twin hardcodes the read's answer and tails with `0`: the
        // session's keep print must not ride main's native tail (which
        // abandons the exit drops) and its read of the live binding is
        // the pinned mode's borrow, not the ordinary hand-off
        "fn main() {\nvar x = res { id: 1 }\nx = res { id: 2 }\nx = res { id: 3 \
         }\nprintln(\"keep:3\")\n0\n}\n",
    ));
    assert_eq!(
        program_lines(&out, &["dying ", "keep:"]),
        program_lines(&twin, &["dying ", "keep:"]),
        "the session's fired set matches the fresh run byte for byte"
    );
}

/// A `var` re-assigned inside a loop (the rollover shape: the carried
/// claim survives the back-edge join, each iteration's store firing the
/// content it replaces) fires every content's deinit exactly once, the
/// final one at the session end — matching a fresh `ds run` through the
/// ordinary exit drops.
#[test]
fn a_loop_rollovers_replaced_values_fire_like_a_fresh_run() {
    let (out, ok) = session(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n",
        "var x = res { id: 1 }\n",
        "var i = 0\n",
        "while i < 2 {\nx = res { id: i + 10 }\ni = i + 1\n}\n",
        "x.id\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &["dying 1", "dying 10", "11\n: int", "dying 11"]);
    assert_eq!(
        out.matches("dying ").count(),
        3,
        "each content fires once: {out}"
    );
    let twin = run_stdout(concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}\n",
        "fn main() {\nvar x = res { id: 1 }\nvar i = 0\nwhile i < 2 {\nx = res { id: i + 10 }\ni \
         = i + 1\n}\n0\n}\n",
    ));
    assert_eq!(
        program_lines(&out, &["dying "]),
        program_lines(&twin, &["dying "]),
        "the session's fired set matches the fresh run byte for byte"
    );
}

/// One line event off a piped child's stdout: a detached reader thread
/// per pipe, so the assertions never block on a quiet pipe.
#[cfg(target_os = "linux")]
fn line_channel(pipe: impl std::io::Read + Send + 'static) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufRead::lines(std::io::BufReader::new(pipe)) {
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

/// A parked submission wakes at the pump between the host's reads: the
/// submission's sleep parks its frame (the session's VM installs the
/// platform's reactor, the `ds run` precedent), the prompt returns and
/// stays silent while the host blocks on stdin — the deadline fires
/// with nothing pumping — and the next line's pass pumps the seam
/// first, the expired deadline waking the parked fiber exactly `ds
/// run`'s executor would: the submission's remaining prints land ahead
/// of the line just read. The shape is the linux driver's own; a host
/// without one keeps the blocking sleep twin, the submission never
/// parking.
#[cfg(target_os = "linux")]
#[test]
fn a_parked_sleep_submission_wakes_at_the_next_reads_pump() {
    use std::{io::Write as _, process::Stdio, sync::mpsc::Receiver, thread, time::Duration};
    let mut child = ds()
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary spawns");
    let mut stdin = child.stdin.take().expect("stdin pipes");
    let stdout = child.stdout.take().expect("stdout pipes");
    let lines: Receiver<String> = line_channel(stdout);
    let mut seen: Vec<String> = Vec::new();
    let mut next_line = |stem: &str| {
        let line = lines
            .recv_timeout(Duration::from_secs(90))
            .unwrap_or_else(|_| panic!("no `{stem}` line within 90s"));
        seen.push(line.clone());
        line
    };
    // the sleeping submission: one print before the park, one after
    stdin
        .write_all(b"{\nprintln(\"before\")\nsleep(200000000)\nprintln(\"after\")\n}\n")
        .expect("the submission writes");
    stdin.flush().expect("the submission flushes");
    // the banner rides stderr (nulled here): stdout opens with the
    // submission's own print
    let before = next_line("before");
    assert!(
        before.contains("before"),
        "the submission prints before the park: {before}"
    );
    // the sleep's 200ms deadline fires while the host blocks on stdin:
    // no pump runs, so the parked submission's tail cannot print
    thread::sleep(Duration::from_millis(600));
    assert!(
        lines.try_recv().is_err(),
        "the parked submission stays silent while the host blocks on stdin"
    );
    // the read's pass pumps the seam first: the expired deadline wakes
    // the submission, its tail landing ahead of the line just read
    stdin.write_all(b"1 + 1\n").expect("the line writes");
    stdin.flush().expect("the line flushes");
    let woken = next_line("after");
    assert!(
        woken.contains("after"),
        "the pump wakes the submission: {woken}"
    );
    // the landing's report (the unit type, the effect row) prints ahead
    // of the line the read just answered
    let unit = next_line(": ()");
    assert!(
        unit.contains(": ()"),
        "the landing reports its story: {unit}"
    );
    let row = next_line("~");
    assert!(
        row.starts_with('~'),
        "the landing reports its effect row: {row}"
    );
    let answer = next_line("2");
    assert!(
        answer.contains('2'),
        "the new line runs after the landing: {answer}"
    );
    drop(stdin);
    let status = child.wait().expect("the session drains");
    assert!(status.success(), "the session exits cleanly");
    assert_eq!(
        seen.iter().filter(|line| line.contains("after")).count(),
        1,
        "the parked submission's tail prints exactly once: {seen:?}"
    );
}

/// A spawned session whose drop kills it: a pin that panics mid-compute
/// must not leave a `ds repl` computing behind.
#[cfg(unix)]
struct SessionChild(std::process::Child);

#[cfg(unix)]
impl Drop for SessionChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Spawns one piped session writing both streams into `path`: the merged
/// transcript the ordering pins read.
#[cfg(unix)]
fn spawn_session(path: &std::path::Path) -> (SessionChild, std::process::ChildStdin) {
    let stdout = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .expect("the transcript file opens");
    let stderr = stdout.try_clone().expect("the transcript handle clones");
    let mut child = ds()
        .arg("repl")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::from(stdout))
        .stderr(std::process::Stdio::from(stderr))
        .spawn()
        .expect("the binary spawns");
    let stdin = child.stdin.take().expect("stdin pipes");
    (SessionChild(child), stdin)
}

/// Waits until `needle` reaches the transcript, or panics with the text
/// read so far: the pin's synchronisation with the child's own output.
#[cfg(unix)]
fn await_transcript(path: &std::path::Path, needle: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if text.contains(needle) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "`{needle}` never reached the transcript: {text}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Sends one Ctrl-C to the session, the way a terminal would.
#[cfg(unix)]
fn interrupt(child: &SessionChild) {
    let status = Command::new("kill")
        .arg("-INT")
        .arg(child.0.id().to_string())
        .status()
        .expect("kill runs");
    assert!(status.success(), "the signal delivers");
}

/// A piped session has no terminal to render a prompt, and its Ctrl-C
/// route is the process's own: a raise while a submission computes
/// abandons exactly that submission (the drive's quanta door reads the
/// handler's flag as `Trap::Interrupt`, the round rolls back a trap's
/// way), the session survives and answers the next submission, and the
/// raise is no failure — the process exits clean. The pin drives the
/// signal itself, so no real terminal is involved.
#[cfg(unix)]
#[test]
fn an_interrupt_abandons_a_computing_submission() {
    use std::io::Write as _;
    let dir = support::guarded_dir("ds-repl-interrupt-");
    let path = dir.join("transcript.log");
    let (mut child, mut stdin) = spawn_session(&path);
    // the print lands inside the same submission's compute window the
    // loop never leaves: the child's own write order is the
    // synchronisation, so no sleep guesses when to raise
    stdin
        .write_all(b"println(\"spinning\")\nwhile true {\n}\n2 + 2\n")
        .expect("the submission writes");
    stdin.flush().expect("the submission flushes");
    await_transcript(&path, "spinning");
    interrupt(&child);
    // the queued line remains: the interrupted round rolls back, and the
    // next submission answers
    drop(stdin);
    let exit = child.0.wait().expect("the session drains");
    let out = std::fs::read_to_string(&path).expect("the transcript reads");
    assert!(
        exit.success(),
        "an interrupted round is not a failure: {out}"
    );
    in_order(&out, &[
        "spinning",
        "^C the submission was interrupted",
        "4\n: int",
    ]);
}

/// The container answers render the house faces the show machinery
/// spells: a list its elements, a map its rows in entry order (the
/// string keys the quoted part face), bytes the byte list, a tuple one
/// line over the type's own layout, the strings inside parts quoted and
/// a nested tuple one part — and a very large container elides with an
/// explicit marker instead of flooding the terminal. The type lines
/// spell as ever.
#[test]
fn the_container_answers_render_the_house_faces() {
    let (out, ok) = session(concat!(
        "[1, 2, 3]\n",
        "[\"a\", \"b\"]\n",
        "[[1], [2]]\n",
        "var m = map[string, int]()\n",
        "m.set(\"k\", 1)\n",
        "m.set(\"b\", 2)\n",
        "m\n",
        "bytes_of([b'a', b'b'])\n",
        "(1, \"a\", (2, none))\n",
        "var xs = list[int]()\n",
        "for i in 0..30 { xs.push(i) }\n",
        "xs\n",
    ));
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &[
        "[1, 2, 3]\n: list[int]",
        "[\"a\", \"b\"]\n: list[string]",
        "[[1], [2]]\n: list[list[int]]",
        "{\"k\": 1, \"b\": 2}\n: map[string, int]",
        "bytes[97, 98]\n: bytes",
        "(1, \"a\", (2, none))\n: (int, string, (int, none))",
        "[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, ... +10 more]\n: \
         list[int]",
    ]);
}

/// A part the type names renders the checked face: a `char` part its
/// code point, a unit-tag part the case the type spells when the tag
/// table answers nothing.
#[test]
fn a_typed_part_renders_the_checked_face() {
    let (out, ok) = session("('x', 1)\n(none, 1)\n");
    assert!(ok, "the session exits cleanly: {out}");
    in_order(&out, &["(x, 1)\n: (char, int)", "(none, 1)\n: (none, int)"]);
}

/// Ctrl-C with nothing computing takes the signal's default effect: the
/// window is closed, so the handler resets the disposition and
/// re-raises, and the blocked pipe read dies with the process — a piped
/// session stays ^C-killable at its prompt and during `:` commands, the
/// state before the route ever installed.
#[cfg(unix)]
#[test]
fn an_interrupt_at_the_prompt_terminates_the_piped_session() {
    let dir = support::guarded_dir("ds-repl-prompt-interrupt-");
    let path = dir.join("transcript.log");
    let (mut child, stdin) = spawn_session(&path);
    // the banner follows the route's install, so the raise reaches the
    // handler instead of a process still booting
    await_transcript(&path, "DreamScript repl");
    interrupt(&child);
    drop(stdin);
    let exit = child.0.wait().expect("the session drains");
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&exit),
        Some(2),
        "the default disposition ends the process: {exit}"
    );
    let out = std::fs::read_to_string(&path).expect("the transcript reads");
    assert!(!out.contains("^C"), "no round was interrupted: {out}");
    assert!(
        !out.contains("2\n: int"),
        "no submission answers past the raise: {out}"
    );
}
