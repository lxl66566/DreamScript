---
id: net-fanout-stall-guard
description: Keep-alive FATAL traced to the probe source's unchecked EOF empty string (stack overflow, nursery cut, honest deadlock); the receiver miscount is disproven
status: done
priority: 1
type: task
tags: [net, concurrency, scheduler]
assignee: lane-stall
created_at: 2026-12-10T22:34:07.819210625Z
updated_at: 2026-12-11T03:38:18.280649016Z
done_at: 2026-12-11T03:38:18.280649016Z
---
Found by the 2026-12-11 http-server-surface probe (lane-httpd, tree d65baa9c, artifacts `/tmp/httpd-lane/`, repro `httpd.ds` + curl). Root cause corrected 2026-12-11 by lane-stall (machine-verified, full-chain trace preserved at `/tmp/httpd-lane/probes-stall/stall-trace2.log`).

1. The original premise — the guard's wake analysis misses a chan receiver beside an armed recv_deadline — is disproven (machine finding, 2026-12-11). Chan send/recv pairing walks the heap waiter queue (`chan_send_paired` → `chan_live_receiver` → `wake_chan_waiter`) and never consults the reactor or the scheduler's timers; the decisive probe `/tmp/httpd-lane/pair_min.ds` (ports 18486/18487) and the landed pin `stall_chan_send_pairs_with_a_parked_receiver_beside_an_armed_recv_deadline` (`crates/ds-cli/tests/stall_chan_pairing_run.rs`) both show rendezvous sends pairing cleanly with a parked `chan.recv()` while a holder fiber sits on an armed recv_deadline, the guard silent. The verified FATAL chain: an idle keep-alive worker parked in the `read_head` recursion eats the peer's EOF, the EOF contract answers the empty string (`more` with `byte_len()==0`, `probes-stall/eof_min.ds`), the probe's `recv_text` never checks `byte_len()==0`, the recursion grows frames until `Trap::StackOverflow`, `trap_child` raises the nursery cancel flag (the documented discipline: a child dying trapped raises the cancel flag for the rest), the remaining chan-parked workers are cut (`ChildOutcome::Cancelled`), and main's later `conns.send(h)` parks as an invisible chan sender with waits=timers=ready=io_int=0 — an honest `Trap::SchedulerDeadlock`. The fix lives in the probe source: `/tmp/httpd-lane/httpd.ds`'s `recv_text` treats a zero-length read as terminal (answers none); re-verified end to end — curl#1 `/hello` answers, curl#2 answers, the process stays alive, no guard fires. The VM scheduler carries no bug per this evidence; no VM patch landed. Open question for the author (not decided, no card opened): if EOF needs a more explicit signal (an own eof member instead of the empty string), that is a language ruling to open separately.

2. Shutdown hole — machine-made ruling (2026-12-11, record only, no primitive this round): a worker permanently parked on `chan.recv()` blocks the nursery join at scope exit (`a fiber cancelled its nursery and never resumed`); a long-lived server has no honest way to stop its worker pool — no chan close/stop primitive, no select over recv+stop. Recorded as the open todo `chan-stop-shutdown-hole`; the primitive is not decided and nothing landed.

3. The check/lower divergence found on the way (`is`-narrowing on a loop-carried union inside a while body passes `ds check` but refuses to lower, DS4009) is homed on `tail-borrow-refusal` (the same DS4009 class for server-shaped functions); the loop-carried-union repro detail was appended to that card.

Landing (2026-12-11, lane-stall): the probe fix double-curl green over the clean build, the two pins in `crates/ds-cli/tests/stall_chan_pairing_run.rs` green (nextest filter `test(stall)`), `net_deadline_run.rs` and the vm net/chan scheduler suites green, all debug instrumentation removed from the tree, branch `lane/r12-stall` commit f178b2e9 on top of main 17b6b772.
