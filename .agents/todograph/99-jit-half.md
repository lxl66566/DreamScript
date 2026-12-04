---
id: 99-jit-half
description: The locked try_compile/Tier contract flips when the JIT tier lands its first word writer; the tier-2 arc consumer seam
status: open
priority: 2
type: task
deps: ["99"]
tags: [M8, S, plumbing]
created_at: 2026-12-03T20:21:14.500521655Z
updated_at: 2026-12-04T04:17:45.3532721Z
---

the tiering-door ruling landed 2026-12-04: loop-body OSR first, copy-and-patch stencils, this card's flip lands with the tier-off switch after SSA coverage per the ruling — see design-decisions.md
2026-12-04: gates re-verified green at de9d037f on lane/jitflip (nextest 763 passed, clippy -D warnings clean, cargo fmt --check and tombi fmt clean); the tier-off switch and the load-path lowering storage await merge; the first word-1 writer is the next slice, so this card stays open2026-12-04: the H1.5 landing order's first two steps merged to main (the ssacov lane's CALLS-over-mint and ERR_MARK retirements at 6a4bf110/3f173990, the switch lane's de9d037f, the refusal pin re-anchored on the arena boundary at 05f72a03, artifacts reseated at 5a38cd21); combined ds-vm 694 + ds-jit/ds-abi gates green; the card's remaining step is the first x86-64 word-1 writer behind the default-off switch, then the card closes with the differential's tier-pair extension