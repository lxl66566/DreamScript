---
id: stencil-extract-assert-polarity
description: ds-jit build.rs's stencil extraction failure assert is inverted vs its own contract, so the verified host degrades to an empty stencil table silently
status: done
priority: 1
type: task
tags: [ds-jit, stencil, hygiene]
created_at: 2026-12-14T21:09:33.030353704Z
updated_at: 2026-12-14T22:02:28.78194398Z
done_at: 2026-12-14T22:02:28.78194398Z
---
Current state: crates/ds-jit/build.rs's extraction-failure branch reads `assert!(stencil_target::failure_is_regression(&host, &target), "the stencil build failed on the verified target: {reason}")` followed by the warn-and-degrade path. `failure_is_regression` is `host == target` (its doc: a failure on the host's own target is a build-host regression that "must fail here instead of shipping the empty table"; a cross-build "warns and degrades instead"). `assert!(cond, msg)` panics when cond is false, so the branch panics exactly on the cross-build shape the comment says must degrade, and warns-and-degrades on the host-own-target shape both doc comments say must stop the build. The polarity is inverted.

Observed live (2026-12-15, this dev host, x86_64-unknown-linux-gnu == host == target): under `cargo fuzz build`, cargo-fuzz's sanitizer CFLAGS compile stencil/x86_64.c with ASan — the object carries `__asan_report_store8` PLT relocations in `.rela.text.s_entry` (34336 bytes vs 14096 uninstrumented) — the relocation-free paste contract refuses, the branch prints "the stencil build answers nothing for x86_64-unknown-linux-gnu from this host: entry: the stencil's own bytes must be relocation-free", sets `rustc-cfg=ds_jit_stencil_target` anyway, and ships a 105-line empty word1_stencils.rs beside the full 240-line one. Every cargo-fuzz campaign today therefore exercises tier 1 only, with the empty table and STENCIL_TARGET=true, silently. The main workspace build (no sanitizer) extracts clean.

The fix is one polarity flip (`assert!(!failure_is_regression(...))`), but it needs an adjudication first: with the correct polarity, every cargo-fuzz build on x86-64 Linux fails the build outright, because ASan-instrumented stencil C always breaks the relocation-free contract. The shape to pick: cargo-fuzz runs pass `--sanitizer none`, or the build script degrades when the environment carries a sanitizer/fuzzing marker, or the extraction tolerates the instrumented bytes under one. The fix belongs to a crates lane (the r19eng engineering lane excludes crates/ sources by red line); this card records the evidence and the decision.

Next slice: author (or a ds-jit lane) picks the shape above, flips the assert, and adds a build-script test pinning both faces (host-own failure fails; cross-build failure degrades with the warning).
