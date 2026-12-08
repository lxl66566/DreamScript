//! The call ABI: the staged-word facts a call site reads, closure staging,
//! the native invocation seam, and the overlay and bound-call checks.

use super::{cell::take_hook_stamp, *};

/// One `Raw`-staged word a call site reads per call: the parameter
/// position (the mismatch trap's index), the staged slot's u8 address, and
/// the callee parameter's static type the word's runtime kind must match.
#[derive(Clone, Copy, Debug)]
pub(super) struct RawStagedWord {
    pub(super) index: u8,
    pub(super) slot: u8,
    pub(super) expected: SlotType,
}

/// A call site's layout-static facts, derived once per (caller, callee)
/// layout pair at cache fill and cached beside the callee: the validated
/// slide plan plus the `Raw`-staged words the site reads per call, or the
/// plan's layout-static refusal, which the call seam re-raises exactly
/// where the per-call derivation raised it (never answered as a hit-side
/// trap: the refusal rides the entry under the same key discipline, so a
/// refill after any install re-derives it).
#[derive(Clone, Debug)]
pub(super) enum SiteFacts {
    /// The plan validated; `raw` is `None` when the caller's area stages
    /// no `Raw` word (then no word is read at all). `frame_size` is the
    /// callee's, so the frame push reads no version table on a hit.
    Ready {
        plan: SlidePlan,
        raw: Option<Arc<[RawStagedWord]>>,
        frame_size: u32,
    },
    /// The layout pair refuses the slide.
    Refused(SlideError),
}

impl SiteFacts {
    /// Derives the facts from a caller/callee layout pair — a pure
    /// function of the pair, [`ds_abi::slide_plan`] the authority.
    // caller/callee is this contract's domain vocabulary, not a naming slip.
    #[allow(clippy::similar_names)]
    pub(super) fn derive(caller: &FrameLayout, callee: &FrameLayout) -> Self {
        match ds_abi::slide_plan(caller, callee) {
            Ok(plan) => Self::Ready {
                plan,
                raw: raw_staged_words(caller, callee),
                frame_size: callee.frame_size(),
            },
            Err(error) => Self::Refused(error),
        }
    }

    /// The refusal, when the pair refused the slide.
    pub(super) fn refused(&self) -> SlideError {
        match self {
            Self::Refused(error) => *error,
            Self::Ready { .. } => unreachable!("a ready site carries no refusal"),
        }
    }
}

/// The `Raw`-staged words of a proven plan the call site must read per
/// call: exactly the staged-`Raw` positions whose callee parameter is not
/// itself `Raw` (a `Raw` parameter is the wildcard — the word can never
/// fail, so the site never reads it). `None` when there is nothing to
/// read.
// caller/callee is this contract's domain vocabulary, not a naming slip.
#[allow(clippy::similar_names)]
pub(super) fn raw_staged_words(
    caller: &FrameLayout,
    callee: &FrameLayout,
) -> Option<Arc<[RawStagedWord]>> {
    if !caller.arg_area_has_raw() {
        return None;
    }
    let start = caller.arg_area().start;
    let words: Vec<RawStagedWord> = caller.arg_types()[..callee.params_len()]
        .iter()
        .zip(callee.params())
        .enumerate()
        .filter(|&(_, (&staged, &expected))| staged == SlotType::Raw && expected != SlotType::Raw)
        .map(|(index, (_, &expected))| RawStagedWord {
            index: u8::try_from(index).expect("parameter index fits u8"),
            slot: u8::try_from(start + index).expect("slot index fits u8"),
            expected,
        })
        .collect();
    (!words.is_empty()).then(|| words.into())
}

/// Reads a closure word's header and stages its capture block through the
/// shared buffer, routing to the word's own heap. The disjoint-field
/// parameters keep the staged slice's borrow on the staging buffer alone,
/// so the caller may push frames and route count mutations while it lives.
pub(super) fn stage_closure<'s>(
    objects: &mut Objects,
    pool: &mut [Fiber],
    owner: FiberId,
    staging: &'s mut CaptureStaging,
    word: RefId,
) -> Result<(FuncRef, &'s [Value]), Trap> {
    let store = if word.fiber() == owner {
        objects
    } else {
        pool.get_mut(word.fiber().index())
            .map(|fiber| &mut fiber.objects)
            .ok_or_else(|| Trap::UnknownObject { obj: word.id() })?
    };
    let (header, block) = store.closure_at(word.id())?;
    Ok((header, staging.stage(block)))
}

/// Runs a native in the caller's frame: reads the staged overlay words
/// as arguments (type-checked against the native's parameter list, the
/// same discipline a uop callee's layout gets) and invokes the body.
/// Under `diag` the staged `Ref` words enter their owning stores' borrow
/// rows for the body's window and leave them at the flush, so a body
/// that frees a word its staging borrows dies loudly at the dec-death
/// funnel instead of dangling. The
/// CALL site then places the result on the caller's overlay words
/// ([`overlay_native`]); the CALLT site returns it from the tail
/// position. No frame is pushed and no metadata word moves. A free
/// function over the disjoint state the dispatcher hands it (stack, heap,
/// sink), so the registry borrow the callee came from stays alive.
pub(super) fn invoke_native(
    nf: &NativeFunction,
    staged: usize,
    stack: &mut Segment,
    heaps: &mut Heaps,
    out: &mut OutputSink,
    caller: &FrameLayout,
    fp: usize,
) -> Result<NativeResult, Trap> {
    let body_len = caller.body_len();
    if nf.params.len() > caller.arg_area_len() || staged < nf.params.len() {
        return Err(Trap::CallLayout(SlideError::StagingTooSmall {
            available: caller.arg_area_len(),
            needed: nf.params.len(),
        }));
    }
    let start = caller.arg_area().start;
    // the argument list stages inline — every native table entry sits well
    // under the inline width — with the heap buffer the oversized fallback;
    // a variadic native reads the whole staged span (its `params` cover the
    // named prefix), every other native exactly its parameter count
    let words = if nf.variadic { staged } else { nf.params.len() };
    let mut staged_words = StagedWords::new();
    let args = staged_words.stage(words, |i| {
        let slot = u8::try_from(start + i).expect("slot index fits u8");
        read_value_staged(stack, fp, slot, caller.slots(), body_len)
    })?;
    for (index, (&value, &want)) in args.iter().zip(nf.params).enumerate() {
        // a `Raw` parameter is the wildcard: the native's argument kind
        // varies by call site (list_push's element), so the body receives
        // whatever word staged. A `Ref` word against a `Fn` parameter is
        // the callable-defaulted slot: the arriving word may be a
        // capturing lambda's closure object, and the body resolves the
        // callee by the word's runtime kind — the same exemption
        // `slide_plan` and `generic_kind_check` admit.
        let kind = value.slot_type();
        if kind != want && want != SlotType::Raw && !(kind == SlotType::Ref && want == SlotType::Fn)
        {
            return Err(Trap::CallLayout(SlideError::TypeMismatch {
                index,
                staged: kind,
                expected: want,
            }));
        }
    }
    #[cfg(not(feature = "diag"))]
    {
        (nf.func)(heaps, out, args)
    }
    #[cfg(feature = "diag")]
    {
        heaps.diag_stage_borrows(args);
        let driven = (nf.func)(heaps, out, args);
        heaps.diag_flush_borrows(args);
        driven
    }
}

impl Vm {
    /// Queues the hook fact a refused call site staged: the site mints the
    /// claim spend and the trailing stamp between its argument moves and
    /// its `CALL`, so a refusal the call site answers itself leaves the
    /// payload with no frame drop site and the fact fires nowhere.
    /// `prefix` is the row's staged leading words, the payload span the
    /// staged span behind them with the trailing stamp stripped. The fire
    /// is count-free — the staged words stay the caller frame's own — so
    /// the trap's drain releases them. A staged span the strip cannot
    /// decode answers no fire: the refusal trap stands.
    pub(super) fn queue_refused_call_fact(
        &mut self,
        caller: &FrameLayout,
        fp: usize,
        nargs: u8,
        version: VersionIdx,
        prefix: usize,
    ) {
        if usize::from(nargs) <= prefix {
            return;
        }
        let Ok(mut words) = (prefix..usize::from(nargs))
            .map(|index| control_word(&self.stack, fp, caller, index))
            .collect::<Result<Vec<_>, Trap>>()
        else {
            return;
        };
        let module = self
            .registry
            .module_id(self.registry.pinned(version).name())
            .unwrap_or(u32::MAX);
        let Ok(hook) = take_hook_stamp(&self.registry, &mut words, version, module) else {
            return;
        };
        self.queue_refused_fire(hook.as_ref(), &words);
    }
}

/// Places a native's result on the caller's outgoing-argument overlay:
/// one word on argument slot 0, a fallible native's two-word
/// tag+payload span on argument slots 0 and 1, or a span
/// channel's discriminant plus multi-word payload on slots
/// `0 ..= payload.len()`. Like a RET's write, this bypasses slot typing:
/// the overlay words belong to the call ABI, and reading them as typed
/// slots is the lowering's discipline (mixed shapes declare the slots
/// `Raw`). The fixed widths are pre-checked at the call site; a span
/// channel answer's width is runtime data, so its write bounds-checks
/// against the overlay area here (the lowering sizes the area, RETSPAN's
/// discipline — a violation names hand-assembled code).
pub(super) fn overlay_native(
    result: NativeResult,
    stack: &mut Segment,
    caller: &FrameLayout,
    fp: usize,
) -> Result<(), Trap> {
    let body_len = caller.body_len();
    let start = caller.arg_area().start;
    match result {
        NativeResult::Word(value) => {
            stack[word_of(fp, start, body_len)] = Word::Slot(value);
        },
        // a park request never overlays: the site parked, the wake
        // delivering the completed answer there instead
        NativeResult::Park(_) => unreachable!("a world park never overlays"),
        NativeResult::Tag { tag, payload } => {
            debug_assert!(caller.arg_area_len() >= 2, "width pre-checked");
            stack[word_of(fp, start, body_len)] = Word::Slot(Value::Tag(tag));
            stack[word_of(fp, start + 1, body_len)] = Word::Slot(payload);
        },
        NativeResult::Span { tag, payload } => {
            let span = 1 + payload.len();
            if span > caller.arg_area_len() {
                return Err(Trap::RetSpanTooWide {
                    span: u16::try_from(span).expect("span widths fit u16"),
                    caller_area: u16::try_from(caller.arg_area_len())
                        .expect("argument areas fit u16"),
                });
            }
            stack[word_of(fp, start, body_len)] = Word::Slot(Value::Tag(tag));
            for (index, value) in payload.into_iter().enumerate() {
                let slot = start + 1 + index;
                stack[word_of(fp, slot, body_len)] = Word::Slot(value);
            }
        },
        // the tag-less total rides the same bounds-checked write with no
        // discriminant: the words are the answer, slots `0 .. n`
        NativeResult::Total { words } => {
            if words.len() > caller.arg_area_len() {
                return Err(Trap::RetSpanTooWide {
                    span: u16::try_from(words.len()).expect("span widths fit u16"),
                    caller_area: u16::try_from(caller.arg_area_len())
                        .expect("argument areas fit u16"),
                });
            }
            for (index, value) in words.into_iter().enumerate() {
                let slot = start + index;
                stack[word_of(fp, slot, body_len)] = Word::Slot(value);
            }
        },
        // a park request never reaches an overlay: the CALLG path parks
        // (or refuses and releases) before it, and the CALLTG site
        // refuses the fork before its spawn phase runs
        NativeResult::Fork { .. } => {
            unreachable!("the dispatcher parks or refuses a fork request first")
        },
    }
    Ok(())
}

/// Reads the i64 the caller staged on overlay word `index` for a control
/// native — the same staged-type discipline `invoke_native` applies to
/// ordinary natives.
pub(super) fn control_i64(
    stack: &Segment,
    fp: usize,
    caller: &FrameLayout,
    index: usize,
) -> Result<i64, Trap> {
    let body_len = caller.body_len();
    let slot = u8::try_from(caller.arg_area().start + index).expect("slot index fits u8");
    match read_value_staged(stack, fp, slot, caller.slots(), body_len)? {
        Value::I64(v) => Ok(v),
        v => Err(Trap::CallLayout(SlideError::TypeMismatch {
            index,
            staged: v.slot_type(),
            expected: SlotType::I64,
        })),
    }
}

/// Reads one staged word of any kind on overlay word `index` for a
/// control native (the callable and cancel seams carry words whose kinds
/// the call site proves, not the table).
pub(super) fn control_word(
    stack: &Segment,
    fp: usize,
    caller: &FrameLayout,
    index: usize,
) -> Result<Value, Trap> {
    let body_len = caller.body_len();
    let slot = u8::try_from(caller.arg_area().start + index).expect("slot index fits u8");
    read_value_staged(stack, fp, slot, caller.slots(), body_len)
}

/// The control paths' infallible one-word overlay: a `Word` write has no
/// width check to fail (only the span channel's dynamic width can), so
/// the switch and delivery sites keep the unchecked shape.
pub(super) fn overlay_word(value: Value, stack: &mut Segment, caller: &FrameLayout, fp: usize) {
    let body_len = caller.body_len();
    let start = caller.arg_area().start;
    stack[word_of(fp, start, body_len)] = Word::Slot(value);
}

/// The boundary seam's infallible tag-plus-flat-span overlay: the area
/// is checked against `1 + payload.len()` by the caller
/// ([`overlay_boundary`]), so like [`overlay_word`] the write cannot
/// fail.
pub(super) fn overlay_tag(
    tag: u8,
    payload: &[Value],
    stack: &mut Segment,
    caller: &FrameLayout,
    fp: usize,
) {
    debug_assert!(
        caller.arg_area_len() >= 2,
        "the static floor is pre-checked"
    );
    let body_len = caller.body_len();
    let start = caller.arg_area().start;
    stack[word_of(fp, start, body_len)] = Word::Slot(Value::Tag(tag));
    for (index, value) in payload.iter().enumerate() {
        let slot = start + 1 + index;
        debug_assert!(
            slot < caller.arg_area().start + caller.arg_area_len(),
            "width pre-checked"
        );
        stack[word_of(fp, slot, body_len)] = Word::Slot(*value);
    }
}

/// Runs one bound extern's C-ABI call in the caller's frame: the
/// staged words read exactly like a native's, each marshaling per its
/// own kind — a scalar word singly, a string or bytes word as its
/// call-scoped (pointer, length) pair over the borrowed content, a heap
/// word routed to its owning store, and an arena handle read from the
/// running fiber's arena — beside each parameter's crossing shape the
/// pool constant spells, a wide aggregate's field pair following the
/// target ABI's rule (the SysV register pair, or the x86_64 Windows
/// caller's copy behind one pointer word) (the lowering proved the
/// written signature inside the marshaling slice ahead of the run) — and the foreign
/// answer boxes by the pool constant's return word: a scalar its own
/// kind, a unit return the canonical unit word, an opaque handle its
/// one key word (the value's one field slot), and a `string`/`bytes`
/// answer a fresh object on the running fiber's store under the calling
/// frame's claim (the pair's bytes were copied out of the callee's buffer
/// at the copy-out, which runs after the foreign frame returned, so the
/// callee's allocation never crosses into the heap and the answer is
/// nobody else's), and the wide envelope's two field words riding the
/// call's whole result span. An export whose recorded loader resolution
/// is missing refuses here, before any staged word is read, and so does
/// an export whose recorded kind is data (an ELF `STT_OBJECT` or
/// `STT_TLS` global — a data address no call can serve). A blocking
/// call pins the calling fiber for its whole duration — no preemption
/// point exists inside the C call — and a foreign abort kills the process
/// (panic=abort, the VM never unwinding through a foreign frame).
#[allow(clippy::too_many_arguments)]
#[allow(clippy::cast_possible_wrap)]
pub(super) fn invoke_bound(
    heaps: &mut Heaps<'_>,
    artifact: &str,
    module: &crate::bound::BoundModule,
    index: u32,
    ret: BoundRet,
    params: &[BoundParam],
    staged: usize,
    stack: &mut Segment,
    caller: &FrameLayout,
    fp: usize,
) -> Result<NativeResult, Trap> {
    let body_len = caller.body_len();
    check_bound_call_site(caller, staged, usize::from(ret.answer_words()))?;
    let symbol = match module.resolution(index) {
        Some(crate::bound::BoundSymbol::Resolved(symbol)) => symbol,
        Some(crate::bound::BoundSymbol::Missing) => {
            return Err(Trap::MissingBoundSymbol {
                artifact: artifact.to_owned(),
                symbol: module.name(index).to_owned(),
            });
        },
        None => {
            return Err(Trap::BoundMarshaling {
                symbol: module.name(index).to_owned(),
                reason: "an export index past the artifact's enumeration",
            });
        },
    };
    // the object format's recorded kind: a data export resolves to a data
    // address, and calling it would transmute the address into a function
    // pointer — refused before any staged word is read, naming the export
    // and its recorded kind. `STT_NOTYPE` (a linker alias, a hand-written
    // assembly symbol) and the kind-less formats stay admitted: the
    // declaration is their claim.
    if let Some(kind @ (ds_ffi::ExportKind::Object | ds_ffi::ExportKind::Tls)) = module.kind(index)
    {
        return Err(Trap::BoundDataSymbol {
            symbol: module.name(index).to_owned(),
            kind: kind.recorded(),
        });
    }
    let start = caller.arg_area().start;
    let mut staged_words = StagedWords::new();
    let args = staged_words.stage(staged, |i| {
        let slot = u8::try_from(start + i).expect("slot index fits u8");
        read_value_staged(stack, fp, slot, caller.slots(), body_len)
    })?;
    let outside = |word: &'static str| Trap::BoundMarshaling {
        symbol: module.name(index).to_owned(),
        reason: word,
    };
    // the marshaled arguments stage inline like the staged words, with the
    // heap buffer the oversized fallback; the marshaling list keeps its own
    // buffer because each entry is written in place from the marshaling
    // match, where a staged span is read through a word source
    let mut inline = [ds_ffi::Arg::Int(0); INLINE_WORDS];
    let mut heap = Vec::new();
    let marshaled: &mut [ds_ffi::Arg<'_>] = if args.len() <= INLINE_WORDS {
        &mut inline[..args.len()]
    } else {
        heap.resize(args.len(), ds_ffi::Arg::Int(0));
        &mut heap
    };
    // the staged words marshal against the pool constant's parameter
    // crossings: a plain parameter's own word (or pair) marshals by its
    // kind, a wide aggregate's field pair follows the target ABI's rule —
    // the SysV register pair staging each field word, the x86_64 Windows
    // one the caller's copy behind a single pointer word. A constant
    // spelling no crossings (the empty payload, a module the older
    // vocabulary or a hand builder wrote) marshals every staged word by
    // its own kind alone.
    let by_ref = ds_abi::wide_aggregate_by_ref();
    let wide_count = params
        .iter()
        .filter(|crossing| **crossing == BoundParam::WideAggregate)
        .count();
    // the copies reserve their exact span before any pointer is staged,
    // so no later push ever reallocates across a handed pointer
    let mut wide_copies: Vec<[i64; 2]> = Vec::new();
    if by_ref {
        wide_copies
            .try_reserve_exact(wide_count)
            .map_err(|_| outside("the wide aggregate copies exceed the call's own memory"))?;
    }
    let marshal_word = |value: &Value| -> Result<(ds_ffi::Param, ds_ffi::Arg<'_>), Trap> {
        match value {
            Value::I64(word) => Ok((ds_ffi::Param::Int, ds_ffi::Arg::Int(*word))),
            Value::Bool(flag) => Ok((ds_ffi::Param::Bool, ds_ffi::Arg::Bool(*flag))),
            Value::F64(number) => Ok((ds_ffi::Param::Float, ds_ffi::Arg::Float(*number))),
            // a string or bytes word marshals as its call-scoped
            // (pointer, length) pair: a heap word's own payload decides
            // the encoding (the store holds exactly one of the two
            // kinds), an arena handle is a concat temporary over the
            // running fiber's arena
            Value::Ref(id) => {
                if let Ok(text) = heaps.str_ref(*id) {
                    Ok((ds_ffi::Param::Str, ds_ffi::Arg::Str(text)))
                } else if let Ok(data) = heaps.bytes_ref(*id) {
                    Ok((ds_ffi::Param::Bytes, ds_ffi::Arg::Bytes(data)))
                } else {
                    Err(outside(
                        "a staged word outside the int, bool, float, string, and bytes slice",
                    ))
                }
            },
            Value::Arena(handle) => {
                // the arena word marshals by its bytes alone: sound while
                // string concat is the only arena-word minter. A bytes
                // arena producer must land with this arm gated on the
                // declared parameter's encoding, or every legal `bytes`
                // argument dies in the UTF-8 check below.
                let (chunk, offset, len) = handle.unpack();
                let bytes = heaps.pool[heaps.owner.index()]
                    .arena
                    .bytes_at(ds_rt::Mark::at(chunk, offset), len)
                    .map_err(|_| outside("a staged arena word outside the running fiber"))?;
                // SAFETY: the claim ledger is the aliasing discipline for
                // arena words: the running frame granted these bytes and no
                // restore reclaims them before the instruction reading them
                // completes.
                let bytes = unsafe { &*bytes };
                let text = core::str::from_utf8(bytes)
                    .map_err(|_| outside("a staged arena word outside UTF-8 text"))?;
                Ok((ds_ffi::Param::Str, ds_ffi::Arg::Str(text)))
            },
            _ => Err(outside(
                "a staged word outside the int, bool, float, string, and bytes slice",
            )),
        }
    };
    let mut sig_params = Vec::with_capacity(args.len());
    let mut filled = 0usize;
    let mut at = 0usize;
    if params.is_empty() {
        for value in args {
            let (param, arg) = marshal_word(value)?;
            sig_params.push(param);
            marshaled[filled] = arg;
            filled += 1;
        }
    } else {
        for crossing in params {
            match crossing {
                BoundParam::Words => {
                    let (param, arg) = marshal_word(&args[at])?;
                    sig_params.push(param);
                    marshaled[filled] = arg;
                    filled += 1;
                    at += 1;
                },
                BoundParam::WideAggregate => {
                    let fields = args.get(at..at + 2).ok_or_else(|| {
                        outside("a wide aggregate crossing past the staged words")
                    })?;
                    if by_ref {
                        let Value::I64(low) = fields[0] else {
                            return Err(outside(
                                "a wide aggregate's staged word is not its GP field word",
                            ));
                        };
                        let Value::I64(high) = fields[1] else {
                            return Err(outside(
                                "a wide aggregate's staged word is not its GP field word",
                            ));
                        };
                        // the caller's copy the ABI requires: the field
                        // words laid out in declaration order, the pointer
                        // the one GP word the callee reads its fields
                        // through
                        wide_copies.push([low, high]);
                        sig_params.push(ds_ffi::Param::Int);
                        marshaled[filled] = ds_ffi::Arg::Int(
                            wide_copies.last().expect("just pushed").as_ptr() as usize as i64,
                        );
                        filled += 1;
                    } else {
                        for value in fields {
                            let (param, arg) = marshal_word(value)?;
                            sig_params.push(param);
                            marshaled[filled] = arg;
                            filled += 1;
                        }
                    }
                    at += 2;
                },
            }
        }
        if at != args.len() {
            return Err(outside(
                "the parameter crossings disagree with the staged word count",
            ));
        }
    }
    let sig = ds_ffi::Sig {
        params: sig_params,
        ret: crate::bound::marshal_ret(ret),
    };
    let answer =
        symbol
            .call(&sig, &marshaled[..filled])
            .map_err(|error| Trap::BoundMarshaling {
                symbol: module.name(index).to_owned(),
                reason: match error {
                    ds_ffi::MarshalError::Kind { .. } => {
                        "a staged word disagrees with its parameter's marshaling encoding"
                    },
                    ds_ffi::MarshalError::Count { .. } => {
                        "the staged argument count disagrees with the callee's signature"
                    },
                    ds_ffi::MarshalError::Prep => {
                        "the libffi call interface refused to prepare the marshaled signature"
                    },
                    ds_ffi::MarshalError::Pair { .. } => {
                        "the answer's (pointer, length) pair names no readable buffer"
                    },
                    ds_ffi::MarshalError::Text => "the string answer's bytes are not UTF-8",
                },
            })?;
    // the marshaled borrows end with the call: the pair answer's fresh
    // object is the only thing left to allocate; the wide envelope's
    // field words land on the call's whole result span instead
    match (answer, ret) {
        (ds_ffi::Answer::Wide(words), BoundRet::Wide) => Ok(NativeResult::Total {
            words: words.map(Value::I64).into(),
        }),
        (answer, ret) => Ok(NativeResult::Word(crate::bound::answer_value(
            heaps, answer, ret,
        ))),
    }
}
