---
id: rev-b1
description: "B1 blocker: script top-level ? is a silent no-op, errors swallowed with exit 0; make it propagate like a fn body"
status: open
priority: 0
type: task
tags: [review, correctness]
assignee: lane-b
created_at: 2026-11-29T20:34:44.80978615Z
updated_at: 2026-11-29T20:34:44.80978615Z
---
Review 2026-11-29 section 4.1 B1 and the section 7 order item 1. Repro: `const text = read_file("missing")?` at script top level then `println("nope")` still prints, exit 0. In-fn `?` behaves correctly. Fix surface: the script fold plus the `?` check interaction. Target semantics: top-level `?` propagates the failing union as the script answer, non-zero exit with the rendered error, consistent with a `main -> () | io_err` body. Keep probe scripts under /tmp, verify with affected-package tests only.
