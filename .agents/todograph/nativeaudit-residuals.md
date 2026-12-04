---
id: nativeaudit-residuals
description: "Lane nativeaudit residuals: the non-UTF-8 export drop and the FFI data-kind seam"
status: open
priority: 3
type: task
tags: [audit, vm, ffi]
created_at: 2026-12-04T07:48:01.319623494Z
updated_at: 2026-12-04T11:24:31.415921379Z
---
Read-audit residuals from the native-surface lane (ds-vm/ds-ffi, 2026-12-04). The lane's landed fixes: the net argument guards (a port outside the u16 vocabulary, a non-positive read bound) answered `net_err::refused` and now floor on `net_other`, pinned by `argument_guards_floor_on_net_other`; the builtin gap pin `the_builtin_table_is_row_driven` hand-listed its reserved slots and missed 115/116/124/125 (sort_by, min, list_count, map_count), now covered.

Residuals outside this lane's crates or below its bar:

1. Landed (commit 9e8e44d2): `the_failure_classes_are_distinct_per_family` names every family through an exhaustive `family_name` match, so an added variant fails to compile, and its loop covers `FailureClasses::NetUtf8` beside the rest — the string recv's net classes plus `utf8_err` carry their tag-distinctness pin.

2. Landed 2026-12-04 (lane lowerresidual): the dead `args.len() < 3` guards in `list_set_fn`/`list_insert_fn` are gone from `crates/ds-vm/src/native/list.rs`. Both abi rows name three words apiece (`[Ref, I64, Raw]`, variadic) and the dispatcher's variadic arity gate (`crates/ds-vm/src/vm/site.rs`) admits at least the named count, so no call path reaches the bodies short; `crates/ds-vm/tests/native_store_arity.rs` stages a two-word span and pins `ArityMismatch { expected: 3, given: 2 }`, green with the guards restored as well, so the body's check never answered. `map_set_fn`'s guard stays live: its row names the map and the key alone, so an empty value span reaches the body.

3. `crates/ds-ffi/src/exports.rs` drops an exported name whose bytes are not UTF-8 (`if let Ok(text) = std::str::from_utf8(name)`) in both the PE and ELF readers, so a legal non-UTF-8 ELF/PE export enumerates without it and `BoundModule::bind` can never address it. Whether the read should refuse the library or report the lossy name is a ruling: the enumeration is also `ds bind`'s report.

FFI boundary residuals (lane ffiaudit2, 2026-12-04, the fresh contract audit; the landed fixes are the marshaling shapes' pins in `crates/ds-ffi/tests/marshal_shapes.rs`, the class-disagreement trap in `crates/ds-ffi/src/word.rs`, and the darwin refusal pin in `crates/ds-ffi/tests/fixture_dylib.rs`):

4. A global data export is indistinguishable from a callable at every seam: the ELF reader filters on binding and definition alone (an `STT_OBJECT` global passes), the PE export directory carries no kind, and `Library::symbol` resolves a data address the same way — so an `extern fn` declared over a library's global object lowers and binds, and the call transmutes a data address into a function pointer (UB, no diagnostic possible at the call). The seam's blind spot is pinned by `DS_COUNTER` in `crates/ds-ffi/tests/fixture_dylib.rs` (the enumeration and the loader both report it). A ruling is needed before any filter: the ELF side can test `STT_FUNC`/`STT_GNU_IFUNC`, but `STT_NOTYPE` is both a linker alias and a hand-written assembly symbol, so a kind filter can drop a real function, while the PE side has no signal at all.
5. Landed 2026-12-04 (lane cacheresidual): the count disagreement carries its own `MarshalError::Count { index }` variant (the first position past the shorter side, where no argument lives), `Symbol::call` refuses the mismatched count under it, and ds-vm's exhaustive `invoke_bound` match names the arm. `a_disagreeing_argument_or_count_refuses_with_its_index` pins both sides' indices: the kind refusal at 1, the count refusals at 1 under a short list, 2 over a long one, and 4 past the word boundary.
6. `BoundModule::bind` is all-or-nothing over the enumerated set: one export the loader cannot resolve (`BindError::MissingSymbol` — a PE forwarder to a missing DLL, an ELF name whose only version is non-default) refuses the whole artifact, while the compile-time fold never checks resolvability. A source whose own extern resolves cleanly then reads an artifact-that-does-not-bind refusal at run. Per-name resolution at the install (or a resolvability check in the fold) is the fix; both sites are outside ds-ffi.

Display-face residuals (lane showaudit, 2026-12-04). ds-vm landed the fixed-point width's exact window (`str_fixed` now clamps at the 1074 decimal places an `f64` can carry; 767 was the widest exact significand, so subnormal tails were rounded away) with the pin `str_fixed_clamps_at_the_widest_exact_fraction`. Two doc homes outside this lane still spell the old bound and must reseat with their crates: `crates/ds-abi/src/native/ids.rs`'s `str_fixed` row doc ("0..=767 ... a wider one clamps to 767") and the ambient's `extern fn str_fixed` doc (`crates/ds-stdlib/src/ambient.ds`, with `reference.md` regenerated from it). The remaining display findings are cards `showaudit-show-spelling`, `showaudit-container-show`, and `box-borrowed-read-early-fire`.
