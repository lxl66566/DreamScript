---
id: probe-round-r1
description: "The r1 fresh-eyes probe sweep summary: 135 probes over 6 families plus fmt idempotency, 9 new face cards, clean-face ledger for future lanes"
status: done
priority: 3
type: task
tags: [audit, diag]
assignee: lane-probe
created_at: 2026-12-07T20:39:45.40942902Z
updated_at: 2026-12-08T20:40:25.782953864Z
done_at: 2026-12-08T20:40:25.782953864Z
---
Fresh-eyes diagnostics probe round r1 (lane-probe), 2026-12-08. Runner: the prebuilt /root/programs/DreamScript/target/debug/ds (7h older than main's tip commit, pre-fix binary — the nonecase/headname/tag gates in flight today are NOT in it; the excluded known faces verified present: enum case none still floods 136). Probes live uncommitted in /root/programs/DreamScript-wt/r1-probe/probes/lane-probe/ (135 .ds files + harness.sh + card-bodies/).

Probes by family (135 files): a) reserved/ambient names as user declaration names 20; b) cross-kind collisions 12; c) import/selection spellings 10; d) block-local fn / lambda / for binders and use-before-declaration 19; e) interpolation and container rendering 39; f) handler seams (? / .ok / .err / unwrap / cancel) 12; base controls 3. Family g (fmt idempotency) ran over all 135: every file that parses formats idempotently (pass1 == pass2; only the two parse-refusal files refuse fmt). --error-format=json renders the biggest flood structured with correct primary spans (checked on fn none).

Faces found (cards): probe-none-claim-decl-kinds, probe-dup-claim-ambient-flood, probe-checkrun-ds4009-parity (7 repros), probe-container-union-ctor-refusal, probe-case-fn-silent-shadow, probe-string-len-beats-free, probe-import-as-std-silent, probe-q-on-plain-noop, probe-cancel-outside-nursery. Also observed, covered by existing cards: a user STRUCT head named like an ambient member-match binder (`struct e`) reproduces the ambient-headname-binder-leak flood at the same json arm spans — the head-arm fix should cover struct heads, not only enum heads.

Faces ruled clean (do not re-probe): tag bool/string/int shadow the primitive atoms legally with no flood; tag ok/err, struct field named none/len/head-name, const none, generic params named str/io_err, lambda and block-local fn binders named like ambient heads/binders (e), for binder named none — all clean, no ambient leak; duplicate gates fire at the user's span for fn/struct/enum/alias/trait redeclarations (int, json, str alias aside — carded), trait show/ord, fields, panic, println; user decls named like ambient CASES (timed_out, not_found as fn/struct/alias/enum-case) do not hijack member-match arms; user case+head same name (enum t { t }) clean; qualified ctor under fn shadow (t::a) clean; import dup rows, unknown member/module crisp DS4019 at the row, pub/pkg/plain legal in scripts, pub(bogus) parses-refuses; block-local fn use-before-decl and trailing-block-before-decl refuse DS2004 at the use span; local fn dup DS2005 in scope; interpolation renders correctly over nested lists, empty list, map of lists, deep nesting, tuple with none, floats dotted in containers, bare none, bytes, quoted strings in containers, member .show(); bare show(...) refusing as a type is correct (trait namespace); mixed list literal refuses correctly, annotated union-element literal works; e07-style missing-show container refusal crisp at the hole; extraction family gates crisp (unwrap_or/ok_or over int, handler param/answer mismatches, ? containment DS2008, ? in closure DS2008); str-over-byte/char/bool holes and the a$b hole spelling run correctly.
