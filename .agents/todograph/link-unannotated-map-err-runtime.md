---
id: link-unannotated-map-err-runtime
description: "The unannotated map_err handler runs on the success side: the runtime drops the value member the checked union keeps"
status: done
priority: 2
type: task
tags: [link, diag]
assignee: lane-maperr
created_at: 2026-12-07T22:56:05.537038424Z
updated_at: 2026-12-07T23:15:25.460384255Z
done_at: 2026-12-07T23:15:25.460384255Z
---
Found during the link-error-alias-cross-package repro (2026-12-08, lane-alias; present at main a12b64d8 and unchanged by the alias crossing landing 9678843f).

Repro (single file, ds run):

fn main() -> int {
  const m = "80".parse_int().map_err((e) => io_err::timed_out)
  if m is int { println("int ${m}") } else { println("io side") }
  0
}

Observed: the run answers "io side" - the handler ran although the receiver (int | parse_err) carries no parse_err for "80", so the success value dropped. The checker is silent (the unannotated handler maps the failure family face, extraction.rs keeps the value members in the answered union), so the solved type says int | io_err::timed_out while the runtime behaves as if the handler consumed everything. The ANNOTATED spelling answers correctly (map_err((e: parse_err) => ...) keeps int on success) - the unannotated route's lowering disagrees with its checked type, an M3-contract face (the value's checked type and runtime representation disagree, the DS4009 family's shape) with the checker accepting.

Also reproduces with a tag handler: "80".parse_int().map_err((e) => parse_err(pos: 1)) answers the parse_err side for "80". Baseline verified on the main repo build (a12b64d8) and the r1-docs worktree base.

## Machine ruling (2026-12-08, lane-maperr, machine-made)

Ruling: option (a) — the checker's unannotated derivation was already the runtime's routing; the seam was the missing record plus a span-key mismatch. The `map_err` checker arm derived the receiver's failure-taxonomy face (`failure_face`) for the answer union but never wrote `handler_handled` at the site (the `.err`/`.ok` arms do), and the extraction lowering leg passed the callee NAME span as the handler site while the checker records at the call span, so `ok_value`'s lookup missed and the site-local kept rule (`ok_side`: everything the body answer does not keep) routed the whole receiver — value member included — to the handler. Landed (0dbee7a3 on lane/r1-maperr): the derived handled set records at the call span in the `map_err` arm (`record_handler_handled`, same channel and placement as `err_ok`), and the extraction leg reads it at the call span (`extraction_value` now carries the call span, `MapErr` lowers through `ok_value` with it — the same site key the `.err`/`.ok` legs use). Refused sites keep the old fallbacks (the receiver-gate refusal still returns before the record). Pins: the e2e fixture gains `remap`/`remap_report` — the unannotated handler over `int | parse_err` flows the int member on success and maps parse_err onto bad_port on failure — and the annotated `reword` legs stay; `nextest -p ds-check -p ds-lower -p ds-cli` 2716 passed / 0 failed, fmt clean, clippy `-D warnings` clean. Repro before: `"80".parse_int().map_err((e) => io_err::timed_out)` answered "io side" behind a silent check; after: "int 80", the failure leg still answers the mapped side.
