---
id: clippy-stable-roll
description: "Workspace clippy reds under the current stable/nightly toolchains: ds-parse/rebase.rs arms and casts, query.rs complexity, landed ds-check/ds-lower rows"
status: done
priority: 2
type: task
tags: [M9, S, chore]
assignee: lane-clippy-3
created_at: 2026-11-29T12:56:03.179937358Z
updated_at: 2026-11-30T19:22:01.308168457Z
done_at: 2026-11-30T19:22:01.308168457Z
---
Two lanes flagged it independently (2026-11-29): cargo clippy fails on landed code under the host's stable 1.100.1 and nightly alike — crates/ds-parse/src/rebase.rs (match_same_arms x3, cast_possible_truncation x2, blocking a clean clippy over ds-fmt), a query.rs type_complexity red, and further reds in landed ds-check/ds-lower code reported by the 76-6 lane. CI pulls the current stable at run time, so the next stable roll hits CI with the same reds; per the testing-and-perf board's ruling, fix them under the toolchains that reproduce rather than ruling them tool-local.

Enumerate the whole residue in one pass with `cargo +stable clippy --workspace --all-targets --all-features --keep-going -j 4` (and once more under nightly) before fixing; a failing crate masks the later crates. Fix mechanically (merge match arms, exact casts, split the over-complex fn); no behavior change, tests stay green. Coordinate with parallel lanes: files another active lane owns this round are excluded — ds-lower and ds-check are off-limits while the keying lane runs; fix their reds only after it lands (the card re-opens for a second slice if reds remain there).

Enumeration (2026-11-29, stable 1.100.1 and nightly 2026-11-13 report the identical 42-warning set; both toolchains deny warnings in the CI gate):

r2f slice (every crate outside ds-lower/ds-check):
- ds-parse/src/rebase.rs:68,306,399 — match_same_arms (3)
- ds-parse/src/lib.rs:207:37,207:49 — cast_possible_truncation (2)
- ds-dsi/src/records.rs:1478,1483 — explicit_iter_loop (2)
- ds-dsi/src/surface.rs:356 — arc_with_non_send_sync (1, cfg(test) helper `served`)
- ds-query/src/queries.rs:146 — arc_with_non_send_sync (1)
- ds-cli/tests/timeout.rs:501 — used_underscore_binding (1)
- ds-cli/tests/package.rs:6844 — needless_borrow (1)
- ds-vm/tests/bridge.rs:850 — let_unit_value + ignored_unit_patterns (2)
- ds-vm/src/bridge.rs:343 — semicolon_if_nothing_returned (1)
- ds-vm/src/object/cell.rs:141 — unnecessary_wraps (1)

Second slice (r2d lane's ds-lower/ds-check, left for after that lane lands):
- ds-check/src/resolve/query.rs:71 — type_complexity (1)
- ds-lower/src/func/instance.rs:246,249,252,255,258,261,264,267,270,280 — for_kv_map (10)
- ds-lower/src/func/instance.rs:728 — too_many_arguments (10/8); :769 — needless_lifetimes
- ds-lower/src/func/ownership.rs:261,263 — needless_pass_by_value; :530 — only_used_in_recursion
- ds-lower/src/func/tail.rs:86 — needless_borrow
- ds-lower/src/func.rs:1008,1068,1176,1181 — items_after_statements (4)
- ds-lower/tests/linked_facts_e2e.rs:301,538,770,1065,1295 — arc_with_non_send_sync (5)
- ds-lower/tests/deinit_e2e.rs:50 — uninlined_format_args

Landing note (r2f slice, 2026-11-29): every red outside ds-lower/ds-check is fixed on lane/r2f with zero behavior change — rebase.rs's three identical-arm pairs merged, lib.rs's reserved-word span offsets narrowed through `u32::try_from` with the Files-contract overflow expect, records.rs's two iter_mut loops spelled over `&mut` maps, the two `Arc<Package>` shares allowed as the handle shape the single-threaded Package requires (the module.rs precedent), the cell test helper's Option wrapper dropped with `Some(hook(..))` at the five call sites, the bridge test's unit let dropped, the dead-twin assert's semicolon restored, and the two ds-cli test spellings (underscore binding, needless borrow) fixed. The ds-parse/ds-query src edits re-keyed `ambient.dsmod` at its header alone (payload byte-identical); the regenerated artifact lands with the code. Verified green under both stable 1.100.1 and nightly on every owned crate and target-selected test target, with nextest green per touched crate (ds-parse 273, ds-dsi 18, ds-query 78, ds-vm 596, ds-stdlib 22, ds-cli 569). Remaining for the second slice: the 27 ds-lower/ds-check sites above, owned by the keying lane this round.Landing note (second slice, 2026-12-01, lane/clippy-roll d786a8e8): the 27 enumerated ds-lower/ds-check sites are fixed with zero behavior change — query.rs's row named through the existing LinkedTemplates alias, the ten replayed-record loops spelled over .values(), instance_key's scope taken by reference, key_fold_keys' 10-argument seam allowed beside call_callee_keys, call_callee_at's lifetime elided, claim_from_site's site/shape by reference, atom_claim_multi's recursion-only span dropped (cascade through claim_member_in and the nested-field walks), tail.rs's needless borrow dropped, seed_replay's Decoded/DemandBody and replay_vars' walk_ty/walk_atom hoisted ahead of every statement (walks at module scope so the lens gate still attributes the def_types read to replay_vars), the five test Arc<Package> sites behind one allowed shared_package helper (analyze_resolved owns the Arc; the module.rs precedent), deinit_e2e's panic arg inlined. The src edits re-key ambient.dsmod's build identity (16-byte header only, payload byte-identical); the regenerated artifact lands with the code. All 27 sites clippy-green under stable 1.100.1 and nightly; nextest ds-lower+ds-check 1370 passed. Card stays open: the tree now reports 14 further reds in these two crates beyond the 2026-11-29 enumeration (ds-lower func.rs:558 struct_excessive_bools, lib.rs:851 for_kv_map, func/instance.rs:1271 single_match_else; ds-check import.rs:588,733,1987,2023,3202, decls/foreign.rs:544,1092, resolve/package.rs:838, type_of/call/select.rs:145, type_of/ops.rs:185, tests/resolve.rs:2749), plus ds-pkg/manifest.rs x4 and ds-vm x6 from the post-slice perf commits.Second slice landed (d786a8e8, re-based 2ac56488); releasing the claim for the third slice under lane-clippy-3.Third slice landed (2026-12-01, lane/clippy-3 060cbb5c): the enumerated ds-check/ds-lower/ds-pkg/ds-vm sites fixed with zero behavior change — import.rs's of_def and install_foreign_struct's 9-argument seams allowed, the TraitFact literal reordered to the field order, the effects arg and the one-row registry slice spelled through slice::from_ref, contains_key over get().is_none(), the single-element test loop unrolled, foreign's shared fallback through ?, the Tag/PayloadedTag or-pattern nested, select.rs's borrow dropped, binary_val split through the string_concat_mixed helper beside equality_val (268/260 lines), the test closure spelled Option::is_some, FnLower's four provenance flags allowed (each a distinct frame kind), lib's linked-deinit iteration through .keys(), instance.rs's served match through if let/else, manifest.rs's concat!/trailing comma dropped with to_owned-to-clone and two borrows dropped, send_impl's wrap allowed (the vm/tls/fsys/proc/tz native-seam precedent), recv_raw gained its recv twin's must_use, the platform test's position narrowed through u32::try_from, rc's spill reborrow dropped, net's underscore heaps renames to its used name and resp to response. The ds-lower src edits re-key ambient.dsmod's build identity (16-byte header only, payload byte-identical); the regenerated artifact lands with the code; ambient.dsi unchanged. Workspace clippy green under stable 1.100.1 and nightly excluding live-lane files; nextest ds-check+ds-lower+ds-pkg+ds-vm 2106 passed. Remaining reds, all in live-lane files outside this slice: ds-check/src/type_of/pattern.rs:85 pattern_walk (too_many_arguments 9/8, too_many_lines 284/260, both toolchains) and ds-cli/tests/bind.rs:287 (format_push_string, stable only) — owned by their lanes this round.