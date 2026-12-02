---
id: rev-script-tail-face
description: A bare pure-failure tail at script top level answers module tags the host prints only under --print-result, C6-adjacent
status: done
priority: 3
type: task
tags: [review, diagnostics]
assignee: coordinator
created_at: 2026-11-29T21:27:29.872274987Z
updated_at: 2026-12-01T13:10:27.509675669Z
done_at: 2026-12-01T13:10:27.509675669Z
---
Residual noted by rev-b1: when a script's last statement is a bare call returning a failure union (e.g. cleanup() -> io_err), the tags flow back as the script answer that the host prints only under --print-result, so a plain run looks silent-successful. The halt gate (script_failure_halt in ds-lower/src/func/extraction.rs) is the hook where a top-level failure-valued tail could render like the ? exits. Scope after rev-diag lands so the two diagnostic touches do not collide.
