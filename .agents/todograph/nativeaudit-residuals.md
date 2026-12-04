---
id: nativeaudit-residuals
description: "Lane nativeaudit residuals: the ds-lower NetUtf8 pin gap, the dead list_set/list_insert arity guards, and the export reader's silent drop of non-UTF-8 names"
status: open
priority: 3
type: task
tags: [audit, vm, ffi]
created_at: 2026-12-04T07:48:01.319623494Z
updated_at: 2026-12-04T07:48:01.319623494Z
---
Read-audit residuals from the native-surface lane (ds-vm/ds-ffi, 2026-12-04). The lane's landed fixes: the net argument guards (a port outside the u16 vocabulary, a non-positive read bound) answered `net_err::refused` and now floor on `net_other`, pinned by `argument_guards_floor_on_net_other`; the builtin gap pin `the_builtin_table_is_row_driven` hand-listed its reserved slots and missed 115/116/124/125 (sort_by, min, list_count, map_count), now covered.

Residuals outside this lane's crates or below its bar:
1. `crates/ds-lower/src/native.rs`'s `the_failure_classes_are_distinct_per_family` iterates Io/Net/Parse/Utf8/TimedOut and omits `FailureClasses::NetUtf8`, so the string recv's class set (net classes plus `utf8_err`) carries no tag-distinctness pin. ds-lower is a fold crate; the one-line loop addition needs a fold round.
2. `list_set_fn` and `list_insert_fn` re-check `args.len() < 3` although both rows are variadic with three named params, so the dispatcher's arity gate (`at least` the named count) always refuses first. Dead guards; removing them is safe but touches the bodies' shared trap order.
3. `crates/ds-ffi/src/exports.rs` drops an exported name whose bytes are not UTF-8 (`if let Ok(text) = std::str::from_utf8(name)`) in both the PE and ELF readers, so a legal non-UTF-8 ELF/PE export enumerates without it and `BoundModule::bind` can never address it. Whether the read should refuse the library or report the lossy name is a ruling: the enumeration is also `ds bind`'s report.