---
id: a7-cli-print-result-string
description: "The shared print seam renders a string answer's text instead of its object index: `ds run --print-result`, the REPL and the dev hot-swap prints inherit it"
status: done
priority: 3
type: task
tags: [ds-cli, diagnostics]
assignee: lane-a7
created_at: 2026-12-03T04:25:30.033995034Z
updated_at: 2026-12-03T06:34:49.487757217Z
done_at: 2026-12-03T06:34:49.487757217Z
---
Found by lane a7 during the net/fs audit round (2026-12-03): `ds run --print-result` on a script whose entry answers a string prints `<object 0>` and exits 0, while an int entry prints its value (and answers the exit status). Repro: a script whose whole body is `fn main() -> string { "hello-result" }`, run with `--print-result`, prints `<object 0>`; the same script answering `int` prints `42`. Cause: the shared print seam `print_value` (`crates/ds-cli/src/run.rs:1163`, the `Value::Ref` arm at the `<object {}>` println) renders every heap reference by its object-table index, and a string answer word is a Ref; the seam is shared by `ds run --print-result`, the REPL's `print_result`, and the dev hot-swap prints, so all three render a string answer the same way. Next slice: give the Ref arm a string render — read the heap kind from the VM's answer (or a string-kind check beside the print call) and print the string's UTF-8 content the way interpolation encodes it, keeping `<object N>` for the kinds with no render. Low priority: printing is cosmetic here and the value itself is unaffected.

Landed (2026-12-03, lane print-seam): `print_value` takes the VM and resolves the reference's heap kind — a string object prints its UTF-8 text the way interpolation encodes it, and every other heap kind (bytes, list, map, chan, cell, arena) keeps `<object N>`, the arm naming why. The one seam carries the fix to all three faces: both `ds run --print-result` answer arms, the REPL's `print_result` (which now takes the VM), and the dev hot-swap's `report_answer`. Pinned by `crates/ds-cli/tests/run.rs::a_string_answer_prints_its_text`; manual probes over a private cache print `hello-result` for a string entry, `42` plus the exit code for an int entry, and `<object N>` for a `list[int]` entry and a `bytes` entry.
