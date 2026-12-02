//! The owning container's hooked seams: the construction and the store
//! over a deinit-carrying held value. The held value's hook fact is code
//! identity beside the container's edge counts — the fact the hook's
//! function-table index plus the version row pinning the body — minted
//! from the calling frame's own context (the same mint the channel
//! send's stamp performs) and fired at whichever door ends the held
//! value's life: the container's own death cascade, the store's replaced
//! value, or the take's move-out, whose fact dies with the emptied
//! container while the answer's own claim registration owns the hook
//! from there.

use ds_abi::native::{HOOK_STAMP, HOOK_STAMP_GUARDED};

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
                let mut words = (0..count)
                    .map(|index| control_word(&self.stack, fp, caller, index))
                    .collect::<Result<Vec<_>, Trap>>()?;
                // the shared cell's mint (`cell[t](v)`): the trailing
                // marker word — the reserved guarded-stamp discriminant
                // no user tag mints and no box staging ends with — names
                // the fiber-confined shared flavor. A cell payload never
                // stages a hook fact (the checker admits `Copyable`
                // elements alone), so the mint takes none.
                if matches!(
                    words.last(),
                    Some(Value::Tag(tag)) if *tag == HOOK_STAMP_GUARDED
                ) {
                    words.pop();
                    let held = self.heaps().alloc_shared_cell(&words)?;
                    return Ok(NativeResult::Word(held));
                }
                let hook = take_hook_stamp(&mut words, version, module)?;
                let held = self.heaps().alloc_cell(&words, hook)?;
                Ok(NativeResult::Word(held))
            },
            CellNative::Set => {
                let Value::Ref(target) = control_word(&self.stack, fp, caller, 0)? else {
                    return Err(Trap::UnknownObject { obj: 0 });
                };
                let count = usize::from(nargs);
                let mut words = (1..count)
                    .map(|index| control_word(&self.stack, fp, caller, index))
                    .collect::<Result<Vec<_>, Trap>>()?;
                let hook = take_hook_stamp(&mut words, version, module)?;
                // the shared cell's store writes in place at every alias
                // count — the flavor, never the count, decides — and
                // answers the receiver's own word
                if self.heaps().cell_shared(target)? {
                    if hook.is_some() {
                        return Err(Trap::UnknownObject { obj: target.id() });
                    }
                    let answer = self.heaps().cell_shared_set(target, &words)?;
                    return Ok(NativeResult::Word(answer));
                }
                // the copy-before-write door answers a unique-count
                // receiver's own word and refuses a claimed held value's
                // shared-count copy before anything moves
                let (target, answer) = self.heaps().cell_mutation_word(target)?;
                self.heaps().cell_set(target, &words, hook)?;
                Ok(NativeResult::Word(answer))
            },
        }
    }
}

/// Strips the trailing hook-fact stamp off a staged span: the last word
/// the stamp tag names the fact (the `$deinit` function-table index
/// riding the word before it), the calling frame's version row and
/// module id minting the fact. A guarded stamp carries its guard pair
/// ahead of the index — the member tag with its payload word, then the
/// hook's argument window — decoded exactly the channel send's mint.
/// A span without the stamp stages no fact — the stamp's values are
/// reserved platform discriminants no user tag mints, so the last staged
/// word decides the staging's shape.
pub(super) fn take_hook_stamp(
    words: &mut Vec<Value>,
    version: VersionIdx,
    module: u32,
) -> Result<Option<ChanHook>, Trap> {
    let Some(Value::Tag(tag)) = words.last().copied() else {
        return Ok(None);
    };
    let guarded = tag == HOOK_STAMP_GUARDED;
    if tag != HOOK_STAMP && !guarded {
        return Ok(None);
    }
    words.pop();
    let Value::I64(idx) = words.pop().ok_or(Trap::UnknownObject { obj: 0 })? else {
        return Err(Trap::UnknownObject { obj: 0 });
    };
    let guard = if guarded {
        let Value::I64(window) = words.pop().ok_or(Trap::UnknownObject { obj: 0 })? else {
            return Err(Trap::UnknownObject { obj: 0 });
        };
        let Value::I64(guard) = words.pop().ok_or(Trap::UnknownObject { obj: 0 })? else {
            return Err(Trap::UnknownObject { obj: 0 });
        };
        Some(HookGuard::decode(guard, window).ok_or(Trap::UnknownObject { obj: 0 })?)
    } else {
        None
    };
    let func = u32::try_from(idx).map_err(|_| Trap::UnknownObject { obj: 0 })?;
    let width = u8::try_from(words.len()).map_err(|_| Trap::UnknownObject { obj: 0 })?;
    Ok(Some(ChanHook {
        version,
        module,
        func,
        width,
        guard,
    }))
}
