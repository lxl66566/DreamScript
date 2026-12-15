//! The claims-driven teardown: the drain walk over a dying fiber's frames, the
//! deinit-hook directories, and the drive the hooks run under.

use super::*;

impl Vm {
    /// [`Self::drain_claims`] holding `held` back — a word about to ride
    /// its recorded outcome to a delivery keeps its claim. The claims are
    /// taken before any dec runs, so both doors ride the walk's no-ledger
    /// dec: a fiber running under the live context through its context
    /// store, every other case (and every fiber while the drive is parked)
    /// through the pool, the scratch never receiving a walk's dec.
    pub(super) fn drain_claims_except(&mut self, fiber: FiberId, held: &[RefId]) {
        let live_here = self.ctx_live && fiber == self.current;
        for (word, n) in self.claims[fiber.index()].take_all_except(held) {
            for _ in 0..n {
                let _ = if live_here {
                    self.heaps().dec_walk(word)
                } else {
                    self.heaps_walk().dec_walk(word)
                };
            }
        }
        // the door's frames never run again, so the fiber's intern pins
        // release with the walk (interrupted, marking, reuse, and reset
        // deaths; a live-here death releases again in `die_current`,
        // idempotently)
        if live_here {
            self.objects.release_pins();
        } else {
            self.pool[fiber.index()].objects.release_pins();
        }
        // the release freed the store's canonical string copies, so this
        // fiber's intern rows are stale hints from here on — and code can
        // still run on this context (the teardown pass fires its hook
        // drives again after this drain): drop the rows, so every later
        // load re-interns through the full path instead of serving a
        // freed id off a pinned-row hit
        self.reclaim_fiber_kstr_rows(fiber);
        // the door's frames never run again, so the fiber's arena
        // temporaries die with them: a wholesale rewind to the base, the
        // frame marks dropping with it (a recycled slot starts empty)
        self.pool[fiber.index()].arena.release_all();
    }

    /// The teardown deinit pass (teardown walks frames running deinits):
    /// every deinit claim of the dying fiber's kept frames
    /// whose liveness the claim ledger certifies fires its hook, exactly
    /// once, deterministically — frames innermost-first (an unwind's
    /// order), each frame's claims in directory (drop-site) order. The
    /// drive rides [`Vm::call_hosted`] on a live context: the dying
    /// fiber's own when it is current (the cancel-cut door), a takeover
    /// of its parked context otherwise (interrupted and dead fibers carry
    /// no resume point, so the three ownership swaps run directly). A
    /// takeover over a live third fiber parks that fiber's context first
    /// and re-adopts it after the pass: the door's caller continues on
    /// its own frames.
    ///
    /// The drive rule: a teardown hook must return to its driver. A hook
    /// that parks (a yield, a resume switch), dies (a `HALT`), traps,
    /// observes a raised cancel flag at a backward branch, or calls a
    /// nursery control seam (the natives refuse at the dispatch under the
    /// drive flag) refuses with [`Trap::ReentrancyRefused`]; its
    /// already-run effects stand, the pass ends at that hook, and the
    /// remaining hooks' claims drain unfired — teardown never re-enters
    /// the nursery and never surfaces a user-hook failure, exactly the
    /// death walk's bogus-word honesty.
    pub(crate) fn fire_teardown_hooks(&mut self, fiber: FiberId, held: &[RefId]) {
        self.fire_teardown_hooks_past(fiber, held, None, None, true);
    }

    /// [`Self::fire_teardown_hooks`] with the REPL rollback's partial
    /// gate: `pre` — the pre-step ledger reading — and `parked` — the
    /// parked frame's words as the step entered — together skip every
    /// claim that was already live before the partial run started (a
    /// band set in the parked words is the parked frame's own binder, a
    /// span word already counted in the reading is a value moved into a
    /// dying frame through a parked binding), so only the claims the run
    /// itself established fire and every surviving value keeps its hook
    /// for its real death.
    pub(crate) fn fire_teardown_hooks_past(
        &mut self,
        fiber: FiberId,
        held: &[RefId],
        pre: Option<&ClaimReading>,
        parked: Option<&[Word]>,
        chan_sweep: bool,
    ) {
        if self.teardown_drive {
            // a door inside a teardown drive never starts a second pass.
            // The nursery seams refuse under the drive flag, so no path
            // reaches a door in-drive; this stays as the safety net for an
            // exotic switch tangle — the outer pass remains the only walker
            return;
        }
        let mut drives: Vec<(VersionIdx, FuncRef, Vec<Value>, Vec<Value>)> = Vec::new();
        // the cut sweep's queue fires go first: the queued span is the
        // innermost value's death, and its hook reads objects the drain
        // has not released yet. A guarded fact whose payload carries
        // another arm queues no drive — its held counts are the parked
        // frame's own, released by the drain
        if chan_sweep {
            for fire in self.sweep_chan_leases(fiber) {
                let Some(args) = fire.hook.member_args(&fire.words) else {
                    continue;
                };
                drives.push((
                    fire.hook.version,
                    FuncRef::new(fire.hook.module, fire.hook.func),
                    args.to_vec(),
                    Vec::new(),
                ));
            }
        }
        drives.extend(
            self.collect_teardown_drives(fiber, held, pre, parked)
                .into_iter()
                .map(|(row, callee, words)| (row, callee, words, Vec::new())),
        );
        // the pending fires: the loss doors that could not drive (the
        // deadline wake's deregistration) and the cascade deaths the
        // doors have not drained — each releasing its held edge counts
        // after its hook returns
        let mut pending = std::mem::take(&mut self.chan_fires);
        pending.extend(self.take_store_fires(fiber));
        self.objects.clear_fire_stamp();
        for fire in pending {
            if self.fire_gated_out(&fire) {
                // a stale queue fire, a corrupted fact, or a collector-staged
                // span naming a freed member: no hook fires, and the held edge
                // counts the fact kept alive release here
                for word in &fire.held {
                    if let Value::Ref(id) = word
                        && self.heaps().dec_edge(*id).is_err()
                    {
                        break;
                    }
                }
                continue;
            }
            let Some(args) = fire.hook.member_args(&fire.words) else {
                // a guarded fact whose payload carries another arm: no
                // hook, the held edge counts releasing alone
                for word in &fire.held {
                    if let Value::Ref(id) = word
                        && self.heaps().dec_edge(*id).is_err()
                    {
                        break;
                    }
                }
                continue;
            };
            drives.push((
                fire.hook.version,
                FuncRef::new(fire.hook.module, fire.hook.func),
                args.to_vec(),
                fire.held,
            ));
        }
        if drives.is_empty() {
            return;
        }
        let takeover = !(self.ctx_live && self.current == fiber);
        let interrupted = takeover.then_some(self.current).filter(|_| self.ctx_live);
        if takeover {
            self.host_release();
            let slot = &mut self.pool[fiber.index()];
            std::mem::swap(&mut self.stack, &mut slot.segment);
            std::mem::swap(&mut self.callinfo, &mut slot.callinfo);
            std::mem::swap(&mut self.objects, &mut slot.objects);
            self.current = fiber;
            self.ctx_live = true;
            self.refresh_cancel_armed();
        }
        self.teardown_drive = true;
        let mut refused = false;
        for (row, callee, words, release) in drives {
            if !refused {
                refused = self.call_hook_hosted(row, callee, &words).is_err();
            }
            // a refusing hook ends the pass (its effects stand, the hooks
            // behind it never fire), and every drive still releases the edge
            // counts its fire held back from the plain dec
            for word in &release {
                if let Value::Ref(id) = word
                    && self.heaps().dec_edge(*id).is_err()
                {
                    break;
                }
            }
        }
        self.teardown_drive = false;
        if takeover {
            self.host_release();
        }
        if let Some(resume) = interrupted {
            // the door fired mid-flight of a live fiber (a spawner's
            // recycle door over a dead slot): the drive's caller
            // continues on its own frames, so the parked context swaps
            // back in — otherwise it stays stranded in its slot while
            // the caller runs on the dying fiber's stale scratch buffer
            let slot = &mut self.pool[resume.index()];
            std::mem::swap(&mut self.stack, &mut slot.segment);
            std::mem::swap(&mut self.callinfo, &mut slot.callinfo);
            std::mem::swap(&mut self.objects, &mut slot.objects);
            self.current = resume;
            self.ctx_live = true;
            self.refresh_cancel_armed();
        }
    }

    /// The pass's drive list: for each kept frame (innermost-first) and
    /// each directory site (drop-site order), the hook target plus the
    /// span words read from the frame, gated on the site's establishment
    /// band when it carries one — the frame word the claim's
    /// registration set and every death path cleared, so the doors fire
    /// exactly the claims that live at their slots: Ref-free spans
    /// included, dead claims whose counts survive on outstanding borrows
    /// excluded. A bandless site (a hand-assembled shape) falls back to
    /// the claim ledger: every `Ref` word of the span must still hold
    /// its kind (the frame word is a live reference, not zero init or a
    /// clobbered slot) and a count (the claim's own drop releases its
    /// counts, so a dead claim answers zero), so a span with no `Ref`
    /// word stays unfired there. The held-back cancel payload skips, a
    /// word consumed by an earlier drive never fires twice, and each
    /// fired band clears in its frame word so a later door on the same
    /// kept frames cannot fire the claim again. Each drive names its
    /// owning frame's version row too: the hook declares in that row's
    /// module, so the hosted drive resolves it through the row (the
    /// frame-own rule), never the module's current slot.
    pub(super) fn collect_teardown_drives(
        &mut self,
        fiber: FiberId,
        held: &[RefId],
        pre: Option<&ClaimReading>,
        parked: Option<&[Word]>,
    ) -> Vec<(VersionIdx, FuncRef, Vec<Value>)> {
        let live = self.ctx_live && self.current == fiber;
        // the frames are read by index, innermost first: each frame's
        // version row is Copy, so the walk holds no handle at all
        let depth =
            if live { self.callinfo.len() } else { self.pool[fiber.index()].callinfo.len() };
        let mut drives = Vec::new();
        let mut driven_words: Vec<RefId> = Vec::new();
        let mut driven_bases: Vec<u8> = Vec::new();
        for index in (0..depth).rev() {
            let (fp, version, func) = if live {
                let frame = &self.callinfo[index];
                (frame.fp, frame.module, frame.func)
            } else {
                let frame = &self.pool[fiber.index()].callinfo[index];
                (frame.fp, frame.module, frame.func)
            };
            let Some(module_id) = self
                .registry
                .module_id(self.registry.pinned(version).name())
            else {
                continue;
            };
            let sites = self.hook_sites_for(version, func);
            if sites.is_empty() {
                continue;
            }
            driven_bases.clear();
            for site in sites.iter().copied() {
                // the partial gate's band witness: a site of the frame
                // the parked words cover whose establishment band was
                // already set before the partial run started belongs to
                // the parked frame's own binder — its claim survives the
                // rollback for the value's real death, so only a band
                // the run itself established fires
                if let (Some(words), Some(band)) = (parked, site.band) {
                    let at = fp + 1 + usize::from(band);
                    if matches!(words.get(at), Some(Word::Slot(Value::Tag(CLAIM_BAND_SET)))) {
                        continue;
                    }
                }
                if driven_bases.contains(&site.base) {
                    continue; // one value lives in one slot per frame
                }
                let Some((hook_row, callee, words)) = self.gate_teardown_site(
                    fiber,
                    fp,
                    version,
                    site,
                    module_id,
                    held,
                    &driven_words,
                    pre,
                ) else {
                    continue;
                };
                driven_bases.push(site.base);
                driven_words.extend(words.iter().filter_map(|w| match w {
                    Value::Ref(word) => Some(*word),
                    _ => None,
                }));
                if let Some(band) = site.band {
                    // the fired claim's band clears in the frame word
                    // itself: the drive runs the hook, not the body's own
                    // clear op, and a later door over the same kept frames
                    // (the recycle safety net) must never fire it twice
                    let at = fp + 1 + usize::from(band);
                    let cleared = Word::Slot(Value::Tag(CLAIM_BAND_CLEAR));
                    if live {
                        self.stack[at] = cleared;
                    } else {
                        self.pool[fiber.index()].segment[at] = cleared;
                    }
                }
                // the hook addresses its own module — this frame's for a
                // local hook, the linked dep's row for a foreign one — so
                // that row (not the chain's innermost entry) drives the
                // resolution
                drives.push((hook_row, callee, words));
            }
        }
        drives
    }

    /// One site's gate: reads the span words out of the frame (the live
    /// stack under the dying fiber's context, its pool segment otherwise)
    /// and checks every span word against the hook's parameter kinds. A
    /// site carrying an establishment band (the marker the body's own
    /// drop clears right after the hook call) reads the band word: set
    /// means the claim lives at this slot — the exact once-per-value
    /// witness, firing Ref-free spans and refusing dead claims whose
    /// counts survive on outstanding borrows. A bandless site (a
    /// hand-assembled shape) falls back to the claim ledger: every `Ref`
    /// word of the span must still hold a count. `pre` — the pre-step
    /// ledger reading of a partial run's rollback — skips the site when
    /// any `Ref` word already carried a count before the run started:
    /// that value survives the rollback through its parked claim.
    /// `None` = skip. The answered drive names the hook's own module —
    /// this frame's version row for a local hook, the linked dep's
    /// current row for a foreign one.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn gate_teardown_site(
        &self,
        fiber: FiberId,
        fp: usize,
        version: VersionIdx,
        site: HookSite,
        module_id: u32,
        held: &[RefId],
        driven_words: &[RefId],
        pre: Option<&ClaimReading>,
    ) -> Option<(VersionIdx, FuncRef, Vec<Value>)> {
        let (hook_row, hook_module, hook_fn) = match site.module {
            None => {
                let pinned = self.registry.pinned(version);
                (
                    version,
                    module_id,
                    pinned.functions().get(site.hook as usize)?,
                )
            },
            Some(dep) => {
                let name = self.registry.module_name(dep)?;
                let row = self.registry.slots(name)?.current_idx();
                let pinned = self.registry.pinned(row);
                (row, dep, pinned.functions().get(site.hook as usize)?)
            },
        };
        let params = hook_fn.layout.params();
        let width = usize::from(site.width);
        if params.len() != width {
            return None; // not this body's drop shape (a stale directory)
        }
        let read = |at: usize| -> Option<Value> {
            let word = if self.ctx_live && self.current == fiber {
                self.stack.get(fp + 1 + at)
            } else {
                self.pool[fiber.index()].segment.get(fp + 1 + at)
            }?;
            match word {
                Word::Slot(v) => Some(*v),
                Word::Meta(_) => None,
            }
        };
        let mut words = Vec::with_capacity(width);
        for at in usize::from(site.base)..usize::from(site.base) + width {
            words.push(read(at)?);
        }
        if !held.is_empty() {
            // the outcome's payload rides to a delivery: its values are
            // alive
            if words
                .iter()
                .any(|w| matches!(w, Value::Ref(word) if held.contains(word)))
            {
                return None;
            }
        }
        // the establishment band is the witness; span kinds still check
        // (a clobbered slot refuses) and a word an earlier drive consumed
        // never fires twice, but the ledger's counts gate nothing
        if site.band.is_some_and(|band| {
            !matches!(read(usize::from(band)), Some(Value::Tag(CLAIM_BAND_SET)))
        }) {
            return None;
        }
        let ledger_witness = site.band.is_none();
        let mut witness = false;
        // one match classifies each span word against the hook's parameter
        // kind: the layout's own Ref arm names its object (an arena word
        // refuses there — it classifies Ref but names no object), a Raw
        // parameter stages any word, every other kind checks once
        for (word, ty) in words.iter().zip(params.iter()) {
            match (word, ty) {
                (Value::Ref(id), SlotType::Ref) => {
                    if driven_words.contains(id)
                        || (ledger_witness && self.claims[fiber.index()].count_of(*id) == 0)
                        || pre.is_some_and(|reading| reading.count_of(*id) > 0)
                    {
                        return None;
                    }
                    witness = true;
                },
                (_, SlotType::Raw) => {},
                (_, SlotType::Ref) => return None,
                (word, ty) if word.slot_type() == *ty => {},
                _ => return None,
            }
        }
        // a band carries its own witness; the ledger path needs a Ref word
        (witness || site.band.is_some())
            .then(|| (hook_row, FuncRef::new(hook_module, site.hook), words))
    }

    /// The derived deinit-claim directory of one function (crates/ds-vm/
    /// src/claims.rs), cached per (version, function) and swept wholesale
    /// when the registry generation moves — the kstr cache's discipline. The
    /// key leaves out the version's module id, which the pinned row's name
    /// derives here alone.
    pub(crate) fn hook_sites_for(&mut self, version: VersionIdx, func: u32) -> Arc<Vec<HookSite>> {
        let generation = self.registry.generation();
        if self.hook_dirs_stamp != generation {
            self.hook_dirs.clear();
            self.hook_dirs_stamp = generation;
        }
        // the key is the version's pinned address: stable for the row's
        // whole life, and the directory clears at the same install that
        // sweeps the row, so a reused address never meets a stale row
        let pinned = self.registry.pinned(version);
        let key = (std::ptr::from_ref(pinned) as usize, func);
        if let Some(sites) = self.hook_dirs.get(&key) {
            return Arc::clone(sites);
        }
        let sites = {
            let registry = &self.registry;
            let own_id = registry
                .module_id(pinned.name())
                .expect("a pinned row's name keeps its module id");
            let resolve = DepResolve {
                id_version: &|id| registry.id_version(id),
                name_id: &|name| registry.module_id(name),
            };
            hook_sites(pinned, func, own_id, &resolve)
        };
        self.hook_dirs.insert(key, Arc::clone(&sites));
        sites
    }

    /// Whether a fire door drops `fire` without firing it: the shared
    /// [`ChanFire::gated_out`] gate over this door's own liveness read.
    pub(crate) fn fire_gated_out(&mut self, fire: &ChanFire) -> bool {
        fire.gated_out(|words| self.fire_words_live(words))
    }

    /// Whether every `Ref` word still names a live object: the fire
    /// doors' staleness gate (a stale queue entry whose sender's drain
    /// already freed the span fires nothing).
    pub(crate) fn fire_words_live(&mut self, words: &[Value]) -> bool {
        words.iter().all(|word| match word {
            Value::Ref(id) => self.heaps().word_live(*id).unwrap_or(false),
            _ => true,
        })
    }

    /// One death door's full teardown: the lease sweep and the frame
    /// hooks fire under the hosted drive (the cut sender's queued fact
    /// first — the innermost value's death, its objects alive before the
    /// drain releases the frame's counts), then the drain walks the
    /// claims, then a second pass fires what the drain's cascades queued
    /// (the bands are cleared, so no frame claim can fire twice; the
    /// leases are taken, so the sweep answers empty). Every hook must
    /// return to its driver; a refusal's effects stand and the remaining
    /// claims drain unfired.
    pub(crate) fn teardown_fiber(&mut self, fiber: FiberId, held: &[RefId]) {
        self.fire_teardown_hooks(fiber, held);
        self.drain_claims_except(fiber, held);
        self.fire_teardown_hooks(fiber, held);
    }

    /// A value crossing to the host from the drive-ended fiber: its
    /// claim leaves the ledger. The host never releases, so the count
    /// lives until the stores die — exactly the pre-split behavior.
    pub(crate) fn host_delivery(&mut self, value: &Value) {
        if let Value::Ref(word) = value {
            self.claims[self.current.index()].release(*word);
        }
    }

    /// The payload span a nursery trap carries: delivered to the host
    /// like any drive-ending value, one `Ref` word at a time.
    pub(crate) fn trap_delivery(&mut self, trap: &Trap) {
        match trap {
            Trap::NurseryCancelled { payload } | Trap::NurseryUncontained { payload } => {
                for value in payload {
                    self.host_delivery(value);
                }
            },
            _ => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use ds_abi::{ConstIdx, Inst, Uop};

    use super::*;
    use crate::program::{Const, ConstFuncRef, FunctionDef, assemble};

    /// One module carrying a lowered deinit drop shape: `owner` stages body
    /// slot 1 into the overlay and calls the synthesized `resource$deinit`.
    fn hook_module() -> ModuleVersion {
        let body_len = 2_u8;
        let owner = FunctionDef {
            name: "owner".into(),
            layout: FrameLayout::new(vec![SlotType::I64, SlotType::Ref, SlotType::Raw], 1, 1)
                .expect("valid layout"),
            pool: vec![Const::FuncRef(ConstFuncRef::Named {
                module: "m".into(),
                func: 1,
            })],
            code: assemble(&[
                Inst::Uop(Uop::Mov {
                    dst: body_len,
                    src: 1,
                }),
                Inst::Uop(Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 1,
                }),
            ])
            .expect("encodes"),
        };
        let deinit = FunctionDef {
            name: "res$deinit".into(),
            layout: FrameLayout::new(vec![SlotType::Ref], 1, 0).expect("valid layout"),
            pool: Vec::new(),
            code: assemble(&[Inst::Uop(Uop::Funcf { frame_slots: 1 })]).expect("encodes"),
        };
        ModuleVersion::new("m", vec![owner, deinit]).expect("valid module")
    }

    /// The directory is cleared when the generation moves, before its first
    /// post-install read. An install that moves no uop version (a native
    /// table's replacement) leaves the key's pinned address standing, so
    /// only the clear stands between an address the allocator hands out
    /// again and the previous generation's sites.
    #[test]
    fn the_hook_directory_clears_before_its_first_post_install_read() {
        let mut vm = Vm::new(ModuleRegistry::new());
        let row = vm.registry.install(hook_module());
        let pinned = std::ptr::from_ref(vm.registry.pinned(row));
        let cold = vm.hook_sites_for(row, 0);
        assert_eq!(cold.len(), 1, "the fixture's drop shape derives one site");
        assert!(
            Arc::ptr_eq(&cold, &vm.hook_sites_for(row, 0)),
            "the same generation's second read is warm"
        );
        vm.registry.install_native("probe", Vec::new());
        assert!(
            std::ptr::eq(pinned, std::ptr::from_ref(vm.registry.pinned(row))),
            "the key's version half survives a native-table install"
        );
        let fresh = vm.hook_sites_for(row, 0);
        assert!(
            !Arc::ptr_eq(&cold, &fresh),
            "the generation move cleared the entry before the read"
        );
        assert_eq!(
            fresh.as_slice(),
            cold.as_slice(),
            "the fresh derivation answers the same sites"
        );
        assert!(
            Arc::ptr_eq(&fresh, &vm.hook_sites_for(row, 0)),
            "the stamp moved with the clear, so the next read is warm again"
        );
    }
}
