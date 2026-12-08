---
id: link-bare-case-labels
description: Bare case labels over a linked enum refuse DS2004+DS2002 dupes at the consumer; only qualified spellings cross, bare unit arms resolve
status: done
priority: 2
type: task
tags: [link, diag]
assignee: lane-barecase
created_at: 2026-12-07T22:02:23.140428811Z
updated_at: 2026-12-07T23:05:46.1429946Z
done_at: 2026-12-07T23:05:46.1429946Z
---
Minimal repro: probes/lane-linkprobe/a1-tags-ok/bare-labels-adv (app imports @tagkit's `shake` enum; producer in ../tagkit, worktree r1-docs, ds built 2026-12-08). Land copy tracked at probes/lane-barecase/a1-bare-labels (worktree nonecase, lane/r1-barecase).

Observed at the consumer over a LINKED enum: bare struct-payload pattern `boom { code, msg }` refuses DS2004 unknown pattern; bare construction `boom(code: 3, msg: "x")` refuses DS2004 unknown name + DS2002 not-a-value (two diagnostics per site); bare unit value `fine` in a typed argument refuses DS2004+DS2002 with a self-referential note ("did you mean `fine`? replace with `fine` at <same span>"). 5 diagnostics for 3 spellings. The same three spellings check clean in one file (ds check solo, exit 0). Bare unit labels DO resolve type-directed in match arms over the linked scrutinee (`fine => 0` clean, probes/lane-linkprobe/a3-tagmatch-adv) — the inconsistency is the face: arm-position bare unit resolves while value/constructor/pattern bare spellings refuse, and the qualified spellings (shake::boom { code, msg }, shake::boom(code: 3, msg: "x"), tree::leaf) all serve.

Expected: either the type-directed bare-label resolution that serves arms extends to the other positions over a linked head's own cases, or the refusal is one truthful diagnostic per site (and the did-you-mean note never names its own span). rev-qualified-case-ctor landed the qualified side 2026-12-01 with the note "bare case labels work wherever the faces need them" — this probe shows the bare side does not hold at consumers.

Ruling (machine-made, 2026-12-08, lane-barecase): the bare label resolves through the import-bound enum's registered case defs — mirroring the qualified rule's reach — so a consumer that imported the enum spells its cases bare exactly like a local enum's. The resolver route (`linked_case_label`) reads the foreign case def keyed by name, gated on kind Case, `pub` visibility, the case fact naming its head, and the head name being THIS file's import binding bound to the enum def; it sits last in every bare-name chain (locals, the package's value/type/case namespaces, import selections, module aliases all answer first), so a consumer-local declaration shadows the imported one by the ordinary priority. A name that resolves to NO bound enum's case keeps the existing unknown-name/duplicate refusals with their honest spans (no flood). The self-referential did-you-mean note is gone at the source: `nearest` never suggests the written name itself.

Shadowing order verified: a consumer-local fn of the same label wins by namespace priority (pinned green); a consumer-local case label of the same name is a collision the one-label rule already governs at the registration gate — the linked enum refuses its bind at the import row (DS4028), never silently claiming both families (pinned).

Landed (37c48a2f, fix(ds-check): a linked enum's bare case label resolves through the import): resolver route at the four bare sites — value use, call form, pattern path, type position (`is` label) — plus the bare brace-construction head, so the checker's cross-spelling refusal keeps parity with the qualified form; pins in crates/ds-check/tests/bare_case_link.rs (7): bare value/call/brace-arm/unit-arm/is green through the import, local fn shadow, local case collision DS4028, missing label DS2004+DS2002 without a self-note, unimported enum refuses at the user span, pub(pkg) case keeps the refusal, foreign family's label refuses. End-to-end `ds run` green on the a1 probe (qualified sibling stays green; a3's bare unit arm unchanged). Suite: 1640/1644 in ds-check+ds-cli; the 4 failures (ambient/std dsmod artifact drift) are pre-existing at the lane base cceddbce and fixed upstream by 42f2ebc0, which regenerates the embedded artifacts.
