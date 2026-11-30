---
id: rev-main-fail-exit
description: A failing member escaping a written main with an error-union return silently exits 0; decide whether the host must report it loudly
status: open
priority: 2
type: decision
tags: [correctness, runtime]
created_at: 2026-11-30T11:54:27.558719608Z
updated_at: 2026-11-30T11:54:27.558719608Z
---
Found by the rev-io-breadth lane while re-pinning the removed boundary chain test. A written main that annotates its return with an error union (fn main() -> int | io_err) discards a failing member on its way out: the host drops the union value as an ordinary return, prints nothing, and exits 0 (probes chain3.ds and chain7.ds, verified twice on lane/rev-io at 4ab545cb). A top-level bare script's `?` behaves correctly: the failure line, the error trace hops, and exit code 1. The boundary contract in status.md only covers the folded entry, so this is pre-existing behavior outside it, not a regression of that test.
Decision needed: must a failing member escaping a written main be reported loudly (print + nonzero exit), and if yes, at which seam (host glue, check-time refusal of an unhandled union in the main signature, or a documented pinned refusal)? After the ruling, pin the behavior with a test.
