//! # The list natives (indices 20-23)
//!
//! A list is one RC'd heap object — len, capacity, and the element value
//! words inline in a single object-table entry (the header's
//! `{type_id, rc}` words are the precise-RC slot over the same table;
//! see [`crate::object::Objects`]). Elements are plain value words, so
//! the one kind serves every element type, and a multi-word element (a
//! struct) is stored as its whole inline word span at a per-list element
//! stride taken from `list[t]`'s compile-time shape: the first append
//! fixes the stride, every later append repeats it, and the readers
//! (`list_len`, the checked `list_get` span) slice by it — so a
//! wider checked read answers through [`NativeResult::Span`], the span
//! channel, one payload word per element word with a count per `Ref`
//! word. Construction (`list_new`, `list_concat`, and the producers
//! `split`/`fs_list`) and reads (`list_len`, `list_get`) are pure
//! natives. The mutations are `list_push` (index 27, the construction
//! append list literals lower to), `list_set`, `list_insert`,
//! `list_remove`, and `list_clear`, all through the checker's exclusive
//! `mut` windows: each reads the receiver object's count and answers the
//! receiver's post-mutation word under one count — the receiver's own
//! object at a unique count, a fresh copy at a shared one, so a
//! mutation through one name stays invisible at the other — and the
//! member's call site re-stores the word through the receiver's window.
//! `list_push`'s staged span is variadic (the list word plus the
//! element's every word), the one native whose argument count varies by
//! call site; growth is the backing buffer's amortized doubling
//! (`list_concat` reserves the joined length up front).

use ds_rt::Reference;

use super::{
    sink::{i64_arg, ref_arg},
    *,
};
use crate::object::{ElementSpan, span_holds_ref};

// total: the Result is the calling convention every native shares, not
// this body's
#[allow(clippy::unnecessary_wraps)]
pub(super) fn list_new_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    _args: &[Value],
) -> Result<NativeResult, Trap> {
    Ok(NativeResult::Word(heaps.new_list(Vec::new())))
}

/// `list_contains(xs, x: element words) -> bool` — the list membership
/// read: the probe's whole element span against every element span, each
/// pair through the structural content walk the `==` chain's list
/// compare serves (the first match answering true). Both operands stay
/// borrowed (the native call convention's staging owns no count).
pub(super) fn list_contains_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let list = ref_arg(args, 0)?;
    let hit = heaps.list_contains(list, &args[1..])?;
    Ok(NativeResult::Word(Value::Bool(hit)))
}

pub(super) fn list_len_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let (elems, stride) = heaps.list_at(ref_arg(args, 0)?)?;
    // stride 0 iff empty, so the division is exact and the empty list
    // answers 0 whatever elements it would take
    let n = i64::try_from(elems.len() / stride.max(1)).expect("list length fits i64");
    Ok(NativeResult::Word(Value::I64(n)))
}

pub(super) fn list_get_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let (elems, stride) = heaps.list_at(ref_arg(args, 0)?)?;
    let index = i64_arg(args, 1)?;
    // Bounds follow the crate's checked-API convention (the span shape
    // `parse_int` answers): a generic
    // element type has no benign total answer, and a trap would deny the
    // caller the `t | none` extraction. A negative index fails the
    // usize conversion, so both out-of-range sides meet in `None`. The
    // hit is one element's whole inline span — `stride` words — handed
    // out under one count per `Ref` word (the one-word stride keeps the
    // allocation-free Tag shape).
    let hit = usize::try_from(index)
        .ok()
        .filter(|&at| at < elems.len() / stride.max(1))
        .map(|at| &elems[at * stride..(at + 1) * stride]);
    Ok(match hit {
        Some([only]) => {
            // the one-word stride reads through the `Tag` shape: no span
            // buffer, and the slice dies before the count goes on
            let word = *only;
            native_result_word(heaps, word)?
        },
        Some(words) => {
            // the slice dies with the list borrow before the retains run
            let words = words.to_vec();
            native_result_span(heaps, words)?
        },
        None => NativeResult::Tag {
            tag: PLATFORM_NONE,
            payload: Value::I64(index),
        },
    })
}

/// A checked read's one-word hit: the element word handed out under one
/// count when it is a `Ref` (the list keeps its own) — the
/// allocation-free `Tag` shape.
pub(super) fn native_result_word(heaps: &mut Heaps, word: Value) -> Result<NativeResult, Trap> {
    if let Value::Ref(id) = word {
        heaps.inc(id)?;
    }
    Ok(NativeResult::Tag {
        tag: PLATFORM_IO_OK,
        payload: word,
    })
}

/// A checked read's wider hit (two or more words): the element's whole
/// word span handed out with one count per `Ref` word for the reader (the
/// list keeps its own). The vec moves into the span payload, so the
/// span the caller sliced out of the store is the copy's only one.
pub(super) fn native_result_span(
    heaps: &mut Heaps,
    words: Vec<Value>,
) -> Result<NativeResult, Trap> {
    for value in &words {
        if let Value::Ref(word) = *value {
            heaps.inc(word)?;
        }
    }
    Ok(NativeResult::Span {
        tag: PLATFORM_IO_OK,
        payload: words,
    })
}

pub(super) fn list_concat_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let joined = heaps.concat_lists(ref_arg(args, 0)?, ref_arg(args, 1)?)?;
    Ok(NativeResult::Word(heaps.word(joined)))
}

// total: the Result is the calling convention every native shares, not
// this body's
#[allow(clippy::unnecessary_wraps)]
pub(super) fn list_push_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let list = ref_arg(args, 0)?;
    // the copy-before-write door: a shared-count receiver's append lands
    // on a fresh copy the member answers, the other holders keeping the
    // original; a unique one appends in place. The variadic tail is the
    // element's whole inline word span; the first push fixes the list's
    // stride, a disagreeing later push traps
    let (target, answer) = heaps.list_mutation_word(list)?;
    heaps.push_list(target, &args[1..])?;
    Ok(NativeResult::Word(answer))
}

/// `list_push_unique(xs, x: element words) -> list` — the construction
/// append's static door: the receiver is the newborn list the
/// constructing frame uniquely owns, so the append lands in place and
/// the answer is the receiver's own word with no count move (the call
/// site's own claim persisting). The count-one rule is the lowering's
/// proof; the debug check keeps a misrouted shared receiver from
/// silently corrupting its siblings.
// total: the Result is the calling convention every native shares, not
// this body's
#[allow(clippy::unnecessary_wraps)]
pub(super) fn list_push_unique_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let list = ref_arg(args, 0)?;
    #[cfg(debug_assertions)]
    debug_assert!(
        matches!(heaps.count_is_unique(list), Ok(true)),
        "the unique push's receiver carries a shared count",
    );
    heaps.push_list(list, &args[1..])?;
    Ok(NativeResult::Word(Value::Ref(list)))
}

pub(super) fn list_set_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    // the staged span is the list word, the index word, then the
    // element's whole inline word span (`list_push`'s variadic shape at
    // the element position); the variadic site gate demands at least the
    // three named words
    let (target, answer) = heaps.list_mutation_word(ref_arg(args, 0)?)?;
    heaps.set_list(target, i64_arg(args, 1)?, &args[2..])?;
    Ok(NativeResult::Word(answer))
}

pub(super) fn list_remove_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let (target, answer) = heaps.list_mutation_word(ref_arg(args, 0)?)?;
    heaps.remove_list(target, i64_arg(args, 1)?)?;
    Ok(NativeResult::Word(answer))
}

pub(super) fn list_insert_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    // `list_set`'s staging shape: the list word, the index word, then
    // the element's whole inline word span
    let (target, answer) = heaps.list_mutation_word(ref_arg(args, 0)?)?;
    heaps.insert_list(target, i64_arg(args, 1)?, &args[2..])?;
    Ok(NativeResult::Word(answer))
}

pub(super) fn list_clear_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let (target, answer) = heaps.list_mutation_word(ref_arg(args, 0)?)?;
    heaps.clear_list(target)?;
    Ok(NativeResult::Word(answer))
}

/// The copy natives' shared finisher: the fresh list's edge owns one
/// count per `Ref` word of `elems` (taken on the one walk the copy
/// already pays), the sources keep their own, and the vec moves
/// into the adopting list with no second pass. The fresh list carries
/// the source's stride (an empty copy keeps stride 0) and the source's
/// holds-a-`Ref` fact, so a span that cannot hold a count skips the walk.
pub(super) fn copy_into_fresh_list(
    heaps: &mut Heaps,
    elems: Vec<Value>,
    stride: usize,
    holds_ref: bool,
) -> Result<NativeResult, Trap> {
    if holds_ref {
        for value in &elems {
            if let Value::Ref(word) = *value {
                heaps.inc_edge(word)?;
            }
        }
    }
    Ok(NativeResult::Word(
        heaps.new_list_strided_holding(elems, stride, holds_ref),
    ))
}

pub(super) fn cons_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    // the staged span is the head element's whole word span riding the
    // front (`list_push`'s variadic shape at the other end) then the
    // list `Ref` last — at least one head word plus the list
    let (list_arg, head) = args.split_last().ok_or(Trap::ArityMismatch {
        expected: 2,
        given: args.len(),
    })?;
    if head.is_empty() {
        return Err(Trap::ArityMismatch {
            expected: 2,
            given: args.len(),
        });
    }
    let list = match *list_arg {
        Value::Ref(word) => word,
        other => {
            return Err(Trap::SlotTypeMismatch {
                slot: u8::try_from(args.len() - 1).expect("slot index fits u8"),
                expected: SlotType::Ref,
                actual: other.slot_type(),
            })
        },
    };
    // the head's staged span is the one part of the fresh element buffer
    // that is not the source's, so the join's fact is the source's OR the
    // head's (read before the source's span borrows the router). A
    // claimed source refuses: the fresh list would copy the claimed
    // elements beside the source's own row, one element's death firing
    // twice (the claimed container's copy rule)
    if heaps.list_claimed(list)? {
        return Err(Trap::ClaimCopy { obj: list.id() });
    }
    let holds_ref = heaps.list_holds_ref(list)? || span_holds_ref(head);
    // an empty rest list is stride-polymorphic, so the head's width fixes
    // the fresh stride; a non-empty one must repeat it exactly
    let (rest_len, stride) = {
        let (rest, stride) = heaps.list_at(list)?;
        (rest.len(), stride)
    };
    let stride = match stride {
        0 => head.len(),
        s if s == head.len() => s,
        s => {
            return Err(Trap::ElementStride {
                obj: list.id(),
                stride: s,
                given: head.len(),
            })
        },
    };
    // the fresh span comes from the store's pool, so the source's slice
    // borrows the router again only after the buffer is taken
    let mut elems = heaps.span_buffer(rest_len + head.len());
    let (rest, _) = heaps.list_at(list)?;
    elems.extend_from_slice(head);
    elems.extend_from_slice(rest);
    copy_into_fresh_list(heaps, elems, stride, holds_ref)
}

pub(super) fn tail_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    // an empty list skips nothing and answers the empty list. A claimed
    // source refuses (the copy rule)
    let source = ref_arg(args, 0)?;
    if heaps.list_claimed(source)? {
        return Err(Trap::ClaimCopy { obj: source.id() });
    }
    let holds_ref = heaps.list_holds_ref(source)?;
    let (skipped, stride) = {
        let (elems, stride) = heaps.list_at(source)?;
        (elems.len().saturating_sub(stride), stride)
    };
    let mut fresh = heaps.span_buffer(skipped);
    let (elems, _) = heaps.list_at(source)?;
    fresh.extend_from_slice(elems.get(stride..).unwrap_or(&[]));
    copy_into_fresh_list(heaps, fresh, stride, holds_ref)
}

pub(super) fn collect_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let source = ref_arg(args, 0)?;
    // a claimed source refuses (the copy rule)
    if heaps.list_claimed(source)? {
        return Err(Trap::ClaimCopy { obj: source.id() });
    }
    let holds_ref = heaps.list_holds_ref(source)?;
    let (width, stride) = {
        let (elems, stride) = heaps.list_at(source)?;
        (elems.len(), stride)
    };
    let mut fresh = heaps.span_buffer(width);
    let (elems, _) = heaps.list_at(source)?;
    fresh.extend_from_slice(elems);
    copy_into_fresh_list(heaps, fresh, stride, holds_ref)
}

/// `first`'s one body: the checked first element in
/// `list_get`'s span shape — the hit is the first element's whole
/// inline span, handed out under one count per `Ref` word, and an
/// empty list answers the `none` span member, never a trap. The miss
/// payload is the inert unit word: there is no rejected index to carry,
/// and callers read the payload only on the hit.
pub(super) fn first_element_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let (elems, stride) = heaps.list_at(ref_arg(args, 0)?)?;
    let hit = (!elems.is_empty()).then(|| &elems[..stride]);
    Ok(match hit {
        Some([only]) => {
            // the one-word element reads through the `Tag` shape: no span
            // buffer, and the slice dies before the count goes on
            let word = *only;
            native_result_word(heaps, word)?
        },
        Some(words) => {
            let words = words.to_vec();
            native_result_span(heaps, words)?
        },
        None => NativeResult::Tag {
            tag: PLATFORM_NONE,
            payload: Value::I64(0),
        },
    })
}

// The arena natives (the read-side aliasing container): ordinary pure
// natives over the object store — no scheduler step, so no dispatcher
// interception; the handle packing and the slot discipline live in the
// store (`crate::object`).

pub(super) fn arena_new_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    _args: &[Value],
) -> Result<NativeResult, Trap> {
    Ok(NativeResult::Word(heaps.alloc_arena()?))
}

pub(super) fn arena_insert_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let arena = ref_arg(args, 0)?;
    // the variadic tail is the element's whole word span (the staged
    // element slot's shape, `list_push`'s exact sibling)
    let handle = heaps.arena_insert(arena, &args[1..])?;
    Ok(NativeResult::Word(Value::I64(handle)))
}

pub(super) fn arena_remove_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let arena = ref_arg(args, 0)?;
    let handle = i64_arg(args, 1)?;
    heaps.arena_remove(arena, handle)?;
    // the inert unit word: no caller reads the overlay result
    Ok(NativeResult::Word(Value::I64(0)))
}

pub(super) fn arena_at_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let arena = ref_arg(args, 0)?;
    let handle = i64_arg(args, 1)?;
    // each `Ref` element word answers as one retained count (the arena
    // keeps its own), a scalar word verbatim; a dangling handle traps
    // here. A wider element answers the total-by-result-type span
    let words = heaps.arena_at(arena, handle)?;
    Ok(match words {
        ElementSpan::One(word) => NativeResult::Word(word),
        ElementSpan::Span(words) => NativeResult::Total { words },
    })
}

// total: the Result is the calling convention every native shares, not this
// body's
#[allow(clippy::unnecessary_wraps)]
pub(super) fn arena_ref_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let arena = ref_arg(args, 0)?;
    let handle = i64_arg(args, 1)?;
    // the reference's two plain slots: the same live-slot check `arena_at`
    // runs, remembering rather than copying the element
    let reference = heaps.arena_ref(arena, handle)?;
    Ok(NativeResult::Total {
        words: reference.words().map(Value::I64).to_vec(),
    })
}

pub(super) fn ref_deref_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    // the reference is two slots, no `Ref` word and no count of its own
    let reference = Reference::from_words([i64_arg(args, 0)?, i64_arg(args, 1)?]);
    // the borrowed staging: the element's whole span crosses with no count
    // moved, its arena's edge keeping it alive for the answer's reach
    Ok(match heaps.arena_deref(reference)? {
        ElementSpan::One(word) => NativeResult::Word(word),
        ElementSpan::Span(words) => NativeResult::Total { words },
    })
}
