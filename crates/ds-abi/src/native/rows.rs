//! The monomorphic row table every lowered call site resolves onto.

use super::*;

/// Every native row: the builtin core's, the comptime module's, then the platform world ops'.
pub const NATIVES: &[Native] = &[
    Native {
        name: "str_int",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_INT,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "str_float",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_FLOAT,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "str_bool",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_BOOL,
        params: &[SlotType::Bool],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "str_show",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_SHOW,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the ok/none span re-spans into the call's own `string | none` union, the payload the
    // in-range slice's Ref (an out-of-range request answers the none member)
    Native {
        name: "str_substring",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_SUBSTRING,
        params: &[SlotType::Ref, SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    Native {
        name: "str_concat",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CONCAT,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "str_to_upper",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TO_UPPER,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "str_to_lower",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TO_LOWER,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "str_trim",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TRIM,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "str_parse_int",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_PARSE_INT,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::I64,
            family: FailureClasses::Parse,
        },
    },
    // the separator union's staged span (the tag word the checker's tag tests read, then the
    // region's one word per member kind: the text Ref beside the char's code point I64, the live
    // member's word carrying the value) beside the char member's own tag id — the dispatch
    // constant the body reads the span through, tag ids being per-compile facts no row can name
    Native {
        name: "str_split",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_SPLIT,
        params: &[
            SlotType::Ref,
            SlotType::Tag,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::I64,
        ],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the ok/none span re-spans into the call's own `char | none` union (the hit payload the
    // code point in the integer slot, exactly the word `char_of` mints); an out-of-range index
    // answers the none member
    Native {
        name: "str_char_at",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAR_AT,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    Native {
        name: "str_parse_float",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_PARSE_FLOAT,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::F64,
            fail_payload: SlotType::I64,
            family: FailureClasses::Parse,
        },
    },
    Native {
        name: "list_new",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_NEW,
        params: &[],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "fiber_resume",
        routing: NativeRouting::Installed,
        module: NativeModule::Builtin,
        index: BUILTIN_FIBER_RESUME,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::Raw),
    },
    Native {
        name: "nursery_join",
        routing: NativeRouting::Installed,
        module: NativeModule::Builtin,
        index: BUILTIN_NURSERY_JOIN,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "list_push",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_PUSH,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "map_new",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_NEW,
        params: &[],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "map_set",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_SET,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // The nursery surface's internal seams: no ambient spelling declares these, so no call site
    // resolves them by name — the `nursery`/`spawn`/`cancel` emissions synthesize the pool
    // FuncRefs.
    Native {
        name: "nursery_open",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_NURSERY_OPEN,
        params: &[],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "nursery_spawn",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_NURSERY_SPAWN,
        params: &[SlotType::I64, SlotType::Fn],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "nursery_boundary",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_NURSERY_BOUNDARY,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    Native {
        name: "nursery_cancel",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_NURSERY_CANCEL,
        params: &[SlotType::Tag],
        variadic: true,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "list_join",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_JOIN,
        params: &[
            SlotType::Ref,
            SlotType::Tag,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::I64,
        ],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "total_compare",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TOTAL_COMPARE,
        params: &[SlotType::F64, SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "str_compare",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_COMPARE,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "char_compare",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAR_COMPARE,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "byte_compare",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTE_COMPARE,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "str_hash",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_HASH,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "float_hash",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_FLOAT_HASH,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "char_hash",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAR_HASH,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "repl_park",
        routing: NativeRouting::Installed,
        module: NativeModule::Builtin,
        index: BUILTIN_REPL_PARK,
        params: &[],
        variadic: true,
        shape: NativeShape::Total(SlotType::Raw),
    },
    // the fixed-point float formatter: the digits word clamps into the honest f64 fraction window,
    // the answer one string word
    Native {
        name: "str_fixed",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_FIXED,
        params: &[SlotType::F64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the codepoint→char reader: the ok/none span the @std json parser's `\u` decoding extracts,
    // the payload kind the call site's own `char | none` union holds (the code point in the
    // integer slot)
    Native {
        name: "char_of",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAR_OF,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    Native {
        name: "code_of",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CODE_OF,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the byte string's construction seam: the `list[byte]` bridge in, one payload byte per
    // element word
    Native {
        name: "bytes_of",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTES_OF,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the bridge back out: one fresh list word per payload byte
    Native {
        name: "byte_list",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTE_LIST,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the checked indexed read, the ok/none span re-spanning into the call's own `byte | none`
    // union, the payload the in-range byte's shared integer word
    Native {
        name: "byte_at",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTE_AT,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    // the bytes collection's structural content compare: the `==`/`!=` chain over bytes operands
    // routes here through the synthesized CALL (no source spelling names it), the string's EqStr
    // uop reading string objects alone
    Native {
        name: "bytes_eq",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTES_EQ,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    // the bytes sort key the `ord` derive orders bytes parts through: lexicographic over the
    // payloads, a shorter prefix first
    Native {
        name: "bytes_compare",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTES_COMPARE,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the bytes content hash the `hash` derive folds bytes parts through: FNV-1a over the payload
    Native {
        name: "bytes_hash",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTES_HASH,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the string->bytes bridge: the string's own UTF-8 bytes
    Native {
        name: "utf8_encode",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_UTF8_ENCODE,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the bytes->string bridge: UTF-8 validated on the way back, invalid sequences answering the
    // taxonomy's utf8_err tag
    Native {
        name: "utf8_decode",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_UTF8_DECODE,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Utf8,
        },
    },
    // the bare trap primitive: the `die(msg)` spelling's seam — the unit shape only satisfies the
    // call site's width check, the native never answers
    Native {
        name: "trap",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TRAP,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the list collection's structural content compare: the `==`/`!=` chain over list operands (a
    // struct or tuple field, a union payload, `in` membership, the plain pair) routes here through
    // the synthesized CALL, the string's EqStr uop reading string objects alone
    Native {
        name: "list_eq",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_EQ,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    // the map collection's structural content compare: the `==`/`!=` chain over map operands
    // routes here through the synthesized CALL
    Native {
        name: "map_eq",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_EQ,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    // the byte width bridge in: the ok/none span re-spanning into the call's own `byte | none`
    // union, the payload the in-range byte's shared integer word
    Native {
        name: "byte_of",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTE_OF,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    // the byte width bridge read back: the 0-255 number for the json face's json_int construction
    Native {
        name: "int_of_byte",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_INT_OF_BYTE,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the u32 width bridge in: the ok/none span re-spanning into the call's own `u32 | none`
    // union, the payload the in-range number's word
    Native {
        name: "u32_of",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_U32_OF,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    // the u32 width bridge read back: the word's number for the json face's json_int construction
    Native {
        name: "int_of_u32",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_INT_OF_U32,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // The pure-builtin round's families: the float math answers one f64 word each, total by
    // construction (IEEE edge answers — a negative sqrt NaN, never a trap), and the string search
    // triple rides the string surface's own channels — the membership bit, the checked
    // first-occurrence char index (substring's indexing, so the answer composes with the checked
    // slice), the one-pass swap's fresh string.
    Native {
        name: "float_sqrt",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_SQRT,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    Native {
        name: "float_sin",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_SIN,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    Native {
        name: "float_cos",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_COS,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    // (y, x): the quadrant reads off both operands' signs
    Native {
        name: "float_atan2",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_ATAN2,
        params: &[SlotType::F64, SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    Native {
        name: "float_floor",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_FLOOR,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    Native {
        name: "float_ceil",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CEIL,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    // (base, exp): powf's IEEE edge answers
    Native {
        name: "float_pow",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_POW,
        params: &[SlotType::F64, SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    // the membership read, the empty needle always occurring
    Native {
        name: "str_contains",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CONTAINS,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    // the checked search: the ok/none span re-spans into the call's own `int | none` union, the
    // payload the first occurrence's char index; a miss answers the none member, the empty needle
    // index 0
    Native {
        name: "str_index_of",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_INDEX_OF,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Checked,
    },
    // the one-pass swap: every non-overlapping occurrence replaced left to right, the inserted
    // text never re-scanned
    Native {
        name: "str_replace",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_REPLACE,
        params: &[SlotType::Ref, SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the bounded channel's seams: the constructor answers the channel's Ref word, send the unit
    // word, and recv's answer kind is the call's own result type's — the `reduce` keying, the
    // payload's one word
    Native {
        name: "chan_new",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAN_NEW,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "chan_send",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAN_SEND,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "chan_recv",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAN_RECV,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::TotalByResultType,
    },
    // the in-place element replacement at the index: the element's whole word span stages variadic
    // (`list_push`'s shape), an out-of-range index trapping — the checked read keeps the `t |
    // none` miss answer because the caller can extract it
    Native {
        name: "list_set",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_SET,
        params: &[SlotType::Ref, SlotType::I64, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the in-place element removal, the removed words releasing their counts; an out-of-range
    // index traps like `list_set`'s
    Native {
        name: "list_remove",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_REMOVE,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the in-place splice before the index, `index == len` appending; the element stages variadic
    // like `list_set`'s
    Native {
        name: "list_insert",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_INSERT,
        params: &[SlotType::Ref, SlotType::I64, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the in-place emptying, every element word releasing its count
    Native {
        name: "list_clear",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_CLEAR,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the in-place row removal, a missing key a no-op
    Native {
        name: "map_remove",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_REMOVE,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the membership read, no value handed out
    Native {
        name: "map_contains",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_CONTAINS,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    // the entry-order pair list: one key word then the value span per row, the fresh list's edge
    // owning one count per `Ref` word
    Native {
        name: "map_entries",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_MAP_ENTRIES,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the read-side aliasing container's seams: the constructor answers the arena's Ref word,
    // insert stages the element's whole word span (the variadic tail) behind the packed
    // (index, generation) handle word, remove the unit word, and at's answer kind is the call's
    // own result type's (the element's whole span)
    Native {
        name: "arena_new",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_ARENA_NEW,
        params: &[],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "arena_insert",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_ARENA_INSERT,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "arena_remove",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_ARENA_REMOVE,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "arena_at",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_ARENA_AT,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::TotalByResultType,
    },
    // the half rounds away from zero, the IEEE edges answering (a NaN or infinite operand
    // answering itself)
    Native {
        name: "float_round",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_ROUND,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    // the integer-valued float, the fraction discarded toward zero
    Native {
        name: "float_trunc",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TRUNC,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    // the natural logarithm (Rust's `ln` spelling: the flat `log` name stays the corpus files' own
    // extern), 0.0 to negative infinity, a negative operand to NaN
    Native {
        name: "float_ln",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LN,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    // the natural exponential
    Native {
        name: "float_exp",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_EXP,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    Native {
        name: "float_tan",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TAN,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    // the timer race: the deadline's failure class the io taxonomy's own `timed_out` tag, the
    // success payload's kind the call's own result union's success member (the keying `reduce`
    // takes from the result type); the call site re-spans the two-word platform span into the `t |
    // timed_out` union so `?`, `.err`, and match handle the deadline through the ordinary error
    // machinery
    Native {
        name: "timeout",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TIMEOUT,
        params: &[SlotType::I64, SlotType::Fn],
        variadic: false,
        shape: NativeShape::FallibleByResultType {
            fail_payload: SlotType::I64,
            family: FailureClasses::TimedOut,
        },
    },
    // the bounded channel's deadline twins (the timer race's loser shape over the channel's own
    // waiter queues): the winner the ok unit (the send) or the element's word under the ok
    // discriminant (the recv), the loser the io taxonomy's own `timed_out` tag over the inert unit
    // word; the call site re-spans the two-word platform span into the call's own union so `?`,
    // `.err`, and match handle the deadline through the ordinary error machinery
    Native {
        name: "chan_send_deadline",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAN_SEND_DEADLINE,
        params: &[SlotType::Ref, SlotType::I64, SlotType::Raw],
        variadic: true,
        shape: NativeShape::FallibleByResultType {
            fail_payload: SlotType::I64,
            family: FailureClasses::TimedOut,
        },
    },
    Native {
        name: "chan_recv_deadline",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAN_RECV_DEADLINE,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::FallibleByResultType {
            fail_payload: SlotType::I64,
            family: FailureClasses::TimedOut,
        },
    },
    // the list membership read: the probe's whole element span against every element, the
    // structural content walk the `==` chain's list compare serves
    Native {
        name: "list_contains",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_CONTAINS,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::Bool),
    },
    // the scalar-to-text conversion over the char width: the code point's UTF-8 encoding, the
    // interpolation hole's and the `show` impl's seat for a char word
    Native {
        name: "str_char",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_CHAR,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "fields",
        routing: NativeRouting::Lowered,
        module: NativeModule::Comptime,
        index: COMPTIME_FIELDS,
        params: &[SlotType::Tag],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "type_name",
        routing: NativeRouting::Lowered,
        module: NativeModule::Comptime,
        index: COMPTIME_TYPE_NAME,
        params: &[SlotType::Tag],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "println",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PRINTLN,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "print",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PRINT,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "read_file",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_READ_FILE,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "write_file",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_WRITE_FILE,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "file_exists",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_FILE_EXISTS,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Bool,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "fs_list",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_FS_LIST,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "file_size",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_FILE_SIZE,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "net_connect",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_CONNECT,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    Native {
        name: "net_send",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_SEND,
        params: &[SlotType::I64, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    Native {
        name: "net_recv",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_RECV,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::NetUtf8,
        },
    },
    Native {
        name: "net_close",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_CLOSE,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "http_get",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_HTTP_GET,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::FallibleByResultType {
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    Native {
        name: "open_file",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_OPEN_FILE,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "read_raw",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_READ_RAW,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "close_raw",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_CLOSE_RAW,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "time",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_TIME,
        params: &[],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "https_get",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_HTTPS_GET,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::FallibleByResultType {
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    // the stdin read's checked span: one line under the ok member, the none member at end of input
    Native {
        name: "read_line",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_READ_LINE,
        params: &[],
        variadic: false,
        shape: NativeShape::Checked,
    },
    Native {
        name: "eprintln",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_EPRINTLN,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "eprint",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_EPRINT,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the host-staged process arguments, one list object
    Native {
        name: "args",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_ARGS,
        params: &[],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the environment read's checked span: the value under the ok member, the none member when
    // unset
    Native {
        name: "env",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_ENV,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Checked,
    },
    Native {
        name: "proc_run",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_RUN,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    // the `exit(code)` spelling's seam (the proc capability's deliberate-status row): the unit
    // shape only satisfies the call site's width check, the native never answers — the status
    // rides the trap out
    Native {
        name: "exit",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_EXIT,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the monotonic clock read: nanoseconds since a process-fixed origin, never moving backward
    Native {
        name: "mono",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_MONO,
        params: &[],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the parking sleep: the unit word on wake (the timer-only wait under an installed reactor,
    // the thread's own sleep otherwise)
    Native {
        name: "sleep",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_SLEEP,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the listener face: `net_listen` and `net_accept` answer the two-word span (the
    // bound/accepted handle's word on success, the net error class on failure), and the ambient
    // declares their `net_listener | net_err` and `net_handle | net_err` spellings — the success
    // word re-spans into the handle member, whose deinit claim the call site registers at the join
    Native {
        name: "net_listen",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_LISTEN,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    Native {
        name: "net_accept",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_ACCEPT,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    // the raw idempotent-close seam (the `net_listener` deinit pairs with it, `net_close`'s
    // contract)
    Native {
        name: "net_listener_close",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_LISTENER_CLOSE,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the capture half: `proc_spawn` answers the two-word span (the piped child's handle word on
    // success, the io error class on failure), and the ambient declares its
    // `proc_handle | io_err` spelling over the deinit-carrying handle
    Native {
        name: "proc_spawn",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_SPAWN,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "proc_write",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_WRITE,
        params: &[SlotType::I64, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "proc_read",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_READ,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "proc_wait",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_WAIT,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    // the raw idempotent-close seam (the `proc_handle` deinit pairs with it — kills and reaps a
    // still-running child)
    Native {
        name: "proc_close",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_CLOSE,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the stdin-close seam (the write row's own close): the child's end-of-input while the handle
    // stays live, total and idempotent like the close it narrows
    Native {
        name: "proc_close_in",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_CLOSE_IN,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the stderr read row, `proc_read`'s own discipline over the child's captured diagnostics
    Native {
        name: "proc_read_err",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_READ_ERR,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    // the non-blocking poll's checked span: the already-reaped status under the ok member, the
    // none member while the child runs
    Native {
        name: "proc_try_wait",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_PROC_TRY_WAIT,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    // the bound listener's local address, the port-0 bind's report (the ds-source `local_addr`
    // handler over the raw seam) — a total string word like `args`
    Native {
        name: "net_local_addr",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_LOCAL_ADDR,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // the listener face's tls upgrade (the tls capability's own op): the accepted connection's
    // handle word on success, the net error class on failure — the ambient's
    // `net_handle | net_err` spelling over the deinit-carrying handle
    Native {
        name: "net_accept_tls",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_ACCEPT_TLS,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    // the fsys path round (@std's ambient path face declares the spellings beside the file
    // readers): `mkdir` creates one directory, a single level — `already_exists` the branchable
    // outcome — and answers the unit word over the ok member
    Native {
        name: "mkdir",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_MKDIR,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    // `remove` removes one entry — a file or link over remove_file, a directory over the
    // empty-only remove_dir (the platform's not-empty kind folding into the io_other floor)
    Native {
        name: "remove",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_REMOVE,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    // the datetime face's one world touch (the time capability): the host's local UTC offset for
    // the timestamp, seconds east — total, the calendar math and formatting composing in @std ds
    // source over the word
    Native {
        name: "utc_offset",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_UTC_OFFSET,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // the binary twins: the send stages the bytes' one `Ref` word (the
    // payload as it stands), the read answers the bytes it took, the
    // string faces unchanged beside them
    Native {
        name: "net_send_raw",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_SEND_RAW,
        params: &[SlotType::I64, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    Native {
        name: "net_recv_raw",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_RECV_RAW,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    // the write-mode file face: the open stages create-or-truncate over
    // the handle table the read open owns, the write drains the bytes
    // whole at the handle's position, the flush is the face's buffer
    // seam, the seek answers the new absolute offset
    Native {
        name: "open_write",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_OPEN_WRITE,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "write_raw",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_WRITE_RAW,
        params: &[SlotType::I64, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "flush_raw",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_FLUSH_RAW,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "seek_raw",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_SEEK_RAW,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    // the deadline twins: the source-supplied bound rides the second
    // argument (the chan deadline members' order), the expiry answering
    // the net taxonomy's own timeout class — every shape its untimed
    // sibling's own
    Native {
        name: "net_recv_deadline",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_RECV_DEADLINE,
        params: &[SlotType::I64, SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::NetUtf8,
        },
    },
    Native {
        name: "net_send_deadline",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_SEND_DEADLINE,
        params: &[SlotType::I64, SlotType::I64, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    Native {
        name: "net_recv_raw_deadline",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_RECV_RAW_DEADLINE,
        params: &[SlotType::I64, SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    Native {
        name: "net_send_raw_deadline",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_SEND_RAW_DEADLINE,
        params: &[SlotType::I64, SlotType::I64, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    Native {
        name: "net_accept_deadline",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_NET_ACCEPT_DEADLINE,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Net,
        },
    },
    // the fsys path face's platform facts (@std's fs member composes the
    // string-in/string-out path members over these): the host's separator
    // (the one fact no ds-source composition can answer), the directory
    // probe (the existence check's twin, the stat its honest face), and
    // the rename and cwd rows, each failure landing on its io_err class
    Native {
        name: "fs_sep",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_FS_SEP,
        params: &[],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "fs_is_dir",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_FS_IS_DIR,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Bool,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "fs_rename",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_FS_RENAME,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::I64,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    Native {
        name: "fs_cwd",
        routing: NativeRouting::Lowered,
        module: NativeModule::Platform,
        index: OP_FS_CWD,
        params: &[],
        variadic: false,
        shape: NativeShape::Fallible {
            payload: SlotType::Ref,
            fail_payload: SlotType::Ref,
            family: FailureClasses::Io,
        },
    },
    // the owning container's seams: the constructor adopts the value's whole word span into one
    // fresh object (acquiring one count per `Ref` word, the staged words' own counts dying at the
    // call's window flush), the read hands the span out under fresh counts, and the store releases
    // the held span's counts before adopting the incoming one
    Native {
        name: "box_new",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BOX_NEW,
        params: &[SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "box_get",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BOX_GET,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::TotalByResultType,
    },
    Native {
        name: "box_set",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BOX_SET,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::Ref),
    },
    Native {
        name: "box_take",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BOX_TAKE,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::TotalByResultType,
    },
    Native {
        name: "box_eq",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BOX_EQ,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    Native {
        name: "arena_ref",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_ARENA_REF,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::TaglessTotal,
    },
    // the element's whole span crosses borrowed: the native moves no count, and the arena's own
    // edge keeps the element alive for the statement the answer's reach ends at
    Native {
        name: "ref_deref",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_REF_DEREF,
        params: &[SlotType::I64, SlotType::I64],
        variadic: false,
        shape: NativeShape::Borrowed,
    },
    // the borrowed read over a claimed held value: the held span's words answer with no count
    // moved, the value's hook fact staying anchored in the container whose own death fires it
    Native {
        name: "box_read",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BOX_READ,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Borrowed,
    },
    // the int width's float read: the conversion's own rounding is the semantics, no failure
    // member riding beside it
    Native {
        name: "int_to_float",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TO_FLOAT,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::F64),
    },
    // the float width's int read: the truncated value under the ok discriminant, none for NaN
    // and for magnitudes at or past the 2^63 edge
    Native {
        name: "float_to_int",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_TO_INT,
        params: &[SlotType::F64],
        variadic: false,
        shape: NativeShape::Checked,
    },
    // the shared cell's identity compare: the two words name the same object or they do not,
    // the held values never read (the equality decision's identity carve-out over mutable cells)
    Native {
        name: "cell_eq",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CELL_EQ,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    // The construction push's static door: an installed-only row the name lookup never
    // resolves, so no declared extern can reach the no-count answer — the list literal's
    // construction push synthesizes the pool FuncRef against its reserved index alone.
    Native {
        name: "list_push_unique",
        routing: NativeRouting::Installed,
        module: NativeModule::Builtin,
        index: BUILTIN_LIST_PUSH_UNIQUE,
        params: &[SlotType::Ref, SlotType::Raw],
        variadic: true,
        shape: NativeShape::Total(SlotType::Ref),
    },
    // The additive string face: both operands borrow, so the byte-prefix facts compare without a
    // copy; the empty operand answers true on either side.
    Native {
        name: "str_starts_with",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_STARTS_WITH,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    Native {
        name: "str_ends_with",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_ENDS_WITH,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Bool),
    },
    Native {
        name: "str_byte_len",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_BYTE_LEN,
        params: &[SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    Native {
        name: "char_utf8_len",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_CHAR_UTF8_LEN,
        params: &[SlotType::I64],
        variadic: false,
        shape: NativeShape::Total(SlotType::I64),
    },
    // The for-walk's one step: the char word and the next byte offset, no discriminant (the loop
    // checks the frozen byte length at its head, so the step always stands inside the text).
    Native {
        name: "str_char_step",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_STR_CHAR_STEP,
        params: &[SlotType::Ref, SlotType::I64],
        variadic: false,
        shape: NativeShape::TaglessTotal,
    },
    // the two payloads joined into one fresh counted block: both operands borrow shared, the
    // bytes `concat` member's own seam
    Native {
        name: "bytes_concat",
        routing: NativeRouting::Lowered,
        module: NativeModule::Builtin,
        index: BUILTIN_BYTES_CONCAT,
        params: &[SlotType::Ref, SlotType::Ref],
        variadic: false,
        shape: NativeShape::Total(SlotType::Ref),
    },
];
