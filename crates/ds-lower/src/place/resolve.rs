//! The resolution entries the walk calls: productions mark words owned,
//! binder registrations alias words and derive their deaths, scope ends
//! release what only the leaving binders kept, and the temporary
//! classification books the slots eligible for the borrow rewrite.

use std::collections::HashMap;

use ds_diag::Span;
use rustc_hash::FxHashSet;

use super::{Owned, Placement, span_order};
use crate::func::Op;

impl Placement {
    // ---- productions and binders ------------------------------------------------

    /// A fresh reference landed in `slot` (STRCAT, a call result
    /// copied off the overlay, a zero-init dead Ref payload word — and
    /// KSTR loads through [`Self::produced_kstr`]). A non-KSTR
    /// production disqualifies the slot's borrow classification: the
    /// word's count traces to another producer.
    pub(crate) fn produced(&mut self, slot: u8) {
        self.touched.insert(slot);
        self.kstr_slots.remove(&slot);
        self.strcat_slots.remove(&slot);
        self.owned.insert(slot, Owned {
            hook: None,
            band: None,
            band_live: false,
            count: true,
            pinned: self.pin_bound && self.pin_later.remove(&slot),
            depth: self.loop_depth,
        });
    }

    /// A KSTR load landed in `slot` at the walk's current position: the
    /// word qualifies for the borrow rewrite when the slot survives to
    /// finalization with only these productions and no transition.
    pub(crate) fn produced_kstr(&mut self, slot: u8) {
        self.produced(slot);
        self.kstr_slots.insert(slot);
    }

    /// A fresh STRCAT result landed in `slot` at the walk's current
    /// position: the word qualifies for arena serving (the rewrite to
    /// STRCAT_ARENA at finalization) when the slot survives to
    /// finalization with only this production and no transition, and no
    /// back edge ever carries it alive.
    pub(crate) fn produced_strcat(&mut self, slot: u8) {
        self.produced(slot);
        self.strcat_slots.insert(slot);
    }

    /// One count-moving site touched `slot` (a dup inc, a call-staging
    /// forward, a foreign count written into the slot, an exit transfer,
    /// a loop carry, a claim fold): the borrow rewrite does not apply, on
    /// any path — the acquire keeps the count's movement honest.
    pub(super) fn transit(&mut self, slot: u8) {
        self.touched.insert(slot);
        self.kstr_slots.remove(&slot);
        self.strcat_slots.remove(&slot);
    }

    /// A word staged into a closure's capture block (the Mov is
    /// emitted): the construction acquires its own count per `Ref`
    /// capture inside the op, so the word transits — a produced
    /// temporary (an arena-served StrCat result, a borrow-loaded KSTR)
    /// keeps its counted spelling, the only spelling the count-bearing
    /// capture site accepts.
    pub(crate) fn captured(&mut self, slot: u8) {
        self.transit(slot);
    }

    /// The slots that qualified for the borrow rewrite: drained at
    /// finalization, after the whole walk, so a transition on any path
    /// has already disqualified its slot.
    pub(crate) fn take_kstr_slots(&mut self) -> FxHashSet<u8> {
        std::mem::take(&mut self.kstr_slots)
    }

    /// The slots that qualified for arena serving: drained at
    /// finalization, after the whole walk (see the module docs'
    /// temporary classification).
    pub(crate) fn take_strcat_slots(&mut self) -> FxHashSet<u8> {
        std::mem::take(&mut self.strcat_slots)
    }

    /// A binder starts naming `words`. Aliases add to the set; the word's
    /// death use widens to the latest last-use among all its binders.
    pub(crate) fn bound(&mut self, binder: Span, words: &[u8]) {
        self.registered.insert(binder, words.to_vec());
        self.binder_words.insert(binder, words.to_vec());
        for &word in words {
            self.binders.entry(word).or_default().insert(binder);
            if self.pin_bound {
                if let Some(owned) = self.owned.get_mut(&word) {
                    owned.pinned = true;
                } else {
                    self.pin_later.insert(word);
                }
            }
            self.recompute_death(word);
        }
    }

    /// Turns on the binder pin rule (the resumed-frame session's `main`).
    pub(crate) fn pinning_binders(&mut self) {
        self.pin_bound = true;
    }

    /// The receiver word one checked-reference mint read: the answer aliases
    /// that arena object at later uses, so the word's release defers to the
    /// frame exit instead of its last source use — the conservative reach of
    /// an alias the frame may store in a field, a tuple, or a collection. The
    /// slot-keyed record survives the mut window's re-store of the same word.
    pub(crate) fn pin_alias(&mut self, word: u8) {
        self.aliases.insert(word);
        self.death.remove(&word);
    }

    /// Whether the frame holds `word` under at least one binder: a
    /// produced temporary carries none, so no scope waits to release it.
    pub(crate) fn bound_word(&self, word: u8) -> bool {
        self.binders
            .get(&word)
            .is_some_and(|binders| !binders.is_empty())
    }

    /// A borrowing binder's registration (a parameter, a handler's
    /// member alias, a pattern field): `base` is the aliased value's
    /// own word, so it joins the borrowed set — a local later binding
    /// the same word (a const alias, a match binder, a discard) must
    /// not re-establish this frame's claim over it, the owner's drop
    /// firing the hook once.
    pub(crate) fn bound_borrowed(&mut self, binder: Span, base: u8, words: &[u8]) {
        // borrowed registrations never anchor this frame's claim, so the
        // drop seam must not find them: an alias's death is its owner's
        self.borrowed_window_word(base);
        self.bound(binder, words);
    }

    /// One word of a borrowed value's anchor window (the value's base or
    /// a claim anchor its type carries): it joins the borrowed set, so
    /// no binder re-establishes this frame's claim over it — the
    /// owner's own drop site fires the hook. A word inside a claim this
    /// frame owns is that value's interior (a local union's member
    /// binder is also its claim's anchor), so it stays anchorable or a
    /// later store re-arming the claim at that word would find it
    /// borrowed and skip the registration. The guard is what a
    /// base-only mark misses: a guarded union's claim anchors at its
    /// member's payload word, and leaving it anchorable lets a const
    /// alias or discard arm a second claim beside the owner's and fire
    /// the hook twice.
    pub(crate) fn borrowed_window_word(&mut self, word: u8) {
        if self.claim_base_of(word).is_none() {
            self.borrowed.insert(word);
        }
    }

    /// One capture block word: the frame's copy carries the count alone,
    /// the captured death belonging to the closure object's hook fact.
    pub(crate) fn capture_slot(&mut self, word: u8) {
        self.capture_slots.insert(word);
    }

    /// Whether `word` sits in a capture block (see
    /// [`capture_slot`](Self::capture_slot)).
    pub(crate) fn is_capture_slot(&self, word: u8) -> bool {
        self.capture_slots.contains(&word)
    }

    /// Whether the frame may anchor a deinit claim at `base`: a
    /// borrowed word never anchors one (the owner's own drop fires
    /// the hook), everything else — a produced temp, a moved hand-off,
    /// a fresh word — does.
    pub(crate) fn anchors_claim(&self, base: u8) -> bool {
        !self.borrowed.contains(&base)
    }

    /// Takes the session-long registration record (the lowerer hands it
    /// to the caller beside the finished body).
    pub(crate) fn take_registered(&mut self) -> HashMap<Span, Vec<u8>> {
        std::mem::take(&mut self.registered)
    }

    /// A binder's scope ends: drop what only it kept alive. Bind order is
    /// the deinit order, so callers pass the scope's binders in order.
    pub(crate) fn scope_end(&mut self, code: &mut Vec<Op>, binder: Span) {
        let Some(words) = self.binder_words.remove(&binder) else {
            return;
        };
        for word in words {
            if let Some(names) = self.binders.get_mut(&word) {
                names.remove(&binder);
            }
            self.recompute_death(word);
            // the last alias leaving an owned word kills it here; words
            // with surviving aliases wait for the outer scope or the exit.
            // A value block's staged tail answer escapes to the consumer
            // outside the block, so its release is the consumer's, not
            // the scope's.
            if self.owned.contains_key(&word)
                && self.binders.get(&word).is_none_or(FxHashSet::is_empty)
                && !self.tail_staged.contains(&word)
            {
                self.drop_word(code, word);
            }
        }
    }

    /// The staging bracket a value block retires its tail-answer staging
    /// back to: the staging length before the block lowers (the nested
    /// blocks inside it retire their own staging first, so the entry
    /// length is the pre-stage length).
    pub(crate) fn staging_bracket(&self) -> usize {
        self.tail_staged.len()
    }

    /// Stages the words a value block's tail answer carries out of its
    /// scope: the consumer claims them outside the block (a binding's
    /// alias, a call's staging, a join's copy), so the scope end must
    /// not release their counts first. A tail read of a local binder
    /// answers the binder's own words — a frame tail clears the map at
    /// its exit, but a value block's scope end runs before any consumer
    /// exists. Retired by [`Self::unstage_tail_answer`] once the scope
    /// pop has consumed the staging.
    pub(crate) fn stage_tail_answer(&mut self, words: &[u8]) {
        self.tail_staged.extend(words.iter().copied());
    }

    /// Retires the tail-answer staging back to its bracket: the words
    /// return to the ordinary death discipline (the consumer's claim or
    /// the enclosing scope's end releases them). Truncating to the
    /// bracket pops exactly this block's staging — a clear would also
    /// drop any outer bracket's words, silently reintroducing the
    /// premature release the staging exists to prevent.
    pub(crate) fn unstage_tail_answer(&mut self, bracket: usize) {
        self.tail_staged.truncate(bracket);
    }

    pub(super) fn recompute_death(&mut self, word: u8) {
        // A pinned word's death never derives from last uses: the
        // value stays live to its drop site, so only the checker's
        // forced moves (the consuming use that transfers ownership) may
        // claim it at a use.
        if self.owned.get(&word).is_some_and(|owned| owned.pinned) {
            return;
        }
        // One arena object a reference was minted against outlives every
        // source use of its word: a later deref still names it.
        if self.aliases.contains(&word) {
            return;
        }
        let death = self
            .binders
            .get(&word)
            .into_iter()
            .flatten()
            .filter_map(|b| self.facts.last_use(*b).map(|(at, _)| at))
            .max_by(span_order);
        match death {
            Some(at) => {
                self.death.insert(word, at);
            },
            None => {
                self.death.remove(&word);
            },
        }
    }

    // ---- uses ---------------------------------------------------------------------

    /// One use of `binder` at `at` (a path use or a punned field read):
    /// records the position the death test compares against.
    pub(crate) fn use_of(&mut self, binder: Span, at: Span) {
        let Some(words) = self.binder_words.get(&binder) else {
            return;
        };
        let forced = self.facts.is_move(binder, at);
        for &word in words {
            // a fresh use context clears the forward marker of the prior one
            if self.seen.get(&word).is_none_or(|seen| *seen != at) {
                self.forwarded.remove(&word);
            }
            self.seen.insert(word, at);
            if forced {
                self.death.insert(word, at);
            }
        }
    }

    /// Whether the word's current use is its death: the checker-recorded
    /// latest use of every alias, reached, without a loop re-execution in
    /// between. Anonymous words (no binder) die at first consumption. A
    /// loop-carried word never dies in-body: its content's count rolls
    /// over at the next overwrite and the carried claim dies past the
    /// loop.
    pub(crate) fn dies_at(&self, word: u8) -> bool {
        let Some(owned) = self.owned.get(&word) else {
            return false;
        };
        if self.loop_depth > owned.depth {
            return false;
        }
        if self.loop_carried(word) {
            return false;
        }
        match self.death.get(&word) {
            Some(death) => self.seen.get(&word).is_some_and(|seen| seen == death),
            None => self.binders.get(&word).is_none_or(FxHashSet::is_empty),
        }
    }

    /// Whether an enclosing loop carried `word` in from outside its body.
    pub(super) fn loop_carried(&self, word: u8) -> bool {
        self.loop_claims.iter().any(|claims| claims.contains(&word))
    }
}
