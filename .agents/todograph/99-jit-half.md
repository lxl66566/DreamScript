---
id: 99-jit-half
description: The locked try_compile/Tier contract flips when the JIT tier lands its first word writer; the tier-2 arc consumer seam
status: done
priority: 2
type: task
deps: ["99"]
tags: [M8, S, plumbing]
created_at: 2026-12-03T20:21:14.500521655Z
updated_at: 2026-12-04T04:57:28.668467385Z
done_at: 2026-12-04T04:57:28.668467385Z
---

the tiering-door ruling landed 2026-12-04: loop-body OSR first, copy-and-patch stencils, this card's flip lands with the tier-off switch after SSA coverage per the ruling — see design-decisions.md
2026-12-04: gates re-verified green at de9d037f on lane/jitflip (nextest 763 passed, clippy -D warnings clean, cargo fmt --check and tombi fmt clean); the tier-off switch and the load-path lowering storage await merge; the first word-1 writer is the next slice, so this card stays open2026-12-04: the H1.5 landing order's first two steps merged to main (the ssacov lane's CALLS-over-mint and ERR_MARK retirements at 6a4bf110/3f173990, the switch lane's de9d037f, the refusal pin re-anchored on the arena boundary at 05f72a03, artifacts reseated at 5a38cd21); combined ds-vm 694 + ds-jit/ds-abi gates green; the card's remaining step is the first x86-64 word-1 writer behind the default-off switch, then the card closes with the differential's tier-pair extension
2026-12-04: the first x86-64 word-1 writer landed on lane/word1: build-time-compiled copy-and-patch stencils (33 forms over cc/iced-x86/object, shape-verified with empty-table degradation), the writer over the covered subset, the loader compiling behind the default-off switch and CAS-flipping covered descriptors at install, the ds-vm call seam (CALL/CALLT/CALLS) entering flipped callees without a frame push, and the differential tier-pair leg (plain, tail, callable-word, loop, f64 shapes) pinning switch-off equality and flip/degradation either way; the tier pair caught and fixed a stub-fallthrough bug in edge move sequences (each moving stub closes with an explicit jump to the block body); gates on the lane tree: nextest 4131 passed, clippy -D warnings clean, fmt/tombi clean, comment_refs zero-delta, ds-cli green after the dsmod reseat the Cargo.lock change re-keyed
