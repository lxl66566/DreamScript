---
id: dd-e2-io-split
description: Split design-decisions.md's E2 scheduler/io ruling block into docs/en/design-io-runtime.md (structure ruling, awaits author)
status: open
priority: 3
type: decision
tags: [docs, structure]
assignee: r19docs
created_at: 2026-12-14T21:06:43.48215257Z
updated_at: 2026-12-14T21:06:43.48215257Z
---
### The split

design-decisions.md is 356 lines but 66 KB, and one concern dominates: the E2 scheduler/io block (lines 103-141) is ~30 KB — the store-privacy protocol with its four landed executor slices, the reactor and park-on-world-op rulings, the server/connection/DNS/TLS/process/signal faces, the threadpool bridge, the readiness/completion split, and E5's 11 KB fairness paragraph. The charter ("单个文档持续加长时按关注点拆新文件") names this the file's one clear boundary. Nothing else in the file is oversized: the next-largest concerns (C4/C5 memory rulings, B6/H3 polymorphism) are each under 12 KB and are held together by decision numbering.

### Proposed boundary

New file `docs/en/design-io-runtime.md`, the working record of the scheduler/io rulings, subordinate to design-decisions.md (which stays the authority index; the status header gains one sentence naming the file).

Moves wholesale, in landing-date order, keeping their original wording:

1. E2's "Scheduler and reactor rulings (2026-11-21)" paragraph.
2. "Executor eager-start (2026-11-22, item 79)".
3. The multi-thread executor block: the store-privacy protocol (item 164-1) and slices 1-4 (items 164-2..164-5).
4. "Server half (2026-11-22)", "Connection half (2026-11-23)", "DNS twin (2026-11-24)", "Server TLS (2026-11-23)", "Process face parked waits (2026-11-23)", "Signal and shutdown (2026-11-24)", "Pure compute observation (2026-12-01)", "Threadpool bridge (2026-11-28, item 79)", "Readiness/completion split (2026-12-09, item 79)".
5. From E5: the "Fairness turn ceiling (2026-12-11)" paragraph (scheduler concern; E5 keeps a one-line cross-reference).

Stays in design-decisions.md under E2: the fiber/nursery contract, the 2026-11-12 and 2026-12-01 amendments, the lowering refusals, `NurseryUncontained` — everything a language-level reader needs; the moved block is runtime/scheduler mechanics.

### Migration mapping

- design-decisions.md E2 keeps its heading and first paragraph plus one sentence: "the scheduler/io rulings live in design-io-runtime.md".
- The new file opens with a status line mirroring the parent's (authority, date span, decision/item ids carried per paragraph).
- Cross-references to update: H1.5a/b/c/d cite E2 slices by item id only (no file change needed); E5's fairness paragraph replaced by a pointer; pitfalls/ rows citing "design-decisions E2" for scheduler faces gain the new file name only if they name the section (grep `E2` under pitfalls/ before landing).
- No decision numbers move; the B/C/D/E/F/G/H index stays complete in the parent.

### Trigger and scope guard

The split lands only on the author's go-ahead, as one docs commit (no code, no reference.md regen — reference is dumper output and cites members, not decisions). If the author declines, the file stays and this card closes as wontfix.
