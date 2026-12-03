---
id: a7-cli-print-result-string
description: "--print-result renders a string entry answer as `<object 0>` while int/bool render plainly: the shared print seam has no string face for its Ref arm"
status: open
priority: 3
type: task
tags: [ds-cli, diagnostics]
assignee: lane-a7
created_at: 2026-12-03T04:25:30.033995034Z
updated_at: 2026-12-03T04:25:30.033995034Z
---
Found by lane a7 during the net/fs audit round (2026-12-03): `ds run --print-result` on a script whose entry answers a string prints `<object 0>` and exits 0, while an int entry prints its value (and answers the exit status). Repro: a script whose whole body is `fn main() -> string { "hello-result" }`, run with `--print-result`, prints `<object 0>`; the same script answering `int` prints `42`. Cause: the shared print seam `print_value` (`crates/ds-cli/src/run.rs:1163`, the `Value::Ref` arm at the `<object {}>` println) renders every heap reference by its object-table index, and a string answer word is a Ref; the seam is shared by `ds run --print-result`, the REPL's `print_result`, and the dev hot-swap prints, so all three render a string answer the same way. Next slice: give the Ref arm a string render — read the heap kind from the VM's answer (or a string-kind check beside the print call) and print the string's UTF-8 content the way interpolation encodes it, keeping `<object N>` for the kinds with no render. Low priority: printing is cosmetic here and the value itself is unaffected.
