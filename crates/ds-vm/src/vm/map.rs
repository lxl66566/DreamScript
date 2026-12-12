//! The map store's hooked seam: the stores over a deinit-carrying
//! value and a deinit-carrying key. A stored side's hook fact is code
//! identity beside the map's edge counts — the row beside the entry
//! words (`MapData.hooks` for the values, `MapData.key_hooks` for the
//! keys, one row per entry in entry order) — minted from the calling
//! frame's own context (the channel send's and the owning container's
//! mint) and fired at whichever door ends that side's life in a loss:
//! the removed row, the replaced store, the map's own death cascade. A
//! plain store strips no stamp and arms no row — the last staged word
//! decides the staging's shape, so the scalar hot path pays nothing.

use super::{
    cell::{take_hook_stamp, take_key_stamp},
    *,
};
use crate::native::MapNative;

impl Vm {
    /// The map store's switch behind a `CALL` site: the step answers in
    /// place (the store never parks), the receiver's post-mutation word
    /// overlaying argument slot 0 exactly a plain native's answer.
    pub(super) fn map_switch(
        &mut self,
        map: MapNative,
        active: &Active,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
    ) -> Result<(), Trap> {
        let module = self
            .registry
            .module_id(self.registry.pinned(active.version).name())
            .unwrap_or(u32::MAX);
        let result = self.map_step(map, fp, caller, nargs, active.version, module)?;
        overlay_native(result, &mut self.stack, caller, fp)?;
        Ok(())
    }

    /// One map store step: the receiver's copy-before-write door, then
    /// the hooked store. The staged span names both sides: the key word,
    /// the key's own fact behind its leading marker, then the value span
    /// with the value's optional stamp trailing it — each side's stamp
    /// strips into its own row.
    pub(super) fn map_step(
        &mut self,
        map: MapNative,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
        version: VersionIdx,
        module: u32,
    ) -> Result<NativeResult, Trap> {
        let Value::Ref(receiver) = control_word(&self.stack, fp, caller, 0)? else {
            return Err(Trap::UnknownObject { obj: 0 });
        };
        let key = control_word(&self.stack, fp, caller, 1)?;
        // the key's own fact and the value span and its optional stamp:
        // the key's fact leads behind its marker, the value's trails —
        // the staged words strip down to the spans the store takes
        let words = (map.staged_prefix_words()..usize::from(nargs))
            .map(|index| control_word(&self.stack, fp, caller, index))
            .collect::<Result<Vec<_>, Trap>>()?;
        self.map_store(map, Value::Ref(receiver), key, words, version, module)
    }

    /// One hooked map store over the staged span: the receiver and the
    /// key read already checked (the frame slot's kinds interpreted-side,
    /// the page's packed kinds word compiled-side), the staged span the
    /// strip takes. The key's own fact and the value span's optional
    /// stamp strip into their rows — the hook fact minting from the
    /// calling frame's own context, the version row and module id the
    /// interpreted frame carries and the compiled seam's context faces
    /// stamp — then the receiver's copy-before-write door, the hooked
    /// store, and the refused fire on a store refusal. The answer is the
    /// receiver's post-mutation word, exactly the interpreted store arm's
    /// overlay write.
    pub(super) fn map_store(
        &mut self,
        map: MapNative,
        receiver: Value,
        key: Value,
        mut words: Vec<Value>,
        version: VersionIdx,
        module: u32,
    ) -> Result<NativeResult, Trap> {
        let Value::Ref(receiver) = receiver else {
            return Err(Trap::UnknownObject { obj: 0 });
        };
        let key_hook = take_key_stamp(&self.registry, &mut words, version, module)?;
        let hook = take_hook_stamp(&self.registry, &mut words, version, module)?;
        let refused_key = key_hook.clone();
        let refused = hook.clone();
        let (target, answer) = match self.heaps().map_mutation_word(receiver) {
            Ok(pair) => pair,
            Err(trap) => {
                self.queue_refused_fire(refused_key.as_ref(), &[key]);
                self.queue_refused_fire(refused.as_ref(), &words);
                return Err(trap);
            },
        };
        match map {
            MapNative::Set => {
                if let Err(trap) = self
                    .heaps()
                    .set_map_hooked(target, key, &words, key_hook, hook)
                {
                    self.queue_refused_fire(refused_key.as_ref(), &[key]);
                    self.queue_refused_fire(refused.as_ref(), &words);
                    return Err(trap);
                }
            },
        }
        Ok(NativeResult::Word(answer))
    }
}
