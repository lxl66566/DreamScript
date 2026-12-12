---
id: docs-status-split
description: docs/en/status.md grew to a 65KB single file of per-milestone giant rows; split by milestone into docs/en/status/ with a slim index
status: done
priority: 2
type: task
tags: [M9, docs, structure]
assignee: lane-docs
created_at: 2026-12-08T20:08:52.034633167Z
updated_at: 2026-12-08T20:17:02.314699774Z
done_at: 2026-12-08T20:17:02.314699774Z
---

## Done 2026-12-09 (lane-docs)

- Split `docs/en/status.md` (119 KB, 24 lines) into `docs/en/status/`, one file per milestone: `m0-contracts-bootstrap.md`, `m1-front-end.md`, `m2-checker-core.md`, `m3-lowering-vm.md`, `m4-memory.md`, `m5-concurrency.md`, `m6-derives-comptime-reflection.md`, `m7-modules-packages-ffi-tooling.md`, `m8-tier2-tier3.md`, `m9-hardening.md`. Each file: `# M<n> <title>`, then a one-line status summary (the row cell's first clause), then the original row cell verbatim as one line (table `\|` escapes unescaped). M0/M1 cells are that short the cell itself is the summary.
- The "The lowered subset" section (M3's boundary, the old lines 17-24) moved verbatim into `m3-lowering-vm.md` below the state line, so M3's "the lowered subset below" still reads true in that file.
- `status.md` is now an 18-line index: intro preserved, one row per milestone linking its file with the row's own first clause as the state (M9 shows "not started; early legs landed").
- Fidelity check: per-milestone cell asserted as an exact full line in its file, m3 tail asserted byte-equal, word-multiset diff against HEAD over index plus all files shows zero lost words. Scripts lived in /tmp, deleted after.
- Cross-references updated: README.md status section and docs list now mention the per-milestone files; docs/README.md table row rewritten for the index role; pitfalls/coordination.md row-rewrite hazard reworded to the per-milestone state file. AGENTS.md's status.md sentence still true (entry index), left as-is; implementation-plan.md's "the lowered subset in status" still true; docs/reviews/* left untouched as dated records; tools/test_check_comment_refs.py fixture strings still resolve.
- Commit 95512840 on lane/docs-split, one commit, explicit paths.
- Host note: this box's ripgrep 15.2 returns no matches (exit 1) for a pattern given without an explicit path argument, while the same command with `.` as path finds them — pass an explicit path for repo-wide rg here.
