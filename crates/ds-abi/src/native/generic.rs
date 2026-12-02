//! The CALLG-dispatched row table: the one body a call's instantiation selects.

use super::*;

/// The generic rows: the one body per call name a CALLG site dispatches.
pub const GENERIC_NATIVES: &[GenericNative] = &[
    GenericNative {
        name: "coll_len",
        module: NativeModule::Builtin,
        index: BUILTIN_LEN,
        evidence: 1,
        params: &[SlotType::Ref],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::I64),
        instances: &[
            BuiltinInstance::Str,
            BuiltinInstance::Bytes,
            BuiltinInstance::List,
            BuiltinInstance::Map,
            BuiltinInstance::Arena,
        ],
    },
    GenericNative {
        name: "list_len",
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_LEN,
        evidence: 1,
        params: &[SlotType::Ref],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::I64),
        instances: &[BuiltinInstance::List],
    },
    GenericNative {
        name: "list_get",
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_GET,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::I64],
        staging: Staging::Fixed,
        shape: NativeShape::Checked,
        instances: &[BuiltinInstance::List],
    },
    GenericNative {
        name: "list_concat",
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_CONCAT,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::Ref],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::List],
    },
    GenericNative {
        name: "map_len",
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_LEN,
        evidence: 2,
        params: &[SlotType::Ref],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::I64),
        instances: &[BuiltinInstance::Map],
    },
    GenericNative {
        name: "map_get",
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_GET,
        evidence: 2,
        params: &[SlotType::Ref, SlotType::Raw],
        staging: Staging::Fixed,
        shape: NativeShape::Checked,
        instances: &[BuiltinInstance::Map],
    },
    // the ordered key face: the entry-order key list, one word per
    // key — the constraint list is [k, v] like map_len's, two
    // evidence words recording the receiver's map instance
    GenericNative {
        name: "map_keys",
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_KEYS,
        evidence: 2,
        params: &[SlotType::Ref],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::Map],
    },
    // the receiver is the element: the evidence word names the
    // element's instance (the constraint list's `t`), and the gate
    // is the full vocabulary — the one body prepends any element's
    // whole word span (the solved instance covers the wider head),
    // and an element type no instance names refuses before staging
    GenericNative {
        name: "list_cons",
        module: NativeModule::Builtin,
        index: BUILTIN_CONS,
        evidence: 1,
        params: &[SlotType::Ref],
        staging: Staging::Leading,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[
            BuiltinInstance::Str,
            BuiltinInstance::List,
            BuiltinInstance::Map,
            BuiltinInstance::Int,
            BuiltinInstance::Float,
            BuiltinInstance::Record,
        ],
    },
    GenericNative {
        name: "list_tail",
        module: NativeModule::Builtin,
        index: BUILTIN_TAIL,
        evidence: 1,
        params: &[SlotType::Ref],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::List],
    },
    GenericNative {
        name: "list_collect",
        module: NativeModule::Builtin,
        index: BUILTIN_COLLECT,
        evidence: 1,
        params: &[SlotType::Ref],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::List],
    },
    GenericNative {
        name: "list_first",
        module: NativeModule::Builtin,
        index: BUILTIN_FIRST,
        evidence: 1,
        params: &[SlotType::Ref],
        staging: Staging::Fixed,
        shape: NativeShape::Checked,
        instances: &[BuiltinInstance::List],
    },
    // The two same-shaped operand spans lead the trailing comparator.
    // Only the ambient ord-routed call sites stage this hidden argument.
    GenericNative {
        name: "max",
        module: NativeModule::Builtin,
        index: BUILTIN_MAX,
        evidence: 0,
        params: &[SlotType::Fn],
        staging: Staging::Leading,
        shape: NativeShape::TotalByResultType,
        instances: &[],
    },
    GenericNative {
        name: "min",
        module: NativeModule::Builtin,
        index: BUILTIN_MIN,
        evidence: 0,
        params: &[SlotType::Fn],
        staging: Staging::Leading,
        shape: NativeShape::TotalByResultType,
        instances: &[],
    },
    // abs joins the int and float widths on one spelling: the solved
    // argument type names the numeric instance the evidence word
    // stages, and the result word keys off it
    GenericNative {
        name: "num_abs",
        module: NativeModule::Builtin,
        index: BUILTIN_ABS,
        evidence: 1,
        params: &[SlotType::Raw],
        staging: Staging::Fixed,
        shape: NativeShape::TotalByInstance,
        instances: &[BuiltinInstance::Int, BuiltinInstance::Float],
    },
    // the constraint list is [t, r] — two evidence words recording
    // the receiver's list instance, the map_len precedent — and the
    // lambda parameter stages its word into the callable-defaulted
    // `Fn` slot: the scalar FuncRef or a closure object's `Ref`
    // word (a borrow-window staging, the hosted call resolving either)
    GenericNative {
        name: "list_map",
        module: NativeModule::Builtin,
        index: BUILTIN_MAP,
        evidence: 2,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::List],
    },
    GenericNative {
        name: "list_filter",
        module: NativeModule::Builtin,
        index: BUILTIN_FILTER,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::List],
    },
    // the counting twins: `filter`'s predicate walk answering the
    // accepted element (row) count — one `int` word, no result list
    // built, the filter-then-len spelling's total without the answer
    // list's allocation. The map row stages its key word leading the
    // value span, the constraint list [k, v] like the map reads'.
    GenericNative {
        name: "list_count",
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_COUNT,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::I64),
        instances: &[BuiltinInstance::List],
    },
    GenericNative {
        name: "map_count",
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_COUNT,
        evidence: 2,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::I64),
        instances: &[BuiltinInstance::Map],
    },
    // the result is the folded value's whole word span: its words
    // are the call's own result type's, a per-call-site fact (the
    // receiver's list instance says nothing about the element), and
    // the init's whole span stages between the list and the
    // callable — the interior span, the callable word riding at the
    // staged span's end
    GenericNative {
        name: "list_reduce",
        module: NativeModule::Builtin,
        index: BUILTIN_REDUCE,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Interior,
        shape: NativeShape::TotalByResultType,
        instances: &[BuiltinInstance::List],
    },
    // the pooled fork-join engine seam (the combinator's
    // user-facing spelling is retired from the ds-source package
    // until the fork-join admission round); the
    // constraint list is [t, r] like `map`'s — two evidence words
    // recording the receiver's list instance — and the callable is
    // the callable-defaulted `Fn` word like the hosted
    // combinators': the fork spawns the callable's own function per
    // element (a closure's body, the capture block staged per
    // spawn), its answer the whole span the spawned child's
    // completion carries, the width the callable's checker-proved
    // signature
    GenericNative {
        name: "fork_map",
        module: NativeModule::Builtin,
        index: BUILTIN_PAR_MAP,
        evidence: 2,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::List],
    },
    // the result is the two-list tuple — the tag-less multi-word
    // total: two `Ref` words with no discriminant, their kinds the
    // call's own result type's; the predicate stages like filter's
    // (the callable-defaulted `Fn` word, one evidence word naming
    // the receiver's list instance)
    GenericNative {
        name: "list_partition",
        module: NativeModule::Builtin,
        index: BUILTIN_PARTITION,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Fixed,
        shape: NativeShape::TaglessTotal,
        instances: &[BuiltinInstance::List],
    },
    // the pooled fold's fork-join engine seam;
    // reduce's interior staging over the fork: the
    // init's whole word span stages between the leading list `Ref`
    // and the trailing callable word, the fold chains one spawned
    // child per element answering the next accumulator whole (the
    // callable the callable-defaulted `Fn` word, its checker-proved
    // answer width the fold's own)
    GenericNative {
        name: "fork_reduce",
        module: NativeModule::Builtin,
        index: BUILTIN_PAR_REDUCE,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Interior,
        shape: NativeShape::TotalByResultType,
        instances: &[BuiltinInstance::List],
    },
    // the ord-routed list sort's engine seam: the source spelling
    // carries the list alone (the `ord` bound supplies the
    // comparator), so the free-generic dispatch never routes here —
    // the sort call site's recognition reads this entry for the
    // CALLG addressing and stages the solved instance's compare
    // callable into the `Fn` word beside the list `Ref`, the
    // receiver's list-instance evidence word trailing them like
    // filter's
    GenericNative {
        name: "list_sort",
        module: NativeModule::Builtin,
        index: BUILTIN_SORT,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::List],
    },
    GenericNative {
        name: "list_sort_by",
        module: NativeModule::Builtin,
        index: BUILTIN_SORT_BY,
        evidence: 1,
        params: &[SlotType::Ref, SlotType::Fn],
        staging: Staging::Fixed,
        shape: NativeShape::Total(SlotType::Ref),
        instances: &[BuiltinInstance::List],
    },
];
