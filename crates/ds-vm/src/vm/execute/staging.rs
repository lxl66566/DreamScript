//! The call arms' staging validation: the span contracts and the
//! pre-invocation width checks the CALL/CALLT/CALLG/CALLTG sites and the
//! invocation seams share, named once so the arms stay read-only over
//! the staged span.

use super::*;

/// The generic dispatch's staged-span contract shared by the CALLG and
/// CALLTG paths: the two span forms take at least their named words plus
/// one span word (`cons`'s head span riding the front, a fold's
/// accumulator span between the leading and trailing named words), a
/// fixed entry stages exactly its named count, and the evidence words
/// need the overlay past the whole staged span either way. Answers the
/// needed width.
pub(in crate::vm) fn generic_staged_check(
    g: &crate::native::GenericFunction,
    nargs: u8,
) -> Result<usize, Trap> {
    let given = usize::from(nargs);
    let arity_ok = match g.staging {
        Staging::Fixed => given == g.params.len(),
        Staging::Leading => given >= g.params.len(),
        Staging::Interior => given > g.params.len(),
    };
    if !arity_ok {
        return Err(Trap::ArityMismatch {
            expected: g.params.len(),
            given,
        });
    }
    Ok(given + usize::from(g.evidence))
}

/// The generic dispatch's kind check over the named words: a `Raw`
/// parameter is the wildcard (the staged value words carry the call
/// site's concrete kinds), and a `Ref` word against a `Fn` parameter is
/// the callable-defaulted slot — the combinators' staged lambda
/// may be a closure object. The span forms' dynamic words are the call
/// site's own fact and stay unchecked: a `Leading` entry checks its
/// trailing named words, an `Interior` one its leading named words plus
/// the final named word at the staged span's end. The mismatch's index
/// names the offending word's position among the named words.
pub(in crate::vm) fn generic_kind_check(
    g: &crate::native::GenericFunction,
    args: &[Value],
) -> Result<(), Trap> {
    let check = |index: usize, value: &Value, want: SlotType| -> Result<(), Trap> {
        let staged = value.slot_type();
        if staged != want
            && want != SlotType::Raw
            && !(staged == SlotType::Ref && want == SlotType::Fn)
        {
            return Err(Trap::CallLayout(SlideError::TypeMismatch {
                index,
                staged,
                expected: want,
            }));
        }
        Ok(())
    };
    match g.staging {
        Staging::Fixed => args
            .iter()
            .zip(g.params)
            .enumerate()
            .try_for_each(|(index, (&value, &want))| check(index, &value, want)),
        Staging::Leading => {
            let named = g.params.len();
            args[args.len() - named..]
                .iter()
                .zip(g.params)
                .enumerate()
                .try_for_each(|(index, (&value, &want))| check(index, &value, want))
        },
        Staging::Interior => {
            let lead = g.params.len() - 1;
            (0..lead).try_for_each(|index| check(index, &args[index], g.params[index]))?;
            check(
                lead,
                args.last().expect("the arity check ran"),
                g.params[lead],
            )
        },
    }
}

/// The pre-invocation width check for a native call: the callee's result
/// must fit the overlay area that receives it. For a CALL that is the
/// caller's staging area; for a CALLT the span lands on the ORIGINAL
/// caller's overlay words (the tail frame's slots alias them), so the
/// frame below supplies the area. Checked before the native runs — a
/// world-effect side effect must not happen only for the call to trap
/// on the result width. The checked width is the static `result_words`
/// floor; a span channel answer's extra words bounds-check at the
/// overlay write.
pub(in crate::vm) fn check_native_overlay(area: usize, nf: &NativeFunction) -> Result<(), Trap> {
    if usize::from(nf.result_words) > area {
        return Err(Trap::RetSpanTooWide {
            span: u16::from(nf.result_words),
            caller_area: u16::try_from(area).expect("argument areas fit u16"),
        });
    }
    Ok(())
}

/// The pre-invocation checks for a native CALL, in trap order: the staged
/// arguments must fit the overlay area (the same StagingTooSmall a uop
/// callee's layout yields), then the result width must fit it too.
pub(in crate::vm) fn check_native_call_site(
    caller: &FrameLayout,
    nf: &NativeFunction,
) -> Result<(), Trap> {
    let area = caller.arg_area_len();
    if nf.params.len() > area {
        return Err(Trap::CallLayout(SlideError::StagingTooSmall {
            available: area,
            needed: nf.params.len(),
        }));
    }
    check_native_overlay(area, nf)
}

/// The overlay words a bound extern's return takes: one (a scalar word,
/// the reference word a `string`/`bytes` answer boxes into, the absent
/// word a unit return rides), or the wide envelope's two field words.
pub(in crate::vm) fn bound_answer_words(ret: BoundRet) -> usize {
    match ret {
        BoundRet::Wide => 2,
        _ => 1,
    }
}

/// The pre-invocation width check for a bound extern's CALL: the staged
/// words and the answer's overlay words must fit the caller's staging
/// area — the same discipline [`check_native_call_site`] applies,
/// checked before the foreign call runs so a world-effect side effect
/// never happens only for the trap.
pub(in crate::vm) fn check_bound_call_site(
    caller: &FrameLayout,
    staged: usize,
    answer: usize,
) -> Result<(), Trap> {
    let area = caller.arg_area_len();
    let needed = staged.max(answer).max(1);
    if needed > area {
        return Err(Trap::CallLayout(SlideError::StagingTooSmall {
            available: area,
            needed,
        }));
    }
    Ok(())
}

/// The pre-invocation width check for a bound extern's CALLT: the
/// answer's words land on the ORIGINAL caller's area (the tail frame's
/// slot 0 aliases it), so the frame below supplies the area — the same
/// rule [`check_native_overlay`] applies to a native's `result_words`.
pub(in crate::vm) fn check_bound_overlay(area: usize, ret: BoundRet) -> Result<(), Trap> {
    let span = bound_answer_words(ret);
    if area < span {
        return Err(Trap::RetSpanTooWide {
            span: u16::try_from(span).expect("answer widths fit u16"),
            caller_area: u16::try_from(area).expect("argument areas fit u16"),
        });
    }
    Ok(())
}
