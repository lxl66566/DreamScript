---
id: rev-box-err-face
description: "The error box face at a std-declaring root: any_err alias chain over the payloaded floor tags plus the entering call, and the datetime binding pin"
status: done
priority: 1
type: task
tags: [M7, linking]
assignee: lane-b4
created_at: 2026-11-29T22:41:06.220461862Z
updated_at: 2026-11-29T23:12:11.21967976Z
done_at: 2026-11-29T23:12:11.212412637Z
---
Residual of 172's item 4 after rev-slice-c: box_err and any_err still refuse DS4021 at a std-declaring root because their surface entries carry no type fact — the alias chain over the payloaded floor tags needs the alias mechanism to cross facts for payloaded atoms (rev-slice-a made the tags themselves cross as PayloadedTag; the alias row over them is the missing piece), then the box's entering call and its impl rows become reachable. Scope: teach alias_fact to compose over PayloadedTag members (or record the payloaded composition the checker already solves locally), pin box_err/any_err binding and the entering call at a std root, and add the small pin that the datetime face binds at a std root (it empirically does since the shared identity landed, untested). Then close 172.
Landed (lane/box-err, 042e57a9 rebased): no new row was needed, two gates were stricter than the resolution they feed. The producer's named_name file gate silently fact-lessed every Named reference crossing a member boundary, so any_err's alias fact and box_err's payload spelled nothing; the gate is dropped with the eligible set still excluding ambient defs and foreign defs keeping their re-export gate. The consumer's Named resolution now falls back to the shared records before forcing a mint. The box face binds at script and package roots with the entering call served, payload extraction, ?-routing, and warm pins; the datetime face pin landed. Adjudication on the open question: the general producer relaxation is accepted as the honest semantics, facts referencing a sibling member's eligible declaration should cross, the old silence was an accident, and it is recorded in the pitfalls. 1198/1198. Item 172 closed below.