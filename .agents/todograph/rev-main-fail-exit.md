---
id: rev-main-fail-exit
description: A failing member escaping a written main with an error-union return silently exits 0; decide whether the host must report it loudly
status: done
priority: 2
type: decision
tags: [correctness, runtime]
created_at: 2026-11-30T11:54:27.558719608Z
updated_at: 2026-11-30T14:26:32.097593031Z
done_at: 2026-11-30T14:26:32.097593031Z
---
Found by the rev-io-breadth lane while re-pinning the removed boundary chain test. A written main that annotates its return with an error union (fn main() -> int | io_err) discards a failing member on its way out: the host drops the union value as an ordinary return, prints nothing, and exits 0 (probes chain3.ds and chain7.ds, verified twice on lane/rev-io at 4ab545cb). A top-level bare script's `?` behaves correctly: the failure line, the error trace hops, and exit code 1. The boundary contract in status.md only covers the folded entry, so this is pre-existing behavior outside it, not a regression of that test.
Decision needed: must a failing member escaping a written main be reported loudly (print + nonzero exit), and if yes, at which seam (host glue, check-time refusal of an unhandled union in the main signature, or a documented pinned refusal)? After the ruling, pin the behavior with a test.
Ruled 2026-11-30 by the author: the entry function's answer is the program's verdict, classified by the entry's declared return type carried into the drive, never guessed from the raw answer words. A declared `()` exits 0 silent; a declared `int` answer is the exit code (a value outside 0..=255 clamping to 255, the exit() channel's own precedent, the value still printing under --print-result since printing and the verdict are orthogonal); a member of the standard failure family (io_err, net_err, parse_err, utf8_err, plus the open error box's box_err) landing on the boundary renders exactly like the folded script entry — the failure line plus the armed error trace, exit 1 — closing the silent exit-0 leak; every other value is data (prints under --print-result, exits 0), so a bool-answer, record-answer, or custom-union entry never becomes an exit code or an error. The exit-1 verdict is externally indistinguishable from a trap and the process-face contract documents it. Implementation lives in rev-main-verdict.
