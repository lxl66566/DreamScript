//! The arena store's hooked seam: the element insert over a
//! deinit-carrying element. The stored element's hook fact is code
//! identity beside the slot's edge counts — the row beside the slot's
//! words (`ArenaSlot.hook`) — minted from the calling frame's own context
//! (the channel send's and the owning container's mint) and fired at
//! whichever door ends the element's life in a loss: the removal, the
//! arena's own death cascade. A plain element store strips no stamp and
//! arms no row — the last staged word decides the staging's shape, so the
//! scalar hot path pays nothing.

use super::{cell::take_hook_stamp, *};
use crate::native::ArenaNative;

impl Vm {
    /// The arena insert's switch behind a `CALL` site: the step answers in
    /// place (the store never parks), the packed handle overlaying
    /// argument slot 0 exactly a plain native's answer.
    pub(super) fn arena_switch(
        &mut self,
        arena: ArenaNative,
        active: &Active,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
    ) -> Result<(), Trap> {
        let module = self
            .registry
            .module_id(self.registry.pinned(active.version).name())
            .unwrap_or(u32::MAX);
        let result = self.arena_step(arena, fp, caller, nargs, active.version, module)?;
        overlay_native(result, &mut self.stack, caller, fp)?;
        Ok(())
    }

    /// One arena insert step: the receiver, then the hooked store (the
    /// optional stamp stripped off the staged span — the trailing index
    /// and tag pair, or the guarded fact's band, window word, index and
    /// tag), answering the packed handle.
    pub(super) fn arena_step(
        &mut self,
        arena: ArenaNative,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
        version: VersionIdx,
        module: u32,
    ) -> Result<NativeResult, Trap> {
        let Value::Ref(receiver) = control_word(&self.stack, fp, caller, 0)? else {
            return Err(Trap::UnknownObject { obj: 0 });
        };
        // the element span and its optional stamp: the element's whole
        // word span after the receiver, the stamp trailing it — the staged
        // words strip down to the span the store takes
        let mut words = (arena.staged_prefix_words()..usize::from(nargs))
            .map(|index| control_word(&self.stack, fp, caller, index))
            .collect::<Result<Vec<_>, Trap>>()?;
        let hook = take_hook_stamp(&self.registry, &mut words, version, module)?;
        let refused = hook.clone();
        match arena {
            ArenaNative::Insert => match self.heaps().arena_insert_hooked(receiver, &words, hook) {
                Ok(handle) => Ok(NativeResult::Word(Value::I64(handle))),
                Err(trap) => {
                    self.queue_refused_fire(refused.as_ref(), &words);
                    Err(trap)
                },
            },
        }
    }
}
