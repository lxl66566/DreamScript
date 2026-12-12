---
id: stdfurn-stdlib-furniture
description: The net_err enum has no show face (every error print a five-arm match) and bytes has no concat member (body framing round-trips list[byte] one word per byte)
status: done
priority: 3
type: task
tags: [std, net, bytes]
assignee: lane-stdfurn
created_at: 2026-12-11T04:15:49.924586649Z
updated_at: 2026-12-11T04:41:50.409687726Z
done_at: 2026-12-11T04:41:50.409687726Z
---
The stdlib furniture gaps the http-server-surface probe round's residue list names (the card's furniture paragraph, measured frictions in hit order), homed here because no other card owns them precisely (scripting-stdlib-gaps owns the arg parser/map entry/join trio; http-server-surface owns the server face). Two items, one card because each is a small @std/ambient furniture add with no lowering face beyond the one native row the bytes member needs.

1. net_err show: the `net_err` enum (timeout/refused/addr_in_use/reset/net_other{msg}) carried no rendering face, so every error print was a five-arm match (net_connect_run.rs's ERR_ARMS). Interpolating a union directly is a type error (DS2001 multi-word), but the enum's own one-written-head show impl renders the whole value, so the is-narrowed failure interpolates and prints legibly.

2. bytes concat: `bytes` had no concat member, so body framing round-tripped `list[byte]` one word per byte through the bridge pair. A `concat` member over a private native `bytes_concat` seam (one fresh payload allocation, both operands borrowed) matches the string concat member's own routing (the AMBIENT_MEMBER_SEAMS row), the card's own "one native ask".

Survey 2026-12-11 (machine, lane-stdfurn, tree 783f7194): the surface moved past the probe's reading — `bytes` is a native tag behind one counted block (bytes_of/byte_list/byte_at/utf8 bridges, compare/hash), not `list[byte]`, and the checked `byte_at` plus the derive families already ride it; only concat was missing.

## Shape ruling (machine-made, 2026-12-11, lane-stdfurn)

net_err show: a hand `impl show for net_err` in the ambient, mirroring `impl show for bytes`'s own hand-body precedent, NOT `#[derive(show)]`. Measured: the derive renders byte-identically and works through the real pipeline (the derive expansion precedes every real consumer's lowering, and the ambient blob is the precompiled expanded tree), but the raw-tree lower harnesses — ds-stdlib's member_walker/mint_determinism/prng_e2e, ds-pins's kernel_chain plus its three benches and opcode_census example, seven ds-lower e2e files, ds-cli's relocation_gate and nursery_exit_hooks — parse the ambient fresh and lower without the expansion, so one attribute reds ~12 harness files (mint_determinism's parse-and-mark-preexpanded shortcut also debug-asserts against it). The hand body rides the same pure seams the bytes show body does (str_concat, str_show over the quoted floor message — no trapping op, so no `trap` rides a .show() call site's effect row) and answers B6's standing "show is the reporting interface" ruling; the harness lag itself is recorded separately (card derive-ambient-harness-lag).

bytes concat: the private `bytes_concat` extern seam (tail-appended builtin row 133, BUILTIN_TABLE_LEN 134) plus the bodiless `impl bytes { fn concat }` member, routed through ds-lower's AMBIENT_MEMBER_SEAMS row exactly like string's own concat — one fresh counted block, both operands borrowed inside the native, never the bridge pair's word-per-byte round trip.

Landed 2026-12-11 (machine, lane-stdfurn, lane/r13-stdfurn 31c6bf49+eb77b479): both faces, the dense-index pin reseated to 134 entries, the full artifact chain regenerated in order (std identity, ambient ast/dsi, bundle blob/dsi, both dsmods, reference.md), status.md's member enumeration carrying the two spellings. Pins: ds-cli bytes_concat (stdfurn_bytes_concat_identity_empty_and_multi + the built round trip) and net_err_show (stdfurn_net_err_show_renders_refused_legibly over a dead port, stdfurn_net_err_show_renders_timeout_legibly over a silent peer's cut deadline), both suites green with ds-stdlib, ds-vm, ds-lower, ds-check, ds-meta, ds-pkg, ds-lsp green around them.

Residuals: `io_err` carries the same no-show shape (the furniture's io twin — one hand impl over the same seams when a measured demand lands); bytes `index_of`/find stays open on http-server-surface's furniture list (the binary-body framing half this card did not own).
