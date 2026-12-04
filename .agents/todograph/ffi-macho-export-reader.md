---
id: ffi-macho-export-reader
description: The export reader refuses Mach-O, so every bound extern and ds bind is unavailable on macOS while the ds-vm/ds-cli bound suites assert enumeration success
status: open
priority: 2
type: decision
tags: [audit, ffi]
created_at: 2026-12-04T09:28:38.622778351Z
updated_at: 2026-12-04T09:28:38.622778351Z
---
The export reader carries the PE and ELF64 legs alone (`ExportError::MachO`), and `ds_ffi::enumerate` is the whole bind surface: `ds bind`'s report, the compile-time symbol fold a bound extern resolves against (`ImportGraph::add_artifact` over `ds-cli/src/package.rs`), and the run-time index space (`ds_vm::BoundModule::bind`). On macOS — a released platform whose CI leg runs the full workspace suite — no source holding an `extern` compiles, `ds bind` refuses, and the bound tier is unavailable.

The suites assert the enumeration instead of pinning the refusal: `crates/ds-vm/tests/bound_dispatch.rs`'s `bound_of` and every fixture leg over it, `crates/ds-cli/tests/bind.rs`, `crates/ds-cli/tests/bind_linked.rs`. The ds-ffi leg now pins the darwin refusal (lane ffiaudit2, `crates/ds-ffi/tests/fixture_dylib.rs`), so a macOS run of the workspace gate fails in ds-vm/ds-cli alone.

Decision needed: read the Mach-O export trie (`LC_DYLD_EXPORTS_TRIE` over the linkedit data) so the arms hold on every released platform, or declare the matrix PE/ELF and pin the refusal in the other crates' suites beside the platform row in the status page. The reader is one trie walk (uleb terminal sizes and the exported-symbol flag words) on the existing byte reader, no new dependency; the pin is a documented feature absence on a release-built platform.
