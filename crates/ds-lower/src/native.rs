//! The natives the lowering routes, and the ambient spelling their call sites carry.
//!
//! The rows themselves live in the call ABI (`ds_abi::native`): the names, reserved indices,
//! parameter word kinds, staging disciplines, and result shapes the VM installs from. This module
//! re-exports them and adds the one thing a row cannot say, because it is a fact of the source
//! surface rather than of the call: the failure classes' ambient spelling — the member name each
//! class tag lands on, and the prefix an unhandled failure prints.

pub(crate) use ds_abi::native::{
    BUILTIN_MODULE as BUILTIN_MODULE_NAME, COMPTIME_MODULE as COMPTIME_MODULE_NAME,
    EVIDENCE_MODULE, FailureClasses, GENERIC_NATIVES, GenericNative, NURSERY_BOUNDARY_ERR, Native,
    NativeModule, NativeShape, PLATFORM_IO_OK, PLATFORM_UTF8_ERR as UTF8_ERR,
    STD_PLATFORM_NAME as DEFAULT_PLATFORM_NAME, lookup, lookup_generic,
};

/// Whether an inherent member of a builtin face routes to its native
/// seam (the bodiless ambient collection spellings the lowering serves
/// through the free natives those members moved onto, each addressed
/// through the ambient's own extern bind), answering the seam's native name.
/// The authoritative table lives in `func::calls::evidence`'s
/// `AMBIENT_MEMBER_SEAMS` (the lowering's own routing, with the window and
/// element-first staging marks beside each row); this mirror serves the
/// comptime fence's member door, which must admit exactly the members
/// that lowering would serve. Drift fails visibly in both directions —
/// the fence refusing a member the seam serves, or the belt refusing
/// one the fence admitted — so an edit here must land beside an edit
/// there, and the unit test beside the routing table pins the two
/// tables' agreement.
pub(crate) const MEMBER_SEAMS: &[(&str, &str, &str)] = &[
    ("list", "get", "list_get"),
    ("list", "contains", "list_contains"),
    ("list", "set", "list_set"),
    ("list", "push", "list_push"),
    ("list", "insert", "list_insert"),
    ("list", "remove", "list_remove"),
    ("list", "clear", "list_clear"),
    ("list", "concat", "list_concat"),
    ("map", "get", "map_get"),
    ("map", "set", "map_set"),
    ("map", "remove", "map_remove"),
    ("map", "contains", "map_contains"),
    ("map", "entries", "map_entries"),
    ("chan", "send", "chan_send"),
    ("chan", "recv", "chan_recv"),
    ("chan", "send_deadline", "chan_send_deadline"),
    ("chan", "recv_deadline", "chan_recv_deadline"),
    ("arena", "insert", "arena_insert"),
    ("arena", "remove", "arena_remove"),
    ("arena", "at", "arena_at"),
    ("arena", "ref", "arena_ref"),
    ("ref", "deref", "ref_deref"),
    ("box", "get", "box_get"),
    ("cell", "get", "box_get"),
    ("box", "unbox", "box_take"),
    ("box", "set", "box_set"),
    ("cell", "set", "box_set"),
    ("list", "map", "list_map"),
    ("list", "cons", "list_cons"),
    ("list", "tail", "list_tail"),
    ("list", "collect", "list_collect"),
    ("list", "first", "list_first"),
    ("list", "filter", "list_filter"),
    ("list", "count", "list_count"),
    ("map", "count", "map_count"),
    ("list", "partition", "list_partition"),
    ("list", "reduce", "list_reduce"),
    ("list", "sort_by", "list_sort_by"),
    ("list", "join", "list_join"),
    ("list", "len", "coll_len"),
    ("map", "len", "coll_len"),
    ("string", "len", "coll_len"),
    ("bytes", "len", "coll_len"),
    ("arena", "len", "coll_len"),
    ("string", "concat", "str_concat"),
    ("float", "sqrt", "float_sqrt"),
    ("float", "sin", "float_sin"),
    ("float", "cos", "float_cos"),
    ("float", "tan", "float_tan"),
    ("float", "atan2", "float_atan2"),
    ("float", "floor", "float_floor"),
    ("float", "ceil", "float_ceil"),
    ("float", "round", "float_round"),
    ("float", "trunc", "float_trunc"),
    ("float", "ln", "float_ln"),
    ("float", "exp", "float_exp"),
    ("float", "pow", "float_pow"),
    ("float", "str_fixed", "str_fixed"),
    ("float", "abs", "num_abs"),
    ("int", "abs", "num_abs"),
    ("float", "to_int", "float_to_int"),
    ("int", "to_float", "int_to_float"),
    ("string", "trim", "str_trim"),
    ("string", "parse_int", "str_parse_int"),
    ("string", "parse_float", "str_parse_float"),
    ("string", "split", "str_split"),
    ("string", "substring", "str_substring"),
    ("string", "to_upper", "str_to_upper"),
    ("string", "to_lower", "str_to_lower"),
    ("string", "char_at", "str_char_at"),
    ("string", "contains", "str_contains"),
    ("string", "index_of", "str_index_of"),
    ("string", "replace", "str_replace"),
    ("int", "hex", "int_hex"),
    ("string", "pad_left", "str_pad_left"),
    ("string", "pad_right", "str_pad_right"),
    ("string", "view", "str_view"),
    ("string_view", "len", "view_len"),
    ("string_view", "char_at", "view_char_at"),
    ("string_view", "slice", "view_slice"),
    ("string_view", "eq", "view_eq"),
    ("string_view", "text", "view_text"),
];

/// The comptime fence's member door: one [`MEMBER_SEAMS`](self::MEMBER_SEAMS)
/// row's native name, the door admitting exactly the members the
/// lowering's routing serves.
#[must_use]
pub fn member_seam(target: &str, member: &str) -> Option<&'static str> {
    MEMBER_SEAMS
        .iter()
        .find(|&&(t, m, _)| t == target && m == member)
        .map(|&(_, _, native)| native)
}

/// The ambient spelling of one failure family: the unhandled-failure line's prefix, and one
/// discriminant per class paired with the ambient member name it lands on.
pub(crate) struct FailureSpelling {
    /// The prefix the unhandled-failure line prints, e.g. `io error: `.
    pub err_prefix: &'static str,
    /// The classes the span answers, each with the member name a matching union carries.
    pub classes: &'static [(u8, &'static str)],
}

/// The io classes: the `io_err` alias's member set, `io_other` the floor.
const IO_CLASSES: &[(u8, &str)] = &[
    (ds_abi::native::PLATFORM_IO_NOT_FOUND, "not_found"),
    (
        ds_abi::native::PLATFORM_IO_PERMISSION_DENIED,
        "permission_denied",
    ),
    (ds_abi::native::PLATFORM_IO_ALREADY_EXISTS, "already_exists"),
    (ds_abi::native::PLATFORM_IO_TIMED_OUT, "timed_out"),
    (ds_abi::native::PLATFORM_IO_UNEXPECTED_EOF, "unexpected_eof"),
    (ds_abi::native::PLATFORM_IO_OTHER, "io_other"),
];
/// The net classes: the `net_err` alias's member set, `net_other` the floor.
const NET_CLASSES: &[(u8, &str)] = &[
    (ds_abi::native::PLATFORM_NET_TIMEOUT, "timeout"),
    (ds_abi::native::PLATFORM_NET_REFUSED, "refused"),
    (ds_abi::native::PLATFORM_NET_ADDR_IN_USE, "addr_in_use"),
    (ds_abi::native::PLATFORM_NET_RESET, "reset"),
    (ds_abi::native::PLATFORM_NET_OTHER, "net_other"),
];
/// The parse classes: `parse_err` alone, its member carrying the position payload.
const PARSE_CLASSES: &[(u8, &str)] = &[(ds_abi::native::PLATFORM_PARSE_ERR, "parse_err")];
/// The utf8 classes: the one bare tag.
const UTF8_CLASSES: &[(u8, &str)] = &[(ds_abi::native::PLATFORM_UTF8_ERR, "utf8_err")];
/// The deadline alone: the io taxonomy's `timed_out` member, which io-handling callers absorb by
/// set containment.
const TIMED_OUT_CLASSES: &[(u8, &str)] = &[(ds_abi::native::PLATFORM_IO_TIMED_OUT, "timed_out")];
/// The net classes beside the utf8 tag: the string recv's set, an
/// invalid-UTF-8 payload answering the taxonomy's own `utf8_err` tag,
/// never a net class.
const NET_UTF8_CLASSES: &[(u8, &str)] = &[
    (ds_abi::native::PLATFORM_NET_TIMEOUT, "timeout"),
    (ds_abi::native::PLATFORM_NET_REFUSED, "refused"),
    (ds_abi::native::PLATFORM_NET_ADDR_IN_USE, "addr_in_use"),
    (ds_abi::native::PLATFORM_NET_RESET, "reset"),
    (ds_abi::native::PLATFORM_NET_OTHER, "net_other"),
    (ds_abi::native::PLATFORM_UTF8_ERR, "utf8_err"),
];

/// The ambient spelling of the family a fallible row answers. A [`FailureClasses::TimedOut`] span
/// always re-spans into the call's own union, so its prefix never prints.
pub(crate) const fn failure_spelling(family: FailureClasses) -> FailureSpelling {
    match family {
        FailureClasses::Io => FailureSpelling {
            err_prefix: "io error: ",
            classes: IO_CLASSES,
        },
        FailureClasses::Net => FailureSpelling {
            err_prefix: "net error: ",
            classes: NET_CLASSES,
        },
        FailureClasses::Parse => FailureSpelling {
            err_prefix: "parse error: at position ",
            classes: PARSE_CLASSES,
        },
        FailureClasses::Utf8 => FailureSpelling {
            err_prefix: "utf8 error: ",
            classes: UTF8_CLASSES,
        },
        FailureClasses::TimedOut => FailureSpelling {
            err_prefix: "io error: ",
            classes: TIMED_OUT_CLASSES,
        },
        FailureClasses::NetUtf8 => FailureSpelling {
            err_prefix: "net error: ",
            classes: NET_UTF8_CLASSES,
        },
    }
}

/// The failure family one ambient taxonomy member name lands on: the
/// unhandled-failure prefix, the platform discriminant, and the member
/// label. The script boundary's failure exits consult it; `None` for a
/// name outside the taxonomy — a shadowed member set has no class
/// mapping, and such an exit falls back to the ordinary propagated
/// return.
pub(crate) fn boundary_failure(name: &str) -> Option<(&'static str, u8, &'static str)> {
    const FAMILIES: &[(&str, &[(u8, &str)])] = &[
        ("io error: ", IO_CLASSES),
        ("net error: ", NET_CLASSES),
        ("parse error: at position ", PARSE_CLASSES),
        ("utf8 error: ", UTF8_CLASSES),
    ];
    FAMILIES.iter().find_map(|(prefix, classes)| {
        classes
            .iter()
            .find(|(_, label)| *label == name)
            .map(|(tag, label)| (*prefix, *tag, *label))
    })
}

pub(crate) use ds_abi::native::PLATFORM_NONE as NONE_TAG;

#[cfg(test)]
mod tests {
    use super::*;

    /// The comptime reflection module's name is the evaluator's own table key: the one module name
    /// a surface spells for itself rather than reading the reservation.
    #[test]
    fn the_comptime_module_name_is_the_vm_reservation() {
        assert_eq!(COMPTIME_MODULE_NAME, ds_vm::comptime::COMPTIME_MODULE);
    }

    /// The tag ceiling sits at the reserved run's floor, and the claim band's pair and the hook
    /// stamp sit inside the run: a module mint can never alias a span discriminant or the stamp.
    #[test]
    fn the_tag_ceiling_covers_the_reserved_run() {
        assert_eq!(crate::shape::FIRST_RESERVED_TAG, UTF8_ERR);
        const {
            assert!(
                crate::shape::FIRST_RESERVED_TAG < NURSERY_BOUNDARY_ERR,
                "the mint ceiling must cover every reserved tag"
            );
            assert!(crate::shape::CLAIM_BAND_CLEAR < NURSERY_BOUNDARY_ERR);
            assert!(
                ds_abi::native::HOOK_STAMP >= crate::shape::FIRST_RESERVED_TAG,
                "the hook stamp sits inside the reserved run"
            );
            assert!(
                ds_abi::native::HOOK_STAMP_GUARDED >= crate::shape::FIRST_RESERVED_TAG,
                "the guarded hook stamp sits inside the reserved run"
            );
            assert!(
                ds_abi::native::CELL_SHARED_STAMP >= crate::shape::FIRST_RESERVED_TAG,
                "the shared cell marker sits inside the reserved run"
            );
        }
    }

    /// Every failure family spells its classes once: the tags are the abi's discriminants, the
    /// names the ambient members, and no tag repeats within a family.
    #[test]
    fn the_failure_classes_are_distinct_per_family() {
        for family in [
            FailureClasses::Io,
            FailureClasses::Net,
            FailureClasses::Parse,
            FailureClasses::Utf8,
            FailureClasses::TimedOut,
        ] {
            let spelling = failure_spelling(family);
            assert!(!spelling.classes.is_empty(), "{family:?} names its classes");
            for (at, (tag, name)) in spelling.classes.iter().enumerate() {
                assert!(!name.is_empty(), "a class carries its member name");
                assert!(
                    spelling.classes[at + 1..]
                        .iter()
                        .all(|(other, _)| other != tag),
                    "{name} names its tag once"
                );
            }
        }
    }
}
