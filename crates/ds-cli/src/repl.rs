//! The `ds repl` subcommand: an interactive read-eval-print loop over the
//! in-process pipeline with a persistent session.
//!
//! # Session model
//!
//! The session is one growing module. Declaration submissions (`fn`,
//! `struct`, ...) append verbatim as their own `##` blocks ahead of the
//! REPL-owned `fn main` block; statement and expression submissions
//! append verbatim as `main`'s statements — the only scope where a later
//! line both sees an earlier line's bindings and the block's tail
//! returns the last submission's value. The layout keeps the plan's
//! function table append-stable for statement runs: a statement's
//! synthesized functions mint inside `main`, after every entry the
//! parked frame already holds, so a live direct-call site's keyed index
//! keeps naming its function. A declaration submission still inserts
//! ahead of `main` and shifts the table, but a synthesized lambda's
//! name keys by its mint ordinal inside the enclosing body — the plan
//! replays the ordinal on every replan — so the swap's staged-word
//! re-check finds the same name plus layout at the moved index and
//! re-keys in place, and a declaration installs exactly like a
//! statement. An expression submission lowers as
//! the initializer
//! of one synthesized answer binding (`const __repl_ans = (<it>)`)
//! followed by the binding's name as the tail: the wrapper keeps every
//! component stock, gives `main` a single exit (the answer's `RET`), and
//! forces the value-position lowering that no tail call can replace.
//!
//! Every submission re-runs the memoized queries over the whole session
//! text through one query database the session owns across submissions
//! (the check passes are package-grain: each submission re-derives them
//! once, the ambient prefix served from the process park, and the
//! per-block type and linearity stories stay one-bucket slices), then
//! lowers in the resumed-frame mode over the affine rows the gate's own
//! walk already produced — the lowerer's facts seam, so no submission
//! pays the lowerer's backstop re-walk of the package. `main`'s binders
//! pin, their words claimed to the frame's teardown, since a
//! session-live value must never die at a text-relative last use a later
//! submission may extend.
//!
//! # The resumed frame
//!
//! Execution inverts re-running: the freshly lowered module is spliced
//! (the answer staging `RET` would perform plus a `repl_park` control
//! call at the tail's exit boundary) and installed, and the VM keeps
//! `main`'s frame alive between submissions — prior statements ran once,
//! and only the new statement computes. The resume target is the previous
//! statement's value end in the CURRENT round's own lowering (the
//! lowerer's per-statement fact), so the discarded statement's reference
//! counts release at the next resume without its value ever recomputing;
//! a declaration round re-parks at the boundary, restaging the last
//! answer. A failing or trapping line never commits: the frame rolls
//! back to the parked extent — the partial run's own deinit-carrying
//! bindings fire their hooks exactly once on the rollback's drain
//! (effects that already ran stand; a value the frame still holds
//! through a parked binding survives untouched), then the partial run's
//! words zero and its acquired counts release against a pre-step ledger
//! reading. `:drop <name>`
//! fires one live binding's deinit exactly once and neuters its words,
//! and renames the line so later lines cannot resolve the name: slot
//! words bump-allocate in source order, so a removed line would move
//! every later binder out from under the parked frame's live words,
//! where a renamed one keeps its place. A name a live line still
//! references refuses the drop — a referencing line would poison every
//! later submission's check — while a name only dead text spells is
//! re-spelled to the fresh name the drop leaves behind, so a dropped
//! binding stops blocking the declaration its initializer named. The
//! session end (`:quit`, end of input, `:reset`) is the scope exit:
//! every surviving deinit fires, then the claims drain.
//!
//! # Reading
//!
//! An interactive terminal reads through a line editor (history
//! persisted at the resolvable cache root, so up/down recall crosses an
//! exit — a session whose root resolves none keeps the session-local
//! store; Ctrl-C answers as an event, so the line in progress is
//! discarded and the prompt re-issues while the session survives); a
//! piped stdin reads plain lines and writes no prompt — no editing
//! exists over a pipe, and a pipe's stdout carries the session's own
//! output alone. Ctrl-C while a submission computes abandons that
//! submission: the session's signal route raises the flag the VM's
//! quanta door consumes, the round rolls back exactly a trap's, and the
//! prompt re-issues. A raise with nothing computing belongs to the read
//! layer's own interrupt event and leaves the session untouched.
//!
//! The transcript splits: stdout carries the session's own output (the
//! answers, the program's prints, the `:`-command replies); stderr
//! carries the banner and every failure report (a rendered diagnostic,
//! a lowering, splice, or install refusal, a trap report, a refused
//! drop or command). A piped session's status reports its rounds'
//! failures — any rejected submission, refused command, or trap exits
//! non-zero, the `ds check` rule — while an interactive session's
//! failures were answered in the transcript and its status stays clean.
//!
//! A submission stays open while an expression bracket, a literal, a
//! block comment, or a trailing operator is: the reader keeps asking
//! until the text closes, and `:`-led lines stay content there. End of
//! input inside an open submission drops it — an unfinished text is not a
//! program — so a piped stream ends on its last complete submission. A
//! submission carrying no code (comments and spacing alone) runs nothing
//! and joins no submission.
//!
//! # The executor seam
//!
//! The session's VM installs the platform's reactor (the `ds run`
//! precedent), so a submission whose code parks on a world op — an
//! accept, a recv, a timed sleep — ends its drive in flight instead of
//! blocking the prompt: the session holds the submission, refuses new
//! submissions and `:drop` until it lands, and pumps the executor/wait
//! seam between its own reads, so the parked fiber wakes exactly as
//! under `ds run` while the prompt keeps serving the user. A host
//! without a reactor driver keeps the blocking natives, no submission
//! ever parks, and the pump is inert.

use std::{
    collections::HashMap,
    fs,
    io::{self, BufRead, IsTerminal},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use clap::Args;
use ds_check::{AtomKind, DefKind, TypeId};
use ds_diag::{Diagnostic, FileId, Files, LabelStyle, Span, render};
use ds_lower::{LowerMode, lower_in_mode};
use ds_mod::Hash128;
use ds_parse::{Ast, ItemKind, LocalDecl, Pattern, StmtKind};
use ds_query::{
    Analyzed, BlockIndex, BlockInfo, CancelCheck, Db, DefId, DefIndex, EffectsOf, LinearityCheck,
    PackageEffects, PackageId, PackageLinearity, ParseFile, PlatformCheck, PooledCheck, QueryError,
    Resolve, TypeOf,
};
use ds_vm::{
    FrameAnswer, LoadError, ModuleRegistry, Platform, ReplOutcome, SpliceError, Trap, Value, Vm,
    abi::CodePc, native, splice_park,
};

use crate::{run, scheduler::SchedulerArgs, source};

mod interrupt;

/// The session module's name (the reserved stems `builtin`/`std` are not
/// taken).
const MODULE: &str = "repl";

/// The session file's name in the diagnostic registry.
const SESSION_FILE: &str = "repl.ds";

/// The synthesized answer binding's stem: the wrapper that keeps `main`'s
/// tail a plain path (never a tail call) and `main`'s return the last
/// expression's own type.
const ANS: &str = "__repl_ans";

/// The dead-name stem: the spelling a `:drop` gives the line it neuters
/// (`__repl_dropped_<n>` for a binding, `__repl_dropped_decl_<n>` for a
/// declaration block). A committed line whose declared name carries it is
/// dead text: no later submission resolves it, and a later drop may
/// re-spell what it names.
const DROPPED: &str = "__repl_dropped";

/// The `ds repl` surface.
#[derive(Debug, Args)]
pub struct ReplArgs {
    #[command(flatten)]
    scheduler: SchedulerArgs,
}

/// Runs the read-eval-print loop until `:quit` or end of input.
///
/// # Errors
///
/// Query-engine failures only (the engine's self-describing errors);
/// language-level errors print as diagnostics and never end the session.
pub fn repl(args: &ReplArgs) -> Result<ExitCode> {
    // the process's Ctrl-C route exists before any submission runs, so a
    // raise lands in the pulse the drive's quanta door reads
    interrupt::install();
    let mut session = Session::new(args.scheduler.clone());
    eprintln!(
        "DreamScript repl {} (:quit, :drop <name>, :reset)",
        env!("CARGO_PKG_VERSION")
    );
    eprintln!(
        "each answer ends with its effect row: `~ pure` ran only pure code, `~ trap` may halt on \
         failed arithmetic or an out-of-range index, `~ world` touched the outside"
    );
    if io::stdin().is_terminal() {
        let mut reader = EditorInput::new()?;
        drive(&mut session, &mut reader)?;
        // an interactive session's failures were answered in the
        // transcript; its status stays clean
        Ok(ExitCode::SUCCESS)
    } else {
        let stdin = io::stdin();
        let mut locked = stdin.lock();
        let mut reader = PipedInput {
            input: &mut locked as &mut dyn BufRead,
        };
        // a piped session is a script run: a failed round reports in the
        // status, the `ds check` rule
        let failed = drive(&mut session, &mut reader)?;
        Ok(if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
    }
}

/// The read-dispatch loop over one read layer: submissions run, `:`
/// commands answer, end of input ends the session (the scope exit runs
/// the surviving deinits), an interrupt discards the line in progress and
/// re-issues the prompt. The read is the host's blocking wait, so the
/// pass pumps the executor/wait seam first: a submission parked on a
/// world op wakes between the host's reads — what already stands ready
/// or expired, never blocking the prompt — and its landing reports
/// ahead of the line the read just answered.
fn drive(session: &mut Session, reader: &mut dyn ReadsLines) -> Result<bool> {
    let mut failed = false;
    loop {
        match read_submission(reader) {
            ReadOutcome::Eof => {
                session.vm.repl_teardown();
                reader.persist();
                return Ok(failed);
            },
            // Ctrl-C at the prompt: the submission in progress is already
            // discarded; a newline closes the aborted line and the prompt
            // re-issues. The session survives.
            ReadOutcome::Interrupted => eprintln!(),
            ReadOutcome::Text(line) => {
                // the read blocked for the host's whole wait: take the
                // wake that landed under it before the line is judged
                failed |= !session.pump()?;
                // nothing but comments and spacing carries no statement:
                // committing it would put the line count out of step with
                // the lowered body's statements, and the next submission
                // would resume at another statement's value end
                if !scan_submission(&line).has_code {
                    continue;
                }
                if let Some(command) = line.trim().strip_prefix(':') {
                    match session.command(command)? {
                        CommandEnd::Answered => {},
                        CommandEnd::Refused => failed = true,
                        CommandEnd::Quit => {
                            session.vm.repl_teardown();
                            reader.persist();
                            return Ok(failed);
                        },
                    }
                } else if session.in_flight.is_some() {
                    eprintln!("the previous submission still waits; :reset discards the session");
                    failed = true;
                } else {
                    // the submission's compute window: a Ctrl-C lands in
                    // the drive's flag here alone, and a raise that no
                    // drive consumes dies with the window
                    interrupt::arm();
                    let round = session.submit(&line);
                    interrupt::disarm();
                    if matches!(round?, RoundEnd::Failed) {
                        failed = true;
                    }
                }
            },
        }
    }
}

/// One live session: the query database over the ambient plus the session
/// text, the submitted lines, the persistent VM, the last committed
/// round's placement facts (the `:drop` seam's word discovery), and the
/// in-flight submission parked on a world op (the executor seam's
/// deferred landing).
struct Session {
    db: Db,
    file: FileId,
    decls: Vec<String>,
    /// The statement submissions: one `main` body statement each, since
    /// the resume position reads the lowered body's value ends by this
    /// count. A submission carrying no code never lands here.
    stmts: Vec<String>,
    vm: Vm,
    /// The scheduler asks every fresh VM stages: the bridge serves the
    /// driverless host's completion-shaped net ops, the executor ask
    /// arms the nursery drives.
    scheduler: SchedulerArgs,
    /// `main`'s binder words, from the last committed round's lowering:
    /// keyed by the statement's position and the binder's name, since a
    /// `:drop` edits the session text and shifts every later span.
    binders: HashMap<(usize, String), Vec<u8>>,
    /// The renamed-away drop counter: one fresh unspellable-by-accident
    /// stem per `:drop`.
    drops: usize,
    /// The submission parked on a world op, its text committed ahead (a
    /// clean check ran and its effects stand): the host pumps until it
    /// lands, and a pump-time failure rolls the text back to the
    /// snapshot.
    in_flight: Option<InFlight>,
}

/// The in-flight submission's deferred facts: the snapshot a pump-time
/// failure restores the text to, the resume position its rollback
/// re-parks at, the zone the landing report reads, and the submission's
/// binder registrations the landing commits.
struct InFlight {
    /// The committed-round snapshot (`decls`, `stmts`).
    before: (Vec<String>, Vec<String>),
    /// The resume position a pump-time trap's rollback re-parks at.
    at: u32,
    /// The submission's zone, the landing report's grain.
    zone: Zone,
    /// The round's registered binder spans, the landing's commit.
    binders: HashMap<Span, Vec<u8>>,
}

impl Session {
    /// The growing module text: the declaration blocks, then the
    /// REPL-owned `main` carrying every statement submission in order —
    /// the last expression submission wrapped as one answer binding whose
    /// name is the tail, so `main` returns its value (a binding
    /// submission is its own tail and returns unit). The layout keeps
    /// statement runs append-stable: a statement's synthesized functions
    /// mint inside `main`, behind every declaration, so no live
    /// direct-call site's keyed index ever moves under them.
    fn text(decls: &[String], stmts: &[String]) -> String {
        let mut text = String::new();
        for (index, decl) in decls.iter().enumerate() {
            if index > 0 {
                text.push_str("\n##\n");
            }
            text.push_str(decl);
        }
        if !decls.is_empty() {
            text.push_str("\n##\n");
        }
        text.push_str("fn main() {\n");
        if let Some((last, head)) = stmts.split_last() {
            for stmt in head {
                text.push_str(stmt);
                text.push('\n');
            }
            if is_binding(last) {
                text.push_str(last);
                text.push('\n');
            } else {
                let ans = answer_name(decls, stmts);
                text.push_str("const ");
                text.push_str(&ans);
                text.push_str(" = (");
                text.push_str(last);
                text.push_str(")\n");
                text.push_str(&ans);
                text.push('\n');
            }
        }
        text.push_str("}\n");
        text
    }

    /// The session's VM: every build reads the process's Ctrl-C pulse,
    /// so a frame the session rebuilds stays abandonable.
    fn fresh(scheduler: &SchedulerArgs) -> Vm {
        let mut vm = fresh_vm(scheduler);
        vm.set_interrupt_flag(interrupt::flag());
        vm
    }

    fn new(scheduler: SchedulerArgs) -> Self {
        let mut db = Db::with_declared_rows(source::session_rows().clone())
            .with_world_caps(ds_stdlib::world_caps().clone());
        // The ambient is a session package member: its definitions
        // resolve for every submission, and its file id is never needed
        // again. The host provision rides beside it (the die split): the
        // entry session's own declaration member, rows included.
        let _ambient = db.add_file(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE);
        let _host = db.add_file(source::HOST_FILE, source::HOST_SOURCE);
        let file = db.add_file(SESSION_FILE, &Self::text(&[], &[]));
        Self {
            db,
            file,
            decls: Vec::new(),
            stmts: Vec::new(),
            vm: Self::fresh(&scheduler),
            scheduler,
            binders: HashMap::new(),
            drops: 0,
            in_flight: None,
        }
    }

    /// The committed text, what the database should hold between
    /// submissions.
    fn committed(&self) -> String {
        Self::text(&self.decls, &self.stmts)
    }

    /// Handles one language submission: trial-append the line, run the
    /// memoized query pass over the whole session text, and on a clean
    /// pass drive the resumed frame. A submission with diagnostics, a
    /// lowering refusal, a trap, or an interrupt is not committed — a
    /// poisoned line would re-fail (or re-trap) every later round.
    fn submit(&mut self, line: &str) -> Result<RoundEnd> {
        let before = (self.decls.clone(), self.stmts.clone());
        let zone = declaration_zone(line);
        match &zone {
            Zone::Named(_) | Zone::Nameless => self.decls.push(line.to_owned()),
            Zone::Statement => self.stmts.push(line.to_owned()),
        }
        let trial = self.committed();
        self.db.set_file_content(self.file, &trial)?;
        if !self.check_clean()? {
            self.rollback(&before)?;
            return Ok(RoundEnd::Failed);
        }
        match self.execute(&trial, zone.clone()) {
            Ok(SubmitEnd::Landed) => Ok(RoundEnd::Committed),
            // the submission parked on a world op: its text stays
            // committed and the host pumps between its reads until the
            // drive lands
            Ok(SubmitEnd::Waiting { at, binders }) => {
                self.in_flight = Some(InFlight {
                    before,
                    at,
                    zone,
                    binders,
                });
                Ok(RoundEnd::Committed)
            },
            Err(Failure::Engine(error)) => Err(error),
            // the host's pulse: the round rolls back like a trap, but an
            // interrupt is never the program's failure
            Err(Failure::Interrupted) => {
                self.rollback(&before)?;
                Ok(RoundEnd::Interrupted)
            },
            Err(_) => {
                self.rollback(&before)?;
                Ok(RoundEnd::Failed)
            },
        }
    }

    /// Pumps the executor/wait seam between the host's blocking reads: a
    /// world-parked submission wakes here and lands exactly a drive-time
    /// landing does — its answer reporting, its binders committing — and
    /// a pump-time trap rolls the frame and the text back exactly a
    /// drive-time trap would. The zero budget takes only what already
    /// stands ready or expired, never blocking the prompt.
    fn pump(&mut self) -> Result<bool> {
        let Some(flight) = self.in_flight.take() else {
            return Ok(true);
        };
        match self.vm.repl_continue(Some(Duration::ZERO)) {
            Ok(ReplOutcome::Parked(answer)) => {
                let session = query(self.db.get::<ParseFile>(self.file), "parse")?;
                // the committed text checked clean: the tree exists
                let Some(session_ast) = session.ast.as_deref() else {
                    return Err(anyhow!("the session parse lost its tree"));
                };
                self.binders = placement(session_ast, &flight.binders);
                let analyzed =
                    query(self.db.get::<Analyzed>(PackageId::new(0)), "analyzed")?.analyzed;
                self.report(session_ast, &analyzed, &answer, flight.zone)?;
                Ok(true)
            },
            Ok(ReplOutcome::WorldParked) => {
                // the wait still stands: the next pass pumps again
                self.in_flight = Some(flight);
                Ok(true)
            },
            Ok(ReplOutcome::Died(_)) => {
                // the spliced body has no live exit path, so a completion
                // is a should-not-happen: the frame is gone, the text the
                // snapshot restores, and the session rebuilds from the
                // next submission's fresh start
                self.vm.repl_teardown();
                self.vm = Self::fresh(&self.scheduler);
                self.rollback(&flight.before)?;
                eprintln!("the entry frame completed instead of parking; the session rebuilt");
                Ok(false)
            },
            Err(trap) => {
                // the report reads the interrupted fiber's kept frames
                eprintln!("{}", run::trap_error(&self.vm, &trap));
                if let Err(rebuild) = self.vm.repl_rollback(MODULE, "main", CodePc(flight.at)) {
                    self.vm.repl_teardown();
                    self.vm = Self::fresh(&self.scheduler);
                    eprintln!("{}", run::trap_error(&self.vm, &rebuild));
                }
                self.rollback(&flight.before)?;
                Ok(false)
            },
        }
    }

    /// Removes the just-tried submission from the session and restores
    /// the database; the VM's own state was restored at the failure site.
    fn rollback(&mut self, before: &(Vec<String>, Vec<String>)) -> Result<()> {
        self.decls.clone_from(&before.0);
        self.stmts.clone_from(&before.1);
        let committed = self.committed();
        self.db.set_file_content(self.file, &committed)?;
        Ok(())
    }

    /// The memoized query pass over the session text (the same surface
    /// `ds check` drives): parse, resolve, the per-block typed and
    /// linearity stories, and the platform, pooled, and cancel placement
    /// checks, printing every diagnostic that addresses the session
    /// file. Clean answers true.
    fn check_clean(&mut self) -> Result<bool> {
        let mut reports = Vec::new();
        let parse = query(self.db.get::<ParseFile>(self.file), "parse")?;
        reports.extend(parse.diagnostics.iter().cloned());
        if let Some(ast) = &parse.ast {
            reports.extend(ds_stdlib::std_module_refusals(std::slice::from_ref(ast)));
        }
        let resolved = query(self.db.get::<Resolve>(PackageId::new(0)), "resolve")?;
        reports.extend(
            resolved
                .diags
                .iter()
                .filter(|diag| touches(diag, self.file))
                .cloned(),
        );
        let index = query(self.db.get::<BlockIndex>(self.file), "block index")?;
        for block in index.blocks.iter() {
            let Ok(def) = DefId::from_block(block.id) else {
                reports.push(block_key_overflow(block));
                continue;
            };
            let typed = query(self.db.get::<TypeOf>(def), "type_of")?;
            reports.extend(typed.diags.iter().cloned());
            let linear = query(self.db.get::<LinearityCheck>(def), "linearity_check")?;
            reports.extend(linear.diags.iter().cloned());
        }
        let platform = query(
            self.db.get::<PlatformCheck>(PackageId::new(0)),
            "platform_check",
        )?;
        reports.extend(
            platform
                .diags
                .iter()
                .filter(|diag| touches(diag, self.file))
                .cloned(),
        );
        // The pooled-body refusal rides its query like every other
        // pass: combinator element bodies refuse the members a pooled
        // drive cannot serve.
        let pooled = query(
            self.db.get::<PooledCheck>(PackageId::new(0)),
            "pooled_check",
        )?;
        reports.extend(
            pooled
                .diags
                .iter()
                .filter(|diag| touches(diag, self.file))
                .cloned(),
        );
        // The cancel placement refusal rides its query like every other
        // pass: a `cancel` the session's `main` reaches with no nursery
        // frame above it traps at run.
        let cancel = query(
            self.db.get::<CancelCheck>(PackageId::new(0)),
            "cancel_check",
        )?;
        reports.extend(
            cancel
                .diags
                .iter()
                .filter(|diag| touches(diag, self.file))
                .cloned(),
        );
        if reports.is_empty() {
            return Ok(true);
        }
        reports.sort_by_key(focus);
        for diag in &reports {
            eprint!("{}", render::human(diag, self.db.files()));
        }
        Ok(false)
    }

    /// Compiles the clean session through the analyzed query (the
    /// analyzer's check half over the expansion and resolve memos,
    /// lowered over the bundle's own expanded trees, in the resumed-frame
    /// mode), splices the park into `main`, installs the module over its
    /// own retiring version, and drives the frame: prior statements never
    /// re-run, only the new statement computes, and the parked frame
    /// carries the session's live bindings to the next round. A trap
    /// rolls the frame back to the parked extent before this answers.
    fn execute(&mut self, text: &str, zone: Zone) -> std::result::Result<SubmitEnd, Failure> {
        let analyzed = query(self.db.get::<Analyzed>(PackageId::new(0)), "analyzed")
            .map_err(Failure::Engine)?
            .analyzed;
        // The gate already paid the affine walk (the check pass reads it
        // per block), so the lowering consumes its rows instead of the
        // backstop re-walking the whole package — the same facts seam the
        // run path and `ds dev`'s reload drive. The read is a memo hit
        // over the same revision; `rows()` clones the lists the lowerer
        // plans over, still far under one extra walk of the ambient.
        let linear = query(
            self.db.get::<PackageLinearity>(PackageId::new(0)),
            "package linearity",
        )
        .map_err(Failure::Engine)?
        .rows();
        let lowered = lower_in_mode(
            MODULE,
            Hash128::compute(text.as_bytes()),
            &analyzed.asts,
            &analyzed,
            Some(&linear),
            LowerMode::ResumedFrame,
        )
        .map_err(|error| Failure::lower(&error, self.db.files()))?;
        let Some(ends) = lowered.value_ends("main").map(<[u32]>::to_vec) else {
            return Err(Failure::Engine(anyhow!(
                "the session main lowered no statement value ends"
            )));
        };
        let Some(boundary) = ends.last().copied() else {
            return Err(Failure::Engine(anyhow!(
                "the session main lowered no statement value ends"
            )));
        };
        let binders = lowered.registered("main").cloned().unwrap_or_default();
        let spliced =
            splice_park(lowered.into_module(), "main", boundary).map_err(Failure::splice)?;
        let function_count = spliced.functions().len();
        self.vm
            .install_dsmod(spliced)
            .map_err(|error| Failure::install(&error, function_count))?;
        // The resume begins the new submission's code at the previous
        // statement's value end — the record's entry `stmts.len() - 1`
        // (the leading body start stands for the zeroth statement, and
        // the wrapper is not a committed statement, so the entries up to
        // the new one are exactly the committed statements' value ends) —
        // where the discarded statement's counts release at the next
        // resume; a declaration round owns no statement, so it re-parks
        // at the boundary and the last answer restages.
        let at = if let Zone::Statement = zone {
            let at = (self.stmts.len() - 1).min(ends.len() - 1);
            ends[at]
        } else {
            boundary
        };
        let driven = if self.vm.repl_parked() {
            self.vm.repl_resume(MODULE, "main", CodePc(at))
        } else {
            self.vm.repl_start(MODULE, "main")
        };
        match driven {
            Ok(ReplOutcome::Parked(answer)) => {
                let session =
                    query(self.db.get::<ParseFile>(self.file), "parse").map_err(Failure::Engine)?;
                // a clean check implies the tree exists
                let Some(session_ast) = session.ast.as_deref() else {
                    return Err(Failure::Engine(anyhow!("the session parse lost its tree")));
                };
                self.binders = placement(session_ast, &binders);
                self.report(session_ast, &analyzed, &answer, zone)
                    .map_err(Failure::Engine)?;
                Ok(SubmitEnd::Landed)
            },
            // the submission parked on a world op: the drive hands the
            // host its own waits back, and the pump between the reads
            // lands it — the facts the landing and a pump-time trap
            // need ride out
            Ok(ReplOutcome::WorldParked) => Ok(SubmitEnd::Waiting { at, binders }),
            Ok(ReplOutcome::Died(_)) => {
                // the spliced body has no live exit path, so a completion
                // is a should-not-happen: the frame is gone, and the
                // session rebuilds from the next submission's fresh start
                self.vm.repl_teardown();
                self.vm = Self::fresh(&self.scheduler);
                eprintln!("the entry frame completed instead of parking; the session rebuilt");
                Err(Failure::Frame)
            },
            Err(trap) => {
                let interrupted = matches!(trap, Trap::Interrupt);
                if interrupted {
                    // the host's pulse, not a program failure: the report
                    // names the event alone and the pass's status stays
                    // clean
                    eprintln!("^C the submission was interrupted");
                } else {
                    // the report reads the interrupted fiber's kept frames
                    eprintln!("{}", run::trap_error(&self.vm, &trap));
                }
                if let Err(rebuild) = self.vm.repl_rollback(MODULE, "main", CodePc(at)) {
                    self.vm.repl_teardown();
                    self.vm = Self::fresh(&self.scheduler);
                    eprintln!("{}", run::trap_error(&self.vm, &rebuild));
                    return Err(Failure::Frame);
                }
                Err(if interrupted { Failure::Interrupted } else { Failure::Trap })
            },
        }
    }

    /// Prints the submission's story: the value of an expression tail
    /// (the unit word is inert, so a unit-typed tail prints no value),
    /// the inferred type, and the effect row — the answer expression's
    /// own row from the effects pass's per-span table (an expression
    /// submission's answer is the wrapper's initializer, a binding
    /// submission's the binding line's initializer), falling back to the
    /// touched definition's row when no span covers it.
    fn report(
        &mut self,
        ast: &Ast,
        analyzed: &ds_check::Analyzed,
        span: &FrameAnswer,
        zone: Zone,
    ) -> Result<()> {
        let universe = &analyzed.decls.universe;
        match zone {
            Zone::Named(name) => {
                let Some(def) = analyzed.package.lookup(&name) else {
                    return Ok(());
                };
                match analyzed.package.def(def).kind {
                    DefKind::Fn | DefKind::Const | DefKind::Var => {
                        if let Some(&ty) = analyzed.checked.def_types.get(&def) {
                            println!("{name}: {}", universe.render(ty));
                            self.print_row(DefIndex::new(def.index()))?;
                        }
                    },
                    _ => println!("{name} declared"),
                }
                Ok(())
            },
            Zone::Nameless => {
                println!("declared");
                Ok(())
            },
            Zone::Statement => {
                let Some(answer) = main_answer(ast) else {
                    return Ok(());
                };
                match answer {
                    Answer::Expr(_) => {
                        // The wrapper's initializer is the submission's
                        // expression: `main`'s solved return is its type
                        // (the universe spells the arity-0 tuple "()",
                        // the inert unit word).
                        if let Some(ret) = main_return(analyzed, universe) {
                            if ret != "()" {
                                let layout = answer_layout(universe, analyzed)
                                    .filter(|layout| matches!(layout, AnswerLayout::Tuple(_)));
                                print_result(&self.vm, span, layout.as_ref());
                                run::print_error_trace(&self.vm);
                            }
                            println!(": {ret}");
                        }
                    },
                    Answer::Bindings(local) => {
                        // A binding tail prints each binder's name and
                        // type; the frame's value is the unit word.
                        let mut names = Vec::new();
                        pattern_names(&local.pat, &mut names);
                        for ident in names {
                            if let Some(fact) = analyzed.checked.binders.get(&ident.span) {
                                println!("{}: {}", ident.name, universe.render(fact.ty));
                            }
                        }
                    },
                }
                // The answer's own row (the tightest recorded span
                // covering it — earlier statements' effects stay out);
                // the definition grain is the fallback.
                // the wrapper's initializer carries the submission's own
                // expression; paren layers are placement, not the answer
                let answer_expr = match answer {
                    Answer::Expr(expr) => Some(expr),
                    Answer::Bindings(local) => Some(&local.init),
                }
                .map(unwrap_parens);
                let effects = query(
                    self.db.get::<PackageEffects>(PackageId::new(0)),
                    "package effects",
                )?;
                let row = answer_expr
                    .and_then(|expr| effects.effects.covering_row(expr.span()))
                    .or_else(|| {
                        analyzed
                            .package
                            .lookup("main")
                            .and_then(|def| effects.effects.of(def))
                    });
                if let Some(row) = row {
                    println!("~ {}", row.render());
                }
                Ok(())
            },
        }
    }

    /// The effect row of one definition at the package grain, read through
    /// the `effects_of` query: `pure` or the vocabulary row.
    fn print_row(&mut self, def: DefIndex) -> Result<()> {
        let row = query(self.db.get::<EffectsOf>(def), "effects_of")?;
        println!("~ {}", row.render());
        Ok(())
    }

    /// Handles one `:` command; `:quit` answers [`CommandEnd::Quit`] and
    /// ends the loop (the scope exit runs the surviving deinits first).
    fn command(&mut self, command: &str) -> Result<CommandEnd> {
        let mut words = command.split_whitespace();
        match words.next() {
            Some("quit") => Ok(CommandEnd::Quit),
            Some("drop") => {
                if self.in_flight.is_some() {
                    // a world-parked submission holds the frame mid-drive;
                    // the drop's hook drive needs the frame parked at the
                    // seam
                    eprintln!("the previous submission still waits; :drop needs the frame parked");
                    Ok(CommandEnd::Refused)
                } else if let Some(name) = words.next() {
                    let dropped = self.drop_binding(name);
                    Ok(if dropped { CommandEnd::Answered } else { CommandEnd::Refused })
                } else {
                    eprintln!("usage: :drop <name>");
                    Ok(CommandEnd::Refused)
                }
            },
            Some("reset") => {
                self.in_flight = None;
                self.vm.repl_teardown();
                self.decls.clear();
                self.stmts.clear();
                self.binders.clear();
                let empty = Self::text(&[], &[]);
                self.db.set_file_content(self.file, &empty)?;
                self.vm = Self::fresh(&self.scheduler);
                println!("session reset");
                Ok(CommandEnd::Answered)
            },
            Some(other) => {
                eprintln!("unknown command :{other} (commands: :quit, :drop <name>, :reset)");
                Ok(CommandEnd::Refused)
            },
            None => {
                println!("commands: :quit, :drop <name>, :reset");
                Ok(CommandEnd::Answered)
            },
        }
    }

    /// `:drop <name>`: the binding's death runs now — its deinit fires
    /// exactly once (when its type carries one), its counts release, its
    /// words neuter — and its line is renamed so later submissions cannot
    /// resolve the name.
    fn drop_binding(&mut self, name: &str) -> bool {
        if let Some(at) = self.stmts.iter().position(|s| binds_name(s, name)) {
            self.drop_statement(at, name)
        } else if let Some(at) = self.decls.iter().position(|d| declares_name(d, name)) {
            self.drop_declaration(at, name)
        } else {
            eprintln!("no binding {name} in the session");
            false
        }
    }

    /// The statement half of `:drop`: the frame's own words die at the
    /// drop, and the line keeps its placement under a fresh spelling.
    /// Answers whether the drop released cleanly; a refused or trapped
    /// drop answers false — the piped session's exit status reads it.
    fn drop_statement(&mut self, at: usize, name: &str) -> bool {
        if let Some(line) = self.live_reference(name, Site::Statement(at)) {
            eprintln!("cannot drop {name}: `{line}` still references it");
            return false;
        }
        // the binder's words, when the registration owns them (an
        // alias's death is its owner's)
        let mut released = true;
        match self.binders.get(&(at, name.to_owned())).cloned() {
            // an empty registration is a scalar alias (no words, no
            // counts): the rename is the whole death
            Some(words) if !words.is_empty() => {
                if let Err(trap) = self.vm.repl_drop_binding(MODULE, "main", &words) {
                    eprintln!("{}", run::trap_error(&self.vm, &trap));
                    released = false;
                }
            },
            _ => println!("{name} holds no live words of its own (a constant or an alias)"),
        }
        self.drops += 1;
        let fresh = dropped_binding(self.drops);
        self.stmts[at] = rename_name(&self.stmts[at], &fresh);
        // the dead lines still spelling the name follow the rename; this
        // line's own initializer names another entity of that name, if it
        // names one at all
        self.respell_dead(name, &fresh, Some(at));
        self.commit_drop(name);
        released
    }

    /// The declaration half of `:drop`: a block nothing spells leaves the
    /// session at once, since no frame words exist for it. A block dead
    /// text still spells keeps its place under a fresh name and the dead
    /// spellings follow it — renaming a line moves no slot, where
    /// removing it would shift every later binder past the parked
    /// frame's words.
    fn drop_declaration(&mut self, at: usize, name: &str) -> bool {
        if let Some(line) = self.live_reference(name, Site::Declaration(at)) {
            eprintln!("cannot drop {name}: `{line}` still references it");
            return false;
        }
        if let Some(line) = self.dead_reference(name) {
            if !renamable(&self.decls[at]) {
                eprintln!(
                    "cannot drop {name}: `{line}` still spells it, and a function whose call site \
                     the parked frame holds cannot leave the module (the swap would misroute it); \
                     :reset clears the session"
                );
                return false;
            }
            self.drops += 1;
            let fresh = dropped_declaration(self.drops);
            self.decls[at] = rename_name(&self.decls[at], &fresh);
            // the block's own body follows its rename (a recursive
            // declaration names itself)
            self.respell_dead(name, &fresh, None);
        } else {
            self.decls.remove(at);
        }
        self.commit_drop(name);
        true
    }

    /// Publishes the text a drop edited and reports it.
    fn commit_drop(&mut self, name: &str) {
        let committed = self.committed();
        if self.db.set_file_content(self.file, &committed).is_ok() {
            println!("dropped {name}");
        }
    }

    /// The first committed line that spells `name` and still resolves it,
    /// as its first line — the blocker a `:drop` names. The site being
    /// dropped is exempt (its own text declares the name), as is dead
    /// text: a drop re-spells that in place.
    fn live_reference(&self, name: &str, site: Site) -> Option<String> {
        self.stmts
            .iter()
            .enumerate()
            .filter(|(at, line)| {
                !site.holds(Some(*at), None) && !is_dead(line) && references_name(line, name)
            })
            .map(|(_, line)| first_line(line))
            .chain(
                self.decls
                    .iter()
                    .enumerate()
                    .filter(|(at, decl)| {
                        !site.holds(None, Some(*at))
                            && !is_dead(decl)
                            && references_name(decl, name)
                    })
                    .map(|(_, decl)| first_line(decl)),
            )
            .next()
            .map(str::to_owned)
    }

    /// The first dead line still spelling `name`, as its first line: the
    /// drop then keeps the line that declares it and re-spells that line
    /// instead, and the refusal that cannot names this line.
    fn dead_reference(&self, name: &str) -> Option<String> {
        self.stmts
            .iter()
            .chain(self.decls.iter())
            .find(|line| is_dead(line) && references_name(line, name))
            .map(|line| first_line(line).to_owned())
    }

    /// Re-spells `name` as `fresh` in every dead line that still names
    /// it, so the edited text keeps checking without resolving the
    /// dropped name. `skip` exempts one statement: the dropped binding's
    /// own initializer names another entity of that name, if it names one
    /// at all.
    fn respell_dead(&mut self, name: &str, fresh: &str, skip: Option<usize>) {
        for (at, line) in self.stmts.iter_mut().enumerate() {
            if Some(at) != skip && is_dead(line) && references_name(line, name) {
                *line = rewrite_name(line, name, fresh);
            }
        }
        for line in &mut self.decls {
            if is_dead(line) && references_name(line, name) {
                *line = rewrite_name(line, name, fresh);
            }
        }
    }
}

/// The committed line a `:drop` disposes of: the reference scan exempts
/// it, since its own text declares the name being dropped.
#[derive(Clone, Copy)]
enum Site {
    /// The `at`-th statement of the REPL-owned `main`.
    Statement(usize),
    /// The `at`-th declaration block.
    Declaration(usize),
}

impl Site {
    /// Whether this site is one of the two positions a line scan reports.
    fn holds(self, statement: Option<usize>, declaration: Option<usize>) -> bool {
        match self {
            Self::Statement(at) => statement == Some(at),
            Self::Declaration(at) => declaration == Some(at),
        }
    }
}

/// `main`'s binder words keyed by the statement's position and the
/// binder's name: a `:drop` edits the session text, which shifts every
/// later span, so the placement record cannot key on spans.
fn placement(ast: &Ast, registered: &HashMap<Span, Vec<u8>>) -> HashMap<(usize, String), Vec<u8>> {
    let Some(block) = main_block(ast) else {
        return HashMap::new();
    };
    let mut placed = HashMap::new();
    for (at, stmt) in block.stmts.iter().enumerate() {
        let StmtKind::Local(local) = &stmt.kind else {
            continue;
        };
        let mut names = Vec::new();
        pattern_names(&local.pat, &mut names);
        for ident in names {
            if let Some(words) = registered.get(&ident.span) {
                placed.insert((at, ident.name.clone()), words.clone());
            }
        }
    }
    placed
}

/// The fresh dead spelling of the `n`-th drop's binding.
fn dropped_binding(n: usize) -> String {
    format!("{DROPPED}_{n}")
}

/// The fresh dead spelling of the `n`-th drop's declaration block: the
/// two families share the counter, so the spellings never collide.
fn dropped_declaration(n: usize) -> String {
    format!("{DROPPED}_decl_{n}")
}

/// Whether a committed line is dead text: a `:drop` renamed its binder
/// or its declared name.
fn is_dead(line: &str) -> bool {
    name_at(line).is_some_and(|(name, _)| name.starts_with(DROPPED))
}

/// The head keyword a line opens with (past any attribute tokens and a
/// `pub`/`extern` prefix): the word its declared name follows.
fn declared_kind(line: &str) -> Option<&str> {
    let (_, at) = name_at(line)?;
    let head = line[..at].trim_end();
    let start = head
        .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map_or(0, |at| at + 1);
    Some(&head[start..])
}

/// Whether the module swap can re-key a renamed declaration of this kind:
/// the `struct`, `enum`, and `tag` constructors mint a synthesized name
/// (`{owner}$<ordinal>`) whose re-key translates the parked call sites by
/// content identity, and a `type` alias owns no row at all. A `fn`'s name
/// is the user's own, so a dropped row its call site keys refuses the
/// swap outright.
fn renamable(decl: &str) -> bool {
    matches!(
        declared_kind(decl),
        Some("struct" | "enum" | "tag" | "type")
    )
}

/// Which zone a submission goes to: a declaration block (its declared
/// name, when it carries one — `impl`, `import`, and `platform` blocks
/// declare none the package names), or a statement of the REPL-owned
/// `main`.
#[derive(Clone)]
enum Zone {
    /// A declaration block defining `name`.
    Named(String),
    /// A declaration block the package does not name.
    Nameless,
    /// A statement of the REPL-owned `main`.
    Statement,
}

/// How a clean-checked submission's drive ended: parked at the splice
/// (committed and reported), or parked on a world op (in flight — the
/// host pumps until it lands).
enum SubmitEnd {
    /// The frame parked at the seam: the submission committed, its
    /// story reported.
    Landed,
    /// The submission parked on a world op mid-drive: the resume
    /// position a pump-time trap's rollback re-parks at, and the
    /// round's binder registrations the landing commits.
    Waiting {
        /// The resume position.
        at: u32,
        /// The round's registered binder spans.
        binders: HashMap<Span, Vec<u8>>,
    },
}

/// How one language submission ended: the piped session's exit status
/// reads it, so an interrupt (the host's own event) is not a failure.
enum RoundEnd {
    /// The submission committed (landed, or in flight awaiting its
    /// landing).
    Committed,
    /// The submission was rejected or trapped: the round failed.
    Failed,
    /// The host interrupted the round: it rolled back, and the session's
    /// status stays clean.
    Interrupted,
}

/// How one `:` command ended: the loop continues, or `:quit` ends the
/// session (the scope exit runs the surviving deinits first). A refusal
/// marks the round failed for the session's exit status.
enum CommandEnd {
    /// The command answered as asked.
    Answered,
    /// The command refused: the round counts as failed.
    Refused,
    /// The session ends.
    Quit,
}

/// Why a clean-checked submission still did not run: every arm but
/// [`Failure::Engine`] prints at its own site and leaves the session
/// usable (the caller rolls the text back).
enum Failure {
    /// A query-engine failure; session-fatal.
    Engine(anyhow::Error),
    /// A lowering refusal, rendered like `ds run`'s at construction.
    Lower,
    /// An install failure after a clean check: the swap consumed the
    /// module, so the session rebuilt its frame.
    Install,
    /// A park splice refusal, reported at construction.
    Splice,
    /// A runtime trap: reported and rolled back at its own site.
    Trap,
    /// The host's interrupt pulse: reported as its own line, rolled back
    /// exactly a trap's, and not counted against the round.
    Interrupted,
    /// The frame rebuilt at its own site (a completion or a rollback
    /// refusal).
    Frame,
}

impl Failure {
    /// A lowering refusal: spanned constructs render as diagnostics, the
    /// replay seam's typed refusals render their registered codes, and
    /// the package-level errors stay one line (the `ds run` rule).
    fn lower(error: &ds_lower::LowerError, files: &Files) -> Self {
        if let Some(diagnostic) = source::lower_diagnostic(error) {
            eprint!("{}", render::human(&diagnostic, files));
            eprintln!("the line does not lower under the M3 contract");
        } else {
            eprintln!("{error}");
        }
        Self::Lower
    }

    /// A park splice refusal; a clean check makes this a
    /// should-not-happen, so one self-describing line is enough.
    fn splice(error: SpliceError) -> Self {
        eprintln!("splicing the session park failed: {error}");
        Self::Splice
    }

    /// An install failure; a clean check makes this a should-not-happen,
    /// so one self-describing line is enough — the run path's own
    /// renderer, whose prose names the refused identity, never the
    /// internal Debug payload.
    fn install(error: &LoadError, function_count: usize) -> Self {
        eprintln!(
            "installing the session module failed: {}",
            run::install_error(MODULE, function_count, error)
        );
        Self::Install
    }
}

/// One query failure, self-describing with the pass that failed.
pub(crate) fn query<T>(result: Result<T, QueryError>, pass: &str) -> Result<T> {
    result.with_context(|| format!("{pass} query failed"))
}

/// A fresh VM with the default platform installed: the CLI is the
/// provider, and the install validates pool FuncRefs against it. The
/// scheduler asks install with it, in the doors' one order (the `ds
/// run` shape): a session's world op parks on a would-block where a
/// driver answers, serves the completion-shaped ops through the bridge
/// where the ask stands on a driverless host, and keeps the blocking
/// natives otherwise — the embedder's platform choice, never a
/// language fact; the executor ask arms the nursery drives beside the
/// door.
pub(crate) fn fresh_vm(scheduler: &SchedulerArgs) -> Vm {
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::std());
    let mut vm = Vm::new(registry);
    // the interactive sessions' boundary reports read the recorded
    // error chain: the switch is the VM's debug face, armed here for
    // the session's whole life
    vm.set_trace_errors(true);
    // the tier ask arms at creation: every later submission's install
    // reads the switch at its module build
    scheduler.arm_tier2(&mut vm);
    scheduler.install(&mut vm);
    vm
}

/// One read at the prompt: a completed submission, end of input, or an
/// interrupt that discards the submission in progress (the session
/// continues).
enum ReadOutcome {
    /// A submission whose bracket depth closed.
    Text(String),
    /// End of input.
    Eof,
    /// Ctrl-C: the submission in progress is discarded.
    Interrupted,
}

/// One line event from the read layer: a line, end of input, or an
/// interrupt (Ctrl-C at the prompt — an event the session survives, not a
/// kill).
enum LineEvent {
    /// One read line, its trailing newline trimmed.
    Line(String),
    /// End of input.
    Eof,
    /// An interrupt discarded the line in progress.
    Interrupted,
}

/// The prompt-level read layer: one line per call. The interactive layer
/// is a line editor (up/down recall of prior submissions, Ctrl-C as an
/// event, the prompt rendered by the editor); the piped layer is a plain
/// buffered read — no editing exists over a pipe, there is nothing to
/// interrupt, and no prompt renders into the pipe's stdout.
trait ReadsLines {
    /// Reads one line, rendering `prompt` first on the interactive layer.
    fn read_line(&mut self, prompt: &str) -> Result<LineEvent>;
    /// Records one completed submission for recall.
    fn record(&mut self, submission: &str);
    /// Persists the recorded submissions at the session end
    /// (best-effort; the default keeps nothing).
    fn persist(&mut self) {}
}

/// The piped read layer over any buffered input.
struct PipedInput<'a> {
    input: &'a mut dyn BufRead,
}

impl ReadsLines for PipedInput<'_> {
    fn read_line(&mut self, _prompt: &str) -> Result<LineEvent> {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) => Ok(LineEvent::Eof),
            Ok(_) => Ok(LineEvent::Line(
                line.trim_end_matches(['\r', '\n']).to_owned(),
            )),
            // An interrupted read (a signal landing mid-read) discards its
            // partial line; the loop re-issues the prompt.
            Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(LineEvent::Interrupted),
            Err(error) => {
                eprintln!("cannot read input: {error}");
                Ok(LineEvent::Eof)
            },
        }
    }

    fn record(&mut self, _submission: &str) {}
}

/// The persisted history's file under the resolvable cache root: the
/// store the session loads at its construction and appends at its end.
const HISTORY_FILE: &str = "repl_history";

/// The interactive read layer: a line editor whose history persists at
/// the resolvable cache root (rustyline over the terminal's raw keys on
/// Unix, the console's key events on Windows), so up/down recall crosses
/// an exit and Ctrl-C answers `Interrupted` instead of killing the
/// process. A session whose root resolves none keeps the in-memory
/// store.
struct EditorInput {
    editor: rustyline::DefaultEditor,
    /// The history file; `None` when no cache root resolves.
    history: Option<PathBuf>,
}

impl EditorInput {
    fn new() -> Result<Self> {
        Self::with_history(ds_pkg::store::cache_root().map(|root| root.join(HISTORY_FILE)))
    }

    fn with_history(history: Option<PathBuf>) -> Result<Self> {
        let mut editor = rustyline::DefaultEditor::new().context("the line editor starts")?;
        // a missing or unreadable store starts this session's recall
        // empty: the persistence is best-effort, never a session failure
        if let Some(path) = &history {
            let _ = editor.load_history(path);
        }
        Ok(Self { editor, history })
    }
}

impl ReadsLines for EditorInput {
    fn read_line(&mut self, prompt: &str) -> Result<LineEvent> {
        match self.editor.readline(prompt) {
            Ok(line) => Ok(LineEvent::Line(line)),
            Err(rustyline::error::ReadlineError::Interrupted) => Ok(LineEvent::Interrupted),
            Err(rustyline::error::ReadlineError::Eof) => Ok(LineEvent::Eof),
            Err(error) => Err(anyhow!("the line editor failed: {error}")),
        }
    }

    fn record(&mut self, submission: &str) {
        // Recall is best-effort: a history store refusing one more entry
        // never fails the session.
        let _ = self.editor.add_history_entry(submission);
    }

    fn persist(&mut self) {
        let Some(path) = &self.history else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        // append writes only the entries this session added (the load at
        // the construction fixed the file's tail), best-effort
        let _ = self.editor.append_history(path);
    }
}

/// Reads one submission: lines until the bracket depth closes, `>>> ` for
/// the first line and `... ` while open. End of input mid-submission drops
/// the unfinished text; an interrupt discards it. A completed non-blank
/// submission is recorded for recall. A `:`-led line wins over
/// continuation: the pending text is abandoned and the command answers
/// from a fresh prompt (an open bracket must not swallow `:quit` as
/// submission text).
fn read_submission(reader: &mut dyn ReadsLines) -> ReadOutcome {
    let mut text = String::new();
    loop {
        let prompt = if text.is_empty() { ">>> " } else { "... " };
        let line = match reader.read_line(prompt) {
            Ok(LineEvent::Line(line)) => line,
            Ok(LineEvent::Eof) => {
                if !text.is_empty() {
                    eprintln!("end of input inside an unfinished submission; it did not run");
                }
                return ReadOutcome::Eof;
            },
            Ok(LineEvent::Interrupted) => return ReadOutcome::Interrupted,
            Err(error) => {
                eprintln!("{error:#}");
                return ReadOutcome::Eof;
            },
        };
        let continuation = !text.is_empty();
        if continuation && line.trim().starts_with(':') {
            // a command answers from a fresh prompt unless the pending
            // text still stands inside a literal or a block comment,
            // where the line is content
            let pending = scan_submission(text.trim_end_matches(['\r', '\n']));
            if pending.region == Region::Code {
                text.clear();
            }
        }
        text.push_str(&line);
        text.push('\n');
        let trimmed = text.trim_end_matches(['\r', '\n']);
        let scan = scan_submission(trimmed);
        if scan.depth <= 0 && !scan.dangling && scan.region == Region::Code {
            let submission = trimmed.to_owned();
            if !submission.trim().is_empty() {
                reader.record(&submission);
            }
            return ReadOutcome::Text(submission);
        }
    }
}

/// Where one submission scan stands: in code, or inside a string, char, or
/// raw literal, or inside a block comment. A `:`-led line inside either of
/// the last two is content, never a command.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Region {
    /// Outside every comment and literal.
    Code,
    /// Inside a string, char, or raw literal.
    Literal,
    /// Inside a block comment (`/* ... */`).
    Comment,
}

/// One submission scan's continuation facts: the open-bracket depth, the
/// region the text ends in, whether the text holds any content outside
/// comments and spacing, and whether its last code token still owes a
/// right-hand side (a trailing operator).
struct SubmissionScan {
    depth: i32,
    region: Region,
    has_code: bool,
    dangling: bool,
}

/// Scans one submission's text: `(`/`[`/`{` open, the matching closers
/// close (a paren-depth scan is the slice's continuation contract), and
/// strings, chars, and both comment forms contribute no bracket and no
/// code — a `//` comment never crosses a newline, a `/* */` comment and a
/// raw string do. The last code token's end decides the trailing-operator
/// continuation.
fn scan_submission(text: &str) -> SubmissionScan {
    let mut scan = SubmissionScan {
        depth: 0,
        region: Region::Code,
        has_code: false,
        dangling: false,
    };
    // the end of the last code character consumed (a comment contributes
    // none), the offset the tail rule reads its token from
    let mut last = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '/' if chars.peek().map(|&(_, c)| c) == Some('/') => {
                for (_, c) in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            },
            '/' if chars.peek().map(|&(_, c)| c) == Some('*') => {
                chars.next();
                scan.region = Region::Comment;
                while let Some((_, c)) = chars.next() {
                    if c == '*' && chars.peek().map(|&(_, c)| c) == Some('/') {
                        chars.next();
                        scan.region = Region::Code;
                        break;
                    }
                }
            },
            '"' | '\'' => {
                scan.has_code = true;
                let quote = c;
                scan.region = Region::Literal;
                while let Some((inner, c)) = chars.next() {
                    if c == '\\' {
                        chars.next();
                    } else if c == quote {
                        scan.region = Region::Code;
                        last = Some(inner + 1);
                        break;
                    }
                }
                if scan.region == Region::Literal {
                    // The quote never closed: the rest is literal content.
                    return scan;
                }
            },
            '(' | '[' | '{' => {
                scan.depth += 1;
                scan.has_code = true;
                last = Some(at + 1);
            },
            ')' | ']' | '}' => {
                scan.depth -= 1;
                scan.has_code = true;
                last = Some(at + 1);
            },
            c if !c.is_whitespace() => {
                scan.has_code = true;
                last = Some(at + 1);
            },
            _ => {},
        }
    }
    scan.dangling = last.is_some_and(|end| tail_dangles(&text[..end]));
    scan
}

/// Whether the text's last token owes its right-hand side: a trailing
/// operator, assignment, range, or arrow cannot end a statement, and the
/// word operators (`in`, `is`) owe an operand past the break as well (the
/// parser reads every one of these as a dangling tail, so the reader keeps
/// asking instead of submitting a line that cannot parse). A closed
/// bracket, a literal, a control head (`if`, `while`, `for`, `match`, which
/// takes its half on the same line), or a plain word ends its statement.
fn tail_dangles(text: &str) -> bool {
    const OWES: [&str; 34] = [
        "+", "+%", "-", "-%", "*", "*%", "/", "%", "!", "&", "|", "^", "&&", "||", "=", "+=", "-=",
        "*=", "/=", "%=", "==", "!=", "<", ">", "<=", ">=", "<<", ">>", "<<=", ">>=", "..", "..=",
        "=>", "->",
    ];
    let text = text.trim_end();
    let is_ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    if text.as_bytes().last().copied().is_some_and(is_ident) {
        let start = text
            .as_bytes()
            .iter()
            .rposition(|&c| !is_ident(c))
            .map_or(0, |at| at + 1);
        return matches!(&text[start..], "in" | "is");
    }
    let op_byte = |c: u8| b"+-*/%=<>&|^.!".contains(&c);
    let start = text
        .as_bytes()
        .iter()
        .rposition(|&c| !op_byte(c))
        .map_or(0, |at| at + 1);
    OWES.contains(&&text[start..])
}

/// Which zone a submission belongs to: the first word decides (a
/// `const`/`var` line is a statement of `main`, where later lines see
/// it).
fn declaration_zone(line: &str) -> Zone {
    const NAMED: [&str; 6] = ["fn", "struct", "enum", "tag", "type", "trait"];
    const NAMELESS: [&str; 3] = ["impl", "import", "platform"];
    let first = first_line(line);
    let mut words = first.split_whitespace();
    let Some(mut head) = words.next() else {
        return Zone::Statement;
    };
    // A leading attribute is not the declaration's head (a `#[derive(...)]`
    // token carries no declaration of its own): skip attribute tokens to
    // the first plain word.
    while head.starts_with('#') {
        match words.next() {
            Some(next) => head = next,
            None => return Zone::Statement,
        }
    }
    let head = match head {
        "pub" | "extern" => match words.next() {
            Some(next) => next,
            None => return Zone::Statement,
        },
        _ => head,
    };
    if let Some(name) = NAMED
        .contains(&head)
        .then(|| ident_after(first, head))
        .flatten()
    {
        return Zone::Named(name);
    }
    if NAMELESS.contains(&head) {
        return Zone::Nameless;
    }
    Zone::Statement
}

/// Whether a statement line is a simple `const`/`var` binding.
fn is_binding(line: &str) -> bool {
    matches!(
        first_line(line).split_whitespace().next(),
        Some("const" | "var")
    )
}

/// The name a statement line binds (`const x`/`var x`), when it is a
/// simple binding.
fn binds_name(line: &str, name: &str) -> bool {
    let first = first_line(line);
    let mut words = first.split_whitespace();
    let Some(head) = words.next() else {
        return false;
    };
    if head != "const" && head != "var" {
        return false;
    }
    match ident_after(first, head) {
        Some(bound) => bound == name,
        None => false,
    }
}

/// Whether one line references `name` as a whole word.
fn references_name(line: &str, name: &str) -> bool {
    let mut word = String::new();
    for c in line.chars().chain([' ']) {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            if word == name {
                return true;
            }
            word.clear();
        }
    }
    false
}

/// Whether a declaration block declares `name`.
fn declares_name(line: &str, name: &str) -> bool {
    matches!(declaration_zone(line), Zone::Named(declared) if declared == name)
}

/// The identifier token following `keyword` on the line, if the next
/// token is a plain identifier.
fn ident_after(line: &str, keyword: &str) -> Option<String> {
    let rest = line.split_once(keyword)?.1;
    let mut chars = rest.char_indices().skip_while(|(_, c)| c.is_whitespace());
    let (start, _) = chars.next()?;
    let mut end = rest.len();
    for (index, c) in rest[start..].char_indices() {
        if !(c.is_alphanumeric() || c == '_') {
            end = start + index;
            break;
        }
    }
    let ident = &rest[start..end];
    (!ident.is_empty() && ident.chars().next().is_some_and(char::is_alphabetic))
        .then(|| ident.to_owned())
}

/// The first non-empty, non-comment line of a submission.
fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("//"))
        .unwrap_or("")
}

/// The answer binding's name: the stem, suffixed until no session text
/// holds it (a user binding of the same name must not collide).
fn answer_name(decls: &[String], stmts: &[String]) -> String {
    let mut stem = ANS.to_owned();
    let mut n = 1;
    let holds = |name: &str| {
        decls
            .iter()
            .chain(stmts.iter())
            .any(|text| text.contains(name))
    };
    while holds(&stem) {
        n += 1;
        stem = format!("{ANS}_{n}");
    }
    stem
}

/// Rewrites one committed line's declared name to `fresh` (the `:drop`
/// neutering, and the dead spelling a later drop follows): only the name
/// token changes, so the line's placement and every other line's offsets
/// stay.
fn rename_name(line: &str, fresh: &str) -> String {
    let Some((old, at)) = name_at(line) else {
        return line.to_owned();
    };
    format!("{}{}{}", &line[..at], fresh, &line[at + old.len()..])
}

/// Re-spells every whole word `name` in `line` as `fresh`: the rewrite a
/// dead line's reference gets, read by the same word rule
/// [`references_name`] counts.
fn rewrite_name(line: &str, name: &str, fresh: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut word = String::new();
    for c in line.chars().chain([' ']) {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        out.push_str(if word == name { fresh } else { &word });
        word.clear();
        out.push(c);
    }
    // the sentinel's separator belongs to no line
    out.pop();
    out
}

/// A committed line's declared name and its byte offset in the whole
/// text: a binding's bound name or a declaration block's name. The
/// offset is the token's own position — never a substring hit inside the
/// head keyword (an `n` bound is not the `n` of `const`) or an earlier
/// occurrence of the name on the line.
fn name_at(text: &str) -> Option<(String, usize)> {
    let mut line_at = 0;
    for raw in text.split('\n') {
        let trimmed = raw.trim_start();
        let lead = raw.len() - trimmed.len();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            line_at += raw.len() + 1;
            continue;
        }
        // an attribute line holds no head keyword; the block's head is
        // the next content line
        if trimmed.starts_with('#') && head_name(trimmed).is_none() {
            line_at += raw.len() + 1;
            continue;
        }
        return head_name(trimmed).map(|(name, at)| (name, line_at + lead + at));
    }
    None
}

/// The name one head line declares, and its offset inside the line: the
/// identifier following the head keyword, which follows any `#[...]`
/// attribute tokens and a `pub`/`extern` prefix.
fn head_name(line: &str) -> Option<(String, usize)> {
    let mut at = 0;
    loop {
        let rest = line[at..].trim_start();
        at += line[at..].len() - rest.len();
        if let Some(attribute) = attribute_end(rest) {
            at += attribute;
            continue;
        }
        let word = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'));
        if !matches!(word.map_or(rest, |end| &rest[..end]), "pub" | "extern") {
            break;
        }
        at += word.expect("the prefix word ends the line");
    }
    // the head keyword, then the identifier that follows it
    let head_end = line[at..].find(char::is_whitespace)?;
    let name = line[at + head_end..].trim_start();
    let start = line.len() - name.len();
    let end = name
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(name.len());
    let ident = &name[..end];
    // a name may open with an underscore (the dead spellings do)
    (!ident.is_empty() && ident.starts_with(|c: char| c.is_alphabetic() || c == '_'))
        .then(|| (ident.to_owned(), start))
}

/// The byte length of the `#[...]` attribute token `text` opens with,
/// when it opens with one.
fn attribute_end(text: &str) -> Option<usize> {
    let rest = text.strip_prefix("#[")?;
    let mut depth = 1usize;
    for (at, c) in rest.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(2 + at + 1);
                }
            },
            _ => {},
        }
    }
    None
}

/// The REPL-owned `main`'s body block.
fn main_block(ast: &Ast) -> Option<&ds_parse::BlockExpr> {
    let main = ast.blocks.iter().flat_map(|b| b.items.iter()).find(|item| {
        matches!(
            &item.kind,
            ItemKind::Local(local)
                if matches!(&local.pat, Pattern::Binding { name, .. } if name.name == "main")
        )
    });
    let ItemKind::Local(local) = &main?.kind else {
        return None;
    };
    let ds_parse::Expr::Lambda { body, .. } = &local.init else {
        return None;
    };
    let ds_parse::Expr::Block(block) = body.as_ref() else {
        return None;
    };
    Some(block)
}

/// The last statement of the REPL-owned `main`'s body, as the answer
/// surface sees it.
enum Answer<'a> {
    /// An expression submission: the synthesized wrapper binding's
    /// initializer.
    Expr(&'a ds_parse::Expr),
    /// A binding submission: the binding reports its binders.
    Bindings(&'a LocalDecl),
}

/// The last statement of `main`'s body as the answer surface sees it.
fn main_answer(ast: &Ast) -> Option<Answer<'_>> {
    let stmts = &main_block(ast)?.stmts;
    let stmt = stmts.last()?;
    match &stmt.kind {
        StmtKind::Expr(expr) => {
            if is_answer_path(expr) {
                // the wrapper binding's initializer, one statement below
                // the tail path
                match &stmts.get(stmts.len().checked_sub(2)?)?.kind {
                    StmtKind::Local(local) => Some(Answer::Expr(&local.init)),
                    StmtKind::Expr(expr) => Some(Answer::Expr(expr)),
                    StmtKind::Fn(_) => None,
                }
            } else {
                Some(Answer::Expr(expr))
            }
        },
        // a block-local `fn` reports no answer: its name lives inside
        // its own body alone, nothing outside binds
        StmtKind::Fn(_) => None,
        StmtKind::Local(local) => Some(Answer::Bindings(local)),
    }
}

/// Whether an expression is the session's synthesized answer path.
fn is_answer_path(expr: &ds_parse::Expr) -> bool {
    matches!(expr, ds_parse::Expr::Path { path, .. }
        if path.segments.len() == 1 && path.segments[0].name.starts_with(ANS))
}

/// The expression beneath any paren layers (the wrapper's placement, not
/// the answer itself).
fn unwrap_parens(expr: &ds_parse::Expr) -> &ds_parse::Expr {
    match expr {
        ds_parse::Expr::Paren { inner, .. } => unwrap_parens(inner),
        other => other,
    }
}

/// The rendered return type of the REPL-owned `main`, when its solved
/// type is the zero-arg function it is built to be.
fn main_return(analyzed: &ds_check::Analyzed, universe: &ds_check::Universe) -> Option<String> {
    let def = analyzed.package.lookup("main")?;
    let ty = *analyzed.checked.def_types.get(&def)?;
    let [atom] = universe.members(ty) else {
        return None;
    };
    let (_, ret) = universe.fn_sig(*atom)?;
    Some(universe.render(ret))
}

/// Every binding name of a pattern, in source order.
fn pattern_names(pattern: &Pattern, out: &mut Vec<ds_parse::Ident>) {
    match pattern {
        Pattern::Binding { name, .. } => out.push(name.clone()),
        Pattern::Call { args, .. } => {
            for arg in args {
                pattern_names(arg, out);
            }
        },
        Pattern::Struct { fields, .. } => {
            for (field, pat) in fields {
                match pat {
                    Some(pat) => pattern_names(pat, out),
                    // punning: the field name binds itself
                    None => out.push(field.clone()),
                }
            }
        },
        Pattern::Tuple { pats, .. } | Pattern::Or { pats, .. } => {
            for pat in pats {
                pattern_names(pat, out);
            }
        },
        _ => {},
    }
}

/// Whether any label of the diagnostic addresses the session file.
pub(crate) fn touches(diag: &Diagnostic, file: FileId) -> bool {
    diag.labels.iter().any(|label| label.span.file == file)
}

/// The spanned diagnostic for a block past the DefId block-key field: a
/// block whose index does not fit the 32-bit packing cannot be keyed for
/// its typed and linearity slices, so the block skips with its own span
/// and the pass continues — never a bare engine escape that would swallow
/// every diagnostic already collected.
pub(crate) fn block_key_overflow(block: &BlockInfo) -> Diagnostic {
    Diagnostic::error(
        ds_diag::ErrorCode::DefIdBlockOverflow,
        format!(
            "block {} of file {} does not fit the DefId packing",
            block.id.index,
            block.id.file.as_u32()
        ),
    )
    .with_primary(
        block.span,
        "this block is past the 32-bit block-key field; its checks are skipped",
    )
}

/// Sort key of one diagnostic: the focus span (primary label, else
/// first), source position order like `ds check`.
pub(crate) fn focus(diag: &Diagnostic) -> (u32, u32, u32) {
    diag.labels
        .iter()
        .find(|label| label.style == LabelStyle::Primary)
        .or_else(|| diag.labels.first())
        .map_or((u32::MAX, u32::MAX, u32::MAX), |label| {
            (label.span.file.as_u32(), label.span.start, label.span.end)
        })
}

/// Prints one run result's whole answer span: a tuple-typed answer
/// prints the construction face over the type's own layout (one line,
/// the parts in position order, each its own span — a tuple answer is
/// never a union, so its head part's tag cannot read as a failure
/// discriminant); the platform failure tags are halted runs (the lowered
/// unhandled-failure handler already printed the message) and the `none`
/// member of a checked read prints by name, both riding the span's head
/// word; everything else prints one line per word exactly like `ds run`,
/// so a multi-word answer never truncates to its head word.
fn print_result(vm: &Vm, span: &FrameAnswer, layout: Option<&AnswerLayout>) {
    if let Some(AnswerLayout::Tuple(_)) = layout
        && let Some(text) = layout.and_then(|layout| render_answer(vm, span.as_slice(), layout))
    {
        println!("{text}");
        return;
    }
    match span.as_slice() {
        [Value::Tag(tag), ..] if native::is_io_class(*tag) => {
            println!("halted on an unhandled io failure");
        },
        [Value::Tag(tag), ..] if native::is_net_class(*tag) => {
            println!("halted on an unhandled net failure");
        },
        [Value::Tag(tag), ..] if *tag == native::PLATFORM_PARSE_ERR => {
            println!("halted on an unhandled parse failure");
        },
        [Value::Tag(tag), ..] if *tag == native::PLATFORM_UTF8_ERR => {
            println!("halted on an unhandled utf8 failure");
        },
        [Value::Tag(tag), ..] if *tag == native::PLATFORM_NONE => println!("none"),
        words => {
            if let Some(text) = layout.and_then(|layout| render_answer(vm, words, layout)) {
                println!("{text}");
            } else {
                for value in words {
                    run::print_value(vm, MODULE, value);
                }
            }
        },
    }
}

/// The answer layout one answer type lays over the frame's words: how
/// the span splits into the parts the construction face renders. A
/// union, a record, and every other shape the atom table cannot bound
/// lay no layout — those answers keep the per-word face.
enum AnswerLayout {
    /// One word; the atom's name names the scalar face when one rides
    /// (`char` the code-point face) and the tag's label fallback.
    Word(String),
    /// A tuple: the parts in position order, each its own span.
    Tuple(Vec<AnswerLayout>),
}

/// The layout of the wrapper's solved return — the signature's return
/// type, one atom (a multi-member return is the union the per-word face
/// keeps) — `None` for every shape the atom table cannot bound (a record,
/// a reserved atom).
fn answer_layout(
    universe: &ds_check::Universe,
    analyzed: &ds_check::Analyzed,
) -> Option<AnswerLayout> {
    let def = analyzed.package.lookup("main")?;
    let ty = *analyzed.checked.def_types.get(&def)?;
    let [signature] = universe.members(ty) else {
        return None;
    };
    let (_, ret) = universe.fn_sig(*signature)?;
    let [atom] = universe.members(ret) else {
        return None;
    };
    atom_layout(universe, *atom)
}

/// One atom's layout: a tuple its parts' layouts (position order, each
/// its own word span), a unit tag, a type application, and a signature
/// their one word, the atom naming the face — a struct, an enum, and a
/// reserved atom no layout (the host reads no field span off them).
fn atom_layout(universe: &ds_check::Universe, atom: TypeId) -> Option<AnswerLayout> {
    let decl = universe.atom_decl(atom).ok()?;
    match &decl.kind {
        AtomKind::Tuple(elements) => Some(AnswerLayout::Tuple(
            elements
                .iter()
                .map(|&element| atom_layout(universe, element))
                .collect::<Option<Vec<_>>>()?,
        )),
        AtomKind::Unit | AtomKind::Apply(..) | AtomKind::FnSig(..) => {
            Some(AnswerLayout::Word(decl.name.clone()))
        },
        AtomKind::Struct(_) | AtomKind::Enum(_) | AtomKind::Reserved => None,
    }
}

/// Renders the answer words over the layout: the tuple's construction
/// face `(a, b, ...)`, each part its own word span, a part word the
/// typed part face. `None` when the words do not fill the layout (a
/// mismatch should never stand — the type and the frame fold one
/// compile — and the per-word face keeps those honest).
fn render_answer(vm: &Vm, words: &[Value], layout: &AnswerLayout) -> Option<String> {
    let (text, rest) = render_layout(vm, words, layout);
    rest.is_empty().then_some(text)
}

/// One layout's face over the words' head: the rendered text and the
/// words the layout leaves.
fn render_layout<'a>(vm: &Vm, words: &'a [Value], layout: &AnswerLayout) -> (String, &'a [Value]) {
    match layout {
        AnswerLayout::Word(atom) => match words.split_first() {
            Some((word, rest)) => (
                crate::render::typed_part_value(vm, MODULE, word, atom),
                rest,
            ),
            None => (String::from("()"), words),
        },
        AnswerLayout::Tuple(parts) => {
            let mut text = String::from("(");
            let mut words = words;
            for (at, part) in parts.iter().enumerate() {
                if at > 0 {
                    text.push_str(", ");
                }
                let (piece, rest) = render_layout(vm, words, part);
                text.push_str(&piece);
                words = rest;
            }
            text.push(')');
            (text, words)
        },
    }
}

#[cfg(test)]
mod read_tests {
    use anyhow::Result;
    use rustyline::history::History;

    use super::{
        EditorInput, LineEvent, ReadOutcome, ReadsLines, SchedulerArgs, Session, drive,
        read_submission,
    };

    /// A scripted read layer: line events played in order, recording the
    /// completed submissions it is asked to recall. The injected
    /// `Interrupted` event is the test stand-in for Ctrl-C at the prompt
    /// (a live console event is not portable to spawn from a test).
    struct Scripted {
        events: Vec<LineEvent>,
        recorded: Vec<String>,
    }

    impl ReadsLines for Scripted {
        fn read_line(&mut self, _prompt: &str) -> Result<LineEvent> {
            Ok(self.events.remove(0))
        }

        fn record(&mut self, submission: &str) {
            self.recorded.push(submission.to_owned());
        }
    }

    fn scripted(events: Vec<LineEvent>) -> Scripted {
        Scripted {
            events,
            recorded: Vec::new(),
        }
    }

    /// Multi-line submissions join until the depth closes and record once;
    /// blanks record nothing; an interrupt discards the submission in
    /// progress without recording it.
    #[test]
    fn submissions_join_record_once_and_interrupt_discards() {
        let mut reader = scripted(vec![
            LineEvent::Line("const x = (".into()),
            LineEvent::Line("1,".into()),
            LineEvent::Line("2)".into()),
        ]);
        let read = read_submission(&mut reader);
        assert!(matches!(read, ReadOutcome::Text(text) if text == "const x = (\n1,\n2)"));
        assert_eq!(reader.recorded, ["const x = (\n1,\n2)"]);

        let mut reader = scripted(vec![LineEvent::Line(String::new())]);
        assert!(matches!(read_submission(&mut reader), ReadOutcome::Text(t) if t.is_empty()));
        assert!(reader.recorded.is_empty(), "blank lines never recall");

        let mut reader = scripted(vec![
            LineEvent::Line("fn f() {".into()),
            LineEvent::Interrupted,
        ]);
        assert!(matches!(
            read_submission(&mut reader),
            ReadOutcome::Interrupted
        ));
        assert!(
            reader.recorded.is_empty(),
            "the interrupted partial never recalls"
        );
    }

    /// A `:`-led line wins over bracket continuation: an open bracket
    /// must not swallow `:quit` as submission text — the pending text is
    /// abandoned (the interrupt's discard semantics), the command
    /// answers, and the next submission commits from a fresh prompt.
    #[test]
    fn colon_commands_win_over_continuation() {
        let mut reader = scripted(vec![
            LineEvent::Line("boom(".into()),
            LineEvent::Line(":quit".into()),
        ]);
        let read = read_submission(&mut reader);
        assert!(matches!(read, ReadOutcome::Text(text) if text == ":quit"));
        assert_eq!(
            reader.recorded,
            [":quit"],
            "the command recalls; the abandoned partial never does"
        );

        // The drive loop ends on the swallowed-context `:quit`...
        let mut reader = scripted(vec![
            LineEvent::Line("boom(".into()),
            LineEvent::Line(":quit".into()),
            LineEvent::Eof,
        ]);
        let mut session = Session::new(SchedulerArgs::default());
        let failed = drive(&mut session, &mut reader).expect("the session ends cleanly");
        assert!(!failed, "the clean session reports no failed round");
        assert!(
            session.stmts.is_empty(),
            "the abandoned partial never submits"
        );

        // ...and a session command mid-bracket restores the prompt: the
        // next submission commits whole.
        let mut reader = scripted(vec![
            LineEvent::Line("fn f() {".into()),
            LineEvent::Line(":reset".into()),
            LineEvent::Line("1 + 1".into()),
            LineEvent::Eof,
        ]);
        let mut session = Session::new(SchedulerArgs::default());
        let failed = drive(&mut session, &mut reader).expect("the session ends cleanly");
        assert!(!failed, "the clean session reports no failed round");
        assert_eq!(session.stmts, ["1 + 1"], "the next submission committed");

        // indentation never makes a command a language line
        let mut reader = scripted(vec![LineEvent::Line("  :quit".into()), LineEvent::Eof]);
        let mut session = Session::new(SchedulerArgs::default());
        let failed = drive(&mut session, &mut reader).expect("the session ends cleanly");
        assert!(!failed, "the clean session reports no failed round");
        assert!(session.stmts.is_empty(), "the indented command answered");
    }

    /// The command wins only over continuation, never over literal
    /// content: a raw string body holding a `:`-led line keeps
    /// accumulating until the depth closes.
    #[test]
    fn colon_lines_inside_a_raw_string_stay_content() {
        let mut reader = scripted(vec![
            LineEvent::Line("println(r\"abc".into()),
            LineEvent::Line(":quit".into()),
            LineEvent::Line("\")".into()),
        ]);
        let read = read_submission(&mut reader);
        assert!(matches!(read, ReadOutcome::Text(text) if text == "println(r\"abc\n:quit\n\")"));
    }

    /// A literal opened outside any bracket keeps the submission open — a
    /// raw string is the multi-line spelling, and submitting its first line
    /// alone reports an unterminated string instead.
    #[test]
    fn an_open_literal_keeps_the_submission_open() {
        let mut reader = scripted(vec![
            LineEvent::Line("const s = r\"abc".into()),
            LineEvent::Line("def\"".into()),
        ]);
        let read = read_submission(&mut reader);
        assert!(matches!(read, ReadOutcome::Text(text) if text == "const s = r\"abc\ndef\""));
        assert_eq!(reader.recorded, ["const s = r\"abc\ndef\""]);
    }

    /// A block comment carries no bracket and spans lines: a closer inside
    /// it never ends a submission and an opener inside it never begins one,
    /// so a commented-out shape cannot swallow the lines after it.
    #[test]
    fn a_block_comment_contributes_no_bracket() {
        let mut reader = scripted(vec![
            LineEvent::Line("/* ( */".into()),
            LineEvent::Line("1 + 1".into()),
        ]);
        assert!(
            matches!(read_submission(&mut reader), ReadOutcome::Text(text) if text == "/* ( */")
        );

        let mut reader = scripted(vec![
            LineEvent::Line("fn f() {".into()),
            LineEvent::Line("/* } */".into()),
            LineEvent::Line("}".into()),
        ]);
        assert!(matches!(
            read_submission(&mut reader),
            ReadOutcome::Text(text) if text == "fn f() {\n/* } */\n}"
        ));

        let mut reader = scripted(vec![
            LineEvent::Line("/* note".into()),
            LineEvent::Line("*/".into()),
        ]);
        assert!(
            matches!(read_submission(&mut reader), ReadOutcome::Text(text) if text == "/* note\n*/")
        );
    }

    /// A `:`-led line inside an open block comment is content: the comment
    /// owns the rest of its body, so only a closed one lets a command
    /// answer.
    #[test]
    fn colon_lines_inside_a_block_comment_stay_content() {
        let mut reader = scripted(vec![
            LineEvent::Line("/* note".into()),
            LineEvent::Line(":quit".into()),
            LineEvent::Line("*/".into()),
        ]);
        assert!(matches!(
            read_submission(&mut reader),
            ReadOutcome::Text(text) if text == "/* note\n:quit\n*/"
        ));
    }

    /// A submission of comments and spacing alone carries no statement: the
    /// session commits nothing, so the next submission's resume position still
    /// names the statement it replaced.
    #[test]
    fn a_code_free_submission_commits_nothing() {
        let mut reader = scripted(vec![
            LineEvent::Line("1 + 1".into()),
            LineEvent::Line("/* a note */".into()),
            LineEvent::Line("2 + 2".into()),
            LineEvent::Eof,
        ]);
        let mut session = Session::new(SchedulerArgs::default());
        let failed = drive(&mut session, &mut reader).expect("the session ends cleanly");
        assert!(!failed, "the clean session reports no failed round");
        assert_eq!(
            session.stmts,
            ["1 + 1", "2 + 2"],
            "the comment-only line joins no submission"
        );
    }

    /// A line ending on an operator or `=` keeps asking: its right-hand
    /// side is the next line's, so the submission completes instead of the
    /// first line refusing to parse. A closed statement, a literal, and a
    /// control head (which takes its half on the same line) all end their
    /// submission, and a `:` command still wins over the open tail.
    #[test]
    fn a_dangling_tail_asks_for_the_rest_of_the_line() {
        let mut reader = scripted(vec![
            LineEvent::Line("const x =".into()),
            LineEvent::Line("6 * 7".into()),
        ]);
        assert!(
            matches!(read_submission(&mut reader), ReadOutcome::Text(text) if text == "const x =\n6 * 7")
        );
        assert_eq!(reader.recorded, ["const x =\n6 * 7"]);

        for (open, rest) in [
            ("1 +", "2"),
            ("fn f() ->", "int { 5 }"),
            ("const g = (a: int) =>", "a"),
            ("var h =", "5"),
        ] {
            let mut reader = scripted(vec![
                LineEvent::Line(open.into()),
                LineEvent::Line(rest.into()),
            ]);
            let expected = format!("{open}\n{rest}");
            assert!(
                matches!(read_submission(&mut reader), ReadOutcome::Text(text) if text == expected),
                "`{open}` owes its right-hand side"
            );
        }

        // a closed statement ends at its own line
        let mut reader = scripted(vec![
            LineEvent::Line("1 + 1".into()),
            LineEvent::Line("2".into()),
        ]);
        assert!(matches!(read_submission(&mut reader), ReadOutcome::Text(text) if text == "1 + 1"));

        // the command wins over the open tail, exactly as it wins over an
        // open bracket
        let mut reader = scripted(vec![
            LineEvent::Line("1 +".into()),
            LineEvent::Line(":quit".into()),
        ]);
        assert!(matches!(read_submission(&mut reader), ReadOutcome::Text(text) if text == ":quit"));

        // end of input drops the open tail with its own note
        let mut reader = scripted(vec![LineEvent::Line("1 +".into()), LineEvent::Eof]);
        assert!(matches!(read_submission(&mut reader), ReadOutcome::Eof));
        assert!(reader.recorded.is_empty(), "the dropped tail never recalls");
    }

    /// End of input inside an open submission drops the unfinished text: it
    /// is not a program, and running it would report the wrapper's own
    /// braces instead of the reader's gap.
    #[test]
    fn end_of_input_inside_a_submission_drops_it() {
        let mut reader = scripted(vec![LineEvent::Line("const x = (".into()), LineEvent::Eof]);
        assert!(matches!(read_submission(&mut reader), ReadOutcome::Eof));
        assert!(reader.recorded.is_empty(), "the dropped text never recalls");
    }

    /// Ctrl-C at the prompt keeps the session: the injected interrupt
    /// discards the line in progress, the loop re-issues the prompt, and
    /// the next submission commits and runs.
    #[test]
    fn ctrl_c_at_the_prompt_keeps_the_session() {
        let mut reader = scripted(vec![
            LineEvent::Interrupted,
            LineEvent::Line("1 + 1".into()),
            LineEvent::Eof,
        ]);
        let mut session = Session::new(SchedulerArgs::default());
        let failed = drive(&mut session, &mut reader).expect("the session ends cleanly");
        assert!(!failed, "the clean session reports no failed round");
        assert_eq!(
            session.stmts,
            ["1 + 1"],
            "the post-interrupt line committed"
        );
        assert_eq!(reader.recorded, ["1 + 1"]);
    }

    /// The editor layer records what it is asked to recall into its own
    /// history store (the up/down recall itself is the editor's).
    #[test]
    fn the_editor_records_history_entries() {
        // the store-less construction keeps the unit test hermetic: a
        // live cache root's history would leak into the count
        let mut editor =
            EditorInput::with_history(None).expect("the editor starts without a terminal");
        editor.record("1 + 1");
        assert_eq!(editor.editor.history_mut().len(), 1);
    }

    /// The history persists across editor constructions: the load at the
    /// construction reads the file the last session's end appended (the
    /// resolvable cache root's store), so up/down recall crosses an exit.
    /// A session whose root resolves none keeps the in-memory store and
    /// persists nothing.
    #[test]
    fn history_persists_across_editor_constructions() {
        let path = std::env::temp_dir().join(format!(
            "ds-repl-history-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_file(&path);
        {
            let mut reader =
                EditorInput::with_history(Some(path.clone())).expect("the editor starts");
            reader.record("1 + 1");
            reader.record("2 + 2");
            reader.persist();
        }
        let again = EditorInput::with_history(Some(path.clone())).expect("the editor restarts");
        let history = again.editor.history();
        assert_eq!(history.len(), 2, "the last session's submissions recall");
        let second = history
            .get(1, rustyline::history::SearchDirection::Forward)
            .expect("the history reads")
            .expect("the second entry recalls");
        assert_eq!(second.entry, "2 + 2");

        let mut memory_only = EditorInput::with_history(None).expect("the editor starts");
        memory_only.record("3 + 3");
        memory_only.persist();

        let _ = std::fs::remove_file(&path);
    }

    /// The cancel placement gate rides the submission gate like every
    /// other pass: a `cancel` the session's `main` reaches with no
    /// nursery frame above it refuses the round (the DS2064 class), the
    /// submission never commits, and the session stays usable; a cancel
    /// under a spawned nursery child answers its own boundary and
    /// commits.
    #[test]
    fn an_entry_chain_cancel_refuses_and_a_spawned_one_commits() {
        let mut reader = scripted(vec![
            LineEvent::Line("cancel(net_err::timeout)".into()),
            LineEvent::Line("1 + 1".into()),
            LineEvent::Eof,
        ]);
        let mut session = Session::new(SchedulerArgs::default());
        let failed = drive(&mut session, &mut reader).expect("the session ends cleanly");
        assert!(failed, "the refused round reports in the status");
        assert_eq!(
            session.stmts,
            ["1 + 1"],
            "the refused submission never commits; the next one does"
        );

        // the spawned chain's legal shape: the nursery-owning fn
        // returns the union the boundary unions the payload through,
        // and the spawned body carries no cancel of the entry's own
        // fiber
        let mut reader = scripted(vec![
            LineEvent::Line("fn raced() -> net_err | none {".into()),
            LineEvent::Line("  nursery {".into()),
            LineEvent::Line("    spawn { cancel(net_err::timeout) }".into()),
            LineEvent::Line("  }".into()),
            LineEvent::Line("  none".into()),
            LineEvent::Line("}".into()),
            LineEvent::Line("raced()".into()),
            LineEvent::Eof,
        ]);
        let mut session = Session::new(SchedulerArgs::default());
        let failed = drive(&mut session, &mut reader).expect("the session ends cleanly");
        assert!(
            !failed,
            "the spawned child's cancel answers its own boundary"
        );
        assert_eq!(session.decls.len(), 1, "the fn commits");
        assert_eq!(session.stmts.len(), 1, "the clean submission commits");
    }
}

#[cfg(test)]
mod rename_tests {
    use super::{name_at, rename_name, rewrite_name};

    /// The rename lands on the declared name token's own position: a name
    /// that is a substring of the `const`/`var`/`fn` head, of a leading
    /// comment, or of the initializer never captures the rewrite, and a
    /// multi-line line renames at its first content line.
    #[test]
    fn the_rename_lands_on_the_declared_name_token() {
        assert_eq!(name_at("const n = 5"), Some(("n".to_owned(), 6)));
        assert_eq!(rename_name("const n = 5", "__x"), "const __x = 5");
        assert_eq!(rename_name("var a = a + 1", "__x"), "var __x = a + 1");
        assert_eq!(
            rename_name("// n note\nconst n = 5", "__x"),
            "// n note\nconst __x = 5"
        );
        assert_eq!(
            rename_name("const m = (\n1,\n2)", "__x"),
            "const __x = (\n1,\n2)"
        );
        // a declaration block declares through the same token shape, past
        // an attribute and a `pub` prefix
        assert_eq!(
            rename_name("fn twice(x: int) -> int { x * 2 }", "__x"),
            "fn __x(x: int) -> int { x * 2 }"
        );
        assert_eq!(
            rename_name("#[derive(show)]\nstruct point {\n  x: int\n}", "__x"),
            "#[derive(show)]\nstruct __x {\n  x: int\n}"
        );
        assert_eq!(name_at("pub extern fn f()"), Some(("f".to_owned(), 14)));
    }

    /// The dead-reference rewrite lands on whole words only: the same rule
    /// `references_name` counts, so a spelling a drop refuses on is a
    /// spelling it rewrites.
    #[test]
    fn the_rewrite_lands_on_whole_words() {
        assert_eq!(
            rewrite_name("const a = twice(21)", "twice", "__d"),
            "const a = __d(21)"
        );
        assert_eq!(
            rewrite_name("const b = twice + twice()", "twice", "__d"),
            "const b = __d + __d()"
        );
        assert_eq!(
            rewrite_name("const c = twicefold(twice_)", "twice", "__d"),
            "const c = twicefold(twice_)"
        );
    }
}

#[cfg(test)]
mod query_riding_tests {
    use anyhow::Result;
    use ds_diag::FileId;
    use ds_lower::{LowerMode, lower_in_mode};
    use ds_mod::Hash128;
    use ds_query::{Analyzed, PackageId, PackageLinearity, QueryKey};

    use super::{
        LineEvent, MODULE, ReadsLines, SchedulerArgs, Session, drive, test_support::session_db,
    };

    /// The query-ridden lowering answers the backstop's bytes exactly:
    /// for every round of a growing session the module lowered over the
    /// `package_linearity` query's rows (the served walk's) equals the
    /// module the lowerer's own plain re-walk produces — module bytes,
    /// per-statement value ends, and the parked binder registrations —
    /// so riding the queries moves no observable answer.
    #[test]
    fn the_query_rows_lower_the_backstops_bytes_exactly() {
        let res =
            "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}";
        let point = "#[derive(show)]\nstruct point {\n  x: int\n}";
        let rounds: [(Vec<&str>, Vec<&str>); 4] = [
            (vec![res], vec!["const r = res { id: 7 }"]),
            (vec![res], vec![
                "const r = res { id: 7 }",
                "println(\"id ${r.id}\")",
            ]),
            (vec![res, point], vec![
                "const r = res { id: 7 }",
                "println(\"id ${r.id}\")",
                "const p = point { x: 1 }",
                "p",
            ]),
            (vec![res, point, "fn f(x: res) -> int { x.id * 2 }"], vec![
                "const r = res { id: 7 }",
                "println(\"id ${r.id}\")",
                "const p = point { x: 1 }",
                "p",
                "var v = res { id: 2 }",
                "v = res { id: 3 }",
                "f(r)",
            ]),
        ];
        let mut text = Session::text(&[], &[]);
        let (mut db, file) = session_db(&text);
        for (decls, stmts) in rounds {
            text = Session::text(
                &decls
                    .iter()
                    .map(|decl| (*decl).to_owned())
                    .collect::<Vec<_>>(),
                &stmts
                    .iter()
                    .map(|stmt| (*stmt).to_owned())
                    .collect::<Vec<_>>(),
            );
            db.set_file_content(file, &text).unwrap();
            let parse = db.get::<ds_query::ParseFile>(file).unwrap();
            assert!(
                parse.diagnostics.is_empty(),
                "round {decls:?}/{stmts:?} must parse: {:?}",
                parse.diagnostics
            );
            let analyzed = db.get::<Analyzed>(PackageId::new(0)).unwrap().analyzed;
            assert!(
                analyzed.checked.diags.is_empty(),
                "round {decls:?}/{stmts:?} must check: {:?}",
                analyzed.checked.diags
            );
            let rows = db
                .get::<PackageLinearity>(PackageId::new(0))
                .unwrap()
                .rows();
            let hash = Hash128::compute(text.as_bytes());
            let backstop = lower_in_mode(
                MODULE,
                hash,
                &analyzed.asts,
                &analyzed,
                None,
                LowerMode::ResumedFrame,
            )
            .unwrap();
            let queries = lower_in_mode(
                MODULE,
                hash,
                &analyzed.asts,
                &analyzed,
                Some(&rows),
                LowerMode::ResumedFrame,
            )
            .unwrap();
            assert_eq!(
                ds_mod::write(backstop.module()),
                ds_mod::write(queries.module()),
                "round {decls:?}/{stmts:?}: the served rows must lower the backstop's bytes"
            );
            assert_eq!(
                backstop.value_ends("main"),
                queries.value_ends("main"),
                "the per-statement value ends must agree"
            );
            assert_eq!(
                backstop.registered("main"),
                queries.registered("main"),
                "the parked binder registrations must agree"
            );
        }
    }

    /// A scripted read layer over fixed lines.
    struct Lines(Vec<LineEvent>);

    impl ReadsLines for Lines {
        fn read_line(&mut self, _prompt: &str) -> Result<LineEvent> {
            Ok(self.0.remove(0))
        }

        fn record(&mut self, _submission: &str) {}
    }

    /// The per-submission work the engine sees, counted: five clean
    /// submissions re-derive each package-grain pass exactly once (the
    /// necessary work — any edit can move any resolution, so the passes
    /// are package-grain by design) and parse the ambient and host
    /// exactly once for the whole session (the ambient's parse serves
    /// from the embedded blob and no submission touches it again). The
    /// one affine walk per submission serves both the gate's per-block
    /// stories and the lowering's facts seam: before the seam rode here,
    /// every submission's lowering re-walked the whole package — the
    /// ambient included — through the lowerer's plain backstop, a second
    /// full walk these counters could never see because it bypassed the
    /// engine entirely.
    #[test]
    fn five_submissions_recheck_each_pass_once() {
        let submissions = [
            "struct res: ~Copyable {\n  id: int\n  deinit { println(\"dying ${self.id}\") }\n}",
            "const r = res { id: 7 }",
            "r.id + 1",
            "fn f(x: int) -> int { x * 2 }",
            "f(3)",
        ];
        let mut events: Vec<LineEvent> = submissions
            .iter()
            .map(|line| LineEvent::Line((*line).to_owned()))
            .collect();
        events.push(LineEvent::Eof);
        let mut reader = Lines(events);
        let mut session = Session::new(SchedulerArgs::default());
        let failed = drive(&mut session, &mut reader).expect("the session ends cleanly");
        assert!(!failed, "the clean session reports no failed round");
        let db = &session.db;
        // file ids: the ambient (0), the host provision (1), the session (2)
        let session_file = FileId::new(2);
        let pkg = PackageId::new(0);
        let k = submissions.len();
        for (name, key) in [
            ("session parse", QueryKey::ParseFile(session_file)),
            ("expansion", QueryKey::Expanded(pkg)),
            ("resolve", QueryKey::Resolve(pkg)),
            ("checked package", QueryKey::CheckedPackage(pkg)),
            ("analyzed", QueryKey::Analyzed(pkg)),
            ("package linearity", QueryKey::PackageLinearity(pkg)),
            ("package effects", QueryKey::PackageEffects(pkg)),
            ("platform check", QueryKey::PlatformCheck(pkg)),
            ("pooled check", QueryKey::PooledCheck(pkg)),
            ("cancel check", QueryKey::CancelCheck(pkg)),
        ] {
            assert_eq!(
                db.compute_count(&key),
                k,
                "{name}: one re-derivation per submission, never two"
            );
        }
        assert_eq!(
            db.compute_count(&QueryKey::ParseFile(FileId::new(0))),
            1,
            "the ambient parses once for the whole session"
        );
        assert_eq!(
            db.compute_count(&QueryKey::ParseFile(FileId::new(1))),
            1,
            "the host provision parses once for the whole session"
        );
    }
}

#[cfg(test)]
mod placement_tests {
    use ds_lower::{LowerMode, lower_in_mode};
    use ds_mod::Hash128;
    use ds_query::{Analyzed, PackageId};

    use super::{MODULE, Session, placement, test_support::session_db};

    /// Lowers one session text and answers every `main` binder's placed
    /// words by statement position: the placement the parked frame's live
    /// words are read by (the binder's own name is what a `:drop` edits,
    /// so it stays out of the comparison).
    fn placed(text: &str) -> Vec<(usize, Vec<u8>)> {
        let (mut db, file) = session_db(text);
        db.set_file_content(file, text)
            .expect("the session text sets");
        let analyzed = db
            .get::<Analyzed>(PackageId::new(0))
            .expect("the session analyzes")
            .analyzed;
        assert!(
            analyzed.checked.diags.is_empty(),
            "the session text must check: {:?}",
            analyzed.checked.diags
        );
        let lowered = lower_in_mode(
            MODULE,
            Hash128::compute(text.as_bytes()),
            &analyzed.asts,
            &analyzed,
            None,
            LowerMode::ResumedFrame,
        )
        .expect("the session text lowers");
        let registered = lowered.registered("main").cloned().unwrap_or_default();
        let parse = db
            .get::<ds_query::ParseFile>(file)
            .expect("the session parses");
        let ast = parse.ast.as_deref().expect("the session tree");
        let mut rows: Vec<(usize, Vec<u8>)> = placement(ast, &registered)
            .into_iter()
            .map(|((at, _), words)| (at, words))
            .collect();
        rows.sort();
        rows
    }

    /// The dead line's rename keeps every later binder where the parked
    /// frame holds it, where removing the line moves them: slot words are
    /// bump-allocated in source order and never reclaimed, so a `:drop`
    /// may re-spell a line but never shorten the body ahead of a live
    /// binder (the string binder below keeps its counted word, the
    /// placement a scalar cannot show).
    #[test]
    fn the_rename_of_a_dead_line_moves_no_later_binder() {
        let decls = ["fn twice(x: int) -> int { x * 2 }".to_owned()];
        let kept = [
            "const a = twice(21)".to_owned(),
            "const s = string.default()".to_owned(),
            "1 + 1".to_owned(),
        ];
        let renamed = [
            "const __repl_dropped_1 = twice(21)".to_owned(),
            "const s = string.default()".to_owned(),
            "1 + 1".to_owned(),
        ];
        let removed = ["const s = string.default()".to_owned(), "1 + 1".to_owned()];
        let committed = placed(&Session::text(&decls, &kept));
        let spelled = placed(&Session::text(&decls, &renamed));
        let dropped = placed(&Session::text(&decls, &removed));
        assert_eq!(
            spelled, committed,
            "the rename must leave every binder's placement alone"
        );
        assert_ne!(
            dropped, committed,
            "removing the line moves the later binder out from under the parked frame's words"
        );
        assert!(
            committed.iter().any(|(_, words)| !words.is_empty()),
            "the later binder carries a counted word: {committed:?}"
        );
    }
}

#[cfg(test)]
mod test_support {
    use ds_query::Db;

    use super::{FileId, SESSION_FILE};

    /// The session-shaped database over the ambient, the host provision,
    /// and one session file: the exact registration [`Session::new`]
    /// performs, so a test lowers the same package the live REPL lowers.
    pub(super) fn session_db(text: &str) -> (Db, FileId) {
        let mut db = Db::with_declared_rows(crate::source::session_rows().clone())
            .with_world_caps(ds_stdlib::world_caps().clone());
        let _ambient = db.add_file(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE);
        let _host = db.add_file(crate::source::HOST_FILE, crate::source::HOST_SOURCE);
        let file = db.add_file(SESSION_FILE, text);
        (db, file)
    }
}

#[cfg(test)]
mod block_key_tests {
    use ds_diag::{FileId, Span};
    use ds_query::BlockId;

    use super::{BlockInfo, block_key_overflow};

    /// The skip diagnostic names the widened field's bound at the block's
    /// own span: a parsed source cannot reach the 32-bit bound, so the pin
    /// drives the report directly.
    #[test]
    fn a_block_past_the_key_field_reports_its_skip() {
        let block = BlockInfo {
            id: BlockId {
                file: FileId::new(0),
                index: u32::MAX,
            },
            span: Span::new(FileId::new(0), 4, 9),
        };
        let diag = block_key_overflow(&block);
        assert_eq!(diag.code.as_str(), "DS4023");
        assert_eq!(diag.labels.len(), 1);
        assert_eq!(diag.labels[0].span, block.span);
    }
}
