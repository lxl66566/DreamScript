//! The driver and introspection API: the run entries, breakpoints, sampling,
//! and the backtrace over the live frames.

use super::*;

/// Where a backtrace frame stands: a bytecode position, or parked inside
/// a hosted native's reentrant call — the synthetic reentry frame
/// `[Vm::call_hosted]` pushed carries the entry-frame sentinel return pc,
/// which names no real position, so the frame's caller renders the seam
/// instead of a bogus integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramePc {
    /// A real position in the frame's function: the trapping uop for the
    /// innermost frame, the callee's saved return pc for callers.
    At(CodePc),
    /// The frame called a native that reenters the VM per element (the
    /// container combinators' hosted calls): the frame parks inside the
    /// native, so no bytecode position exists.
    Hosted,
}

/// One backtrace entry: a real frame plus its tail chain's elided count.
#[derive(Clone, Debug, PartialEq)]
pub struct BacktraceFrame {
    /// The frame's module.
    pub module: String,
    /// The frame's function.
    pub func: String,
    /// Where the frame is.
    pub pc: FramePc,
    /// How many logical frames this physical frame elided via tail calls
    /// since the normal call that created it.
    pub elided: u32,
    /// The frame position resolved through the module's pc-to-span table,
    /// `None` before a region (or with the section stripped): the
    /// one source channel a renderer names a frame through.
    pub location: Option<SourceLocation>,
}

/// A source position the span table named: file name plus 1-based line
/// and column. The trap renderer, the debugger, and the sampler report
/// through this one shape; nothing else in the VM carries source text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLocation {
    /// The file name as the module's span table recorded it.
    pub file: String,
    /// 1-based line.
    pub line: u32,
    /// 1-based column.
    pub col: u32,
}

/// One hop of the boundary's recorded error chain: the frame whose
/// `?` error leg propagated, innermost first, source resolved through
/// the span table at read time.
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorTraceFrame {
    /// The frame's module.
    pub module: String,
    /// The frame's function.
    pub func: String,
    /// The propagation mark's pc.
    pub pc: u32,
    /// The position the span table names, `None` before a region.
    pub location: Option<SourceLocation>,
}

/// Where the debugger's armed breakpoint stopped the running fiber.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakpointHit {
    /// The module the stopped function runs in.
    pub module: String,
    /// The stopped function.
    pub func: String,
    /// The stop's instruction pc.
    pub pc: u32,
    /// The position the span table names, `None` before a region.
    pub location: Option<SourceLocation>,
}

/// A source position the host arms a breakpoint at: file name plus
/// 1-based line, resolved to instruction pcs through the span tables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breakpoint {
    /// The file name as the module's span table records it.
    pub file: String,
    /// 1-based line.
    pub line: u32,
}

/// One sampling histogram row: a frame position and its backward-branch
/// sample count, source resolved through the span table.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileRow {
    /// The frame's module.
    pub module: String,
    /// The frame's function.
    pub func: String,
    /// Recorded samples.
    pub hits: u64,
    /// The position the span table names, `None` before a region.
    pub location: Option<SourceLocation>,
}

/// What a debugged run ends on: the entry's own answer, or a breakpoint
/// stop the host inspects and resumes past ([`Vm::resume_fiber`]).
#[derive(Clone, Debug, PartialEq)]
pub enum DebugStop {
    /// The entry completed: its whole answer span.
    Answer(FrameAnswer),
    /// The running fiber stopped at an armed breakpoint: it stays
    /// resumable at the stop, [`Vm::breakpoint_hit`] names it.
    Breakpoint,
}

/// Where a root entry's drive goes when the compiled door met it.
enum RootEntry {
    /// No page rode the entry: the interpreted dispatch drives.
    Interpreted,
    /// The page completed the root: the drive's outcome stands.
    Done(Result<FrameAnswer, Trap>),
    /// The ride ended at a live frame (the cancel cut's resume) or at
    /// the entry frame (the suspension restart): the dispatch loop
    /// takes over there.
    Resume(Active, CodePc),
}

impl Vm {
    /// Runs an entry function to its `HALT` or entry-frame `RET`/`RETSPAN`
    /// and reports the resulting answer span: the root fiber's drive to
    /// completion. A multi-word answer (a tuple, a widened span)
    /// crosses whole — one word per span word, never a truncated head.
    /// The root's execution state resets per run (other pool fibers keep
    /// their state); on a `Trap` the state is kept for [`Vm::backtrace`], and
    /// the host that reports the trap must then call [`Vm::release_interrupted`]
    /// for the root: the kept frames' deinit hooks and their claim rows release
    /// only at a release door, the next run's reset, or pool-slot reuse.
    /// A root that parks with the host as resumer is re-entered with the
    /// bare `PLATFORM_NONE` tag as the park's answer — a `run` entry
    /// drives to completion; interactive stepping is
    /// [`Vm::resume_fiber`].
    pub fn run(&mut self, module: &str, func: &str, args: &[Value]) -> Result<FrameAnswer, Trap> {
        self.run_budgeted(module, func, args, None, 0)
    }

    /// The debugger's drive: exactly [`Vm::run`], except an armed
    /// breakpoint stop ends the drive with [`DebugStop::Breakpoint`] —
    /// the fiber stays resumable at the stop, [`Vm::breakpoint_hit`]
    /// names it, and [`Vm::resume_fiber`] continues the program (to the
    /// next stop or the entry's answer, whichever comes first).
    ///
    /// # Errors
    ///
    /// [`Vm::run`]'s own.
    pub fn run_debugged(
        &mut self,
        module: &str,
        func: &str,
        args: &[Value],
    ) -> Result<DebugStop, Trap> {
        self.debug_stops = true;
        let answer = self.run_budgeted(module, func, args, None, 0);
        self.debug_stops = false;
        match answer {
            Ok(_a) if self.breakpoint_park => {
                self.breakpoint_park = false;
                Ok(DebugStop::Breakpoint)
            },
            Ok(a) => Ok(DebugStop::Answer(a)),
            Err(e) => Err(e),
        }
    }

    /// The error-trace switch: armed, the `?` error leg's mark
    /// writes the failing frame's position into the running fiber's
    /// private ring. VM-layer state alone — no lowering input reads it,
    /// so flipping it changes no artifact.
    pub fn set_trace_errors(&mut self, on: bool) {
        self.trace_errors = on;
    }

    /// The running fiber's recorded error chain, innermost first: one
    /// hop per `?` error leg the fiber took, source resolved through the
    /// span tables at read time. The boundary prints it beside the
    /// unhandled-error message; the ring is the trap layer's diagnostic,
    /// carried by no error value.
    #[must_use]
    pub fn error_trace(&self) -> Vec<ErrorTraceFrame> {
        let fiber = &self.pool[self.current.index()];
        fiber
            .err_ring
            .iter()
            .map(|hop| {
                let (module, func, location) = self
                    .registry
                    .version(hop.version)
                    .and_then(|version| {
                        let f = version.functions().get(hop.func as usize)?;
                        let location =
                            version.location(hop.func, hop.pc).map(|(file, line, col)| {
                                SourceLocation {
                                    file: file.to_owned(),
                                    line,
                                    col,
                                }
                            });
                        Some((version.name().to_owned(), f.name.clone(), location))
                    })
                    .unwrap_or_else(|| ("(retired)".to_owned(), format!("fn {}", hop.func), None));
                ErrorTraceFrame {
                    module,
                    func,
                    pc: hop.pc,
                    location,
                }
            })
            .collect()
    }

    /// Arms the debugger's breakpoints: every span-table region whose
    /// position names one of the spots resolves to a stop pc, and the
    /// running fiber parks there before the word executes. Answers how
    /// many pcs the spots resolved to (a spot no installed module's
    /// table names resolves to nothing). An empty slice disarms.
    pub fn arm_breakpoints(&mut self, spots: &[Breakpoint]) -> usize {
        self.breakpoint_skip = None;
        self.last_breakpoint = None;
        self.breakpoint_park = false;
        if spots.is_empty() {
            self.breakpoints = None;
            return 0;
        }
        let mut set = BTreeSet::new();
        for row in 0..self.registry.version_rows() {
            let Some(version) = self.registry.version(VersionIdx(
                u32::try_from(row).expect("version rows fit u32"),
            )) else {
                continue;
            };
            let Some(spans) = version.pc_spans() else {
                continue;
            };
            for row_spans in &spans.funcs {
                for region in &row_spans.regions {
                    let named = spans.file(region.at.file).unwrap_or_default();
                    if spots
                        .iter()
                        .any(|spot| spot.file == named && spot.line == region.at.line)
                    {
                        set.insert((
                            u32::try_from(row).expect("version rows fit u32"),
                            row_spans.func,
                            region.pc,
                        ));
                    }
                }
            }
        }
        let resolved = set.len();
        self.breakpoints = Some(set);
        resolved
    }

    /// Whether the last drive ended parked at an armed breakpoint (the
    /// resume word is in the host's hand): read without consuming the
    /// stop's memory, which [`Vm::breakpoint_hit`] does.
    #[must_use]
    pub fn parked_at_breakpoint(&self) -> bool {
        self.breakpoint_park
    }

    /// The breakpoint the running fiber last stopped at, resetting the
    /// stop's memory: `None` once the program moved past it (a completed
    /// resume reads `None` exactly once).
    pub fn breakpoint_hit(&mut self) -> Option<BreakpointHit> {
        let (version, func, pc) = self.last_breakpoint.take()?;
        self.breakpoint_park = false;
        let named = self.registry.version(version).and_then(|version| {
            let f = version.functions().get(func as usize)?;
            let location = version
                .location(func, pc)
                .map(|(file, line, col)| SourceLocation {
                    file: file.to_owned(),
                    line,
                    col,
                });
            Some((version.name().to_owned(), f.name.clone(), location))
        });
        let Some((module, func_name, location)) = named else {
            return Some(BreakpointHit {
                module: "(retired)".to_owned(),
                func: format!("fn {func}"),
                pc,
                location: None,
            });
        };
        Some(BreakpointHit {
            module,
            func: func_name,
            pc,
            location,
        })
    }

    /// Arms the sampling profiler: every `every`-th taken backward
    /// branch records the running frame's position into the histogram
    /// (0 disarms and clears). A compiled page's stop door feeds the
    /// same histogram — one observation per door window records at the
    /// door's own position, the window advancing the tick by its edge
    /// volume — so a page-resident loop samples at the interpreted
    /// per-edge weight. The samples' source resolves only at report
    /// time, through the span tables — the shared substrate the trap
    /// renderer and the debugger read.
    pub fn arm_sampling(&mut self, every: u32) {
        self.sample_every = every;
        self.sample_tick = 0;
        if every == 0 {
            self.samples.clear();
        }
    }

    /// The sampling histogram, heaviest first: one row per sampled
    /// frame position, ties broken by module, function, and pc for a
    /// deterministic report.
    #[must_use]
    pub fn sampling_report(&self) -> Vec<ProfileRow> {
        let mut rows: Vec<((u32, u32, u32), u64)> =
            self.samples.iter().map(|(k, v)| (*k, *v)).collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        rows.into_iter()
            .map(|((version, func, pc), hits)| {
                let named = self.registry.version(VersionIdx(version)).and_then(|v| {
                    let f = v.functions().get(func as usize)?;
                    let location = v
                        .location(func, pc)
                        .map(|(file, line, col)| SourceLocation {
                            file: file.to_owned(),
                            line,
                            col,
                        });
                    Some((v.name().to_owned(), f.name.clone(), location))
                });
                let (module, func_name, location) =
                    named.unwrap_or_else(|| ("(retired)".to_owned(), format!("fn {func}"), None));
                ProfileRow {
                    module,
                    func: func_name,
                    hits,
                    location,
                }
            })
            .collect()
    }

    /// [`Vm::run`] under a total step budget (the comptime fence's
    /// runaway bound): the fueled instantiation of the dispatch loop
    /// charges one step per decoded instruction, and a drive past the
    /// budget answers [`Trap::OutOfFuel`] instead of hanging — a pure
    /// fn whose loop never terminates while its stack stays flat has
    /// no other termination witness. `heap_words` caps the payload words
    /// the drive may materialize (`0` leaves the heap unbounded): the
    /// same instantiation reads the store's materialized count against
    /// the cap and answers [`Trap::OutOfHeap`] past it, so a body that
    /// stays inside its steps while allocating without bound refuses
    /// instead of exhausting the host's memory. Both budgets are the
    /// calling host's policy, never a property of the code; every
    /// unbounded drive keeps [`Vm::run`].
    pub fn run_with_budget(
        &mut self,
        module: &str,
        func: &str,
        args: &[Value],
        fuel: u64,
        heap_words: u64,
    ) -> Result<FrameAnswer, Trap> {
        self.run_budgeted(module, func, args, Some(fuel), heap_words)
    }

    /// The last budgeted drive's unconsumed steps: the charge it never
    /// spent. A caller driving several budgeted runs against one
    /// compile-wide pool draws the pool down by the spent difference,
    /// so a drive that answers well inside its charge costs the pool
    /// only what it ran.
    pub fn last_fuel_left(&self) -> u64 {
        self.last_fuel_left
    }

    /// The two run entries' shared setup and drive: `fuel` selects the
    /// dispatch loop's instantiation, so the unbounded run's dispatch
    /// cost stays untouched (the pin table's contract), and `heap_words`
    /// arms that instantiation's object-heap cap beside it.
    pub(super) fn run_budgeted(
        &mut self,
        module: &str,
        func: &str,
        args: &[Value],
        fuel: Option<u64>,
        heap_words: u64,
    ) -> Result<FrameAnswer, Trap> {
        self.trap_pc = None;
        let (version, func_id) = self.resolve_entry(module, func, args)?;
        let frame_size = self.registry.pinned(version).functions()[func_id as usize]
            .layout
            .frame_size() as usize;
        self.host_release(); // stash any interrupted drive's context
        // the reset door of the death walk: a halted or trapped root
        // drive's kept frames fire their deinits here, then release
        // their claims before the reset discards them (the tail-native
        // abandon's count dies here now, at the next run, instead of
        // leaking to the VM's drop) — and a trapped root's abandoned
        // nurseries die with it here, their never-entered children
        // releasing their rows and slots the same way
        self.teardown_fiber(FIBER_ROOT, &[]);
        self.release_owned_nurseries(FIBER_ROOT);
        let root = &mut self.pool[FIBER_ROOT.index()];
        root.segment.clear();
        root.err_ring.clear();
        Self::push_entry_frame(root, version, func_id, args, frame_size);
        root.resume = None;
        root.resumer = None;
        root.state = FiberState::Running;
        let root_slot = &mut self.pool[FIBER_ROOT.index()];
        std::mem::swap(&mut self.stack, &mut root_slot.segment);
        std::mem::swap(&mut self.callinfo, &mut root_slot.callinfo);
        std::mem::swap(&mut self.objects, &mut root_slot.objects);
        self.current = FIBER_ROOT;
        self.ctx_live = true;
        self.refresh_cancel_armed();
        let active = Active {
            version,
            func: func_id,
        };
        let answer = if let Some(fuel) = fuel {
            self.fuel = fuel;
            self.fuel_armed = true;
            self.heap_cap = heap_words;
            self.heap_base = self.objects.materialized_words();
            let answer = match self.word1_root_entry(version, func_id) {
                RootEntry::Done(answer) => answer,
                RootEntry::Resume(active, pc) => self.root_drive::<true>(active, pc),
                RootEntry::Interpreted => self.root_drive::<true>(active, CodePc(0)),
            };
            // the leftover before the reset: the steps the drive was
            // charged and never spent, which the calling pool keeps
            self.last_fuel_left = self.fuel;
            answer
        } else {
            self.fuel_armed = false;
            match self.word1_root_entry(version, func_id) {
                RootEntry::Done(answer) => answer,
                RootEntry::Resume(active, pc) => self.root_drive::<false>(active, pc),
                RootEntry::Interpreted => self.root_drive::<false>(active, CodePc(0)),
            }
        };
        self.fuel = 0;
        self.fuel_armed = false;
        self.heap_cap = 0;
        // the blocking twin's stop flag answers the same shutdown trap
        // the reactor path's wake does: record the observation so the
        // host reads one fact whatever door the event came through
        if matches!(answer, Err(Trap::Shutdown)) {
            self.shutdown = true;
        }
        answer
    }

    /// The completed root's boundary, shared by the interpreted drive's
    /// death and the compiled entry's answer: the exit facts drain (a
    /// container's death cascade inside the final scope's drop sequence
    /// fires before the host takes the answer), the drive's context
    /// stashes, and the answer span crosses to the host, one delivered
    /// word per span word.
    fn finish_root(&mut self, answer: FrameAnswer) -> Result<FrameAnswer, Trap> {
        if self.chan_fires_pending() {
            let drained = self.drain_chan_fires();
            // the death door released the store's intern pins (the
            // canonical copies a borrow load names) before this drive,
            // whose hook bodies pin fresh copies of their own literals:
            // no frame of this store runs again, so the fire door runs
            // the same idempotent release and drops the intern rows the
            // drive reopened
            self.objects.release_pins();
            self.reclaim_fiber_kstr_rows(self.current);
            drained?;
        }
        self.host_release();
        for value in answer.as_slice() {
            self.host_delivery(value);
        }
        Ok(answer)
    }

    /// The root entry's compiled door: a flipped entry rides its page
    /// instead of the interpreted dispatch — the same seam a compiled
    /// callee's call rides, entered with the entry frame's own staging.
    /// The parameters the entry frame carries copy into the
    /// outgoing-argument area the seam reads, the raw words a call site
    /// stages. A completed answer runs the root's death boundary; a page
    /// trap takes the row the entered page's frame carries (the tail
    /// hops' count, a tail-reused frame's size) and pushes the compiled
    /// hops above it, the positions tier 1's pushed frames would render;
    /// a cancel cut rides the same `cancel_current` the dispatch's arms
    /// ride. The interpreted dispatch answers unchanged when the switch
    /// is off, the descriptor never flipped, or a staging refusal named
    /// no entered page (nothing ran, so nothing re-runs).
    fn word1_root_entry(&mut self, version: VersionIdx, func_id: u32) -> RootEntry {
        // the debugger's stop-before guards the interpreted dispatch's
        // per-word read, and a preempt-batch drive's cargo door wants a
        // call site to resume at — the entry frame has neither, so a
        // debugged or worker-batched drive stays interpreted
        if !self.tier2 || self.breakpoints.is_some() || self.cargo_door.is_some() {
            return RootEntry::Interpreted;
        }
        if self.registry.pinned(version).word1(func_id).is_none() {
            return RootEntry::Interpreted;
        }
        let layout = self.registry.pinned(version).functions()[func_id as usize]
            .layout
            .clone();
        let body_len = layout.body_len();
        let params_len = layout.params_len();
        // the outgoing-argument area sizes to this function's own call
        // sites; an entry whose area cannot carry its parameters stays
        // interpreted
        if layout.arg_area_len() < params_len {
            return RootEntry::Interpreted;
        }
        let arg_start = layout.arg_area().start;
        for index in 0..params_len {
            let from = word_of(0, index, body_len);
            let to = word_of(0, arg_start + index, body_len);
            self.stack[to] = self.stack[from];
        }
        // the eligibility gate, the dispatch hook's own spelling: an
        // OSR-eligible body (the facts bit — no guarded self-call, no
        // self tail transfer) arms the marking and stamps the armed
        // stop-door shim into this seam's own context, the marking
        // save/restored around the seam call
        let osr_eligible = self
            .registry
            .pinned(version)
            .word1(func_id)
            .is_some_and(|facts| facts.osr_eligible);
        let was_osr = self.osr_entered.take();
        if osr_eligible {
            self.osr_entered = Some(func_id);
        }
        let vm = std::ptr::from_ref(self);
        let ctx = word1::word1_ctx(
            &self.registry,
            &self.objects,
            &self.pool,
            &self.claims,
            self.current,
            self.ctx_live,
            version,
            vm,
            &mut self.out,
        );
        let ctx = if osr_eligible { word1::arm_osr_shim(ctx) } else { ctx };
        let outcome = word1::call(
            &self.registry,
            &self.stack,
            &ctx,
            version,
            func_id,
            &layout,
            0,
            &[],
        );
        self.osr_entered = was_osr;
        match outcome {
            // the page answered the root: the death boundary runs the
            // same walk the interpreted drive's death did — the
            // delivered word's claim crosses with it, the store's
            // intern pins release (the canonical copies the page's
            // borrow loads named), the kstr rows drop, and the fiber's
            // arena releases whole (the page's boundary bracket left
            // the cursor at the frame entry; the death rewinds to the
            // base the interpreted death rewinds to) — then the drain
            // and delivery
            Ok(Some(word1::SeamAnswer::Word(value))) => {
                if let Value::Ref(word) = value {
                    self.claims[self.current.index()].release(word);
                }
                self.objects.release_pins();
                self.reclaim_fiber_kstr_rows(self.current);
                self.pool[self.current.index()].arena.release_all();
                let fiber = &mut self.pool[self.current.index()];
                fiber.state = FiberState::Dead;
                fiber.resume = None;
                RootEntry::Done(self.finish_root(FrameAnswer::one(value)))
            },
            // the root entry's whole-span answer crosses the same death
            // boundary the word answer crosses: every Ref word's claim
            // releases with its delivered word, then the pins, the kstr
            // rows, and the arena, the span riding the completion whole —
            // the interpreted drive's span death, word for word. A
            // staging refusal names no entered page, so nothing ran and
            // the interpreted dispatch answers either way
            Ok(Some(word1::SeamAnswer::Span { words, len })) => {
                for &word in &words[..len] {
                    if let Value::Ref(word) = word {
                        self.claims[self.current.index()].release(word);
                    }
                }
                self.objects.release_pins();
                self.reclaim_fiber_kstr_rows(self.current);
                self.pool[self.current.index()].arena.release_all();
                let fiber = &mut self.pool[self.current.index()];
                fiber.state = FiberState::Dead;
                fiber.resume = None;
                RootEntry::Done(self.finish_root(FrameAnswer::many(words[..len].to_vec())))
            },
            Ok(None) | Err(word1::SeamRefusal::Trap { page: None, .. }) => RootEntry::Interpreted,
            // the cut fiber is the root with no resume point: the
            // sentinel death the dispatch arms answer when no frame
            // resumes
            Err(word1::SeamRefusal::Cancel) => match self.cancel_current() {
                Some((active, pc)) => RootEntry::Resume(active, pc),
                None => RootEntry::Done(Ok(FrameAnswer::one(Value::Tag(PLATFORM_CANCELLED)))),
            },
            // the batch pump's stop door never arms on a root drive
            // (the door refuses to engage under it), so this ride-end
            // answers the same sentinel death
            Err(word1::SeamRefusal::Cargo) => {
                RootEntry::Done(Ok(FrameAnswer::one(Value::Tag(PLATFORM_CANCELLED))))
            },
            // the fair OSR exit: the spill run moved the edge transfer
            // into the anchors — the live set decodes into the standing
            // entry frame's slots (fp 0, slot i at 1+i), the words the
            // interpreted continuation reads — and the dispatch loop
            // takes over at the back edge's own pc, mid-body, the
            // resume never a whole-body restart
            Err(word1::SeamRefusal::Fair { func, at, live }) => {
                let kinds = self.registry.pinned(version).functions()[func as usize]
                    .layout
                    .slots();
                for (slot, word) in live.iter().enumerate() {
                    let Some(kind) = kinds.get(slot) else {
                        break;
                    };
                    let frame_slot = 1 + slot;
                    if frame_slot < self.stack.len() {
                        self.stack[frame_slot] = Word::Slot(word1::value_of(*word, *kind));
                    }
                }
                RootEntry::Resume(Active { version, func }, CodePc(at))
            },
            // the dev host's suspension request the page's door observed:
            // the request is consumed, and the dispatch loop takes over
            // at the entry frame — the hook re-consults the page, whose
            // restart runs the body whole, the same transparent re-drive
            // an interpreted root's suspension park takes at this
            // boundary
            Err(word1::SeamRefusal::Suspend) => RootEntry::Resume(
                Active {
                    version,
                    func: func_id,
                },
                CodePc(0),
            ),
            Err(word1::SeamRefusal::Trap {
                trap,
                page: Some(page),
            }) => {
                // the report's first row is the entered page's own: the
                // seam hop a compiled call rides never happened here, so
                // that row rides the live entry frame instead of pushing —
                // the identity and the reused frame's size the entered
                // page's tail hops left, the count they accumulated
                let frames = word1::report_frames(version, &page, 0);
                let (row_version, row_fn, _, row_elided) = frames[0];
                let row_layout = self.registry.pinned(row_version).functions()[row_fn as usize]
                    .layout
                    .clone();
                let frame_size = row_layout.frame_size();
                match &mut self.stack[0] {
                    Word::Meta(meta) => {
                        meta.frame_size = frame_size;
                        meta.tail.elided = meta.tail.elided.saturating_add(row_elided);
                    },
                    Word::Slot(_) => {},
                }
                self.callinfo[0].func = row_fn;
                // the compiled hops below the entered page push as tier 1's
                // calls would have, each at its caller's call-site position
                // (the hosted rows a hosted trap kept ride at the tail, the
                // sentinel metadata rendering them hosted)
                let mut st = StackState {
                    stack: &mut self.stack,
                    callinfo: &mut self.callinfo,
                    versions: &self.registry,
                    limit: self.limit,
                    max_len: &mut self.pool[self.current.index()].max_len,
                };
                let pushed = st.push_report_chain(&frames[1..], 0, row_layout.body_len());
                let at = if pushed.is_ok() {
                    CodePc(page.at)
                } else {
                    // the hops' pushes refused: the entered page's own
                    // call site answers, the first hop's word
                    CodePc(page.rows[0].pc)
                };
                self.trap_pc = Some(at);
                self.host_release();
                // the drive may have ended on a nursery child entered
                // in-language: ledger it and raise its nursery's flag
                self.trap_child(self.current, &trap);
                // the trap's payload word crosses to the host
                self.trap_delivery(&trap);
                RootEntry::Done(Err(trap))
            },
        }
    }

    /// A root drive's completion loop, shared by the two run entries:
    /// the constant parameter selects the dispatch loop's instantiation,
    /// so the unbounded drive compiles exactly the dispatch it always
    /// had and the budgeted drive adds its per-instruction step charge
    /// inside the fueled instantiation alone. `pc` is where the dispatch
    /// resumes: the entry's first word for a fresh drive, the ride-end
    /// position a compiled entry's cancel cut hands back.
    pub(super) fn root_drive<const FUELED: bool>(
        &mut self,
        active: Active,
        pc: CodePc,
    ) -> Result<FrameAnswer, Trap> {
        let mut active = active;
        let mut pc = pc;
        loop {
            match self.execute_host_step::<FUELED>(active, pc, usize::MAX) {
                Ok(DriveOutcome::Died(answer)) => {
                    return self.finish_root(answer);
                },
                Ok(DriveOutcome::Yielded(_)) => {
                    // a debugged root's breakpoint stop hands the host
                    // the parked fiber: the drive ends, the host inspects
                    // (the backtrace now carries positions) and resumes
                    // through [`Vm::resume_fiber`]. An un-debugged run
                    // never parks this way, so the switch_in path is the
                    // ordinary one.
                    if self.breakpoint_park && self.debug_stops {
                        self.host_release();
                        return Ok(FrameAnswer::one(Value::Tag(PLATFORM_NONE)));
                    }
                    let (a, p) = self.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
                    active = a;
                    pc = p;
                },
                // the drive went quiet on a world park: register the
                // wait, then the single-thread executor's continuation —
                // the next ready fiber (FIFO), the reactor's wait
                // bridging the gap when nothing is runnable
                Ok(DriveOutcome::WorldPark(req)) => {
                    if let ParkKind::World(wait) = req.kind {
                        self.register_wait(req.fiber, wait);
                    }
                    match self.executor_continue(FIBER_ROOT, None) {
                        Ok(ExecutorStep::Continue((a, p))) => {
                            active = a;
                            pc = p;
                        },
                        Ok(ExecutorStep::HostAnswer(answer)) => {
                            self.host_release();
                            for value in answer.as_slice() {
                                self.host_delivery(value);
                            }
                            return Ok(answer);
                        },
                        Ok(ExecutorStep::Shutdown) => {
                            self.host_release();
                            return Err(Trap::Shutdown);
                        },
                        // the blocking drive never idles: its wait loops
                        // until a wake
                        Ok(ExecutorStep::Idle) => {
                            unreachable!("the blocking executor wait never idles")
                        },
                        Err(trap) => {
                            self.trap_pc = self.executor_trap_anchor(Some(pc));
                            self.host_release();
                            self.trap_child(self.current, &trap);
                            self.trap_delivery(&trap);
                            return Err(trap);
                        },
                    }
                },
                Ok(DriveOutcome::Frame(_)) => {
                    unreachable!("a host drive answers no reentry frame")
                },
                Ok(DriveOutcome::Interlock(_)) => {
                    unreachable!("the step drains every interlock before returning")
                },
                Err((trap, at)) => {
                    self.trap_pc = Some(at);
                    self.host_release();
                    // the drive may have ended on a nursery child entered
                    // in-language: ledger it and raise its nursery's flag
                    self.trap_child(self.current, &trap);
                    // the trap's payload word crosses to the host
                    self.trap_delivery(&trap);
                    return Err(trap);
                },
            }
        }
    }

    /// Whether the live call chain still carries this drive's reentry
    /// frame (the sentinel-metadata frame [`Vm::call_hosted`] pushed at
    /// `boundary - 1`): the honesty condition for effects that cannot
    /// suspend the Rust-side native loop. A fiber switched in mid-drive
    /// never carries one — a resumable fiber parks only at switch
    /// points, never mid-native — so the sentinel test cannot
    /// false-positive across a switch.
    pub(super) fn reentry_live(&self, boundary: usize) -> bool {
        if boundary == usize::MAX || self.callinfo.len() < boundary {
            return false;
        }
        matches!(
            self.stack[self.callinfo[boundary - 1].fp],
            Word::Meta(m) if m.return_pc.0 == u32::MAX
        )
    }

    /// Whether a tail site's compiled span answer may enter the callee's
    /// page: the original caller's overlay must hold the width — the same
    /// face RETSPAN's own check raises RetSpanTooWide through — while the
    /// reentry frame and the root answer through the drive outcome, no
    /// caller overlay reads them, and a callee with no compiled entry
    /// gates nothing. The gate reads before the page runs, so no page
    /// effect ever stands behind a refused answer.
    pub(super) fn word1_tail_span_fits(
        &self,
        version: VersionIdx,
        func: u32,
        fp: usize,
        boundary: usize,
    ) -> bool {
        let at_reentry = boundary != usize::MAX
            && self.callinfo.len() == boundary
            && matches!(self.stack[fp], Word::Meta(m) if m.return_pc.0 == u32::MAX);
        if self.callinfo.len() <= 1 || at_reentry {
            return true;
        }
        match self.registry.pinned(version).word1(func) {
            None => true,
            Some(facts) => usize::from(facts.words) <= self.caller_arg_area().unwrap_or(usize::MAX),
        }
    }

    /// The outgoing-argument area of the frame below the executing one,
    /// when the chain has one: a tail site's answer overlays that caller's
    /// area, never the reusing frame's own.
    pub(super) fn caller_arg_area(&self) -> Option<usize> {
        let at = self.callinfo.len().checked_sub(2)?;
        let caller = &self.callinfo[at];
        Some(
            self.registry.pinned(caller.module).functions()[caller.func as usize]
                .layout
                .arg_area_len(),
        )
    }

    /// The position an executor-sourced trap reports at: the fiber the
    /// last drive ended on, when it stands parked, anchors at its resume
    /// point's park position — the stall guard's report renders the
    /// stranded fiber's parking site this way, where the last step's own
    /// start pc would render a stale position for any step that parked
    /// mid-way. A woken fiber's staged trap, or a fiber the drive never
    /// left, answers `last_step` — `None` when the pump drove no step.
    pub(crate) fn executor_trap_anchor(&self, last_step: Option<CodePc>) -> Option<CodePc> {
        let fiber = &self.pool[self.current.index()];
        fiber
            .resume
            .as_ref()
            .filter(|_| {
                matches!(
                    fiber.state,
                    FiberState::Suspended | FiberState::WorldParked | FiberState::Preempted
                )
            })
            .map(|point| point.park)
            .or(last_step)
    }

    /// Renders the live frames of the fiber the last drive ended on
    /// (innermost first): each real frame with its position plus the
    /// tail-chain elided count. The counter is always available;
    /// per-elision `ElisionRecord`s for lazy materialization come with
    /// per-fiber debug recording, so the count reports how many logical frames
    /// a debugger would materialize later.
    #[must_use]
    pub fn backtrace(&self) -> Vec<BacktraceFrame> {
        let fiber = &self.pool[self.current.index()];
        let mut frames = Vec::with_capacity(fiber.callinfo.len());
        for depth in (0..fiber.callinfo.len()).rev() {
            let ci = &fiber.callinfo[depth];
            let f = &self.registry.pinned(ci.module).functions()[ci.func as usize];
            let pc = if depth + 1 == fiber.callinfo.len() {
                FramePc::At(self.trap_pc.unwrap_or(CodePc(0)))
            } else {
                match fiber.segment[fiber.callinfo[depth + 1].fp] {
                    Word::Meta(m) if m.return_pc.0 == u32::MAX => FramePc::Hosted,
                    Word::Meta(m) => FramePc::At(m.return_pc),
                    Word::Slot(_) => FramePc::At(CodePc(0)),
                }
            };
            let elided = match fiber.segment[ci.fp] {
                Word::Meta(m) => m.tail.elided,
                Word::Slot(_) => 0,
            };
            let version = self.registry.pinned(ci.module);
            let location = match pc {
                FramePc::At(at) => {
                    version
                        .location(ci.func, at.0)
                        .map(|(file, line, col)| SourceLocation {
                            file: file.to_owned(),
                            line,
                            col,
                        })
                },
                FramePc::Hosted => None,
            };
            frames.push(BacktraceFrame {
                module: version.name().to_owned(),
                func: f.name.clone(),
                pc,
                elided,
                location,
            });
        }
        frames
    }
}
