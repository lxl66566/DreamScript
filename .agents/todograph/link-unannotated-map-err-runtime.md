---
id: link-unannotated-map-err-runtime
description: "The unannotated map_err handler runs on the success side: the runtime drops the value member the checked union keeps"
status: open
priority: 2
type: task
tags: [link, diag]
created_at: 2026-12-07T22:56:05.537038424Z
updated_at: 2026-12-07T22:56:05.537038424Z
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
