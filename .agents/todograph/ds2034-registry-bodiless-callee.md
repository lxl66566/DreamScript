---
id: ds2034-registry-bodiless-callee
description: DS2034's registry description omits the bodiless-callee refusal class the evaluator now mints
status: done
priority: 3
type: task
tags: [ds-diag, diagnostics, docs]
assignee: lane-diagfix
created_at: 2026-12-04T05:03:05.202137642Z
updated_at: 2026-12-04T05:24:14.067822067Z
done_at: 2026-12-04T05:24:14.067822067Z
---
The registry entry for ComptimeEvalRefusal (DS2034, crates/ds-diag/src/code.rs) names three refusal classes: an argument shape the evaluator does not stage, a result it cannot embed, or a trap the fenced run raised. The comptime round of 2026-12-04 added a fourth class minting the same code: a comptime call whose callee is a bodiless `fn` signature the fn collection holds no body of refuses at the drive loop naming the callee (crates/ds-comptime/src/lib.rs). Update the registry doc-comment to name the class and regenerate docs/en/errors.md with `ds doc --errors`; the errors table is generated, so the doc itself cannot carry the correction.