---
id: rev-b1
description: "B1 blocker: script top-level ? is a silent no-op, errors swallowed with exit 0; make it propagate like a fn body"
status: done
priority: 0
type: task
tags: [review, correctness]
assignee: lane-b
created_at: 2026-11-29T20:34:44.80978615Z
updated_at: 2026-11-29T21:27:29.863729694Z
done_at: 2026-11-29T21:27:29.855218086Z
---
Review 2026-11-29 section 4.1 B1 and the section 7 order item 1. Repro: `const text = read_file("missing")?` at script top level then `println("nope")` still prints, exit 0. In-fn `?` behaves correctly. Fix surface: the script fold plus the `?` check interaction. Target semantics: top-level `?` propagates the failing union as the script answer, non-zero exit with the rendered error, consistent with a `main -> () | io_err` body. Keep probe scripts under /tmp, verify with affected-package tests only.
Landed e7f4b5c3 (lane/rev-b1, 90a61f7a rebased): the fold wrote ret Some(Unit) so the checker split every top-level ? against () and swallowed it; the fold now leaves the entry un-annotated, the checker supplies the boundary return () | io_err | net_err | parse_err | utf8_err through the ordinary name path so shadowing reads like a written annotation, and lowering's script_entry renders the failure at ? exits exactly like the unhandled-fallible-native path, halting with the platform discriminant so the run answers nonzero. Adjudications: none stays excluded from the boundary union, it is not a failure and argv.get(0)? keeping none in the binding is the intended semantics; the deinit drain order shift of one statement is accepted with the re-pinned golden; the bare pure-failure tail printed only under --print-result is queued as rev-script-tail-face. Suites 1806 + 600 green, probe matrix green.