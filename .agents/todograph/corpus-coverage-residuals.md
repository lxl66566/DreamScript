---
id: corpus-coverage-residuals
description: "Corpus coverage audit: the lowered-subset families no conformance file exercises, with the exact missing fixture each one wants"
status: open
priority: 3
type: task
tags: [M7, conformance, audit]
assignee: lane-corpuscov
created_at: 2026-12-04T14:09:32.844556593Z
updated_at: 2026-12-04T14:09:32.844556593Z
---
Corpus coverage audit of the families named in `docs/en/status.md`'s "The lowered subset", landed fixtures for the three corpus-amenable gaps (`conformance/member_clause_surface.ds`, `conformance/chan_deadline_surface.ds`, `conformance/collection_value_semantics.ds`). The rest, family -> missing file:

- block parameters -> `conformance/block_parameters.ds`: the ds-jit SSA's block parameters (the whole frame environment with explicit edge args) are tier-2 host lowering, and `ds run` installs with `Vm::enable_tier2` default off with no CLI flag, so no corpus file can reach them; the `ds-jit` differential and word1 suites own the pin.
- the native answer span -> `conformance/native_answer_span.ds`: `Constant::NativeCall`'s carried answer width is a dsmod pool constant read only by the ds-jit lowering, likewise behind the default-off tier switch; `crates/ds-lower/tests/native_answer_span.rs` and `crates/ds-jit/tests/coverage.rs` own the pin.
- the `is` narrow onto a multi-case generic application -> `conformance/applied_union_narrow.ds`: the general `is` narrow runs in `types_hybrid.ds` and `box_surface.ds`, but the 2026-12-04 re-based binder slice has only the tutorial fence and `crates/ds-lower/tests/applied_union_read_e2e.rs`; no corpus file narrows a wider union holding a multi-case application.
- the error box's `?` containment and payload extraction -> `conformance/error_box_surface.ds`: `box_surface.ds` exercises `box_err.of`, the `is box_err` narrow, and the message read, but no corpus file routes a boxed member out through `?` or extracts the payload through the member arms; the dedicated fixture stays in `crates/ds-cli/tests/fixtures/error_box_face.ds`.
- the world faces' net and tls legs -> `conformance/net_face.ds`: the corpus runs the console, path, process, and time legs (`io_fallible.ds`, `real_cli_tool.ds`, `real_dir_sync.ds`, `timeout_surface.ds`), but `net_connect`/`net_listen`/`accept`/`http_get` and the tls hand-off need live sockets and stay in the ds-cli net_connect_run/net_server_run/io_sched_run suites.
