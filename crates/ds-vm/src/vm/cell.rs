//! The owning container's hooked seams: the construction and the store
//! over a deinit-carrying held value. The held value's hook fact is code
//! identity beside the container's edge counts — the fact the hook's
//! module-scoped index word (the function-table index beside the
//! declaring module's dep encoding) plus the version row pinning the
//! body — decoded to the declaring module's own identity (the same mint
//! the channel send's stamp performs) and fired at whichever door ends
//! the held value's life: the container's own death cascade, the store's
//! replaced value, or the take's move-out, whose fact dies with the
//! emptied container while the answer's own claim registration owns the
//! hook from there.

use ds_abi::native::{CELL_SHARED_STAMP, HOOK_STAMP, HOOK_STAMP_GUARDED, MAP_KEY_STAMP};

use super::*;

impl Vm {
    /// The owning container's switch behind a `CALL` site: the step
    /// answers in place (the construction and the store never park).
    pub(super) fn cell_switch(
        &mut self,
        cell: CellNative,
        active: &Active,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
    ) -> Result<(), Trap> {
        let module = self
            .registry
            .module_id(self.registry.pinned(active.version).name())
            .unwrap_or(u32::MAX);
        let result = self.cell_step(cell, fp, caller, nargs, active.version, module)?;
        overlay_native(result, &mut self.stack, caller, fp)?;
        Ok(())
    }

    /// One owning container step: the construction allocates the
    /// container over the staged span under one owned count per `Ref`
    /// word (the staged words' own counts dying at the call's window
    /// flush, the fresh object's edges its own), the store replacing the
    /// held span in place — the replaced value's fact firing through the
    /// store's fire queue, the incoming fact riding the minted stamp —
    /// and answering the receiver's post-mutation word.
    pub(super) fn cell_step(
        &mut self,
        cell: CellNative,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
        version: VersionIdx,
        module: u32,
    ) -> Result<NativeResult, Trap> {
        match cell {
            CellNative::New => {
                let count = usize::from(nargs);
                let mut words = (cell.staged_prefix_words()..count)
                    .map(|index| control_word(&self.stack, fp, caller, index))
                    .collect::<Result<Vec<_>, Trap>>()?;
                // the shared cell's mint (`cell[t](v)`): the leading
                // marker word — a reserved tag no payload word opens
                // with and no hook stamp writes (a stamp trails its
                // span) — names the fiber-confined shared flavor. A cell
                // payload never stages a hook fact (the checker admits
                // `Copyable` elements alone), so the mint takes none.
                if matches!(
                    words.first(),
                    Some(Value::Tag(tag)) if *tag == CELL_SHARED_STAMP
                ) {
                    words.remove(0);
                    let held = self.heaps().alloc_shared_cell(&words)?;
                    return Ok(NativeResult::Word(held));
                }
                let hook = take_hook_stamp(&self.registry, &mut words, version, module)?;
                // the staging spent the claim, so a refused construction
                // queues the minted fact count-free here: the frame's own
                // drop site fires nothing (the arena insert's same defense)
                let refused = hook.clone();
                match self.heaps().alloc_cell(&words, hook) {
                    Ok(held) => Ok(NativeResult::Word(held)),
                    Err(trap) => {
                        self.queue_refused_fire(refused.as_ref(), &words);
                        Err(trap)
                    },
                }
            },
            CellNative::Set => {
                let Value::Ref(target) = control_word(&self.stack, fp, caller, 0)? else {
                    return Err(Trap::UnknownObject { obj: 0 });
                };
                let count = usize::from(nargs);
                let mut words = (cell.staged_prefix_words()..count)
                    .map(|index| control_word(&self.stack, fp, caller, index))
                    .collect::<Result<Vec<_>, Trap>>()?;
                let hook = take_hook_stamp(&self.registry, &mut words, version, module)?;
                let refused = hook.clone();
                // the shared cell's store writes in place at every alias
                // count — the flavor, never the count, decides — and
                // answers the receiver's own word
                let shared = match self.heaps().cell_shared(target) {
                    Ok(shared) => shared,
                    Err(trap) => {
                        self.queue_refused_fire(refused.as_ref(), &words);
                        return Err(trap);
                    },
                };
                if shared {
                    if hook.is_some() {
                        self.queue_refused_fire(refused.as_ref(), &words);
                        return Err(Trap::UnknownObject { obj: target.id() });
                    }
                    let answer = match self.heaps().cell_shared_set(target, &words) {
                        Ok(answer) => answer,
                        Err(trap) => {
                            self.queue_refused_fire(refused.as_ref(), &words);
                            return Err(trap);
                        },
                    };
                    return Ok(NativeResult::Word(answer));
                }
                // the copy-before-write door answers a unique-count
                // receiver's own word and refuses a claimed held value's
                // shared-count copy before anything moves
                let (target, answer) = match self.heaps().cell_mutation_word(target) {
                    Ok(pair) => pair,
                    Err(trap) => {
                        self.queue_refused_fire(refused.as_ref(), &words);
                        return Err(trap);
                    },
                };
                if let Err(trap) = self.heaps().cell_set(target, &words, hook) {
                    self.queue_refused_fire(refused.as_ref(), &words);
                    return Err(trap);
                }
                Ok(NativeResult::Word(answer))
            },
        }
    }
}

/// Whether a staged span's last word opens a hook-fact stamp: the stamp
/// tags are reserved platform discriminants no user tag mints, so the
/// last staged word decides the staging's shape. The read-only probe
/// beside the strip's own entry test, so a door that must decide before
/// anything moves reads the same discriminator the strip reads.
pub(super) fn stages_hook_fact(last: Option<&Value>) -> bool {
    matches!(
        last,
        Some(Value::Tag(tag)) if *tag == HOOK_STAMP || *tag == HOOK_STAMP_GUARDED
    )
}

/// One stamped fact's code identity: the hook's function-table index
/// beside the declaring module's dep encoding — the lower packs the
/// encoding into the index word's high half (the FuncRef dep spelling:
/// `0` the minting module itself, `n` its dep list's `n-1`-th entry),
/// so a linked producer's hook names its own module the way the
/// scope-death claim's FuncRef names it.
#[derive(Debug, PartialEq)]
struct StampRef {
    func: u32,
    dep: u32,
    guard: Option<HookGuard>,
}

/// Unpacks the module-scoped index word: the low half the function
/// index, the high half the dep encoding. A negative or oversized word
/// (no lower mint writes one) answers an encoding the identity walk
/// refuses as malformed.
pub(super) fn unpack_stamp_index(idx: i64) -> (u32, u32) {
    let bits = idx.cast_unsigned();
    // the packing's own split: the halves are the decode, and a packed
    // word's truncation to its halves loses nothing the mint staged
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    (bits as u32, (bits >> 32) as u32)
}

/// The fact's own identity: the minting frame's (module id, version
/// row) for the local encoding, and for a foreign one the packed dep
/// position's declared module — its install id beside its current row —
/// the same resolution the claim directory performs for a scope-death
/// hook's foreign FuncRef.
pub(super) fn hook_identity(
    registry: &ModuleRegistry,
    version: VersionIdx,
    module: u32,
    dep: u32,
) -> Result<(u32, VersionIdx), Trap> {
    if dep == 0 {
        return Ok((module, version));
    }
    let at = usize::try_from(dep - 1).map_err(|_| Trap::MalformedHookStamp)?;
    let name = registry
        .pinned(version)
        .dep_name(at)
        .ok_or(Trap::MalformedHookStamp)?;
    let id = registry.module_id(name).ok_or(Trap::MalformedHookStamp)?;
    let row = registry
        .slots(name)
        .map(ModuleSlots::current_idx)
        .ok_or(Trap::MalformedHookStamp)?;
    Ok((id, row))
}

/// Strips one trailing hook-fact stamp off a staged span: the last word
/// the stamp tag names the fact (the module-scoped `$deinit` index word
/// riding the word before it). A guarded stamp carries its guard band
/// ahead of the index — one packed member word per union nesting level
/// (outermost first), then the window word holding the hook's argument
/// window and the band's member count; a band with no member is a flat
/// fact windowed inside a wider span. Decoded exactly the channel send's
/// mint. A span without a trailing stamp stages no fact — the stamp's
/// values are reserved platform discriminants no user tag mints, so the
/// last staged word decides the staging's shape. The fact's width is the
/// caller's read of what the strip leaves behind.
fn strip_hook_stamp(words: &mut Vec<Value>) -> Result<Option<StampRef>, Trap> {
    if !stages_hook_fact(words.last()) {
        return Ok(None);
    }
    let Some(Value::Tag(tag)) = words.last().copied() else {
        unreachable!("the probe answered a trailing stamp tag");
    };
    let guarded = tag == HOOK_STAMP_GUARDED;
    words.pop();
    let Value::I64(idx) = words.pop().ok_or(Trap::MalformedHookStamp)? else {
        return Err(Trap::MalformedHookStamp);
    };
    let guard = if guarded {
        let Value::I64(window) = words.pop().ok_or(Trap::MalformedHookStamp)? else {
            return Err(Trap::MalformedHookStamp);
        };
        let count = HookGuard::members_in(window).ok_or(Trap::MalformedHookStamp)?;
        let mut members = Vec::with_capacity(count);
        for _ in 0..count {
            let Value::I64(member) = words.pop().ok_or(Trap::MalformedHookStamp)? else {
                return Err(Trap::MalformedHookStamp);
            };
            members.push(member);
        }
        members.reverse();
        Some(HookGuard::decode(&members, window).ok_or(Trap::MalformedHookStamp)?)
    } else {
        None
    };
    let (func, dep) = unpack_stamp_index(idx);
    Ok(Some(StampRef { func, dep, guard }))
}

/// Strips the trailing hook-fact stamp off a staged span, answering the
/// fact its own packed module identity mints (the minting frame's for a
/// local hook, the declaring dep's for a linked one): the owning
/// container's construction and store stages one fact.
pub(super) fn take_hook_stamp(
    registry: &ModuleRegistry,
    words: &mut Vec<Value>,
    version: VersionIdx,
    module: u32,
) -> Result<Option<ChanHook>, Trap> {
    let Some(StampRef { func, dep, guard }) = strip_hook_stamp(words)? else {
        return Ok(None);
    };
    let width = u8::try_from(words.len()).map_err(|_| Trap::MalformedHookStamp)?;
    let (module, version) = hook_identity(registry, version, module, dep)?;
    Ok(Some(ChanHook {
        version,
        module,
        func,
        width,
        guard,
    }))
}

/// Strips the key side's hook fact off a map store's staged span: the
/// marker word right after the key names the side (a fact always trails
/// its span, so a leading stamp cannot be mistaken for one), and the
/// key's own fact follows it in the whole-span pair the flat stamp
/// writes — the key is one machine word, so its fact carries no band.
/// `width` is the key span the fire door gates on.
pub(super) fn take_key_stamp(
    registry: &ModuleRegistry,
    words: &mut Vec<Value>,
    version: VersionIdx,
    module: u32,
) -> Result<Option<ChanHook>, Trap> {
    if !matches!(words.first(), Some(Value::Tag(tag)) if *tag == MAP_KEY_STAMP) {
        return Ok(None);
    }
    let (Some(Value::I64(idx)), Some(Value::Tag(tag))) =
        (words.get(1).copied(), words.get(2).copied())
    else {
        return Err(Trap::MalformedHookStamp);
    };
    if tag != HOOK_STAMP {
        return Err(Trap::MalformedHookStamp);
    }
    let (func, dep) = unpack_stamp_index(idx);
    let (module, version) = hook_identity(registry, version, module, dep)?;
    words.drain(..3);
    Ok(Some(ChanHook {
        version,
        module,
        func,
        width: 1,
        guard: None,
    }))
}

/// Enumerates every trailing hook fact a staged span carries, in the
/// order the mint staged them: the closure object's capture block stages
/// one fact per captured claim, each trailing the block, so the last
/// staged word decides whether another fact stands ahead of the one the
/// strip just took. Every fact's width is the span the strip leaves, the
/// fire door's staleness gate.
pub(super) fn take_hook_stamps(
    registry: &ModuleRegistry,
    words: &mut Vec<Value>,
    version: VersionIdx,
    module: u32,
) -> Result<Vec<ChanHook>, Trap> {
    let mut facts = Vec::new();
    while let Some(StampRef { func, dep, guard }) = strip_hook_stamp(words)? {
        facts.push((func, dep, guard));
    }
    let width = u8::try_from(words.len()).map_err(|_| Trap::MalformedHookStamp)?;
    facts.reverse();
    let mut hooks = Vec::with_capacity(facts.len());
    for (func, dep, guard) in facts {
        let (module, version) = hook_identity(registry, version, module, dep)?;
        hooks.push(ChanHook {
            version,
            module,
            func,
            width,
            guard,
        });
    }
    Ok(hooks)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe answers the strip's own entry test: a span trailing a
    /// stamp tag stages a fact, any other last word stages none.
    #[test]
    fn the_probe_answers_the_strips_entry_test() {
        let stamped = [Value::I64(3), Value::I64(9), Value::Tag(HOOK_STAMP)];
        assert!(stages_hook_fact(stamped.last()));
        let guarded = [Value::I64(3), Value::Tag(HOOK_STAMP_GUARDED)];
        assert!(stages_hook_fact(guarded.last()));
        let plain = [Value::I64(3), Value::I64(9)];
        assert!(!stages_hook_fact(plain.last()));
        assert!(!stages_hook_fact(None), "an empty span stages nothing");
    }

    /// The single-member stamp is the four words the guarded mint always
    /// staged: the member word (tag with the payload word holding it), the
    /// window word, the index, and the stamp tag.
    #[test]
    fn a_single_member_guard_stamp_decodes() {
        let mut words = vec![
            Value::I64(3),
            Value::I64(i64::from(4) | (i64::from(6) << 8)),
            Value::I64(i64::from(1) | (i64::from(2) << 8)),
            Value::I64(9),
            Value::Tag(HOOK_STAMP_GUARDED),
        ];
        let hook = take_hook_stamp(&ModuleRegistry::new(), &mut words, VersionIdx(0), 0)
            .expect("the stamp decodes")
            .expect("the stamp names a fact");
        assert_eq!(hook.func, 9);
        assert_eq!(hook.width, 1, "the payload span excludes the stamp");
        let guard = hook.guard.expect("a guarded fact");
        assert_eq!(guard.members, vec![(4, 6)], "the single member's pair");
        assert_eq!((guard.span, guard.width), (1, 2));
    }

    /// A claim a second union guards stages one member word per level,
    /// outermost first, the window word's spare byte counting them.
    #[test]
    fn a_nested_guard_stamp_decodes_its_band() {
        let mut words = vec![
            Value::I64(i64::from(4) | (i64::from(0) << 8)),
            Value::I64(i64::from(7) | (i64::from(1) << 8)),
            Value::I64(i64::from(2) | (i64::from(1) << 8) | (i64::from(1) << 16)),
            Value::I64(9),
            Value::Tag(HOOK_STAMP_GUARDED),
        ];
        let hook = take_hook_stamp(&ModuleRegistry::new(), &mut words, VersionIdx(0), 0)
            .expect("the stamp decodes")
            .expect("the stamp names a fact");
        let guard = hook.guard.expect("a guarded fact");
        assert_eq!(guard.members, vec![(4, 0), (7, 1)]);
        assert_eq!((guard.span, guard.width), (2, 1));
        assert_eq!(hook.width, 0, "no payload word stands before the band");
    }

    /// A flat fact inside a wider span stages its window word and the
    /// index with no member word, the spare byte's top value naming the
    /// empty band: the fire stages the window's own words while the span
    /// stays the staleness gate's whole count.
    #[test]
    fn a_windowed_flat_stamp_decodes_its_window() {
        let mut words = vec![
            Value::I64(7),
            Value::I64(9),
            Value::I64(11),
            Value::I64(i64::from(1) | (i64::from(1) << 8) | (i64::from(u8::MAX) << 16)),
            Value::I64(3),
            Value::Tag(HOOK_STAMP_GUARDED),
        ];
        let hook = take_hook_stamp(&ModuleRegistry::new(), &mut words, VersionIdx(0), 0)
            .expect("the stamp decodes")
            .expect("the stamp names a fact");
        assert_eq!(hook.func, 3);
        assert_eq!(hook.width, 3, "the whole span the stamp stripped off");
        let guard = hook.guard.clone().expect("a windowed fact carries a band");
        assert_eq!(guard.members, Vec::new(), "no tag test");
        assert_eq!((guard.span, guard.width), (1, 1));
        assert_eq!(
            hook.member_args(&words),
            Some([Value::I64(9)].as_slice()),
            "the hook's arguments are the window alone"
        );
    }

    /// The key side's fact leads behind its marker: the map store strips
    /// it off the staged span's front while the value's fact still trails.
    #[test]
    fn a_map_key_stamp_decodes_from_the_front() {
        let mut words = vec![
            Value::Tag(MAP_KEY_STAMP),
            Value::I64(9),
            Value::Tag(HOOK_STAMP),
            Value::I64(7),
        ];
        let hook = take_key_stamp(&ModuleRegistry::new(), &mut words, VersionIdx(0), 0)
            .expect("the stamp decodes")
            .expect("the marker names a fact");
        assert_eq!(hook.func, 9);
        assert_eq!(hook.width, 1, "the key is one machine word");
        assert!(hook.guard.is_none(), "a key fact carries no band");
        assert_eq!(words, [Value::I64(7)], "the value span remains");
        assert!(
            take_key_stamp(&ModuleRegistry::new(), &mut words, VersionIdx(0), 0)
                .expect("a span without the marker answers no fact")
                .is_none()
        );
    }

    /// The closure's capture block stages one fact per claim: the
    /// enumerating door strips every trailing stamp and answers the facts
    /// in capture order, each width the block the strip leaves.
    #[test]
    fn the_capture_stamps_enumerate_every_claim() {
        let mut words = vec![
            Value::I64(7),
            Value::I64(9),
            Value::I64(i64::from(0) | (i64::from(1) << 8) | (i64::from(u8::MAX) << 16)),
            Value::I64(3),
            Value::Tag(HOOK_STAMP_GUARDED),
            Value::I64(i64::from(1) | (i64::from(1) << 8) | (i64::from(u8::MAX) << 16)),
            Value::I64(4),
            Value::Tag(HOOK_STAMP_GUARDED),
        ];
        let hooks = take_hook_stamps(&ModuleRegistry::new(), &mut words, VersionIdx(0), 0)
            .expect("the stamps decode");
        assert_eq!(
            words,
            [Value::I64(7), Value::I64(9)],
            "two capture words remain"
        );
        assert_eq!(hooks.len(), 2, "one fact per claim");
        assert_eq!((hooks[0].func, hooks[1].func), (3, 4), "capture order");
        assert_eq!(hooks[0].width, 2, "each fact's span is the stripped block");
        assert_eq!(hooks[1].width, 2);
        assert_eq!(
            hooks[1].member_args(&words),
            Some([Value::I64(9)].as_slice()),
            "the second claim's window names the block's second word"
        );
    }

    /// A corrupted or stale stamp traps under its own name: the words
    /// the stamp's tag promises are missing or hold the wrong kind, so
    /// the decode answers MalformedHookStamp — no object id exists to
    /// name, so UnknownObject would misattribute the refusal.
    #[test]
    fn a_corrupted_stamp_traps_under_its_own_name() {
        let mut headless = vec![Value::Tag(HOOK_STAMP)];
        assert_eq!(
            strip_hook_stamp(&mut headless),
            Err(Trap::MalformedHookStamp),
            "the stamp tag stands with no index word behind it"
        );
        let mut mistyped = vec![Value::Tag(0), Value::Tag(HOOK_STAMP)];
        assert_eq!(
            strip_hook_stamp(&mut mistyped),
            Err(Trap::MalformedHookStamp),
            "the promised index word holds a tag, not the scalar"
        );
        let mut headless_key = vec![Value::Tag(MAP_KEY_STAMP)];
        assert!(
            matches!(
                take_key_stamp(&ModuleRegistry::new(), &mut headless_key, VersionIdx(0), 0),
                Err(Trap::MalformedHookStamp)
            ),
            "the key marker stands with no fact behind it"
        );
    }
}
