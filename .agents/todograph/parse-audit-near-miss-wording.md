---
id: parse-audit-near-miss-wording
description: The for-flag's comptime binding answers DS1020 naming the next token, not the eaten name; brace_map_colon mis-weighs quotes in chars and raw strings
status: open
priority: 3
type: task
tags: [parse, diagnostics]
created_at: 2026-12-06T06:10:04.780756559Z
updated_at: 2026-12-06T06:16:36.575644742Z
---
Facts (the parse-audit round, lane/audit-parse2, machine, 2026-12-06): two near-miss diagnostics, both wording-class with no parse defect behind them. (1) `for comptime in xs {}` answers DS1020 rendering "`in` is a reserved word", never mentioning that the `for` flag slot already consumed `comptime` as its flag word — the author's intended binding name is eaten silently and the diagnostic names the wrong token as the offender (probes/audit-parse2/flag_binding_probe.ds pins the shape; `comptime` is a contextual keyword by design-decisions' ruling, correct everywhere else — `const comptime = 1`, `for (comptime, x) in pairs`, `fn comptime()`, and `"$comptime"` all accept). (2) brace_map_colon's string tracking does not recognize `"` inside char literals or raw strings, so a near-miss note can attach over an interpolated `{`-balanced line that is actually inside a char/raw-string payload (cosmetic; no wrong refusal).

Next slice: a wording round for the DS1020 flag-consumption case — the flag site knows which word it consumed, so the diagnostic can name the eaten binding name instead of the following keyword; the brace_map_colon note gate can reuse the scanner's own char/raw-string awareness. Both ride the diagnostics-voice round; no parser behavior change.


The audit round's unread residual faces (from the lane summary, 2026-12-06): the systematic span audit (per-node span vs source slice, multi-byte chars, EOF empty spans, doc-run and attr edges), the pathological-input timing probes (long `1+1` chains against the 128-term conversion cap, postfix chains, `pat_single` ordering, `struct_lit` pre-attempts, file-level `top_gap` backtracking, else-if and arrow chains to the budget edge — read tests/fuzz_parse.rs cost model first), and the pin-face sampling (parse_suite, fuzz_parse, conformance, parse_stack, platform_item, script_entry). The comptime ruling was verified non-defect: contextual by design, `const comptime = 1`, `for (comptime, x) in pairs`, `fn comptime()`, and `"$comptime"` all accept; member doc-runs verified correct through convert/expr.rs block()-pooled deep trivia (the field/trait-member/enum-payload doc claims stay on their own lines; a body `///` never migrates).