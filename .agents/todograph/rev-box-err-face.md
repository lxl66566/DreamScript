---
id: rev-box-err-face
description: "The error box face at a std-declaring root: any_err alias chain over the payloaded floor tags plus the entering call, and the datetime binding pin"
status: in_progress
priority: 1
type: task
tags: [M7, linking]
assignee: lane-b4
created_at: 2026-11-29T22:41:06.220461862Z
updated_at: 2026-11-29T22:48:06.578933864Z
---
Residual of 172's item 4 after rev-slice-c: box_err and any_err still refuse DS4021 at a std-declaring root because their surface entries carry no type fact — the alias chain over the payloaded floor tags needs the alias mechanism to cross facts for payloaded atoms (rev-slice-a made the tags themselves cross as PayloadedTag; the alias row over them is the missing piece), then the box's entering call and its impl rows become reachable. Scope: teach alias_fact to compose over PayloadedTag members (or record the payloaded composition the checker already solves locally), pin box_err/any_err binding and the entering call at a std root, and add the small pin that the datetime face binds at a std root (it empirically does since the shared identity landed, untested). Then close 172.
