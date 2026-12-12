//! Control-flow ownership: loops carry claims across the back edge,
//! branches fork the ownership map per arm and rejoin by intersection,
//! and frame exits transfer the returned words, drop the rest in slot
//! order, and stage the answer hand-off sites a cut frame drain reads.

use ds_diag::Span;
use rustc_hash::FxHashSet;

use super::{Fork, Hook, Owned, Placement, State};
use crate::{
    func::{GuardJump, Op},
    shape::CLAIM_BAND_SET,
};

impl Placement {
    /// The words dying at a loop-exit jump (break/continue): every
    /// binder of the scopes the jump leaves drops its words there when
    /// no alias in a kept scope survives. Computed against the current
    /// map without consuming it — the fall-through path still owns
    /// these words and drops them at its own scope pops, so each
    /// runtime path drops each count exactly once.
    pub(crate) fn loop_exit_drops(&self, doomed: &[Span]) -> Vec<(u8, Owned)> {
        let mut owned = self.owned.clone();
        let mut dying = Vec::new();
        for binder in doomed {
            for &word in self.binder_words.get(binder).into_iter().flatten() {
                let survives = self
                    .binders
                    .get(&word)
                    .is_some_and(|names| names.iter().any(|name| !doomed.contains(name)));
                if !survives && let Some(entry) = owned.remove(&word) {
                    dying.push((word, entry));
                }
            }
        }
        dying
    }

    // ---- loops and branches ----------------------------------------------------------

    /// Enters a loop body: uses at the deeper depth never kill productions
    /// born outside, and the words owned here become the loop's carried
    /// claims — their in-body deaths stay suppressed so a loop-carried
    /// slot keeps exactly one live claim across every iteration.
    pub(crate) fn loop_enter(&mut self) {
        for word in self.owned.keys().copied().collect::<Vec<_>>() {
            self.transit(word);
        }
        self.loop_claims.push(self.owned.keys().copied().collect());
        self.loop_depth += 1;
    }

    pub(crate) fn loop_exit(&mut self) {
        self.loop_claims.pop();
        // a word still owned here was born inside the loop (its birth
        // depth is the body depth) and lives across the back edge: its
        // arena bytes would be reclaimed by the back-edge restore while
        // the word still reads them, so it keeps the counted spelling (a
        // borrowed KSTR word carries no arena bytes and may cross freely)
        for (slot, owned) in &self.owned {
            if owned.depth == self.loop_depth {
                self.strcat_slots.remove(slot);
            }
        }
        self.loop_depth -= 1;
    }

    /// The fork snapshot for a branch arm: the ownership map plus the
    /// borrow classification, so each arm rejoins its own classifications
    /// at the join's intersection.
    pub(crate) fn save(&self) -> Fork {
        Fork {
            owned: self.owned.clone(),
            kstr: self.kstr_slots.clone(),
            strcat: self.strcat_slots.clone(),
            touched: self.touched.clone(),
        }
    }

    /// Installs a snapshot (an arm's walk mutates from there; the arm
    /// starts on a path that has not exited).
    pub(crate) fn restore(&mut self, fork: Fork) {
        self.owned = fork.owned;
        self.kstr_slots = fork.kstr;
        self.strcat_slots = fork.strcat;
        self.touched = fork.touched;
        self.diverged = false;
    }

    /// Reinstalls a snapshot so a sibling emission path drops
    /// from the fork's own map (the equality chain's per-member fail-fast
    /// exit releases the member's dying counts again, from the state the
    /// member's full path forked from) — the walk's divergence marker is
    /// not the fork's to clear.
    pub(crate) fn rewind(&mut self, fork: Fork) {
        self.owned = fork.owned;
        self.kstr_slots = fork.kstr;
        self.strcat_slots = fork.strcat;
        self.touched = fork.touched;
    }

    /// Whether the current path exited the frame since the last fork.
    pub(crate) fn diverged(&self) -> bool {
        self.diverged
    }

    /// Takes the current snapshot (arm end).
    pub(crate) fn take(&mut self) -> Fork {
        Fork {
            owned: std::mem::take(&mut self.owned),
            kstr: std::mem::take(&mut self.kstr_slots),
            strcat: std::mem::take(&mut self.strcat_slots),
            touched: std::mem::take(&mut self.touched),
        }
    }

    /// The balanced branch join: installs the intersection of the
    /// non-diverging arms (an arm that exited the frame never reaches
    /// the join, so it constrains nothing) and returns, per arm, the
    /// words it owns beyond that intersection. A count kept on one
    /// arm's path only dies inside that arm, so the caller splices each
    /// arm's epilogue decs in before its jump to the join point; a
    /// diverging arm owns nothing (its exit path dropped from its own
    /// state). The borrow classification rejoins by the arm rule
    /// ([`Self::keep_classification`]): a slot keeps its borrow spelling
    /// only when no arm touched it without classifying it, so an arm's
    /// counted copy on a slot another arm zero-filled as a constant
    /// keeps its dec.
    pub(crate) fn reconcile(&mut self, arms: &[(Fork, bool)]) -> Vec<Vec<(u8, Owned)>> {
        self.diverged = false;
        let live: Vec<&Fork> = arms
            .iter()
            .filter(|(_, diverged)| !diverged)
            .map(|(fork, _)| fork)
            .collect();
        let keep: State = match live.first() {
            Some(first) => Self::keep_all(first, live.iter().copied()),
            // every arm exited: no path reaches the join, nothing flows on
            None => State::new(),
        };
        self.kstr_slots = Self::keep_classification(arms.iter().map(|(fork, _)| fork), |f| &f.kstr);
        self.strcat_slots =
            Self::keep_classification(arms.iter().map(|(fork, _)| fork), |f| &f.strcat);
        let dying = arms
            .iter()
            .map(|(fork, diverged)| {
                if *diverged {
                    Vec::new()
                } else {
                    fork.owned
                        .iter()
                        .filter(|(word, _)| !keep.contains_key(word))
                        .map(|(word, owned)| (*word, owned.clone()))
                        .collect()
                }
            })
            .collect();
        self.owned = keep;
        for word in self.owned.keys().copied().collect::<Vec<_>>() {
            self.recompute_death(word);
        }
        dying
    }

    /// The keep-filter both branch joins share: a word stays owned
    /// exactly when every arm's state holds it — each runtime path then
    /// holds one count and drops it once — and the kept entry is cloned
    /// from the first arm's own map (the arms carry the same entry for a
    /// shared word, each path's own fork of it). Both joins hand the
    /// first arm in the arm list too, so the filter checks it against
    /// the full set exactly as each join did, walking the arms in the
    /// fork's order.
    fn keep_all<'a, I>(first: &'a Fork, arms: I) -> State
    where
        I: IntoIterator<Item = &'a Fork>,
    {
        let arms: Vec<&Fork> = arms.into_iter().collect();
        first
            .owned
            .iter()
            .filter(|(word, _)| arms.iter().all(|arm| arm.owned.contains_key(word)))
            .map(|(word, owned)| (*word, owned.clone()))
            .collect()
    }

    /// The classification sets' share of the arm rejoin: a slot stays
    /// classified when every arm either classified it or never produced
    /// or count-moved it on its own path. A slot one arm touched without
    /// classifying keeps the counted spelling — the conservative
    /// direction, one acquire/release pair on an interned constant,
    /// never a lost dec. An arm that exited the frame still constrains
    /// the rule: the rewrite deletes decs on every path, so its in-arm
    /// drops count the same way — and its own classified productions
    /// qualify a slot exactly like a live arm's.
    fn keep_classification<'a, I>(
        arms: I,
        set: impl Fn(&'a Fork) -> &'a FxHashSet<u8> + Copy,
    ) -> FxHashSet<u8>
    where
        I: IntoIterator<Item = &'a Fork>,
    {
        let arms: Vec<&Fork> = arms.into_iter().collect();
        let mut kept: FxHashSet<u8> = arms
            .iter()
            .flat_map(|arm| set(arm).iter().copied())
            .collect();
        for arm in &arms {
            for slot in &arm.touched {
                if !set(arm).contains(slot) {
                    kept.remove(slot);
                }
            }
        }
        kept
    }

    /// Rejoins branch arms: a word stays owned exactly when every arm kept
    /// it, so each runtime path holds one count and drops it once. The
    /// borrow classification rejoins by the arm rule
    /// ([`Self::keep_classification`]).
    pub(crate) fn join(&mut self, arms: &[Fork]) {
        let Some(first) = arms.first() else {
            return;
        };
        self.owned = Self::keep_all(first, arms.iter());
        self.kstr_slots = Self::keep_classification(arms.iter(), |fork| &fork.kstr);
        self.strcat_slots = Self::keep_classification(arms.iter(), |fork| &fork.strcat);
        for word in self.owned.keys().copied().collect::<Vec<_>>() {
            self.recompute_death(word);
        }
    }

    // ---- exits ------------------------------------------------------------------------

    /// Stages one answer hand-off after its claim's entry landed on the
    /// return shape: the moved entry at `dst` carries the hook and the
    /// source band, and the site stages from the source slot `src` —
    /// where the value still sits when a cut finds the frame.
    pub(crate) fn stage_handoff_entry(&mut self, src: u8, dst: u8) {
        if let Some(owned) = self.owned.get(&dst)
            && let (Some(hook), Some(band)) = (owned.hook.clone(), owned.band)
        {
            self.handoff_stage.push((src, hook, band));
        }
    }

    /// Spends one claim's establishment band at `word`: a claim the frame
    /// exits with (handed to the answer's receiver) re-arms a band at its
    /// return temp, and the completed exit would leave it SET in the dead
    /// slot memory a later frame's slots recycle — the reserved tags keep
    /// a stale word from spoofing a fresh claim, and the spend keeps the
    /// discipline honest at the source.
    pub(crate) fn spend_band(&mut self, code: &mut Vec<Op>, word: u8) {
        if let Some(owned) = self.owned.get_mut(&word)
            && owned.band_live
            && let Some(band) = owned.band
        {
            Self::emit_band(code, band, false);
            owned.band_live = false;
        }
    }

    /// Stages one answer hand-off straight from the source slot: the
    /// spend-and-rearm hand-off removes the source entry before the
    /// destination registers its own anchors, so the record captures the
    /// source entry's own hook and band — the site stages from the slot
    /// the value still occupies when a cut finds the frame, the spent
    /// band skips it on the completed path.
    pub(crate) fn stage_source_handoff(&mut self, src: u8) {
        if let Some(owned) = self.owned.get(&src)
            && let (Some(hook), Some(band)) = (owned.hook.clone(), owned.band)
        {
            self.handoff_stage.push((src, hook, band));
        }
    }

    /// Stages the hand-off of a claim that leaves in its own words (the
    /// contiguous return): the band spends here — the completed exit must
    /// skip the site — and the word itself is the source slot.
    pub(crate) fn stage_in_place_handoff(&mut self, code: &mut Vec<Op>, word: u8) {
        if let Some(owned) = self.owned.get(&word)
            && let (Some(hook), Some(band)) = (owned.hook.clone(), owned.band)
        {
            Self::emit_band(code, band, false);
            self.handoff_stage.push((word, hook, band));
        }
    }

    /// A frame exit (RET/RETSPAN/CALLT): the transferred words leave with
    /// their counts; every other owned word drops, ascending slot order,
    /// before the exit op. The frame ends on this path — the map clears,
    /// so walk positions after the exit (unreachable code, or sibling arms
    /// that forked their own state) never re-drop the same counts.
    pub(crate) fn exit(&mut self, code: &mut Vec<Op>, transferred: &[u8]) {
        for word in transferred {
            self.transit(*word);
        }
        let dying: Vec<(u8, Owned)> = self
            .owned
            .iter()
            .filter(|(word, _)| !transferred.contains(word))
            .map(|(word, owned)| (*word, owned.clone()))
            .collect();
        for (word, owned) in dying {
            Self::emit_drop(code, word, owned);
        }
        // the answer hand-offs keep their directory sites: a cut frame's
        // drain reads the armed band and fires each claim once from the
        // slot the value still occupies, while the completed exit arrives
        // with every band spent and skips each shape
        for (src, hook, band) in std::mem::take(&mut self.handoff_stage) {
            Self::emit_handoff_site(code, src, &hook, band);
        }
        self.owned.clear();
        self.diverged = true;
    }

    /// Emits one answer hand-off's directory site: the drop shape (the
    /// staging run, the hook call, the establishment band's clear)
    /// guarded on the band reading SET. The completed exit reaches it
    /// with the band the hand-off spent, so the shape skips; a cut frame
    /// never runs the exit, and its drain reads the armed band, stages
    /// from the source slot, and fires the hook exactly once.
    fn emit_handoff_site(code: &mut Vec<Op>, src: u8, hook: &Hook, band: u8) {
        Self::emit_guard(code, band, CLAIM_BAND_SET, GuardJump::NotEqual);
        for index in 0..hook.width {
            code.push(Op::Mov {
                dst: super::func::Slot::overlay(index),
                src: super::func::Slot::body(src + hook.span + index),
            });
        }
        code.push(Op::Call {
            callee: hook.pool,
            nargs: hook.width,
        });
        Self::emit_band(code, band, false);
        code.push(Op::LocalLabel);
    }
}
