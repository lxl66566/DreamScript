//! The call-target caches and the resolvers that own them: the CALL-site and
//! word-keyed inline caches, the KSTR intern rows, and the pool-FuncRef site
//! index the install redirects with.

use super::*;

/// An owned CALL-site resolution handed to a dispatch arm: the uop shape
/// carries the callee's version-table row plus the site's cached layout
/// facts, the native shape the shared table handle plus index — borrows
/// of the arm's own locals, so no loan on the VM outlives the arm's
/// whole-self calls (the control-native switch).
#[derive(Debug)]
pub(super) enum Resolved {
    /// Enter the callee's encoded body.
    Uop {
        /// The callee's module version's table row.
        version: VersionIdx,
        /// The callee's function-table index.
        func: u32,
        /// The site's cached layout facts (the plan to transfer under).
        facts: SiteFacts,
    },
    /// Invoke the native in the caller's frame (no frame push).
    Native {
        /// The native module's shared function table.
        table: Arc<Vec<NativeFunction>>,
        /// The callee's index in the table.
        index: u32,
    },
    /// Invoke the bound artifact's C symbol in the caller's frame, with no
    /// frame push: the artifact's manifest name, the loaded module's
    /// shared symbol table, the export's enumeration index, the return's
    /// marshaling word — the absent word or a scalar word — and each
    /// parameter's crossing shape.
    Bound {
        /// The artifact's manifest name (diagnostics).
        artifact: String,
        /// The bound module's shared symbol table.
        module: Arc<crate::bound::BoundModule>,
        /// The symbol's index in the export enumeration.
        index: u32,
        /// The return's marshaling word: the absent word or a scalar
        /// word.
        ret: BoundRet,
        /// Each parameter's crossing shape, in declaration order; empty
        /// when every parameter's staged words marshal by their own
        /// kinds.
        params: Vec<BoundParam>,
    },
}

/// The ownable form of a call-site resolution the inline cache stores: the
/// uop shape holds the resolved version's table row plus the site's layout
/// facts, the native shape the shared table plus index (natives are not
/// values — the table is the stable handle, the index the callee).
#[derive(Clone, Debug)]
pub(super) enum CachedCallee {
    Uop {
        version: VersionIdx,
        func: u32,
        facts: SiteFacts,
    },
    Native {
        table: Arc<Vec<NativeFunction>>,
        index: u32,
    },
    /// The bound-artifact shape: the artifact's manifest name, the
    /// loaded module's shared symbol table, the export's index, the
    /// return's marshaling word, and each parameter's crossing shape (a
    /// bound symbol is not a value — the table is the stable handle, the
    /// index the callee).
    Bound {
        /// The artifact's manifest name (diagnostics).
        artifact: String,
        /// The bound module's shared symbol table.
        module: Arc<crate::bound::BoundModule>,
        index: u32,
        ret: BoundRet,
        params: Vec<BoundParam>,
    },
}

/// The resolution of a dispatch site's (CALLG/CALLTG) pool FuncRef against
/// the uop module tables: the impl body a trait site's FuncRef names, or
/// the not-a-uop-callee signal that hands the site to the generic builtin
/// tables (the sentinel evidence FuncRef never reaches the resolver).
#[derive(Debug)]
pub(super) enum DispatchResolved {
    /// Enter (or tail-transfer into) the named uop function's body.
    Uop {
        version: VersionIdx,
        func: u32,
        /// The site's cached layout facts (the plan to transfer under).
        facts: SiteFacts,
    },
    /// The FuncRef names no uop function: the generic builtin tables
    /// answer next.
    NotUop,
}

/// One CALL-site inline-cache slot: the resolution of (caller function,
/// pc) as of `stamp`. A hit requires all three to agree — the caller
/// identity is the executing function's address (stable for the version's
/// lifetime; a freed-and-reused address requires an install, which bumps
/// the stamp), the pc discriminates call sites within one body, and the
/// stamp is the registry generation the resolution ran against, so any
/// install (a two-slot swap, a native-table replacement) invalidates every
/// entry at once. A miss falls back to the full lookup, so dispatch
/// correctness never depends on the cache. A uop entry also carries the
/// site's layout facts (the slide plan and its `Raw`-staged reads), a pure
/// function of the caller/callee layout pair the key already pins — the
/// caller address names the caller's layout, the cached callee the
/// callee's — so the plan is re-derived exactly when the callee is, never
/// on a hit.
#[derive(Clone, Debug)]
pub(super) struct CallSite {
    pub(super) caller: usize,
    pub(super) pc: u32,
    pub(super) stamp: u64,
    pub(super) callee: CachedCallee,
}

/// CALL-site cache slot count (direct-mapped, one uop per slot).
pub(super) const CALL_CACHE_SLOTS: usize = 512;

/// One word-keyed inline-cache slot: the resolution of a callable word
/// (the CALLS arm and the hosted-call seam) as of `stamp`. The key is
/// the whole input triple the full resolution takes — the scalar
/// FuncRef or closure header's bits, the caller's owner row, and the
/// staged argument count — so a hit answers exactly what the full path
/// answers, the arity check included (`nargs` rides the key). The stamp
/// is the registry generation the resolution ran against, so any
/// install invalidates every entry at once; a miss falls back to the
/// full lookup, so dispatch correctness never depends on the cache.
/// Traps are never cached: every failure comes from the full path.
#[derive(Clone, Debug)]
pub(super) struct WordCallee {
    pub(super) funcref: FuncRef,
    pub(super) owner: Option<VersionIdx>,
    pub(super) nargs: u8,
    pub(super) stamp: u64,
    pub(super) version: VersionIdx,
    pub(super) func: u32,
}

/// Word-keyed cache slot count (direct-mapped; the monomorphic call
/// sites the bank serves touch a handful of distinct keys per run).
pub(super) const WORD_CACHE_SLOTS: usize = 64;

/// The hosted-call seam's persistent reentry memo: the resolution of
/// the last scalar-callee hosted call, one entry beside the bank the
/// seam shares with CALLS. The key is the same input triple the word
/// cache keys on, and the fill happens only for a scalar callee word
/// (a closure stages captures, so its calls stay on the full path),
/// validated against the registry generation at every use — a hit
/// answers exactly what the full path would, any install invalidates
/// it, and traps never fill it. Consecutive reentries of one callee —
/// the container combinators' per-element loop — read it instead of
/// re-hashing the bank; the reentry frame itself needs no reuse state,
/// since RET truncates the segment's len and never its storage, so the
/// frame's allocation stays between the calls of one loop and the
/// rebuild writes straight into them.
#[derive(Clone, Debug)]
pub(super) struct HostedReentry {
    pub(super) funcref: FuncRef,
    pub(super) owner: Option<VersionIdx>,
    pub(super) nargs: u8,
    pub(super) stamp: u64,
    pub(super) version: VersionIdx,
    pub(super) func: u32,
}

/// A KSTR intern-row key: the pool's address (stable for its version's
/// lifetime) and the loading fiber — each heap interns its own copy of a
/// constant, so a cached id is only ever served against the fiber whose
/// store minted it.
pub(super) type KstrRowKey = (usize, u32);

/// The VM's own table key hasher: the multiply-rotate round the claim
/// ledger and the intern map use, one per key word, so a per-frame table
/// probe never pays the default SipHash. The seed is fixed, never
/// per-process random, so a fuzz run replays exactly.
#[derive(Default)]
pub(super) struct WordKeyHasher(u64);

impl WordKeyHasher {
    pub(super) fn mix(&mut self, word: u64) {
        self.0 = self.0.rotate_left(13) ^ word;
        self.0 = self.0.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

impl Hasher for WordKeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.mix(u64::from(byte));
        }
    }

    fn write_u64(&mut self, n: u64) {
        self.mix(n);
    }

    fn write_usize(&mut self, n: usize) {
        self.mix(n as u64);
    }

    fn write_u32(&mut self, n: u32) {
        self.mix(u64::from(n));
    }
}

pub(super) type KstrRowIndex = HashMap<KstrRowKey, u32, BuildHasherDefault<WordKeyHasher>>;

/// A derived deinit-hook directory's index: (module version address,
/// function) keys, hashed by the VM's own round.
pub(super) type HookDirIndex =
    HashMap<(usize, u32), Arc<Vec<HookSite>>, BuildHasherDefault<WordKeyHasher>>;

/// A frame's resolved KSTR intern row: its index in the row list. Reclaim
/// drops and shifts rows, so the slot is a hint revalidated against the
/// row's own key on every load — a mismatch costs the frame one key
/// lookup, never a wrong serve.
#[derive(Clone, Copy, Debug)]
pub(super) struct KstrRowSlot(pub(super) u32);

/// One cached KSTR serve: the interned object id, whose intern-map row
/// pins it — the store holds one same-heap count on it for the row
/// fiber's whole execution. The pin releases only at that fiber's death
/// doors, which drop the fiber's intern rows in the same breath (a
/// teardown hook pass still runs on the context after the release: its
/// loads re-intern and re-pin fresh rows), and a slot reuse drops the
/// rows before the id ever runs again — so while a frame can hit the
/// row, the id is live and, string content being immutable, exactly
/// what a fresh intern would serve: no per-hit work or validation is
/// needed, claiming or borrowing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct KstrId {
    pub(super) id: u32,
}

/// One (pool, fiber) intern row: the object ids the pool's string
/// constants interned on that fiber's heap, by const index.
#[derive(Debug)]
pub(super) struct KstrRow {
    pub(super) pool: usize,
    pub(super) fiber: u32,
    pub(super) ids: Vec<Option<KstrId>>,
}

impl KstrRow {
    pub(super) fn key(&self) -> KstrRowKey {
        (self.pool, self.fiber)
    }
}

/// The KSTR intern rows: a dense row list plus the key index into it. A
/// frame resolves its row once and its later loads in that frame read the
/// slot directly instead of probing the key index per load, which is the
/// literal-load cost that matters.
#[derive(Debug, Default)]
pub(super) struct KstrRows {
    pub(super) rows: Vec<KstrRow>,
    pub(super) index: KstrRowIndex,
}

impl KstrRows {
    /// The row `slot` names, when it is still `key`'s row.
    pub(super) fn row(&self, slot: KstrRowSlot, key: KstrRowKey) -> Option<&KstrRow> {
        self.rows
            .get(slot.0 as usize)
            .filter(|row| row.key() == key)
    }

    /// The key's row, opened when it has none. A reused pool address can
    /// meet a row of a dead pool's width, so the ids widen before they are
    /// indexed.
    pub(super) fn open(&mut self, key: KstrRowKey, width: usize) -> (KstrRowSlot, &mut KstrRow) {
        let slot = if let Some(&slot) = self.index.get(&key) {
            slot
        } else {
            let slot = u32::try_from(self.rows.len()).expect("row slots fit u32");
            self.rows.push(KstrRow {
                pool: key.0,
                fiber: key.1,
                ids: Vec::new(),
            });
            self.index.insert(key, slot);
            slot
        };
        let row = &mut self.rows[slot as usize];
        if row.ids.len() < width {
            row.ids.resize(width, None);
        }
        (KstrRowSlot(slot), row)
    }

    /// Drops the rows `keep` refuses and rebuilds the index over the
    /// survivors: the row list stays dense, so nothing outlives its
    /// reclaim as a tombstone, and a surviving row keeps its ids.
    pub(super) fn reclaim(&mut self, keep: impl Fn(&KstrRow) -> bool) {
        if self.rows.is_empty() {
            return;
        }
        self.rows.retain(keep);
        self.index.clear();
        for (slot, row) in self.rows.iter().enumerate() {
            let slot = u32::try_from(slot).expect("row slots fit u32");
            self.index.insert(row.key(), slot);
        }
    }

    /// How many (pool, fiber) rows the table holds — the bounded-memory
    /// reclamation witness for test assertions.
    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }
}

/// The dynamic face's facts memo (the CALLS arm and the sentinel
/// evidence dispatches): the same bank and key discipline the static
/// CALL/CALLT arms fill — the caller function's identity, the pc, and
/// the install generation — with the entry's resolution validated
/// against the (version, func) the call reached, so a polymorphic
/// site's target change refills. A hit leaves the entry standing; a
/// miss derives the facts against `caller_layout` once and fills, the
/// refusal riding the entry like a static site's, re-raised at the
/// call seam. Answers the entry's slot for the caller's borrow. The
/// disjoint cache and registry parameters keep the fill composeable
/// with the other field borrows an arm already holds (the staged
/// capture block, the pinned callee row).
pub(super) fn fill_dynamic_facts(
    cache: &mut [Option<CallSite>],
    registry: &ModuleRegistry,
    caller: usize,
    caller_layout: &FrameLayout,
    pc: u32,
    version: VersionIdx,
    func: u32,
) -> usize {
    let at = pc as usize & (CALL_CACHE_SLOTS - 1);
    let stamp = registry.generation();
    let hit = cache[at].as_ref().is_some_and(|entry| {
        entry.caller == caller
            && entry.pc == pc
            && entry.stamp == stamp
            && matches!(
                &entry.callee,
                CachedCallee::Uop {
                    version: site_version,
                    func: site_func,
                    ..
                } if *site_version == version && *site_func == func
            )
    });
    if !hit {
        let target = &registry.pinned(version).functions()[func as usize];
        let facts = SiteFacts::derive(caller_layout, &target.layout);
        cache[at] = Some(CallSite {
            caller,
            pc,
            stamp,
            callee: CachedCallee::Uop {
                version,
                func,
                facts,
            },
        });
    }
    at
}

/// The memoized facts a dynamic face's fill left standing. The cache
/// slice is the borrow's only owner, so the facts ride beside the
/// transfer's disjoint stack borrows.
pub(super) fn dynamic_facts(cache: &[Option<CallSite>], at: usize) -> &SiteFacts {
    match &cache[at]
        .as_ref()
        .expect("the fill stood this site's entry")
        .callee
    {
        CachedCallee::Uop { facts, .. } => facts,
        CachedCallee::Native { .. } | CachedCallee::Bound { .. } => {
            unreachable!("a dynamic face's entry is always a uop")
        },
    }
}

impl Vm {
    /// The host-shadow bounce's callee classification (the store-privacy
    /// protocol's shadow door): which resolutions
    /// a worker-owned fiber may not run, parking the instruction
    /// Preempted for the host to re-execute. A uop callee is the fiber's
    /// own code — never a bounce; a native bounces when the dispatcher
    /// intercepts it (the channel, timer, control and cell seams commit
    /// waiters or mutate host tables, the list, map and arena stores'
    /// mint included) or when its table is not the builtin core (the
    /// world/platform surface, or an embedder's own module — the tables
    /// are the host's); a bound callee bounces (the foreign call pins the
    /// fiber and runs on the host alone).
    pub(super) fn shadow_bounce(&self, resolved: &Resolved) -> bool {
        match resolved {
            Resolved::Uop { .. } => false,
            Resolved::Native { table, index } => {
                let nf = &table[*index as usize];
                (nf.control.is_some()
                    || nf.channel.is_some()
                    || nf.timer.is_some()
                    || nf.cell.is_some()
                    || nf.list.is_some()
                    || nf.map.is_some()
                    || nf.arena.is_some())
                    || !Arc::ptr_eq(table, &self.builtin_table)
            },
            Resolved::Bound { .. } => true,
        }
    }

    /// The current-table index a pool FuncRef's uop target resolves to for
    /// a caller running `caller_row`: the verbatim index unless the caller
    /// runs one of the target module's retiring rows and names its own
    /// module — then the site's index reads the caller row's own index
    /// space, so a kept name translates to the named position (the
    /// synthesized names key by the mint ordinal and survive a table
    /// reorder) and a name the table dropped judges by content: body
    /// plus capture set hashing equal against exactly one current
    /// candidate. `None` names an identity
    /// that did not survive the swap — the call refuses rather than
    /// routing the verbatim index into whatever function now holds it.
    /// Sites crossing modules keep the verbatim rule outright: the
    /// caller's row records no linked version of the target, so the
    /// cross-module redirect stays the current-slot read.
    pub(super) fn uop_site_index(
        registry: &ModuleRegistry,
        caller_row: VersionIdx,
        module: &str,
        index: u32,
    ) -> Option<u32> {
        let row = registry.version(caller_row)?;
        if row.name() != module {
            return Some(index);
        }
        let current = registry.slots(module)?.current_idx();
        if current == caller_row {
            return Some(index);
        }
        let at = usize::try_from(index).ok()?;
        let old = row.functions().get(at)?;
        let current = registry.version(current)?;
        // the kept-name fast path: the current table's function at the
        // same index carries the site's name — verbatim
        if current
            .functions()
            .get(at)
            .is_some_and(|f| f.name == old.name)
        {
            return Some(index);
        }
        // the kept name at a moved position: the synthesized names key
        // by the mint ordinal inside the enclosing entry, so a
        // declaration planned ahead of the entry shifts the position
        // while the name replays — the site translates to the named
        // position, the same judge the staged-word re-check runs (the
        // name is unique)
        if let Some(moved) = current
            .functions()
            .iter()
            .position(|f| f.name == old.name)
            .and_then(|at| u32::try_from(at).ok())
        {
            return Some(moved);
        }
        // the dropped synthesized spelling: the content judge, exactly
        // one match — zero or several answer None (the never-guessing
        // refusal)
        if !old.embeds_mint_ordinal() {
            return None;
        }
        current.content_unique(old.content_hash())
    }

    /// Queues the fact a refused call site staged: the pool entry names the
    /// native row the site staged against, and the row's seam names where
    /// the payload begins in that staged span (a uop body installed over
    /// the row's name still stages the row's span). A plain row stages no
    /// hook fact, so a refusal against one queues nothing.
    fn refuse_call_arity(
        &mut self,
        entry: &ConstFuncRef,
        caller_layout: &FrameLayout,
        fp: usize,
        nargs: u8,
        version: VersionIdx,
    ) {
        let ConstFuncRef::Named { module, func } = entry else {
            return;
        };
        let prefix = self
            .registry
            .native_table(module)
            .and_then(|table| usize::try_from(*func).ok().and_then(|at| table.get(at)))
            .and_then(NativeFunction::staged_prefix_words);
        if let Some(prefix) = prefix {
            self.queue_refused_call_fact(caller_layout, fp, nargs, version, prefix);
        }
    }

    /// Resolves a pool FuncRef for the CALL/CALLT dispatch: the per-site
    /// inline cache first — the entry keyed on the caller function's
    /// identity and pc, validated against the registry's install
    /// generation — then the full lookup as the fallback and the refill.
    /// The full path is the same resolution discipline as ever: uop
    /// modules first (through the target's current slot, a retiring
    /// caller's own-module index translating through the identity its row
    /// records), then the native tables (a uop module installed under a
    /// native table's name shadows the natives); a stamp mismatch after a
    /// swap lands here, so callee resolution always follows the current
    /// slot. Traps are
    /// never cached — every failure comes from the
    /// full path (a refused layout pair rides the entry as its cached
    /// refusal, re-raised at the call seam, never answered as a resolution
    /// failure). A uop fill also derives the site's layout facts against
    /// `caller_layout`, so the plan is re-derived exactly when the callee
    /// is.
    #[inline]
    pub(super) fn resolve_site(
        &mut self,
        pool: &[Const],
        caller: CallerAt,
        caller_layout: &FrameLayout,
        pc: u32,
        fp: usize,
        kidx: ConstIdx,
        nargs: u8,
    ) -> Result<Resolved, Trap> {
        let at = pc as usize & (CALL_CACHE_SLOTS - 1);
        let stamp = self.registry.generation();
        let hit = self.call_cache[at]
            .as_ref()
            .is_some_and(|e| e.caller == caller.func && e.pc == pc && e.stamp == stamp);
        if !hit {
            let entry =
                self.resolve_site_full(pool, caller, caller_layout, pc, fp, kidx, nargs, stamp)?;
            self.call_cache[at] = Some(entry);
        }
        Ok(
            match &self.call_cache[at]
                .as_ref()
                .expect("the slot was just filled")
                .callee
            {
                CachedCallee::Uop {
                    version,
                    func,
                    facts,
                } => Resolved::Uop {
                    version: *version,
                    func: *func,
                    facts: facts.clone(),
                },
                CachedCallee::Native { table, index } => Resolved::Native {
                    table: Arc::clone(table),
                    index: *index,
                },
                CachedCallee::Bound {
                    artifact,
                    module,
                    index,
                    ret,
                    params,
                } => Resolved::Bound {
                    artifact: artifact.clone(),
                    module: Arc::clone(module),
                    index: *index,
                    ret: *ret,
                    params: params.clone(),
                },
            },
        )
    }

    /// The full, uncached call-site resolution the cache falls back to:
    /// pool kind check, the target module's current slot, the entry-word
    /// and arity checks. The pool belongs to the CALLER's module version:
    /// instruction stream and pool are version-stable, callee resolution
    /// follows the target's current slot — the redirect a
    /// parked old frame's next direct call picks up, with a retiring
    /// caller's own-module index translated through the identity its row
    /// records ([`Vm::uop_site_index`]). The pool operand's
    /// index and FuncRef kind were proved at install (module.rs's body
    /// validation), so the fetch indexes directly and the kind arm is the
    /// corrupted-pool tripwire.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_site_full(
        &mut self,
        pool: &[Const],
        caller: CallerAt,
        caller_layout: &FrameLayout,
        pc: u32,
        fp: usize,
        kidx: ConstIdx,
        nargs: u8,
        stamp: u64,
    ) -> Result<CallSite, Trap> {
        let found = &pool[usize::from(kidx.0)];
        let Const::FuncRef(entry) = found else {
            return Err(Trap::PoolKind {
                kidx: kidx.0,
                expected: ConstKind::FuncRef,
                found: found.kind(),
            });
        };
        // a bound callee resolves through the registry's bound tier alone
        // — never a uop module, never the native tables — the
        // artifact's symbol table under its manifest name
        if let ConstFuncRef::Bound {
            module,
            index,
            ret,
            params,
        } = entry
        {
            let bound = self
                .registry
                .bound_table(module)
                .filter(|table| usize::try_from(*index).is_ok_and(|at| at < table.len()))
                .ok_or(Trap::UnknownCallee {
                    module: module.clone(),
                    func: *index,
                })?;
            return Ok(CallSite {
                caller: caller.func,
                pc,
                stamp,
                callee: CachedCallee::Bound {
                    artifact: module.clone(),
                    module: Arc::clone(bound),
                    index: *index,
                    ret: *ret,
                    params: params.clone(),
                },
            });
        }
        // uop first: an install-resolved id addresses the dep's module
        // directly (its name sits in the registry's id vector), a name
        // through the module table — so a uop module installed under a
        // native table's name still shadows the natives. A retiring
        // caller's own-module index translates first; a translation that
        // cannot be proven traps rather than routing the verbatim index.
        let uop_target =
            match entry {
                ConstFuncRef::Uop { module, func } => {
                    let name = self
                        .registry
                        .module_name(*module)
                        .ok_or(Trap::UnknownModule { module: *module })?;
                    let func = Self::uop_site_index(&self.registry, caller.row, name, *func)
                        .ok_or(Trap::UnknownCallee {
                            module: name.to_owned(),
                            func: *func,
                        })?;
                    self.registry.resolve_indexed(name, func)
                },
                ConstFuncRef::Named { module, func } => {
                    let func = Self::uop_site_index(&self.registry, caller.row, module, *func)
                        .ok_or(Trap::UnknownCallee {
                            module: module.clone(),
                            func: *func,
                        })?;
                    self.registry.resolve_indexed(module, func)
                },
                // the bound tier answered ahead of this match
                ConstFuncRef::Bound { .. } => None,
            };
        if let Some((version, func_id)) = uop_target {
            let target = &self.registry.pinned(version).functions()[func_id as usize];
            debug_assert_eq!(target.entry.tier1_prologue(), func_id as usize);
            if usize::from(nargs) != target.layout.params_len() {
                // a worker-owned drive bounces the whole resolution to the
                // host (the shadow door answers the resolution's own Err),
                // and the host redo mints the refusal's hook fact from the
                // same staged span — minting here would strand a duplicate
                // in the cached worker VM, firing twice or gating out
                // against a replaced slot. The skip keeps the dispatch
                // boundaries' "a worker-owned drive queues no hook fire"
                // invariant true.
                if !self.shadow_dispatch {
                    self.refuse_call_arity(entry, caller_layout, fp, nargs, caller.row);
                }
                return Err(Trap::ArityMismatch {
                    expected: target.layout.params_len(),
                    given: usize::from(nargs),
                });
            }
            let facts = SiteFacts::derive(caller_layout, &target.layout);
            return Ok(CallSite {
                caller: caller.func,
                pc,
                stamp,
                callee: CachedCallee::Uop {
                    version,
                    func: func_id,
                    facts,
                },
            });
        }
        // the native fallback belongs to name-keyed callees only: a
        // dep-position callee addressed a uop module at install, so its
        // miss here is a corrupted pool, never a native
        let (module, func) = match entry {
            ConstFuncRef::Uop { module, func } => {
                let name = self
                    .registry
                    .module_name(*module)
                    .ok_or(Trap::UnknownModule { module: *module })?;
                return Err(Trap::UnknownCallee {
                    module: name.to_owned(),
                    func: *func,
                });
            },
            ConstFuncRef::Named { module, func } => (module.as_str(), *func),
            // the bound tier answered ahead of this match
            ConstFuncRef::Bound { .. } => {
                unreachable!("the bound tier resolved ahead of the native fallback")
            },
        };
        let table = self
            .registry
            .native_table(module)
            .filter(|t| usize::try_from(func).is_ok_and(|i| i < t.len()))
            .ok_or(Trap::UnknownCallee {
                module: module.to_owned(),
                func,
            })?;
        // a variadic native takes at least its named parameters (the
        // staged tail is one element's whole word span, its width the
        // call site's static fact); every other native takes exactly them
        let (variadic, named) = {
            let row = &table[func as usize];
            (row.variadic, row.params.len())
        };
        let table = Arc::clone(table);
        let arity_ok =
            if variadic { usize::from(nargs) >= named } else { usize::from(nargs) == named };
        if !arity_ok {
            // the shadow door's mint skip: the bounce hands this refusal
            // to the host, whose redo mints the fact once (see the uop
            // arm's note)
            if !self.shadow_dispatch {
                self.refuse_call_arity(entry, caller_layout, fp, nargs, caller.row);
            }
            return Err(Trap::ArityMismatch {
                expected: named,
                given: usize::from(nargs),
            });
        }
        Ok(CallSite {
            caller: caller.func,
            pc,
            stamp,
            callee: CachedCallee::Native { table, index: func },
        })
    }

    /// Resolves a dispatch site's (CALLG/CALLTG) pool FuncRef — fetched and
    /// matched by the calling arm — against the
    /// uop module tables: the same CALL-site inline cache bank CALL/CALLT
    /// key — the caller function's identity and pc, validated against the
    /// registry's install generation — so a dispatch tail site keys its
    /// callee exactly like every other call site, with the full lookup as
    /// the fallback and the refill. The dispatch arity rule differs from
    /// a plain call: the callee's parameters include the trailing
    /// evidence parameters the body claims, so `nargs` names only the
    /// real arguments and the full path proves `nargs <= params_len`
    /// (the staged evidence words' kinds are the arm's own check, on
    /// both paths). The sentinel evidence FuncRef never reaches here
    /// (its target is runtime data, never cacheable), and a generic
    /// builtin's FuncRef answers [`DispatchResolved::NotUop`] uncached —
    /// the static generic table needs no cache. Traps are never cached:
    /// every failure comes from the full path. The caller hands in the
    /// pool entry it already fetched and matched (the arm's own refusal
    /// path raised the pool traps), so the resolver never re-classifies
    /// the word, and a uop fill derives the site's layout facts against
    /// `caller_layout` — the plan is re-derived exactly when the callee
    /// is.
    pub(super) fn resolve_dispatch_site(
        &mut self,
        entry: &ConstFuncRef,
        caller: usize,
        caller_row: VersionIdx,
        caller_layout: &FrameLayout,
        pc: u32,
        fp: usize,
        nargs: u8,
    ) -> Result<DispatchResolved, Trap> {
        let at = pc as usize & (CALL_CACHE_SLOTS - 1);
        let stamp = self.registry.generation();
        let hit = self.call_cache[at].as_ref().is_some_and(|e| {
            e.caller == caller
                && e.pc == pc
                && e.stamp == stamp
                && matches!(e.callee, CachedCallee::Uop { .. })
        });
        if !hit {
            // an install-resolved id addresses its dep's module directly
            // (the name sits in the registry's id vector), a name through
            // the module table; a retiring caller's own-module index
            // translates through the identity its row records
            let target = match entry {
                ConstFuncRef::Uop { module, func } => {
                    let name = self
                        .registry
                        .module_name(*module)
                        .ok_or(Trap::UnknownModule { module: *module })?;
                    let func = Self::uop_site_index(&self.registry, caller_row, name, *func)
                        .ok_or(Trap::UnknownCallee {
                            module: name.to_owned(),
                            func: *func,
                        })?;
                    self.registry.resolve_indexed(name, func)
                },
                ConstFuncRef::Named { module, func } => {
                    let func = Self::uop_site_index(&self.registry, caller_row, module, *func)
                        .ok_or(Trap::UnknownCallee {
                            module: module.clone(),
                            func: *func,
                        })?;
                    self.registry.resolve_indexed(module, func)
                },
                // a bound C symbol never rides the generic dispatch (the
                // lowering refuses generic bound externs), so the honest
                // refusal names the callee rather than routing a foreign
                // address into the uop tables
                ConstFuncRef::Bound { module, index, .. } => {
                    return Err(Trap::UnknownCallee {
                        module: module.clone(),
                        func: *index,
                    });
                },
            };
            let Some((version, func_id)) = target else {
                return Ok(DispatchResolved::NotUop);
            };
            let target = &self.registry.pinned(version).functions()[func_id as usize];
            debug_assert_eq!(target.entry.tier1_prologue(), func_id as usize);
            if usize::from(nargs) > target.layout.params_len() {
                self.refuse_call_arity(entry, caller_layout, fp, nargs, caller_row);
                return Err(Trap::ArityMismatch {
                    expected: target.layout.params_len(),
                    given: usize::from(nargs),
                });
            }
            let facts = SiteFacts::derive(caller_layout, &target.layout);
            self.call_cache[at] = Some(CallSite {
                caller,
                pc,
                stamp,
                callee: CachedCallee::Uop {
                    version,
                    func: func_id,
                    facts: facts.clone(),
                },
            });
            return Ok(DispatchResolved::Uop {
                version,
                func: func_id,
                facts,
            });
        }
        match &self.call_cache[at]
            .as_ref()
            .expect("the slot was just validated")
            .callee
        {
            CachedCallee::Uop {
                version,
                func,
                facts,
            } => Ok(DispatchResolved::Uop {
                version: *version,
                func: *func,
                facts: facts.clone(),
            }),
            // unreachable by the hit predicate; answered defensively so a
            // corrupted bank degrades to the generic path's honest trap
            CachedCallee::Native { .. } | CachedCallee::Bound { .. } => {
                Ok(DispatchResolved::NotUop)
            },
        }
    }

    /// KSTR over the pool-const table: the cache remembers the (pool,
    /// fiber, index) → object-id mapping from the first load — each heap
    /// interns its own copy of a constant, so a row is only ever served
    /// against the fiber whose store minted it — and a hit serves the id
    /// with no per-hit work and no per-hit validation: every entry is
    /// the store's pinned canonical copy (the intern map's row-owned
    /// count, the claiming intern's birth pin and the borrow intern's
    /// canonical support alike), so the id cannot die or recycle while
    /// the row's fiber runs and the content is fixed. Every claiming
    /// load, first or cached, acquires one count for the destination
    /// slot, exactly the discipline a fresh intern follows; a borrow
    /// load (KSTR_BORROW, the placement pass's proof that the word's
    /// count never moves) claims nothing and the pin is the whole
    /// support. The rows drop at the doors that release the intern pins
    /// (a recycled id's next claim revalidates through a fresh intern),
    /// at the version-retiring swap, and at the pool-slot reuse. The
    /// row key is a hint, never an authority: a dead pool's row can meet
    /// a DIFFERENT pool at the reused address (wrong length, wrong kinds),
    /// so the fetch validates the const's kind and any mismatch degrades
    /// to the miss path — the kind trap stays exactly where an uncached
    /// load raises it. `slot` is the executing frame's
    /// resolved row: the first load of a frame resolves it, every later
    /// load in that frame reads it, and a row reclaimed or shifted under
    /// the frame re-resolves through the key index once.
    pub(super) fn kstr_load(
        &mut self,
        pool: &[Const],
        kidx: ConstIdx,
        claim: bool,
        slot: &mut Option<KstrRowSlot>,
    ) -> Result<u32, Trap> {
        let idx = usize::from(kidx.0);
        // install proved the operand's pool index in range and its kind Str
        // (module.rs's body validation); the fetch indexes directly and the
        // kind arm is the corrupted-pool tripwire
        let text = match &pool[idx] {
            Const::Str(text) => text.as_str(),
            found => {
                return Err(Trap::PoolKind {
                    kidx: kidx.0,
                    expected: ConstKind::Str,
                    found: found.kind(),
                });
            },
        };
        let key: KstrRowKey = (pool.as_ptr() as usize, self.current.0);
        let cached = (*slot)
            .and_then(|at| self.kstr_cache.row(at, key))
            .and_then(|row| row.ids.get(idx))
            .copied()
            .flatten();
        if let Some(entry) = cached {
            // every entry is the store's pinned canonical copy: the
            // intern map's row-owned count holds the id live and its
            // content fixed for the row fiber's whole execution, so the
            // hit serves with no validation. A claiming hit acquires its
            // own count, exactly the discipline a fresh intern follows;
            // a borrow hit claims nothing.
            if claim {
                self.objects.inc(entry.id)?;
            }
            return Ok(entry.id);
        }
        let id = if claim { self.objects.intern(text) } else { self.objects.intern_borrow(text) };
        let (at, row) = self.kstr_cache.open(key, pool.len());
        *slot = Some(at);
        // the intern map's row-owned pin is what makes the skip sound:
        // the id is the store's canonical copy and cannot die or recycle
        // while this row's fiber can run, and the release doors drop the
        // fiber's rows in the same breath they release the pins
        row.ids[idx] = Some(KstrId { id });
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use ds_abi::{Inst, Uop};

    use super::*;
    use crate::program::{FunctionDef, assemble};

    fn k(idx: u16) -> ConstIdx {
        ConstIdx(idx)
    }

    fn def(
        name: &str,
        slots: &[SlotType],
        params: usize,
        args: usize,
        pool: Vec<Const>,
        body: &[Inst],
    ) -> FunctionDef {
        FunctionDef {
            name: name.into(),
            layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
            pool,
            code: assemble(body).expect("fixture body encodes"),
        }
    }

    /// `scaled(n) = n * scale`: the CALL/CALLT/CALLS target the fixture
    /// installs twice under different names, so a banked entry naming the
    /// wrong one answers a different number.
    fn scaled(name: &str, scale: i64) -> ModuleVersion {
        ModuleVersion::new(name, vec![def(
            "scaled",
            &[SlotType::I64, SlotType::I64],
            1,
            0,
            vec![Const::I64(scale)],
            &[
                Uop::Funcf { frame_slots: 2 }.into(),
                Uop::Kimm { dst: 1, kidx: k(0) }.into(),
                Uop::MulI64 {
                    dst: 0,
                    lhs: 0,
                    rhs: 1,
                }
                .into(),
                Uop::Ret { src: 0 }.into(),
            ],
        )])
        .expect("valid scaled module")
    }

    /// The generic dispatch target: `body(n, evidence) = n`, the two-parameter
    /// shape a CALLG site slides its argument and evidence word into.
    fn gimpl() -> ModuleVersion {
        ModuleVersion::new("gimpl", vec![def(
            "body",
            &[SlotType::I64, SlotType::I64],
            2,
            0,
            Vec::new(),
            &[
                Uop::Funcf { frame_slots: 2 }.into(),
                Uop::Ret { src: 0 }.into(),
            ],
        )])
        .expect("valid gimpl module")
    }

    /// One `app` entry per resolution seam the tier-1 banks serve: CALL, the
    /// native shape, CALLT, CALLS, the generic dispatch site, and KSTR. They
    /// answer 42, 21, and true off the `lib` scale of 2, the width bridge's
    /// pass-through, and a repeated pool constant. The call sites sit at
    /// distinct pcs because the bank is direct-mapped on the pc: two sites
    /// sharing one would evict each other instead of each pinning its own
    /// resolution; the padding copies write a dead local.
    fn app() -> ModuleVersion {
        let scaled_call = |name: &str, pads: usize, tail: bool| {
            let mut body = vec![Inst::from(Uop::Funcf { frame_slots: 3 })];
            for _ in 0..pads {
                body.push(Inst::from(Uop::Mov { dst: 1, src: 0 }));
            }
            body.push(Inst::from(Uop::Mov { dst: 2, src: 0 }));
            body.push(Inst::from(if tail {
                Uop::Callt {
                    callee: k(0),
                    nargs: 1,
                }
            } else {
                Uop::Call {
                    callee: k(0),
                    nargs: 1,
                }
            }));
            body.push(Inst::from(Uop::Ret { src: 2 }));
            def(
                name,
                &[SlotType::I64, SlotType::I64, SlotType::I64],
                1,
                1,
                vec![Const::FuncRef(ConstFuncRef::Named {
                    module: "lib".into(),
                    func: 0,
                })],
                &body,
            )
        };
        ModuleVersion::new("app", vec![
            scaled_call("direct", 0, false),
            scaled_call("tail", 1, true),
            def(
                "native",
                &[SlotType::I64, SlotType::I64, SlotType::I64],
                1,
                1,
                vec![Const::FuncRef(ConstFuncRef::Named {
                    module: "probe".into(),
                    func: crate::native::BUILTIN_INT_OF_U32,
                })],
                &[
                    Uop::Funcf { frame_slots: 3 }.into(),
                    Uop::Mov { dst: 1, src: 0 }.into(),
                    Uop::Mov { dst: 1, src: 0 }.into(),
                    Uop::Mov { dst: 2, src: 0 }.into(),
                    Uop::Call {
                        callee: k(0),
                        nargs: 1,
                    }
                    .into(),
                    Uop::Ret { src: 2 }.into(),
                ],
            ),
            def(
                "word",
                &[SlotType::Fn, SlotType::Fn, SlotType::I64],
                1,
                1,
                vec![Const::I64(21)],
                &[
                    Uop::Funcf { frame_slots: 3 }.into(),
                    Uop::Mov { dst: 1, src: 0 }.into(),
                    Uop::Mov { dst: 1, src: 0 }.into(),
                    Uop::Mov { dst: 1, src: 0 }.into(),
                    Uop::Kimm { dst: 2, kidx: k(0) }.into(),
                    Uop::Calls {
                        callee_slot: 1,
                        nargs: 1,
                    }
                    .into(),
                    Uop::Ret { src: 2 }.into(),
                ],
            ),
            def(
                "dispatch",
                &[
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                ],
                1,
                3,
                vec![
                    Const::I64(42),
                    Const::I64(7),
                    Const::FuncRef(ConstFuncRef::Named {
                        module: "gimpl".into(),
                        func: 0,
                    }),
                ],
                &[
                    Uop::Funcf { frame_slots: 5 }.into(),
                    Uop::Mov { dst: 1, src: 0 }.into(),
                    Uop::Mov { dst: 1, src: 0 }.into(),
                    Uop::Mov { dst: 2, src: 0 }.into(),
                    Uop::Kimm { dst: 3, kidx: k(0) }.into(),
                    Uop::Kimm { dst: 4, kidx: k(1) }.into(),
                    Uop::Callg {
                        callee: k(2),
                        nargs: 1,
                    }
                    .into(),
                    Uop::Ret { src: 2 }.into(),
                ],
            ),
            def(
                "kstr",
                &[SlotType::Bool, SlotType::Ref, SlotType::Ref],
                0,
                0,
                vec![Const::Str("dispatch-cache".into())],
                &[
                    Uop::Funcf { frame_slots: 3 }.into(),
                    Uop::Kstr { dst: 1, kidx: k(0) }.into(),
                    Uop::Kstr { dst: 2, kidx: k(0) }.into(),
                    Uop::EqStr {
                        dst: 0,
                        lhs: 1,
                        rhs: 2,
                    }
                    .into(),
                    RcOp::Dec { src: 1 }.into(),
                    RcOp::Dec { src: 2 }.into(),
                    Uop::Ret { src: 0 }.into(),
                ],
            ),
        ])
        .expect("valid app module")
    }

    fn registry() -> ModuleRegistry {
        let mut reg = ModuleRegistry::new();
        reg.install(scaled("lib", 2));
        reg.install(scaled("rival", 100));
        reg.install(gimpl());
        reg.install(app());
        reg.install_native("probe", crate::native::builtin_module());
        reg
    }

    /// Every banked seam's answer over the fixture set, in fixture order:
    /// CALL, the native shape, CALLT, CALLS, the generic dispatch, KSTR's
    /// within-run reuse, and the hosted-call reentry memo.
    fn answers(vm: &mut Vm) -> Vec<Result<FrameAnswer, Trap>> {
        let word = Value::Fn(FuncRef::new(
            vm.registry().module_id("lib").expect("installed"),
            0,
        ));
        vec![
            vm.run("app", "direct", &[Value::I64(21)]),
            vm.run("app", "native", &[Value::I64(21)]),
            vm.run("app", "tail", &[Value::I64(21)]),
            vm.run("app", "word", &[word]),
            vm.run("app", "dispatch", &[Value::I64(21)]),
            vm.run("app", "kstr", &[]),
            vm.call_hosted(word, &[Value::I64(21)]),
        ]
    }

    /// Empties every bank the dispatch path probes.
    fn clear_banks(vm: &mut Vm) {
        vm.call_cache.fill(None);
        vm.word_cache.fill(None);
        vm.reentry = None;
    }

    /// Stamps every filled entry with a generation no install issued and
    /// points it at `rival`: the keys stay right, so only the stamp check
    /// stands between the entry and its wrong target — the shape an install
    /// that swapped the resolved body leaves behind.
    fn stale_banks(vm: &mut Vm) {
        let stale = vm.registry.generation().wrapping_sub(1);
        let rival = vm.registry.slots("rival").expect("installed").current_idx();
        let refused = SiteFacts::Refused(SlideError::LengthMismatch {
            src_len: 1,
            dst_len: 2,
        });
        for entry in vm.call_cache.iter_mut().flatten() {
            entry.stamp = stale;
            entry.callee = CachedCallee::Uop {
                version: rival,
                func: 0,
                facts: refused.clone(),
            };
        }
        for entry in vm.word_cache.iter_mut().flatten() {
            entry.stamp = stale;
            entry.version = rival;
            entry.func = 0;
        }
        if let Some(memo) = vm.reentry.as_mut() {
            memo.stamp = stale;
            memo.version = rival;
            memo.func = 0;
        }
    }

    /// Plants a conflicting entry in every slot of each bank: the keys name
    /// no dispatch site, and the targets are real (`rival`'s body, or a
    /// refused layout pair), so an entry served on a key mismatch answers a
    /// visible wrong word instead of the fixture's own.
    fn poison_banks(vm: &mut Vm) {
        let stamp = vm.registry.generation();
        let rival = vm.registry.slots("rival").expect("installed").current_idx();
        let refused = SiteFacts::Refused(SlideError::LengthMismatch {
            src_len: 1,
            dst_len: 2,
        });
        for slot in &mut vm.call_cache {
            *slot = Some(CallSite {
                caller: usize::MAX,
                pc: u32::MAX,
                stamp,
                callee: CachedCallee::Uop {
                    version: rival,
                    func: 0,
                    facts: refused.clone(),
                },
            });
        }
        for slot in &mut vm.word_cache {
            *slot = Some(WordCallee {
                funcref: FuncRef::new(u32::MAX, u32::MAX),
                owner: None,
                nargs: u8::MAX,
                stamp,
                version: rival,
                func: 0,
            });
        }
        vm.reentry = Some(HostedReentry {
            funcref: FuncRef::new(u32::MAX, u32::MAX),
            owner: None,
            nargs: u8::MAX,
            stamp,
            version: rival,
            func: 0,
        });
    }

    /// The tier-1 banks are hints: a cleared, stale-stamped, or foreign-keyed
    /// entry costs one full resolution, never a served answer. The fixture
    /// set covers every seam a bank holds across drives (CALL, the native
    /// shape, CALLT, CALLS, the generic dispatch site, the hosted reentry
    /// memo); a KSTR row dies with its fiber, so its key
    /// discipline is pinned beside its own table.
    #[test]
    fn cleared_stale_and_foreign_entries_only_cost_a_miss() {
        let mut vm = Vm::new(registry());
        let cold = answers(&mut vm);
        assert_eq!(
            cold,
            vec![
                Ok(FrameAnswer::one(Value::I64(42))),
                Ok(FrameAnswer::one(Value::I64(21))),
                Ok(FrameAnswer::one(Value::I64(42))),
                Ok(FrameAnswer::one(Value::I64(42))),
                Ok(FrameAnswer::one(Value::I64(21))),
                Ok(FrameAnswer::one(Value::Bool(true))),
                Ok(FrameAnswer::one(Value::I64(42))),
            ],
            "the fixture set answers through the full resolution path"
        );
        // the cold run must have filled every bank, or the legs below prove
        // nothing about it
        assert!(
            vm.call_cache
                .iter()
                .flatten()
                .any(|entry| matches!(entry.callee, CachedCallee::Uop { .. })),
            "the CALL sites filled the bank"
        );
        assert!(
            vm.call_cache
                .iter()
                .flatten()
                .any(|entry| matches!(entry.callee, CachedCallee::Native { .. })),
            "the native site filled the bank"
        );
        assert!(
            vm.word_cache.iter().flatten().next().is_some(),
            "the CALLS and hosted seams filled the word bank"
        );
        assert!(vm.reentry.is_some(), "the hosted seam filled its memo");

        assert_eq!(
            answers(&mut vm),
            cold,
            "a warm bank answers exactly the full path's words"
        );
        clear_banks(&mut vm);
        assert_eq!(
            answers(&mut vm),
            cold,
            "a cleared bank costs a miss, never an answer"
        );
        stale_banks(&mut vm);
        assert_eq!(
            answers(&mut vm),
            cold,
            "a stale generation costs a miss, never the swapped target's answer"
        );
        poison_banks(&mut vm);
        assert_eq!(
            answers(&mut vm),
            cold,
            "a foreign key costs a miss, never an answer"
        );
        // the foreign fill really stood in the probed slots: the run replaced
        // them with its own resolutions
        let foreign = FuncRef::new(u32::MAX, u32::MAX);
        assert!(
            vm.call_cache
                .iter()
                .flatten()
                .any(|entry| entry.caller != usize::MAX),
            "the CALL sites refilled over the foreign entries"
        );
        assert!(
            vm.word_cache
                .iter()
                .flatten()
                .any(|entry| entry.funcref != foreign),
            "the word-keyed sites refilled over the foreign entries"
        );
        assert!(
            vm.reentry
                .as_ref()
                .is_some_and(|memo| memo.funcref != foreign),
            "the hosted seam refilled its memo"
        );
    }

    /// A filled entry hands out its table's `Arc`, so a replaced native table
    /// outlives the registry's own handle until the next install's sweep —
    /// retention, never a served target: the stamp check refuses the entry
    /// and refills it against the current table.
    #[test]
    fn a_filled_entry_retains_a_replaced_table_but_never_serves_it() {
        let mut vm = Vm::new(registry());
        vm.run("app", "native", &[Value::I64(21)])
            .expect("the native site answers");
        let table = Arc::clone(
            vm.registry
                .native_table("probe")
                .expect("the probe table installs"),
        );
        let retired = Arc::downgrade(&table);
        drop(table);
        vm.registry
            .install_native("probe", crate::native::builtin_module());
        assert!(
            retired.upgrade().is_some(),
            "the filled entry pins the replaced table"
        );
        assert_eq!(
            vm.run("app", "native", &[Value::I64(21)]),
            Ok(FrameAnswer::one(Value::I64(21))),
            "a replaced table never serves: the stamp check resolves fresh"
        );
        let current = vm
            .registry
            .native_table("probe")
            .expect("the replacement installed");
        assert!(
            vm.call_cache.iter().flatten().any(|entry| {
                matches!(
                    &entry.callee,
                    CachedCallee::Native { table, .. } if Arc::ptr_eq(table, current)
                )
            }),
            "the refusal refilled against the current table"
        );
        assert!(
            retired.upgrade().is_none(),
            "the refill released the retired handle"
        );
        // the sweep door: the refilled entry alone pins its table, which the
        // next install's sweep drops
        vm.registry
            .install_native("probe", crate::native::builtin_module());
        let table = Arc::clone(
            vm.registry
                .native_table("probe")
                .expect("the replacement installed"),
        );
        let swept = Arc::downgrade(&table);
        drop(table);
        vm.run("app", "native", &[Value::I64(21)])
            .expect("the native site answers against the replacement");
        vm.registry
            .install_native("probe", crate::native::builtin_module());
        assert!(
            swept.upgrade().is_some(),
            "the refilled entry alone pins its table"
        );
        vm.install_module(scaled("lib", 3))
            .expect("the swap installs");
        assert!(
            swept.upgrade().is_none(),
            "the next install's sweep drops the entry's handle"
        );
    }
    /// A KSTR row slot names its row only while the key agrees: a reused pool
    /// address or another loading fiber costs one key probe and a fresh row,
    /// never the old row's ids. A row dies with its fiber, so this
    /// is the whole wrong-key defence the in-run hit path needs.
    #[test]
    fn a_kstr_row_slot_serves_only_its_own_key() {
        let mut rows = KstrRows::default();
        let (slot, row) = rows.open((0x1000, 1), 2);
        row.ids[0] = Some(KstrId { id: 7 });
        assert_eq!(
            rows.row(slot, (0x1000, 1)).and_then(|row| row.ids[0]),
            Some(KstrId { id: 7 })
        );
        assert!(
            rows.row(slot, (0x2000, 1)).is_none(),
            "a reused pool address is another row's key"
        );
        assert!(
            rows.row(slot, (0x1000, 2)).is_none(),
            "another loading fiber is another row's key"
        );
        let (fresh, row) = rows.open((0x2000, 1), 2);
        assert_ne!(fresh.0, slot.0, "the foreign key opens its own row");
        assert_eq!(row.ids, vec![None, None], "the fresh row carries no ids");
    }

    /// The claiming row's pin: the first claiming load interns through
    /// the map's pinned row, the claim's dec leaves the pin holding the
    /// id (no death, no unbind), the next claiming load serves the same
    /// id off the pin alone with no per-hit validation or re-intern,
    /// and the release door frees what the pin alone held — the freed
    /// id's next claim revalidates through a fresh intern, so a
    /// recycled id never serves a stranger.
    #[test]
    fn a_claiming_kstr_hit_serves_the_row_pin_across_churn_and_the_drain_reclaims() {
        let mut vm = Vm::new(registry());
        let pool = vec![Const::Str("churn".into())];
        let mut slot: Option<KstrRowSlot> = None;
        let first = vm
            .kstr_load(&pool, k(0), true, &mut slot)
            .expect("the first claiming load interns");
        assert_eq!(
            vm.objects.rc_at(first),
            Ok(2),
            "the claim plus the row's birth pin"
        );
        // the claimant's dec mid-frame: the pin holds the object and the
        // row, so the next claiming load serves the same id
        vm.objects.dec(first).expect("the claim drops");
        assert_eq!(vm.objects.rc_at(first), Ok(1), "the pin alone holds");
        let second = vm
            .kstr_load(&pool, k(0), true, &mut slot)
            .expect("the churned claim serves the pinned entry");
        assert_eq!(second, first, "the pinned row serves the one id");
        assert_eq!(vm.objects.len(), 1, "no re-intern happened");
        assert_eq!(
            vm.objects.rc_at(first),
            Ok(2),
            "the fresh claim beside the pin"
        );
        vm.objects.dec(second).expect("the claim drops");
        vm.objects.release_pins();
        vm.reclaim_fiber_kstr_rows(vm.current);
        assert_eq!(
            vm.objects.str_at(first),
            Err(Trap::UnknownObject { obj: first }),
            "the drain freed what the pin alone held"
        );
        // the stale slot revalidates against the reclaimed row's key and
        // misses: the reload re-interns through the full path
        let reborn = vm
            .kstr_load(&pool, k(0), true, &mut slot)
            .expect("the freed content re-interns fresh");
        assert_eq!(
            reborn, first,
            "the recycled id is claimed by the next intern"
        );
        assert_eq!(vm.objects.str_at(reborn), Ok("churn"));
        assert_eq!(
            vm.objects.rc_at(reborn),
            Ok(2),
            "the claim plus the fresh pin"
        );
    }

    /// The shadow door's mint skip at the resolution refusal: a
    /// sequential resolution queues the refused call's hook fact (the
    /// trap's teardown owns it), and the same refusal under a
    /// worker-owned drive queues nothing — the bounce hands the whole
    /// resolution to the host, whose redo mints the fact from the same
    /// staged span and whose trap teardown fires it once. Without the
    /// skip the worker-side duplicate strands in the cached worker VM,
    /// firing twice or gating out against a replaced slot.
    #[test]
    fn a_shadow_refused_resolution_mints_no_fact_the_host_redo_mints() {
        let registry = |shadow_params: usize| {
            let mut reg = ModuleRegistry::new();
            // the shadow uop module: its function's parameter count is
            // what the four-word staged call refuses against
            reg.install(
                ModuleVersion::new("sd", vec![def(
                    "shadow",
                    &[
                        SlotType::Raw,
                        SlotType::Raw,
                        SlotType::Raw,
                        SlotType::Raw,
                        SlotType::Raw,
                    ],
                    shadow_params,
                    shadow_params,
                    vec![Const::I64(0)],
                    &[
                        Uop::Funcf { frame_slots: 5 }.into(),
                        Uop::Kimm { dst: 1, kidx: k(0) }.into(),
                        Uop::Ret { src: 1 }.into(),
                    ],
                )])
                .expect("valid fixture module"),
            );
            // the native table under the same name: row 0 is the box
            // store's, whose prefix names the payload boundary the
            // refusal's fact strip reads
            let mut table = crate::native::builtin_module();
            table.swap(0, crate::native::BUILTIN_BOX_SET as usize);
            reg.install_native("sd", table);
            reg
        };
        let staged = |vm: &mut Vm| {
            vm.stack.push(Word::Meta(FrameMetadata {
                return_pc: CodePc(u32::MAX),
                frame_size: 8,
                tail: TailChain::default(),
            }));
            vm.stack.grow_to(8);
            // the staged span at the overlay slots: the prefix word, the
            // payload, the hook's function-table index, the stamp
            vm.stack[4] = Word::Slot(Value::I64(9));
            vm.stack[5] = Word::Slot(Value::I64(7));
            vm.stack[6] = Word::Slot(Value::I64(1));
            vm.stack[7] = Word::Slot(Value::Tag(ds_abi::native::HOOK_STAMP));
        };
        let pool = vec![Const::FuncRef(ConstFuncRef::Named {
            module: "sd".into(),
            func: 0,
        })];
        let layout = FrameLayout::new(vec![SlotType::Raw; 6], 0, 4).expect("valid layout");

        // sequential: the refusal queues the fact once
        let mut vm = Vm::new(registry(2));
        let version = vm.registry.resolve("sd", "shadow").expect("the entry").0;
        staged(&mut vm);
        let err = vm.resolve_site_full(
            &pool,
            CallerAt {
                func: 1,
                row: version,
            },
            &layout,
            0,
            0,
            k(0),
            4,
            vm.registry.generation(),
        );
        assert!(
            matches!(
                err,
                Err(Trap::ArityMismatch {
                    expected: 2,
                    given: 4
                })
            ),
            "the refusal itself is unchanged"
        );
        assert_eq!(vm.chan_fires.len(), 1, "the sequential refusal mints once");
        assert_eq!(vm.chan_fires[0].hook.func, 1, "the fact's hook index");
        assert_eq!(vm.chan_fires[0].hook.width, 1, "the payload span's width");
        assert_eq!(vm.chan_fires[0].words, vec![Value::I64(7)]);

        // worker-owned: the same refusal queues nothing — the bounce
        // hands the resolution (and its fact minting) to the host
        let mut vm = Vm::new(registry(2));
        let version = vm.registry.resolve("sd", "shadow").expect("the entry").0;
        staged(&mut vm);
        vm.shadow_dispatch = true;
        let err = vm.resolve_site_full(
            &pool,
            CallerAt {
                func: 1,
                row: version,
            },
            &layout,
            0,
            0,
            k(0),
            4,
            vm.registry.generation(),
        );
        assert!(
            matches!(
                err,
                Err(Trap::ArityMismatch {
                    expected: 2,
                    given: 4
                })
            ),
            "the refusal itself is unchanged"
        );
        assert!(
            vm.chan_fires.is_empty(),
            "a worker-owned drive queues no hook fire: the host redo mints the fact"
        );
    }
}
