---
id: chan-stop-shutdown-hole
description: "Workers parked forever on chan.recv() block the nursery join: no chan close/stop primitive exists (machine ruling 2026-12-11, record only)"
status: done
priority: 1
type: task
deps: [net-fanout-stall-guard]
tags: [net, concurrency, scheduler]
created_at: 2026-12-11T03:38:18.280649016Z
updated_at: 2026-12-12T19:44:12.862105035Z
done_at: 2026-12-12T19:44:12.862105035Z
---
Machine-made ruling (2026-12-11, lane-stall, record only): a worker fiber permanently parked on `chan.recv()` blocks the nursery join at scope exit — the join drive answers `a fiber cancelled its nursery and never resumed` and the run dies. A long-lived server has no honest way to stop its worker pool: no chan close/stop primitive, no select over recv+stop. Repro: `/tmp/httpd-lane/pair_min.ds` (ports 18486/18487) — after the holder fiber and the handoffs complete, the worker stays parked on the rendezvous chan's recv and the final join traps; the trace shows waits=timers=ready=io_int=0 with the worker `WorldParked`, the chan park invisible to the scheduler's wake analysis by design. The pin `stall_an_idle_keepalive_eof_leaves_the_pool_live_for_the_next_handoff` works around the hole the only way the surface allows today: a bounded worker loop. A chan close/stop primitive (or a documented recv_deadline polling discipline) is not decided; nothing landed this round.
