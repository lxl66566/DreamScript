//! The deinit claim placement: a claim anchors the base word of one
//! value, fires the synthesized deinit at its death, folds the plain
//! count words of the span into the claim, and rides the establishment
//! band — set at registration, spent at every death path and consuming
//! move.

use super::{Hook, Owned, Placement};
use crate::func::{GuardJump, Op};

impl Placement {
    /// Registers one deinit-carrying value's claim: the hook
    /// anchors the value's base word and fires at the value's unique
    /// death, dec-ing every `Ref` word of the span (the hook's refs).
    /// The span's other plain-count words fold into the claim — their
    /// decs fire with the hook's, never on their own — while a word
    /// anchoring its own nested claim keeps it (the nested value's
    /// death stays its own). Every already-owned word of the value
    /// pins — its uses are borrows, never deaths.
    ///
    /// `band` is the claim's establishment word: this emits its SET,
    /// the fact the teardown doors read off the dying frame. A site
    /// re-registered at its binder keeps a band that still reads SET
    /// (a literal's temp bound in place writes nothing) and re-SETs one
    /// an intra-frame transfer spent — the claim moved with its word
    /// inside this frame, and the doors must read it live at the slot
    /// it wrote into. A union claim's band is conditioned on the tag it
    /// reads: the guard spends it on the spot when the value carries
    /// another member, so no door fires a hook the member never owns.
    pub(crate) fn claimed(
        &mut self,
        code: &mut Vec<Op>,
        base: u8,
        hook: Hook,
        band: u8,
        words: &[u8],
    ) {
        // an aliased borrow anchors no claim: the word's count and its
        // deinit both belong to the owning frame, whose own drop site
        // fires the hook — a local binding the same word (a const
        // alias, a match binder, a discard) re-establishing one here
        // would fire it early, while the owner still holds the value
        if self.borrowed.contains(&base) {
            return;
        }
        self.transit(base);
        match self.owned.get(&base).map(|owned| owned.band) {
            // the site's own band, re-registered at its binder: set
            // once, unless a transfer spent the runtime word on the way
            Some(Some(live)) if live == band => {
                if let Some(owned) = self.owned.get_mut(&base)
                    && !owned.band_live
                {
                    Self::emit_band(code, band, true);
                }
            },
            // a replaced hook's band retires with it (its drop shapes
            // die at the replacement); the orphan word is never read
            Some(Some(retired)) => {
                Self::emit_band(code, retired, false);
                Self::emit_band(code, band, true);
            },
            _ => Self::emit_band(code, band, true),
        }
        for (guard, back) in hook.guards.iter() {
            // the disarm runs for every other member's value: the deinit
            // member's tag jumps over the band clear, so its claim stays
            // armed for the teardown doors. A nested claim tests every
            // guard on the way to its anchor, each failure clearing the
            // band on the spot
            Self::emit_guard(code, base - *back, *guard, GuardJump::Equal);
            Self::emit_band(code, band, false);
            code.push(Op::LocalLabel);
        }
        match self.owned.get_mut(&base) {
            Some(owned) => {
                owned.hook = Some(hook);
                owned.band = Some(band);
                owned.band_live = true;
                owned.count = false;
                owned.pinned = true;
            },
            None => {
                self.owned.insert(base, Owned {
                    hook: Some(hook),
                    band: Some(band),
                    band_live: true,
                    count: false,
                    pinned: true,
                    depth: self.loop_depth,
                });
            },
        }
        for &word in words {
            self.transit(word);
            match self.owned.get_mut(&word) {
                // a plain count word of the span folds into the claim
                Some(owned) if owned.hook.is_none() => {
                    self.owned.remove(&word);
                },
                // a nested claim keeps its own death
                Some(owned) => {
                    owned.pinned = true;
                },
                None => {},
            }
        }
    }

    /// Whether the placement currently owns `word`'s count (a guard's
    /// consumption check reads ownership before and after its walk).
    pub(crate) fn owns(&self, word: u8) -> bool {
        self.owned.contains_key(&word)
    }

    /// Whether one word anchors a deinit value's claim.
    pub(crate) fn has_claim(&self, word: u8) -> bool {
        self.owned
            .get(&word)
            .is_some_and(|owned| owned.hook.is_some())
    }

    /// The establishment band one claim site records at `base`, if the
    /// site allocated one.
    pub(crate) fn site_band(&self, base: u8) -> Option<u8> {
        self.site_bands.get(&base).copied()
    }

    /// Records one claim site's band at its base word: every arm landing
    /// a claim there re-anchors it under this band.
    pub(crate) fn record_site_band(&mut self, base: u8, band: u8) {
        self.site_bands.insert(base, band);
    }

    /// The establishment band word of the claim anchored at `base`, for
    /// re-registering one site (a literal's temp at its binder): the
    /// band is per site, so both registrations write the same word.
    pub(crate) fn claim_band(&self, base: u8) -> Option<u8> {
        self.owned.get(&base).and_then(|owned| owned.band)
    }

    /// The base word of the span claim covering `word`, if one does: a
    /// folded word of a deinit value answers its claim's base, so a
    /// hand-off can fire the claim while the value's words are live. A
    /// union claim covers its member's payload span, so a payload word
    /// maps back to the claim's own anchor: the tag word for a
    /// base-anchored member claim, the element's word for a member
    /// element's claim.
    pub(crate) fn claim_base_of(&self, word: u8) -> Option<u8> {
        self.owned.iter().find_map(|(base, owned)| {
            let hook = owned.hook.as_ref()?;
            (word >= *base
                && usize::from(word - base) < usize::from(hook.span) + usize::from(hook.width))
            .then_some(*base)
        })
    }

    /// Spends one claim without firing it: the claimed value moved
    /// whole into a destination whose own registration re-arms the
    /// layout's anchors, so this frame's establishment clears and the
    /// entry leaves — no hook, no decs, the counts riding the copied
    /// words to the destination's own claim.
    pub(crate) fn spend_claim(&mut self, code: &mut Vec<Op>, word: u8) {
        if let Some(owned) = self.owned.get_mut(&word)
            && owned.hook.is_some()
        {
            if let Some(band) = owned.band {
                Self::emit_band(code, band, false);
            }
            self.transit(word);
            self.owned.remove(&word);
        }
    }

    /// Fires one word's deinit claim at a hand-off: the word
    /// escapes as a smaller value (a field read of the dying struct),
    /// so the claim the word anchors runs here while the value's other
    /// words are still live. The `Ref` words of the span whose absolute
    /// word the hand-off does not carry dec right after the hook; a
    /// count whose word escapes rides the hand-off untouched — the
    /// claim is spent, the count is the returned value's.
    pub(crate) fn fire_claim(&mut self, code: &mut Vec<Op>, word: u8, escaping: &[u8]) {
        let taken = match self.owned.get_mut(&word) {
            Some(owned) => (owned.hook.take(), owned.band.take()),
            None => return,
        };
        // a claim always registers its band beside its hook: an entry
        // missing either side is no claim, so the takes restore and the
        // entry stays whole (a half-taken entry would strand the span's
        // decs behind a hook the exit never names)
        let (hook, band) = match taken {
            (Some(hook), Some(band)) => (hook, band),
            (hook, band) => {
                if let Some(owned) = self.owned.get_mut(&word) {
                    owned.hook = hook;
                    owned.band = band;
                }
                return;
            },
        };
        for (guard, back) in hook.guards.iter() {
            Self::emit_guard(code, word - *back, *guard, GuardJump::NotEqual);
        }
        for index in 0..hook.width {
            code.push(Op::Mov {
                dst: super::func::Slot::overlay(index),
                src: super::func::Slot::body(word + hook.span + index),
            });
        }
        code.push(Op::Call {
            callee: hook.pool,
            nargs: hook.width,
        });
        Self::emit_band(code, band, false);
        if !hook.guards.is_empty() {
            code.push(Op::LocalLabel);
        }
        for &offset in hook.refs.iter() {
            let count_word = word + offset;
            if !escaping.contains(&count_word) {
                code.push(Op::RcDec {
                    src: super::func::Slot::body(count_word),
                });
            }
        }
    }
}
