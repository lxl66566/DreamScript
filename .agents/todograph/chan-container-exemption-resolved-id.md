---
id: chan-container-exemption-resolved-id
description: The ds-lower chan exemption keys the atom spelling; the stated contract is the resolved ambient declaration id. Reopen when a linked surface can carry chan
status: done
priority: 3
type: task
deps: [checkaudit-member-doors-stringly-table]
tags: [audit, design, ds-check]
assignee: lane-triggers
created_at: 2026-12-04T05:49:17.880342987Z
updated_at: 2026-12-12T05:29:53.735296033Z
done_at: 2026-12-12T05:29:53.735296033Z
---

2026-12-04 (lane-doors): audited for the doors card. ds-lower shape.rs chan_payload reads heap_arg(ty, "chan", 0), which resolves the constructor's declared name through the shared heap-reference word table — the seam the lowerer's container facts own — while the stated contract (ds-check copyable.rs's ambient_handle comparison, indexed by the label's ambient declaration) is the resolved declaration id. A resolved-id re-key (universe.atom_by_name("chan") once per analysis, then TypeId equality) bottoms out at the same spelling and buys no drift protection: the shared table keeps chan local-only (no linked surface can declare it), and a later same-label struct declaration is the duplicate refusal rather than a second constructor. Reopen only when HEAP_REFS lets the chan word cross the linked surface.

2026-12-12 (lane-triggers): the dual-reading witness landed and the card closes under it: ds-cli package.rs the_chan_pool_over_the_linked_http_face_answers_at_both_ambient_readings runs one app — the @std/http module's bindable rows (`percent_decode`, `status_text`; a struct face refuses the cross-package bind DS4021, so `http_req`/`http_route` stay the producer's own) beside the fixture's chan-pool stop over the ambient `chan` — over a @std-declaring root (`std_package_facts` + `std_root_manifest`, http.ds lowering its chan shapes inside the producer's own compile, the consumer seeing no chan word off the link) and over an undeclaring root (`layer_root_manifest`, the merged ambient serving the module row through the implicit @std graph); the two readings answer byte for byte. Every reachable chan spelling keys the heap table and the resolved-id contract at the same ambient constructor: HEAP_REFS keeps chan linked: false (no linked face mints the word), and a same-label struct declaration is the duplicate refusal. No divergence found; closed with evidence.