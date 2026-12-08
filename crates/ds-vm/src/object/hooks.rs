//! The channel element's deinit hook facts: the stamp, the guarded member band, and the fire a lost
//! wait queues.

use super::*;

/// A channel's payload: the bound, the FIFO buffer, and the fibers
/// parked on full and empty. The
/// waiter queues are scheduler state the channel itself owns — a send
/// with room wakes the head receiver, a receive with stock wakes the
/// head sender — so a wake needs no reactor interest and no deadline:
/// the waking fiber is the parked one's resumer, and the executor's
/// run queue carries the hand-off.
/// One buffered or queued element's deinit hook fact: the payload's
/// synthesized `$deinit` (the sending module's function-table index, the
/// module id resolving it, the version row pinning the body) plus the
/// span width the hook stages. The fact is code identity beside the
/// buffer's edge counts — it owns no count and no ledger row (edge
/// retention owns counts, never claims) — and it fires at whichever
/// door ends the element's wait in a loss: the cut-sender teardown, the
/// deadline wake, the channel's own death. A delivery discards it (the
/// receiver's adopted ledger row owns the hook from there).
#[derive(Clone, Debug)]
pub(crate) struct ChanHook {
    /// The version row the hook's body declares in: the fire drive's
    /// owner (the sweep judges the rows facts name, so a hot swap never
    /// reuses one a standing fact pins).
    pub(crate) version: VersionIdx,
    /// The declaring module's install id: the hook resolves through its
    /// own table (the minting frame's for a local hook, the packed dep
    /// encoding's declared module for a linked one).
    pub(crate) module: u32,
    /// The hook's function-table index in the declaring module.
    pub(crate) func: u32,
    /// The payload span's word count (the fire's staleness gate; a
    /// guarded or windowed fact stages the hook's arguments from its
    /// window alone).
    pub(crate) width: u8,
    /// The fact's guard band: one member per union nesting level the
    /// claim crosses, so the fire doors test every level's tag word and
    /// stage the hook's arguments from the innermost member's own words.
    /// `None` names a fact whose arguments are the whole payload span; a
    /// band with no member names a flat fact's window inside a wider span
    /// (a captured claim beside sibling captures) — no tag test, the
    /// window alone.
    pub(crate) guard: Option<HookGuard>,
}

/// A guarded fact's member band: one `(tag id, payload word)` pair per
/// union nesting level the claim crosses, outermost first, plus the hook's
/// argument window inside the payload span (its offset plus width — the
/// claim's own words, staged while the payload spans the whole
/// tag-plus-region chain). An empty band carries the window alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HookGuard {
    /// The deinit members' tag ids beside the payload word index holding
    /// each one's tag, outermost first.
    pub(crate) members: Vec<(u8, u8)>,
    /// The hook's argument window's offset inside the payload span.
    pub(crate) span: u8,
    /// The hook's argument window's width.
    pub(crate) width: u8,
}

impl HookGuard {
    /// The band's member count the window word declares: its spare byte
    /// holds the count minus one, so the single-member stamp stays the
    /// width it was minted at. The byte's top value names a band with no
    /// member — a flat fact's window, the claim's own words inside a wider
    /// payload span; no guard band mints it, one tag word per union nesting
    /// level capping the band under that count. `None` names a mis-packed
    /// staging.
    pub(crate) fn members_in(window: i64) -> Option<usize> {
        if !(0..=0xff_ffff).contains(&window) {
            return None;
        }
        let count = (window >> 16) & i64::from(u8::MAX);
        if count == i64::from(u8::MAX) {
            return Some(0);
        }
        Some(usize::try_from(count).ok()? + 1)
    }

    /// Decodes the stamp's band: one packed word per member (the tag
    /// with the payload word holding it, outermost first) then the
    /// window word (offset, width, and the member count's spare byte).
    /// An empty band is a flat fact's window. `None` names a mis-packed
    /// staging (a value outside the two bytes).
    pub(crate) fn decode(members: &[i64], window: i64) -> Option<Self> {
        let byte =
            |word: i64, shift: u32| -> Option<u8> { u8::try_from((word >> shift) & 0xff).ok() };
        let count = Self::members_in(window)?;
        if members.len() != count {
            return None;
        }
        let mut band = Vec::with_capacity(count);
        for member in members {
            if !(0..=0xffff).contains(member) {
                return None;
            }
            band.push((byte(*member, 0)?, byte(*member, 8)?));
        }
        Some(Self {
            members: band,
            span: byte(window, 0)?,
            width: byte(window, 8)?,
        })
    }
}

impl ChanHook {
    /// The hook's argument words inside `words`, or `None` when a guarded
    /// fact's member test misses: any level's tag word holds another arm
    /// (the error member), so no hook fires and the held edge counts
    /// release alone. A fact without a guard answers the whole span; an
    /// empty band answers its window.
    pub(crate) fn member_args<'a>(&self, words: &'a [Value]) -> Option<&'a [Value]> {
        let Some(guard) = &self.guard else {
            return Some(words);
        };
        for &(tag, word) in &guard.members {
            let armed =
                matches!(words.get(usize::from(word)), Some(Value::Tag(level)) if *level == tag);
            if !armed {
                return None;
            }
        }
        let span = usize::from(guard.span);
        let end = span + usize::from(guard.width);
        words
            .get(span..end)
            .filter(|args| args.len() == usize::from(guard.width))
    }
}

/// One element whose wait ended with no receiver: the span's words (an
/// edge count per `Ref` word held back from the cascade) plus the fact
/// to fire before those counts release. The store-level queue holds the
/// deaths a cascade observed (no drive lives inside the cascade); the
/// VM's doors drain it under a hosted drive.
#[derive(Debug)]
pub(crate) struct ChanFire {
    /// The fact to fire.
    pub(crate) hook: ChanHook,
    /// The element's whole word span, still live.
    pub(crate) words: Vec<Value>,
    /// The span's `Ref` words whose edge counts this fire owns: dec'd
    /// after the hook returns (the fire-before-release door order). A
    /// collector-staged fire filtered its span's garbage members out at
    /// staging (the whole set dies in the same pass), so a held word
    /// always names a survivor.
    pub(crate) held: Vec<Value>,
    /// Whether the fire was staged by a cycle-collector cascade: the staged
    /// words may name members the same pass freed, so the fire's held span is
    /// filtered to the survivors at staging and a fact whose span still names
    /// a freed member drops at the gate (its payload is gone; the gate releases
    /// the filtered held counts).
    pub(crate) collected: bool,
}

impl ChanFire {
    /// A fact a waiter-loss door queued without holding any count: a
    /// parked sender's span (its frame kept the counts) or a channel's
    /// queue entry at the cascade. `collected` marks a collector-staged
    /// fact.
    pub(crate) fn count_free(hook: ChanHook, words: Vec<Value>, collected: bool) -> Self {
        Self {
            hook,
            words,
            held: Vec::new(),
            collected,
        }
    }

    /// Whether a fire door drops this fact without firing it: a corrupted
    /// width, a stale queue entry — a span whose owner's drain already freed
    /// its words while the fire holds no count to release — or a
    /// collector-staged span still naming a member the same pass freed. The
    /// hook's drive acquires one count per `Ref` argument, and a freed member
    /// has none to give (`UnknownObject`), so a fact whose payload the pass
    /// freed fires nothing: the collector already released what the hook would
    /// have freed, and the fire's held span — filtered to the survivors at
    /// staging — releases at the gate instead. Both fire doors read this one
    /// gate, so neither can drift.
    pub(crate) fn gated_out(&self, span_live: impl FnOnce(&[Value]) -> bool) -> bool {
        if self.words.len() != usize::from(self.hook.width) {
            return true;
        }
        if self.collected {
            !span_live(&self.words)
        } else {
            self.held.is_empty() && !span_live(&self.words)
        }
    }
}

/// A fire's held span loses the words a collector pass frees in the same
/// breath: their counts die with the set, so the door must release only
/// what survives.
pub(crate) fn retain_surviving_held(held: &mut Vec<Value>, collected: Option<&CollectedSet>) {
    if let Some(skip) = collected {
        held.retain(|word| match word {
            Value::Ref(id) => !skip.holds(id.id()),
            _ => true,
        });
    }
}

/// The held span a staged fire owns: the span's `Ref` words, filtered from
/// a collector pass's garbage members.
pub(crate) fn held_ref_words(words: &[Value], collected: Option<&CollectedSet>) -> Vec<Value> {
    let mut held: Vec<Value> = words
        .iter()
        .filter(|word| matches!(word, Value::Ref(_)))
        .copied()
        .collect();
    retain_surviving_held(&mut held, collected);
    held
}

/// The cascade's one fire staging: the span's `Ref` words stay live (the
/// fire owns their edge counts, held back from the plain release), the
/// dispatch boundary's door fires the hook under a hosted drive and
/// releases them after it returns. A collector-driven walk marks the fire
/// so its door tests the staged span against the pass's frees (see
/// [`ChanFire::gated_out`]).
pub(crate) fn stage_fire(
    fires: &mut Vec<ChanFire>,
    hook: ChanHook,
    words: Vec<Value>,
    collected: Option<&CollectedSet>,
) {
    let held = held_ref_words(&words, collected);
    fires.push(ChanFire {
        hook,
        words,
        held,
        collected: collected.is_some(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fiber::FIBER_ROOT;

    fn hook(width: u8) -> ChanHook {
        ChanHook {
            version: VersionIdx(0),
            module: 0,
            func: 0,
            width,
            guard: None,
        }
    }

    /// The one fire gate both doors read: a stale queue entry (dead span
    /// words, no held count) fires nothing, a corrupted width fires nothing,
    /// and a collector-staged fact fires exactly when its span still names
    /// live words — the pass that staged it freed the rest, and the hook's
    /// drive would inc a freed id.
    #[test]
    fn a_collector_staged_fact_fires_only_over_a_live_span() {
        let words = vec![Value::I64(1)];
        let dead = |_: &[Value]| false;
        let live = |_: &[Value]| true;
        assert!(
            ChanFire::count_free(hook(1), words.clone(), true).gated_out(dead),
            "a collector-staged span naming a freed member fires nothing"
        );
        assert!(
            !ChanFire::count_free(hook(1), words.clone(), true).gated_out(live),
            "a collector-staged span of live words still fires"
        );
        assert!(
            ChanFire::count_free(hook(1), words.clone(), false).gated_out(dead),
            "a stale queue entry fires nothing"
        );
        assert!(!ChanFire::count_free(hook(1), words.clone(), false).gated_out(live));
        // a fire holding edge counts is a cascade's, and its span is live
        // where it staged it: the held count alone keeps it firing
        let mut held = ChanFire::count_free(hook(1), words.clone(), false);
        held.held = vec![Value::Ref(RefId::new(FIBER_ROOT, 0))];
        assert!(!held.gated_out(dead));
        // a fact whose staged width disagrees with its span never fires
        assert!(ChanFire::count_free(hook(2), words, false).gated_out(live));
    }
}
