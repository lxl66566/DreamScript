//! The natives the lowering routes, and the ambient spelling their call sites carry.
//!
//! The rows themselves live in the call ABI (`ds_abi::native`): the names, reserved indices,
//! parameter word kinds, staging disciplines, and result shapes the VM installs from. This module
//! re-exports them and adds the one thing a row cannot say, because it is a fact of the source
//! surface rather than of the call: the failure classes' ambient spelling — the member name each
//! class tag lands on, and the prefix an unhandled failure prints — and the ambient members'
//! routing table, the `(target, member) -> native` mapping the bodiless member calls lower
//! through and the comptime fence's member door admits from.

pub(crate) use ds_abi::native::{
    BUILTIN_MODULE as BUILTIN_MODULE_NAME, COMPTIME_MODULE as COMPTIME_MODULE_NAME,
    EVIDENCE_MODULE, FailureClasses, GENERIC_NATIVES, GenericNative, NURSERY_BOUNDARY_ERR, Native,
    NativeModule, NativeShape, PLATFORM_IO_OK, PLATFORM_UTF8_ERR as UTF8_ERR,
    STD_PLATFORM_NAME as DEFAULT_PLATFORM_NAME, lookup, lookup_generic,
};

/// One ambient collection member's routing row: the `(target,
/// member)` pair the inherent dispatch resolves, the native seam
/// the bodiless member lowers through (exactly the native's own
/// retired free spelling — the receiver feeding the first
/// argument), and the staging marks: `window` marks the in-place
/// mutations whose member answer re-answers the receiver after the
/// native's unit word, and `element_first` the member whose native
/// takes the receiver at its second parameter (`cons`: the element
/// stages first, the list `Ref` trailing it), so the member route
/// reorders the written arguments behind the receiver swap.
pub(crate) struct AmbientMemberSeam {
    pub(crate) target: &'static str,
    pub(crate) member: &'static str,
    pub(crate) native: &'static str,
    pub(crate) window: bool,
    pub(crate) element_first: bool,
}

/// The ambient collection members' routing table, the authoritative
/// `(target, member) -> native` mapping with the staging marks
/// beside each row. The comptime fence's member door ([`member_seam`])
/// reads the same table, so the door admits exactly the members the
/// routing serves; the checker's consuming-door rows name members
/// this table serves, and the unit test beside the table pins the
/// agreement — a door added without its routing row fails there,
/// never a silent borrow of a consuming staging.
#[rustfmt::skip]
const AMBIENT_MEMBER_SEAMS: &[AmbientMemberSeam] = &[
    AmbientMemberSeam { target: "list", member: "get", native: "list_get", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "contains", native: "list_contains", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "set", native: "list_set", window: true, element_first: false },
    AmbientMemberSeam { target: "list", member: "push", native: "list_push", window: true, element_first: false },
    AmbientMemberSeam { target: "list", member: "insert", native: "list_insert", window: true, element_first: false },
    AmbientMemberSeam { target: "list", member: "remove", native: "list_remove", window: true, element_first: false },
    AmbientMemberSeam { target: "list", member: "clear", native: "list_clear", window: true, element_first: false },
    AmbientMemberSeam { target: "list", member: "concat", native: "list_concat", window: false, element_first: false },
    AmbientMemberSeam { target: "map", member: "get", native: "map_get", window: false, element_first: false },
    AmbientMemberSeam { target: "map", member: "set", native: "map_set", window: true, element_first: false },
    AmbientMemberSeam { target: "map", member: "remove", native: "map_remove", window: true, element_first: false },
    AmbientMemberSeam { target: "map", member: "contains", native: "map_contains", window: false, element_first: false },
    AmbientMemberSeam { target: "map", member: "entries", native: "map_entries", window: false, element_first: false },
    AmbientMemberSeam { target: "chan", member: "send", native: "chan_send", window: false, element_first: false },
    AmbientMemberSeam { target: "chan", member: "recv", native: "chan_recv", window: false, element_first: false },
    AmbientMemberSeam { target: "chan", member: "close", native: "chan_close", window: false, element_first: false },
    AmbientMemberSeam { target: "chan", member: "closed", native: "chan_closed", window: false, element_first: false },
    AmbientMemberSeam { target: "chan", member: "send_deadline", native: "chan_send_deadline", window: false, element_first: false },
    AmbientMemberSeam { target: "chan", member: "recv_deadline", native: "chan_recv_deadline", window: false, element_first: false },
    AmbientMemberSeam { target: "arena", member: "insert", native: "arena_insert", window: false, element_first: false },
    AmbientMemberSeam { target: "arena", member: "remove", native: "arena_remove", window: false, element_first: false },
    AmbientMemberSeam { target: "arena", member: "at", native: "arena_at", window: false, element_first: false },
    AmbientMemberSeam { target: "arena", member: "ref", native: "arena_ref", window: false, element_first: false },
    AmbientMemberSeam { target: "ref", member: "deref", native: "ref_deref", window: false, element_first: false },
    AmbientMemberSeam { target: "box", member: "get", native: "box_get", window: false, element_first: false },
    AmbientMemberSeam { target: "cell", member: "get", native: "box_get", window: false, element_first: false },
    AmbientMemberSeam { target: "box", member: "unbox", native: "box_take", window: false, element_first: false },
    AmbientMemberSeam { target: "box", member: "set", native: "box_set", window: true, element_first: false },
    AmbientMemberSeam { target: "cell", member: "set", native: "box_set", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "map", native: "list_map", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "cons", native: "list_cons", window: false, element_first: true },
    AmbientMemberSeam { target: "list", member: "tail", native: "list_tail", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "collect", native: "list_collect", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "first", native: "list_first", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "filter", native: "list_filter", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "count", native: "list_count", window: false, element_first: false },
    AmbientMemberSeam { target: "map", member: "count", native: "map_count", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "partition", native: "list_partition", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "reduce", native: "list_reduce", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "sort_by", native: "list_sort_by", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "join", native: "list_join", window: false, element_first: false },
    AmbientMemberSeam { target: "list", member: "len", native: "coll_len", window: false, element_first: false },
    AmbientMemberSeam { target: "map", member: "len", native: "coll_len", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "len", native: "coll_len", window: false, element_first: false },
    AmbientMemberSeam { target: "bytes", member: "len", native: "coll_len", window: false, element_first: false },
    AmbientMemberSeam { target: "arena", member: "len", native: "coll_len", window: false, element_first: false },
    AmbientMemberSeam { target: "bytes", member: "concat", native: "bytes_concat", window: false, element_first: false },
    AmbientMemberSeam { target: "bytes", member: "index_of", native: "bytes_index_of", window: false, element_first: false },
    AmbientMemberSeam { target: "bytes", member: "find", native: "bytes_find", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "concat", native: "str_concat", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "sqrt", native: "float_sqrt", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "sin", native: "float_sin", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "cos", native: "float_cos", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "tan", native: "float_tan", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "atan2", native: "float_atan2", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "floor", native: "float_floor", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "ceil", native: "float_ceil", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "round", native: "float_round", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "trunc", native: "float_trunc", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "ln", native: "float_ln", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "exp", native: "float_exp", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "pow", native: "float_pow", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "str_fixed", native: "str_fixed", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "abs", native: "num_abs", window: false, element_first: false },
    AmbientMemberSeam { target: "int", member: "abs", native: "num_abs", window: false, element_first: false },
    AmbientMemberSeam { target: "float", member: "to_int", native: "float_to_int", window: false, element_first: false },
    AmbientMemberSeam { target: "int", member: "to_float", native: "int_to_float", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "trim", native: "str_trim", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "parse_int", native: "str_parse_int", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "parse_float", native: "str_parse_float", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "split", native: "str_split", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "substring", native: "str_substring", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "to_upper", native: "str_to_upper", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "to_lower", native: "str_to_lower", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "char_at", native: "str_char_at", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "contains", native: "str_contains", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "index_of", native: "str_index_of", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "replace", native: "str_replace", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "starts_with", native: "str_starts_with", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "ends_with", native: "str_ends_with", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "byte_len", native: "str_byte_len", window: false, element_first: false },
    AmbientMemberSeam { target: "char", member: "utf8_len", native: "char_utf8_len", window: false, element_first: false },
    AmbientMemberSeam { target: "int", member: "hex", native: "int_hex", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "pad_left", native: "str_pad_left", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "pad_right", native: "str_pad_right", window: false, element_first: false },
    AmbientMemberSeam { target: "string", member: "view", native: "str_view", window: false, element_first: false },
    AmbientMemberSeam { target: "string_view", member: "len", native: "view_len", window: false, element_first: false },
    AmbientMemberSeam { target: "string_view", member: "char_at", native: "view_char_at", window: false, element_first: false },
    AmbientMemberSeam { target: "string_view", member: "slice", native: "view_slice", window: false, element_first: false },
    AmbientMemberSeam { target: "string_view", member: "eq", native: "view_eq", window: false, element_first: false },
    AmbientMemberSeam { target: "string_view", member: "text", native: "view_text", window: false, element_first: false },
];

/// The construction push's unique door: the installed-only row the name
/// lookup never resolves, so no source spelling can reach the no-count
/// answer — the list literal's construction push addresses its reserved
/// index directly.
pub(crate) fn unique_push_row() -> Option<&'static Native> {
    ds_abi::native::rows(NativeModule::Builtin)
        .find(|row| row.index == ds_abi::native::BUILTIN_LIST_PUSH_UNIQUE)
}

/// The routing row of one ambient collection member, with the
/// staging marks its call's lowering reads.
pub(crate) fn ambient_member_seam(
    target: &str,
    member: &str,
) -> Option<&'static AmbientMemberSeam> {
    AMBIENT_MEMBER_SEAMS
        .iter()
        .find(|seam| seam.target == target && seam.member == member)
}

/// The comptime fence's member door: one `AMBIENT_MEMBER_SEAMS`
/// row's native name — the door admits exactly the members the
/// lowering's routing serves, because both read the one table.
#[must_use]
pub fn member_seam(target: &str, member: &str) -> Option<&'static str> {
    ambient_member_seam(target, member).map(|seam| seam.native)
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

/// The checked read's `none` miss alone: the keyed channel recv's drained-and-closed answer, the
/// predeclared `none` member of the call's own `t | none` union. A keyed span always re-spans into
/// the call's own union, so the prefix never prints.
const NONE_MISS_CLASSES: &[(u8, &str)] = &[(ds_abi::native::PLATFORM_NONE, "none")];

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
        FailureClasses::NoneMiss => FailureSpelling {
            err_prefix: "channel closed: ",
            classes: NONE_MISS_CLASSES,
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

    /// Every consuming-door mark a native row carries routes through the
    /// member seam: the door row is some member's seam, the member's
    /// container is a row of the shared heap-reference vocabulary, and
    /// the checker's adapter — resolving the member through its retired
    /// free spelling — answers exactly the row's marks. A door added to
    /// a row with no routing row, or a door member whose ambient
    /// spelling parts from the free spelling, fails here — never a
    /// silent borrow of a consuming staging.
    #[test]
    fn the_consuming_doors_route_through_the_member_seam() {
        for row in ds_abi::native::NATIVES
            .iter()
            .filter(|row| !row.doors.is_empty())
        {
            let seam = AMBIENT_MEMBER_SEAMS
                .iter()
                .find(|seam| seam.native == row.name)
                .unwrap_or_else(|| {
                    panic!(
                        "{} carries doors {:?} but no routing row",
                        row.name, row.doors
                    )
                });
            assert!(
                ds_check::import::heap_ref(seam.target).is_some(),
                "{} is no shared heap-reference container",
                seam.target
            );
            assert!(
                member_seam(seam.target, seam.member).is_some(),
                "{}.{} routes no seam door",
                seam.target,
                seam.member
            );
            assert_eq!(
                ds_check::consuming_doors(seam.target, seam.member),
                row.doors,
                "{}.{} derives doors from the row {}",
                seam.target,
                seam.member,
                row.name
            );
        }
    }

    /// The routing table names each ambient member once: two rows over
    /// one `(target, member)` pair would answer whichever lookup lands
    /// first.
    #[test]
    fn the_member_routing_names_each_member_once() {
        let mut seen = std::collections::HashSet::new();
        for seam in AMBIENT_MEMBER_SEAMS {
            assert!(
                seen.insert((seam.target, seam.member)),
                "{}.{} routes twice",
                seam.target,
                seam.member
            );
        }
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

    /// The family's own name, and the enumeration's totality pin: a `FailureClasses` variant
    /// added without naming it here fails to compile, so the distinctness test below cannot keep
    /// skipping a family the way its hand list skipped the string recv's net+utf8 set.
    fn family_name(family: FailureClasses) -> &'static str {
        match family {
            FailureClasses::Io => "io",
            FailureClasses::Net => "net",
            FailureClasses::Parse => "parse",
            FailureClasses::Utf8 => "utf8",
            FailureClasses::TimedOut => "timed out",
            FailureClasses::NetUtf8 => "net utf8",
            FailureClasses::NoneMiss => "none miss",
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
            FailureClasses::NetUtf8,
            FailureClasses::NoneMiss,
        ] {
            let named = family_name(family);
            let spelling = failure_spelling(family);
            assert!(!spelling.classes.is_empty(), "{named} names its classes");
            for (at, (tag, name)) in spelling.classes.iter().enumerate() {
                assert!(!name.is_empty(), "a {named} class carries its member name");
                assert!(
                    spelling.classes[at + 1..]
                        .iter()
                        .all(|(other, _)| other != tag),
                    "{name} names its {named} tag once"
                );
            }
        }
    }
}
