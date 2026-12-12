---
id: check-supertrait-default-body-ds2013
description: A sub-trait default body calling its supertrait's member refuses DS2013 on the unsolved Self variable even when the impl proves both instances
status: open
priority: 2
type: task
tags: [audit, ds-check]
created_at: 2026-12-09T20:16:09.992493677Z
updated_at: 2026-12-09T20:16:09.992493677Z
---
Repro (probes/lane-checkprobe2/c4b_supertrait_default_only.ds): `trait show2 { fn sh(self) -> string }`, `trait rich: show2 { fn richly(self) -> string { self.sh() } }`, `impl show2 for int`, `impl rich for int { }` — `ds check` refuses at the trait declaration itself: `error[DS2013]: no instance of 'show2' for '$Self#202'` at the default body's `self.sh()`. The supertrait clause must license show2's obligation for Self inside rich's own default body; instead the obligation is checked against the bare unsolved Self, no impl satisfies it at the declaration, and the supertrait default-body composition surface is unreachable (a default body over its own trait's members works; only the supertrait hop fails). The impl-side obligation gate is green and crisp: an impl of `rich` whose head lacks the `show2` instance refuses DS2013 naming super and head (c4_supertrait_obligations.ds). The rendered `$Self#202` internal variable spelling is a second wrinkle on the same site. Expected: the supertrait bound proves the obligation inside the sub-trait's default bodies; observed: DS2013 at the declaration against `$Self#202`. Machine-made, 2026-12-10.
