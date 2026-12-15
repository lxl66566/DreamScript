//! Copies, reads, and drops: transfers and duplications at word copies,
//! death-tested drops at reads and stores, the local and native staging
//! fronts with their LIFO borrow windows, and the drop emission
//! primitives every death routes through.

use rustc_hash::FxHashSet;

use super::{Hook, Owned, Placement, Window};
use crate::{
    func::{GuardJump, Op},
    shape::{CLAIM_BAND_CLEAR, CLAIM_BAND_SET},
};

impl Placement {
    // ---- copies, reads, and drops ---------------------------------------------------

    /// A `Mov` copied `src` into the body word `dst` (already emitted).
    /// Transfer on the source's death, duplication otherwise. A word
    /// folded into a span claim borrows instead: the claim keeps its
    /// count (the hook reads it at the claim's death), so the copy incs
    /// and owns a fresh one — unless the destination sits inside the
    /// moved claim's own span, where the bits ride the claim.
    pub(crate) fn copied(&mut self, code: &mut Vec<Op>, dst: u8, src: u8) {
        if let Some(mut owned) = self.owned.get(&src).cloned() {
            // A pinned word belongs to a deinit value: the copy site is
            // the checker's consuming move (a linear value never
            // alias-copies), so the claim and its count transfer with no
            // dup. The transfer spends the site's establishment: the
            // hook rides the word to its new slot and fires at its own
            // death there, so a teardown door never fires a moved claim
            // where it left (the pinned-transfer rule). An intra-frame
            // landing (a var's slot) re-establishes the band at its own
            // re-registration, which the moved entry's spent marker
            // drives.
            self.transit(src);
            self.transit(dst);
            if owned.pinned || self.dies_at(src) {
                // A capture block slot cannot carry a parked claim: the
                // claim spends — the hook fact staged at the capture owns
                // the captured death — and the slot's own count entry
                // keeps its exit dec, so the frame copy's acquire stays
                // balanced.
                if self.is_capture_slot(dst) {
                    if let Some(band) = owned.band {
                        Self::emit_band(code, band, false);
                    }
                    self.owned.remove(&src);
                    self.forwarded.insert(src);
                    return;
                }
                if let Some(band) = owned.band {
                    Self::emit_band(code, band, false);
                    owned.band_live = false;
                    // a destination already anchoring a claim keeps ITS
                    // band word (a var's slot re-stored by an assignment):
                    // the drop sites the directory decodes name that word,
                    // so the moved claim re-establishes it at its own
                    // re-registration instead of stranding the site on a
                    // band no door reads
                    if let Some(keep) = self
                        .owned
                        .get(&dst)
                        .and_then(|anchored| anchored.band.filter(|_| anchored.hook.is_some()))
                    {
                        owned.band = Some(keep);
                    }
                }
                // the count moves with the word; the source's memory
                // stays readable, so the spent word marks forwarded — a
                // later read in the same statement (one call staging the
                // source in a second argument position after a field
                // store spent it) hands its own count instead of
                // aliasing bare
                self.owned.remove(&src);
                self.forwarded.insert(src);
                self.owned.insert(dst, owned);
            } else {
                self.emit_inc(code, src);
                // the dup is a fresh life: its count starts at the copy,
                // not at the source's birth, so a loop-body copy from an
                // outer-scope source is not itself loop-carried (a
                // re-stored slot's kept entry stays the carrier)
                if !self.owned.contains_key(&dst) {
                    owned.depth = self.loop_depth;
                }
                self.owned.insert(dst, owned);
            }
            return;
        }
        if self.claim_base_of(src).is_some() && self.claim_base_of(dst).is_none() {
            self.emit_inc(code, src);
            self.transit(dst);
            self.owned.insert(dst, Owned {
                hook: None,
                band: None,
                band_live: false,
                count: true,
                pinned: false,
                depth: self.loop_depth,
            });
            self.recompute_death(dst);
        }
    }

    /// One Ref word duplicated unconditionally: a construct that keeps
    /// the source live past its checker-recorded death position (a
    /// guarded match arm's scrutinee copy) owns its dup outright — the
    /// source's count is not this use's to consume, so the death test
    /// does not apply.
    pub(crate) fn duped(&mut self, code: &mut Vec<Op>, dst: u8, src: u8) {
        if self.owned.contains_key(&src) {
            self.emit_inc(code, src);
            self.transit(dst);
            let owned = Owned {
                hook: None,
                band: None,
                band_live: false,
                count: true,
                pinned: false,
                depth: self.loop_depth,
            };
            self.owned.insert(dst, owned);
            self.recompute_death(dst);
        }
    }

    /// Ref operands of an emitted EQSTR/NEQSTR/STRCAT: drop at the use
    /// when it is the value's death.
    pub(crate) fn read(&mut self, code: &mut Vec<Op>, words: &[u8]) {
        for &word in words {
            if self.owned.contains_key(&word) && self.dies_at(word) {
                self.drop_word(code, word);
            }
        }
    }

    /// A statement-position value is discarded: its words die now when
    /// nothing else keeps them.
    pub(crate) fn discard(&mut self, code: &mut Vec<Op>, words: &[u8]) {
        self.read(code, words);
    }

    /// A `var` re-assignment overwrites `words`: the replaced references
    /// die before the store threads (the store site the comment pins).
    /// A loop-carried word's dec is a rollover, not a claim death: the
    /// body re-executes, so the word keeps its claim for the back-edge
    /// join — each iteration's dec consumes the previous content's count
    /// and the final content dies past the loop. A capture slot's entry
    /// is a standing dec the same way: the slot owns one count on
    /// whatever content resides, so the overwrite decs the displaced
    /// content's counts but the entry stays for the incoming one (the
    /// copy paths never re-register a slot entry).
    pub(crate) fn store_over(&mut self, code: &mut Vec<Op>, words: &[u8]) {
        for &word in words {
            if let Some(owned) = self.owned.get(&word).cloned() {
                Self::emit_drop(code, word, owned);
                if !self.loop_carried(word) && !self.is_capture_slot(word) {
                    self.owned.remove(&word);
                }
            }
        }
    }

    /// One captured binding's displaced claim dies at its re-store: a
    /// capture slot over a claimed word is an ordinary owned count slot,
    /// so the overwrite is an owning dec. The displaced value's hook
    /// fires over the words the store replaces (the frame copy still
    /// holds them), the refs decs release the frame copy's counts, and
    /// the closure object's fact — whose window reads the block live at
    /// the object's death — covers the incoming content from now. No
    /// band clears: the slot anchors no claim of this frame. The slot's
    /// standing entry stays (see `store_over`).
    pub(crate) fn capture_store_death(&mut self, code: &mut Vec<Op>, anchor: u8, hook: Hook) {
        Self::emit_drop(code, anchor, Owned {
            hook: Some(hook),
            band: None,
            band_live: false,
            count: false,
            pinned: false,
            depth: self.loop_depth,
        });
    }

    /// One Ref word staged for a local callee (the Mov is
    /// emitted): the callee's borrow parameter owns the handed word and
    /// drops it at its own exit, so a dying source forwards its count and
    /// a live source dups. A word an enclosing native window still reads
    /// cannot forward — the callee decs its parameter inside the CALL,
    /// before the enclosing window's CALL reads the word — so the
    /// handing dups instead and the frame keeps its count for that
    /// window's flush.
    pub(crate) fn staged_local(&mut self, code: &mut Vec<Op>, src: u8) {
        // a borrow parameter never carries the claim: a word anchoring
        // this frame's claim keeps its entry (its hook fires at the
        // owner's death) and the callee's counted parameter gets its own
        // count — forwarding the entry here lost the hook
        if self.has_claim(src) {
            self.emit_inc(code, src);
            return;
        }
        if self.owned.contains_key(&src) {
            if self.dies_at(src) && self.enclosing_window_reads(src) {
                self.emit_inc(code, src);
            } else if self.dies_at(src) {
                self.transit(src);
                self.owned.remove(&src);
                self.forwarded.insert(src);
            } else {
                self.emit_inc(code, src);
            }
        } else if self.forwarded.contains(&src) || self.claim_base_of(src).is_some() {
            // the count already left at this use, or the word belongs to
            // a span claim (a deinit value's borrow): the extra handed
            // word needs its own (the callee drops each parameter once,
            // the claim keeps its count for the hook)
            self.emit_inc(code, src);
        }
    }

    /// Whether an open window below the innermost one reads `word`: its
    /// CALL runs after the current emission's, so the word must outlive
    /// this call.
    fn enclosing_window_reads(&self, word: u8) -> bool {
        self.windows
            .get(..self.windows.len().saturating_sub(1))
            .is_some_and(|below| below.iter().any(|w| w.readers.contains(&word)))
    }

    /// One staged word of a consuming (`move`-mode) argument: the
    /// callee's own parameter binding owns the value's death, so
    /// the count and any claim the word anchors ride the staging
    /// together — the callee's bind-time claim fires the hook exactly
    /// once at its own death site, so this frame never fires it (a
    /// borrowed tail transfer fires its claim because the callee never
    /// will; the consuming form is the silent inverse). The claim's
    /// establishment clears here — the value lives in the callee now,
    /// whose own registration sets the band it reads — so a door on
    /// this frame stays silent. A word already forwarded at this use
    /// (`f(s, s)`) hands the second count its own inc.
    pub(crate) fn staged_move(&mut self, code: &mut Vec<Op>, src: u8) {
        if self.owned.contains_key(&src) || self.claim_base_of(src).is_some() {
            self.transit(src);
            if let Some(band) = self.owned.get(&src).and_then(|owned| owned.band) {
                Self::emit_band(code, band, false);
            }
            self.owned.remove(&src);
            self.forwarded.insert(src);
        } else if self.forwarded.contains(&src) {
            self.emit_inc(code, src);
        }
    }

    /// One Ref word staged for a local callee the frame tail-transfers
    /// to: the transfer ends the frame, so no post-transfer position
    /// exists for a dup or a drop — the count rides the callee (its own
    /// exit drops the handed word) and a claim the word anchors fires
    /// here, at the value's frame-exit death, with its fields alive,
    /// the span's non-escaping `Ref` words dec-ing behind the hook.
    pub(crate) fn staged_tail_local(&mut self, code: &mut Vec<Op>, src: u8) {
        if self.owned.contains_key(&src) {
            self.transit(src);
            self.fire_claim(code, src, &[src]);
            self.owned.remove(&src);
            self.forwarded.insert(src);
        } else if self.forwarded.contains(&src) {
            self.emit_inc(code, src);
        }
    }

    /// One Ref word staged for a native call: a transient borrow window —
    /// no dup, ever; a dying source drops right after the call returns
    /// (retaining natives acquire their own counts inside the call, so
    /// the drop never steals a stored copy's count). `tail` marks the
    /// root frame's tail transfer (CALLT-to-native pops the frame inside
    /// the instruction, so the dec has no legal position and a pre-call
    /// dec would free the object the still-running native reads): the
    /// staged source is abandoned there, and the count dies with the
    /// program — sound only because that transfer ends the program. Every
    /// other frame passes `false` even in tail position (the walk lowers
    /// the call in place and returns), keeping the borrow window
    /// flushable.
    pub(crate) fn staged_native(&mut self, src: u8, tail: bool) {
        self.stage_native(src, tail, true);
    }

    /// One Ref word staged for a native call the window's flush will not
    /// dec: the CALL still reads the word (the readers pin holds for
    /// enclosing windows), but the staging never defers a death into the
    /// window — the equality chain's per-word compares stage this way,
    /// because the chain's fail-fast exit skips a later compare's flush
    /// site, so the caller releases every dying operand where the chain's
    /// exits merge instead.
    pub(crate) fn staged_native_keep(&mut self, src: u8) {
        self.stage_native(src, false, false);
    }

    /// One deinit-carrying value's claim span staged for the seam that
    /// moves it out of the frame with a minted hook fact (the channel
    /// send, the owning container's construction and store, the list
    /// store), `base` the claim's anchor body word: the claim spends AT
    /// the staging — the establishment band clears and the owned entry
    /// leaves (this frame's doors never fire the hook; the hook fact
    /// rides the minted stamp into the container) — while the span's
    /// counts keep the staging's own flush discipline: a bare `RcDec` per
    /// `Ref` word deferred to the window's flush, after the CALL has
    /// handed the span over. The value dies here either way: handed over,
    /// the container's own fire doors own the hook from now; refused at
    /// the door, the spent band never fires.
    pub(crate) fn staged_claim_spend(&mut self, code: &mut Vec<Op>, base: u8, hook: &Hook) {
        let Some(owned) = self.owned.remove(&base) else {
            return;
        };
        if let Some(band) = owned.band {
            Self::emit_band(code, band, false);
        }
        self.transit(base);
        self.forwarded.insert(base);
        if let Some(window) = self.windows.last_mut() {
            for &offset in hook.refs.iter() {
                let word = base + offset;
                if window.seen.insert(word) {
                    window.bare_decs.push(word);
                }
            }
        }
    }

    /// The shared staging front: pins the word in the innermost window's
    /// reader set; `own` marks whether the window's flush owns a dying
    /// source's dec.
    fn stage_native(&mut self, src: u8, tail: bool, own: bool) {
        if !self.owned.contains_key(&src) {
            return;
        }
        // a staged word can be retained by the native; an arena temporary
        // has no count and no object for a retention to acquire, so the
        // staging keeps the counted spelling (a borrow word carries no
        // count and every native retains from the store, so KSTR keeps
        // its classification here)
        self.strcat_slots.remove(&src);
        if tail {
            self.owned.remove(&src);
            return;
        }
        // the window's CALL reads the staged word, so its own death pins
        // inside it
        if let Some(window) = self.windows.last_mut() {
            window.readers.insert(src);
        }
        if own && self.dies_at(src) {
            self.defer_death(src);
        }
    }

    /// Opens one native call's borrow window: the walk pushes it before
    /// evaluating the call's operands (a later operand's own use can fire
    /// an earlier word's last-use dec there, and the window pins every
    /// word the CALL still reads) and pops it at the call's flush.
    pub(crate) fn native_open(&mut self) {
        self.windows.push(Window::default());
    }

    /// Registers words the innermost open window's CALL will read: each
    /// staged Ref argument and, eagerly, the body words the call's
    /// already-evaluated operands resolved to. Any word source serves, so a
    /// call site hands its addresses over without staging a list.
    pub(crate) fn native_reads(&mut self, words: impl IntoIterator<Item = u8>) {
        if let Some(window) = self.windows.last_mut() {
            window.readers.extend(words);
        }
    }

    /// The outermost open window whose CALL reads `word`: an inner
    /// window flushes before an outer CALL reads, so a word several
    /// nested calls read must die at the outermost reader's flush.
    fn pinning_window(&self, word: u8) -> Option<usize> {
        self.windows.iter().position(|w| w.readers.contains(&word))
    }

    /// Defers one death into its pinning window's flush list; false when
    /// no open window reads the word, so the caller drops it now.
    fn defer_death(&mut self, word: u8) -> bool {
        let Some(index) = self.pinning_window(word) else {
            return false;
        };
        let window = &mut self.windows[index];
        if window.seen.insert(word) {
            window.deferred.push(word);
        }
        true
    }

    /// The native call returned: pop its borrow window and flush the
    /// deaths the window deferred — the CALL has consumed the staged
    /// words, so their counts die now, in first-deferral order.
    pub(crate) fn native_done(&mut self, code: &mut Vec<Op>) {
        debug_assert!(
            !self.windows.is_empty(),
            "every native flush pairs with its window's open"
        );
        let Some(window) = self.windows.pop() else {
            return;
        };
        for word in window.deferred {
            if self.owned.contains_key(&word) {
                self.drop_word(code, word);
            }
        }
        for word in window.bare_decs {
            code.push(Op::RcDec {
                src: super::func::Slot::body(word),
            });
        }
    }

    /// The frame's tail transfer flushed its borrow window: the staged
    /// words ride the CALLT with their counts (a local callee owns its
    /// borrow parameters; the root frame's native tail ends the program,
    /// where the heap dies whole), so deferred deaths abandon instead of
    /// dec'ing — no legal position exists after the transfer.
    pub(crate) fn native_tail_transfer(&mut self) {
        debug_assert!(
            !self.windows.is_empty(),
            "every native flush pairs with its window's open"
        );
        let Some(window) = self.windows.pop() else {
            return;
        };
        for word in window.deferred {
            self.owned.remove(&word);
        }
        // the bare decs abandon with the transfer: the root's native tail
        // ends the program, where the heap dies whole
    }

    /// The central drop: a deinit claim stages the value's whole
    /// word span and calls the synthesized deinit function first — while
    /// the value's fields are still alive — then the RCDEC consumes the
    /// count when the word carries one (a unique death pools the block
    /// for reuse inside the `ds-vm/src/object.rs` store — the
    /// dec-to-alloc pairing needs no uop). A death firing while an open
    /// native window's CALL still reads the word defers instead: the dec
    /// moves to that window's flush, after the CALL, and the word stays
    /// owned so the count dies exactly once, at the flush.
    pub(crate) fn drop_word(&mut self, code: &mut Vec<Op>, word: u8) {
        if self.defer_death(word) {
            return;
        }
        let owned = self.owned.remove(&word).unwrap_or(Owned {
            hook: None,
            band: None,
            band_live: false,
            count: true,
            pinned: false,
            depth: 0,
        });
        Self::emit_drop(code, word, owned);
    }

    /// Emits one drop without touching the ownership map — the exit path
    /// emits from a snapshot so sibling paths keep their counts. A claim
    /// stages its span, calls the hook, clears its establishment band
    /// (the clear op the VM's claim directory decodes the band word
    /// from, so it must sit immediately after the call), then decs every
    /// `Ref` word of the claim's span (the hook's refs); an unclaimed
    /// count decs alone. A union claim's hook first tests the value's tag
    /// word: the staging, the call and the band clear land past the
    /// marker when the value carries another member, whose payload words
    /// dec bare.
    pub(super) fn emit_drop(code: &mut Vec<Op>, word: u8, owned: Owned) {
        if let Some(hook) = owned.hook {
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
            if let Some(band) = owned.band {
                Self::emit_band(code, band, false);
            }
            if !hook.guards.is_empty() {
                code.push(Op::LocalLabel);
            }
            for &offset in hook.refs.iter() {
                code.push(Op::RcDec {
                    src: super::func::Slot::body(word + offset),
                });
            }
            return;
        }
        if owned.count {
            code.push(Op::RcDec {
                src: super::func::Slot::body(word),
            });
        }
    }

    /// One union claim's tag guard on its base word `word`: finalize
    /// resolves the pseudo-op into a tag test plus the jump that lands on
    /// the next `LocalLabel` marker. The guarded region follows the
    /// marker's predecessor (the staging, or a registration's band
    /// clear), and `jump` names the tag-test side that skips it.
    pub(super) fn emit_guard(code: &mut Vec<Op>, word: u8, guard: u8, jump: GuardJump) {
        code.push(Op::TagGuard {
            src: super::func::Slot::body(word),
            tag: guard,
            jump,
        });
    }

    /// Writes one establishment band word: `set` lands the SET tag of a
    /// fresh claim, else the CLEAR tag that spends it. A plain TagNew —
    /// the band tags sit below every user-mintable id, so no pool
    /// constant and no user word can collide with either side.
    pub(super) fn emit_band(code: &mut Vec<Op>, band: u8, set: bool) {
        code.push(Op::TagNew {
            dst: super::func::Slot::body(band),
            tag: if set { CLAIM_BAND_SET } else { CLAIM_BAND_CLEAR },
        });
    }

    /// One dup inc on `word`: the count moves into the copy's life, so
    /// the word leaves the borrow classification.
    fn emit_inc(&mut self, code: &mut Vec<Op>, word: u8) {
        self.transit(word);
        code.push(Op::RcInc {
            src: super::func::Slot::body(word),
        });
    }

    /// One branch arm's epilogue: every word the join does not keep dies
    /// inside its arm, deinit hook first like every drop.
    pub(crate) fn emit_drops(code: &mut Vec<Op>, dying: &[(u8, Owned)]) {
        for (word, owned) in dying {
            Self::emit_drop(code, *word, owned.clone());
        }
    }

    /// Drops one expression's consumed operand words when no binder
    /// names them: an anonymous production whose consumption sat inside
    /// a nested loop (the depth and carried guards suppressed its
    /// in-loop dec) dies here instead — once per evaluation of the
    /// enclosing expression, so a per-iteration production inside an
    /// outer loop balances. A named word keeps its carried claim and
    /// dies at its own scope end.
    pub(crate) fn drop_unnamed(&mut self, code: &mut Vec<Op>, words: &[u8]) {
        for &word in words {
            if self.owned.contains_key(&word)
                && self.binders.get(&word).is_none_or(FxHashSet::is_empty)
            {
                self.drop_word(code, word);
            }
        }
    }
}
