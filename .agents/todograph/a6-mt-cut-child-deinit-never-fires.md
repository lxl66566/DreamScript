---
id: a6-mt-cut-child-deinit-never-fires
description: The MT cut-child close miss is pre-open containment (the executor shadow-bounces bound externs before the first call, so the handle is never minted), not a lost deinit fire; the true minted-handle cut drain is still unexercised
status: open
priority: 2
type: task
tags: [ffi, handles, multithread-executor]
created_at: 2026-12-02T23:08:03.888875812Z
updated_at: 2026-12-03T04:15:07.520384114Z
---
## Current state (decided 2026-12-03, lane-mc, base 17ff80b5)

The original premise is wrong: a cut child's deinit-carrying FFI handle is not a minted handle whose cut-drain deinit fire is lost under `--multithread-executor` — the handle is never minted on that path. The deciding experiment used a C fixture whose `dsx_open` appends opens.log and exposes `dsx_opens()` (close side: `dsx_close` appends closes.log, `dsx_closes()`), with probes where the cut child is the only `dsx_open` caller (a sibling's bare `cancel` cuts it; the child parks either in a blocking foreign call or in `sleep(nanos)`):

```
fn cut () -> int | net_err {
  const xs = nursery {
    spawn { cancel(net_err::timeout) }
    spawn {
      const h2 = dsx_open()
      dsx_slow(h2.key)   // twin probes park in sleep(80000000)
    }
  }
  1
}

fn main () -> int {
  const r = cut().err((e: net_err) => 0)
  dsx_opens() * 10 + dsx_closes()
}
```

Verdict (9/9 deterministic, both park shapes):

- Sequential: prints 11 — opens=1, closes=1; the cut drain fires the handle's deinit exactly once.
- `--multithread-executor`: prints 0 — opens=0, closes=0, opens.log never created; the `dsx_open` call never executes.
- Control (completing child, no cancel): prints 11 under MT — a bound-extern handle mints and closes fine on the MT path, so only the cut-before-first-call child is affected.
- Original probe_n2 replica (both children open): sequential prints 22 (opens=2, closes=2), MT prints 11 (opens=1, closes=1) — the lone MT open/close pair is the canceller's; the cut child's open never ran. The audit's 2-vs-1 byte difference is pre-open containment, not a fire loss.

So no deinit fire exists to lose on the MT path: a foreign call that never runs mints nothing and leaks nothing. The FFI handle contract holds on both executors as exercised.

## Cause / owning site

`shadow_bounce` returns true for every `Resolved::Bound` under the MT executor's shadow dispatch (`crates/ds-vm/src/vm/site.rs:398`, checked at `crates/ds-vm/src/vm/execute.rs:1608` and `:1830`): a spawn child is preempted home before its first bound extern runs, and the sibling's cancel lands while the child is still pre-open. The cut arm then runs the normal door (`cancel_current` → `teardown_fiber`) with nothing minted — MTDBG instrumentation showed both children shadow-bounce before the first foreign call and the cut arm collects drives=0 because no claims exist, not because a minted handle's fire was dropped.

## Next slice

The true cut-drain path — a MINTED handle cut while parked — is still unexercised under MT. Build a probe where the child first opens the handle (crossing the foreign call, so it mints under MT: the bounce returns home and the host re-drive executes the open), then parks long enough for a delayed sibling's cancel to land (e.g. the canceller sleeps first, the child parks in a slow foreign call or a long `sleep`), and read closes on both executors. If the minted handle's deinit is missing under MT, the loss sits in the claim/queue landing at the cut door (the door itself runs); if it closes, the cut-drain contract holds and this card closes on the containment finding alone.
