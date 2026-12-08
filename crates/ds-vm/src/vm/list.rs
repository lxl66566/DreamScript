//! The list store's hooked seams: the element stores over a
//! deinit-carrying element. The stored element's hook fact is code
//! identity beside the list's edge counts — the row beside the element
//! words (`ListData.hooks`, one row per element in element order) —
//! minted from the calling frame's own context (the channel send's and
//! the owning container's mint) and fired at whichever door ends the
//! element's life in a loss: the removal doors, the replaced store, the
//! list's own death cascade. A plain element store strips no stamp and
//! arms no row — the last staged word decides the staging's shape, so
//! the scalar hot path pays nothing.

use super::{cell::take_hook_stamp, *};
use crate::native::ListNative;

impl Vm {
    /// The list store's switch behind a `CALL` site: the step answers in
    /// place (the stores never park), the receiver's post-mutation word
    /// overlaying argument slot 0 exactly a plain native's answer.
    pub(super) fn list_switch(
        &mut self,
        list: ListNative,
        active: &Active,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
    ) -> Result<(), Trap> {
        let module = self
            .registry
            .module_id(self.registry.pinned(active.version).name())
            .unwrap_or(u32::MAX);
        let result = self.list_step(list, fp, caller, nargs, active.version, module)?;
        overlay_native(result, &mut self.stack, caller, fp)?;
        Ok(())
    }

    /// One list store step: the receiver's copy-before-write door (the
    /// construction push's unique door excepted — its newborn receiver
    /// skips the read), then the hooked store (the optional stamp
    /// stripped off the staged span — the trailing index and tag pair,
    /// or the guarded fact's band, window word, index and tag),
    /// answering the receiver's post-mutation word.
    pub(super) fn list_step(
        &mut self,
        list: ListNative,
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
        // word span after the receiver (and the store's index word), the
        // stamp trailing it — the staged words strip down to the span the
        // store takes
        let skip = list.staged_prefix_words();
        let words = (skip..usize::from(nargs))
            .map(|index| control_word(&self.stack, fp, caller, index))
            .collect::<Result<Vec<_>, Trap>>()?;
        let index = if matches!(list, ListNative::Push | ListNative::PushUnique) {
            None
        } else {
            Some(control_i64(&self.stack, fp, caller, 1)?)
        };
        self.list_store(list, Value::Ref(receiver), index, words, version, module)
    }

    /// One hooked store over the staged span: the receiver read already
    /// checked (the frame slot's kind interpreted-side, the page's packed
    /// kinds word compiled-side), the index beside it for the store rows,
    /// and the element span the strip leaves behind. The hook fact mints
    /// from the calling frame's own context — the version row and module
    /// id the interpreted frame carries and the compiled seam's context
    /// faces stamp — so a compiled call-out mints the same fact the
    /// interpreted arm does. The receiver's copy-before-write door (the
    /// construction push's unique door excepted — its newborn receiver
    /// skips the read), then the hooked store, then the refused fire on a
    /// store refusal.
    pub(super) fn list_store(
        &mut self,
        list: ListNative,
        receiver: Value,
        index: Option<i64>,
        mut words: Vec<Value>,
        version: VersionIdx,
        module: u32,
    ) -> Result<NativeResult, Trap> {
        let Value::Ref(receiver) = receiver else {
            return Err(Trap::UnknownObject { obj: 0 });
        };
        if !matches!(list, ListNative::Push | ListNative::PushUnique) {
            let index = index.expect("the store rows stage their index beside the receiver");
            let hook = take_hook_stamp(&self.registry, &mut words, version, module)?;
            let refused = hook.clone();
            let (target, answer) = match self.heaps().list_mutation_word(receiver) {
                Ok(pair) => pair,
                Err(trap) => {
                    self.queue_refused_fire(refused.as_ref(), &words);
                    return Err(trap);
                },
            };
            let stored = match list {
                ListNative::Set => self.heaps().set_list_hooked(target, index, &words, hook),
                _ => self.heaps().insert_list_hooked(target, index, &words, hook),
            };
            if let Err(trap) = stored {
                self.queue_refused_fire(refused.as_ref(), &words);
                return Err(trap);
            }
            return Ok(NativeResult::Word(answer));
        }
        let hook = take_hook_stamp(&self.registry, &mut words, version, module)?;
        let refused = hook.clone();
        // the construction push's static door: the receiver is the
        // constructing frame's newborn list word, its count one by the
        // lowering's proof, so the append lands in place and the answer
        // is the receiver's own word — no count moves, the call site's
        // own claim persisting. The door read stays for the member
        // spelling, whose receiver carries any count.
        let (target, answer) = if list == ListNative::PushUnique {
            (receiver, Value::Ref(receiver))
        } else {
            match self.heaps().list_mutation_word(receiver) {
                Ok(pair) => pair,
                Err(trap) => {
                    self.queue_refused_fire(refused.as_ref(), &words);
                    return Err(trap);
                },
            }
        };
        if let Err(trap) = self.heaps().push_list_hooked(target, &words, hook) {
            self.queue_refused_fire(refused.as_ref(), &words);
            return Err(trap);
        }
        Ok(NativeResult::Word(answer))
    }
}
