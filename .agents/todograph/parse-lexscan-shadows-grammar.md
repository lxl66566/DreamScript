---
id: parse-lexscan-shadows-grammar
description: The bracket pre-scan's stray-closer refusal hides the grammar's own refusal at the same byte (missing return type, missing body)
status: done
priority: 2
type: decision
tags: [parse, diagnostics, span]
assignee: lane-r1-lexscan
created_at: 2026-12-04T08:41:28.084148444Z
updated_at: 2026-12-04T21:18:24.18128957Z
done_at: 2026-12-04T21:18:24.18128957Z
---
## Question

Which pass owns the refusal when the bracket-only pre-scan and the grammar disagree about the same byte? `fn f() ->\n}\n` reports DS1008 "stray `}`" (the `{` the fn body would open never did, so the closing brace closes nothing) while the real offense is the `->` with no type; `impl int {\n  fn f(self) ->\n  }\n}` splits the same way one level up. The pre-scan runs first and returns its own diagnostics alone, so the grammar's refusal never surfaces: a missing return type, a missing body, and a missing call parenthesis all read as a stray closer.

## Facts

`crates/ds-parse/src/lexscan.rs` refuses a stray closer at its own byte, with no knowledge of the grammar's constructs; `crates/ds-parse/src/lib.rs` `dangling_tail` names the line-final `->`/`=>` only when the failure reaches `pest_error`, which a stray-closer refusal pre-empts. The reverse case exists too: a construct the grammar would refuse early (`while\n}`) reaches the grammar because the pre-scan sees nothing wrong.

## Options

(a) Keep the pre-scan authoritative (lexical errors first, the order the position sort already preserves) and let the stray-closer message name the likely missing construct — but which construct is a grammar fact the scan does not hold.
(b) Let the pre-scan's bracket findings travel *beside* the grammar's when the bracket stack ended unbalanced at EOF (both classes reported, position-sorted), so the line-final arrow and the stray closer both surface.
(c) Stop refusing a stray closer the pre-scan reaches at a line whose predecessor ends in a tail token, deferring to the grammar's own report.

The author's call, since it sets which diagnostic class owns a byte both passes can see.
## Investigated (2026-12-05, lane-r1-sweep)

**Ground truth.** `parse_mode` (crates/ds-parse/src/lib.rs:144-148) runs `lexscan::scan` first and returns its diagnostics alone, so the grammar (`worker::run`) never starts on any lexical refusal. The stray-closer arm (crates/ds-parse/src/lexscan.rs:197-206) emits `UnbalancedDelimiter` "stray `}` / does not close anything" with no grammar knowledge, and `dangling_tail` (lib.rs:494) is reachable only through `pest_error` (lib.rs:853), so the missing-return-type reading of the same byte is structurally unreachable whenever the scan refuses. The mismatch arm one level up (lexscan.rs:180-195) already shows the richer shape: opener span plus a replace suggestion. Both card repros follow from these lines; verified by reading, not by running.

**Options.**
(a) Scan authoritative with a smarter stray message: needs grammar facts (which construct would have opened) inside a grammar-free pass — entanglement, and the construct is unknowable without running the grammar.
(b) Bracket findings travel beside the grammar when the scan's only refusals are stray closers (stack unbalanced, input otherwise scannable): both classes reported, ordered by the existing one ordering decision (`position_ordered`, lib.rs:150-166). Each pass owns its own facts; the cost is a possible second diagnostic at the same byte for one root cause.
(c) Scan defers a stray when the predecessor line ends in a tail token: a grammar-side handshake inside the scan — the same entanglement as (a), arrived through a heuristic.

**Recommendation.** Option (b): it is the only shape where neither pass learns about the other — the scan reports bracket facts, the grammar reports grammar facts, and the position sort the codebase already treats as the single ordering decision composes them, with the noise risk bounded because both diagnostics coincide on one byte. Cost to land: lexscan.rs separates stray-closer findings from fatal lexical refusals, lib.rs `parse_mode` runs the grammar when only that class is present and unions the findings before the sort; ds-parse only, plus the two repros as tests.

## Ruled (2026-12-05, machine, coordinator)

Option (b): the bracket pre-scan findings travel beside the grammar own diagnostics, each pass owning its facts, composed by the position_ordered decision. The scan stray-closer refusal never replaces the grammar reading at the same byte.

## Landed (2026-12-05, lane-r1-lexscan, machine)

Option (b) landed on lane/r1-lexscan. `lexscan::scan` answers a `Scanned` enum (Clean / Fatal / Strays): the stray-closer arm in `Frames::close` now pushes into an advisory vec, and a scan whose only findings are strays no longer ends the pipeline — `parse_mode` runs the grammar beside them and unions both passes' diagnostics under the existing `position_ordered` sort (grammar findings enter the vec first, so a same-byte tie keeps the grammar's reading in front). Every other scan finding (BOM, unterminated literals, interpolation line breaks, nesting/arrow/else budgets, mismatched pairing, unclosed openers, invalid chars, stray semicolons) stays fatal and behaves exactly as before. When strays exist but the grammar parses, the scan's findings still refuse the file. Pins landed in parse_suite.rs: the fn missing-return-type repro (the grammar names the `->`, the stray keeps its own byte), the impl repro one level up, the lone-closer tie (the grammar leads at the shared byte), and multi-stray position composition; lexscan.rs pins the advisory classification itself. One downstream expectation updated: parse_suite's `stray_closer_is_single_span` became `a_lone_closer_refuses_twice_with_the_grammar_leading` (a lone `}` now refuses twice — the grammar's reading leads, the stray keeps its single-span report beside it). Tests: ds-parse 319/319 pass; ds-fmt, ds-lsp, ds-query all pass. ds-cli shows 101 failures, every one pre-existing on the clean base 7e102707 with one root cause ("the checked-in @std bundle artifact does not verify" — ambient artifact verification, unrelated to diagnostics; verified by stashing the change and re-running a failing test on the base).
