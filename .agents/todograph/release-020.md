---
id: release-020
description: "The 0.2.0 release: correctness and seam gates closed, benchmarks with C baselines, the corpus green, version bump and tag (push owner-approved)"
status: open
priority: 1
type: milestone
deps: ["76", "69", "53", "58", "172", 76-6, fmt-bare-case-docs, linked-enum-cycle, ci-macos, bench-c-baseline, corpus-real-programs]
tags: [M9, release]
created_at: 2026-11-29T12:16:00.196330379Z
updated_at: 2026-12-01T04:07:04.231021117Z
---
0.2.0, cut against the 2026-11-27 roadmap's stage-0 and stage-1 exit criteria.

Hard gates (the deps): the correctness cards closed (76-6's stale-artifact mis-dispatch investigation, fmt-bare-case-docs, linked-enum-cycle); the optional-over-linear union chain complete (76's slices, 69's consumer signatures, 53's library-boundary phasing); the cross-package json/error-box member rows crossed (58, 172, DS4021 retired); the macOS CI leg green; the benchmark tables refreshed with C baselines; the real-program corpus passing on all three platforms.

Verified at the door, carried here rather than as deps: non-Linux IO parity — either the kqueue/IOCP driver rounds land (79) or the author rules the threadpool-bridge route sufficient parity for this release; the residual refusals (76-4's per-position list, 156's linked crossing and arena element, 63-2's handle shapes, 45's admission round, 54's cross-package edit set) stay documented as known boundaries in reference.md and errors.md; the four docs gates green (tutorial fences, corpus index, formatter idempotence, the comment-reference budget at zero).

Chores at the door: workspace version 0.1.0 to 0.2.0; `ds doc` regenerated with reference.md and errors.md checked in; the benchmark results checked in; the tag v0.2.0 pushed — the push needs the owner's explicit approval; release.yml builds all eight targets off the tag.Door check 2026-12-01 (post the three-lane landing round, main c540040e): every hard dep is done — the correctness cards (76-6, fmt-bare-case-docs, linked-enum-cycle) landed; the optional-over-linear chain (76, 69, 53) complete; 58 closed over its slices (the associated-types residual re-homed to associated-types-round); 172 done; ci-macos done; bench-c-baseline done with the 2026-12-01 tables and the first measured C ratios (containers 1.0x through fib 104x, honest band reading in benchmarks/README.md); corpus-real-programs done. The lane round closed pin-table-rebaseline (c96f7e1c), run-golden-verdict-drift (83efcddc), and d2-seam-prefixes (6c730095) with the seal reseat (050134e3) and the clippy stable-roll fix (d916a844); the V2 native-serve restructure re-judged against the re-baselined pins and rejected for good. Workspace gate at 0.2.0: nextest 3647 passed / 1 skipped (valgrind-dependent), stable clippy -D warnings green, ds doc regenerated unchanged. Chores done: version 0.1.0 -> 0.2.0 with the identity and dsmod resealed in the same commit; benchmark tables and C baselines checked in. AWAITING THE OWNER: the non-Linux IO parity ruling (kqueue/IOCP rounds land, or threadpool-bridge ruled sufficient parity for this release, card 79), the relaxed-slots-release decision if it gates this tag, and the v0.2.0 tag + push approval (release.yml builds the eight targets off the tag).
