//! The bounded channel through `ds run`: the source surface — `chan_new(cap)`, the `.send`/`.recv`
//! member spellings, payloads crossing child heaps into the
//! parent-owned buffer — under the CLI's own drive. What the fixtures
//! pin:
//!
//! - park on empty inside a nursery: a spawn that recvs an empty channel parks, a later sibling's
//!   send wakes it, and the received value prints.
//! - park on full: a spawn past the bound parks, the draining sibling refills the freed slot, both
//!   payloads print in order.
//! - a string payload crossing heaps: a child's own-heap string deposits through the foreign-post
//!   funnel and reads back on the parent's drain.
//! - the honest deadlock: a recv with no live sender traps (exit 1, the stall guard's report), the
//!   rendezvous send's own degenerate with it (a parked sender no live fiber serves), the stranded
//!   root rendering the parking call's own position, and a deadlock inside a nursery reporting the
//!   deadlock as the cut's cause at the boundary.
//! - the bound: `chan_new(-1)` traps its named refusal; zero is the rendezvous bound.
//! - the rendezvous (the zero-bound channel): a send parks its staged span until a receive takes it
//!   whole, a receive parks until a send pairs directly — both orders, a multi-word span, and the
//!   answer ordering across a re-parking sender.
//! - multi-word payloads (the collection span seam): a record and a tuple payload cross at the
//!   buffer's element stride, the recv answering the span's words under the ok discriminant; a
//!   parked recv wakes to a multi-word claim, a parked multi-word send refills from the drain, and
//!   a union payload's bare member stages its whole region span.
//! - the deadline twins (the channel send/recv deadlines round): `send_deadline`/`recv_deadline`
//!   bound the wait with the io taxonomy's own `timed_out` loser — a past deadline answering at
//!   once, the win door waking before the deadline with the ok span, the timed-out recv leaving the
//!   next waiter the wake, the timed-out send's staged payload never crossing, a cut loser (the
//!   timer race over a parked deadline send) keeping its deinit and leaving the queue clean — and a
//!   wider element crossing both faces: the deadline send's staged payload, the deadline recv's ok
//!   answer (the buffered read and the win door, the whole span under the ok discriminant).
//! - the lifted deinit seam: a deinit-carrying payload stages with its hook fact — delivery fires
//!   at the receiving binding's death, a never-delivered buffered element at the channel's own
//!   death door, a deadline-cut sender at the wait's loss.
//! - the close face: `close` is the channel's terminal fact — the buffered drain and the staged
//!   senders deliver first, then `recv` answers the `none` miss; a parked receiver wakes at the
//!   close with an element or `none` (the nursery joins); a send after the close refuses; a second
//!   close is the idempotent no-op; the deadline twins answer their cut at once over the closed
//!   channel, `closed` reading the fact.

use std::{env, fs, path::PathBuf, process::Command};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", test_cache());
    command
}

/// A private per-thread script-cache root: spawned runs never read or
/// write a real user cache directory, and the thread's exit removes it.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-chan-cache-")
}

/// Writes `source` to a scratch file and runs it, answering (status,
/// stdout, stderr).
fn run_source(source: &str) -> (std::process::ExitStatus, String, String) {
    let dir = support::guarded_dir("ds-cli-chan-src-");
    let path = dir.join("chan_main.ds");
    fs::write(&path, source).expect("scratch source writes");
    let out = ds().arg("run").arg(&path).output().expect("ds run spawns");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_parked_recv_wakes_through_the_siblings_send() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](1)
  const _ = nursery {
    spawn { println("woke ${ch.recv().unwrap_or(-1)}") }
    spawn { ch.send(42) }
  }
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(
        stdout.contains("woke 42"),
        "the parked receiver printed: {stdout}"
    );
}

#[test]
fn a_parked_sender_refills_from_the_draining_sibling() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](1)
  const _ = nursery {
    spawn {
      ch.send(1)
      ch.send(2)
    }
    spawn {
      const a = ch.recv().unwrap_or(-1)
      const b = ch.recv().unwrap_or(-1)
      println("a=${a} b=${b}")
    }
  }
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(
        stdout.contains("a=1 b=2"),
        "both payloads crossed in order: {stdout}"
    );
}

#[test]
fn a_childs_string_crosses_heaps_into_the_parent_owned_buffer() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[string](1)
  const _ = nursery {
    spawn { ch.send("cross-heap") }
  }
  println(ch.recv().unwrap_or(""))
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(
        stdout.contains("cross-heap"),
        "the foreign payload read back on the drain: {stdout}"
    );
}

#[test]
fn a_recv_with_no_live_sender_traps_the_stall_guard() {
    let (status, _stdout, stderr) = run_source(
        r"fn main() -> int {
  const ch = chan[int](1)
  ch.recv().unwrap_or(0)
}
",
    );
    assert_eq!(status.code(), Some(1), "the deadlock traps: {status}");
    assert!(
        stderr.contains("nothing runnable"),
        "the stall guard reports: {stderr}"
    );
}

#[test]
fn nursery_deadlock_at_the_root_renders_the_parking_site() {
    // the root's own recv parks on an empty channel with no sender: the
    // stall guard traps at the scheduler, and the report anchors the
    // parked root at the parking call's own position — never a stale
    // step-start pc
    let (status, _stdout, stderr) = run_source(
        r"fn main() -> int {
  const ch = chan[int](0)
  ch.recv().unwrap_or(0)
}
",
    );
    assert_eq!(status.code(), Some(1), "the deadlock traps: {status}");
    assert!(
        stderr.contains("nothing runnable"),
        "the stall guard reports: {stderr}"
    );
    assert!(
        stderr.contains("chan_main.ds:3:3"),
        "the stranded root renders its parking site: {stderr}"
    );
    assert!(
        !stderr.contains("at pc 0"),
        "no raw pc stands in for the parking site: {stderr}"
    );
}

#[test]
fn nursery_deadlock_inside_the_block_reports_the_deadlock() {
    // the stall guard raises the block's flag, the parked child cuts,
    // and the boundary answers the cut sentinel — never the clean join
    // answer, whose single word would land in the joiner's
    // reference-classified block value. The report names the deadlock
    // inside the nursery as the cut's cause, never a cancel the
    // script never made
    let (status, _stdout, stderr) = run_source(
        r#"fn main() -> int {
  const xs = nursery {
    spawn {
      const c = chan[int](0)
      c.recv().unwrap_or(0)
    }
    spawn { 41 }
  }
  println("joined ${xs.len()}")
  0
}
"#,
    );
    assert_eq!(status.code(), Some(1), "the cut surfaces: {status}");
    assert!(
        stderr.contains("a nursery ended by its cancel discipline"),
        "the interrupted drive's sentinel reports: {stderr}"
    );
    assert!(
        stderr.contains("deadlock inside the nursery"),
        "the report names the deadlock as the cut's cause: {stderr}"
    );
}

#[test]
fn a_negative_bound_traps_its_named_refusal() {
    let (status, _stdout, stderr) = run_source(
        r"fn main() -> int {
  const ch = chan[int](-1)
  0
}
",
    );
    assert_eq!(status.code(), Some(1), "the bound refuses: {status}");
    assert!(
        stderr.contains("refuses a negative bound"),
        "the refusal names the seam: {stderr}"
    );
}

#[test]
fn a_rendezvous_sender_parks_until_the_sibling_receives() {
    // bound zero: the send parks its staged payload in the channel's
    // own queue, and the later sibling's receive takes it whole — the
    // waking peer the resumer
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](0)
  const _ = nursery {
    spawn { ch.send(41) }
    spawn { println("rendez ${ch.recv().unwrap_or(-1)}") }
  }
  0
}
"#,
    );
    assert!(status.success(), "the rendezvous runs: {stderr}");
    assert!(
        stdout.contains("rendez 41"),
        "the staged payload crossed at the rendezvous: {stdout}"
    );
}

#[test]
fn a_rendezvous_receiver_parks_and_the_sibling_send_pairs_directly() {
    // the other door: the receive parks first, and the send — no
    // buffer room ever — hands its payload straight to the parked
    // receiver
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](0)
  const _ = nursery {
    spawn { println("paired ${ch.recv().unwrap_or(-1)}") }
    spawn { ch.send(77) }
  }
  0
}
"#,
    );
    assert!(status.success(), "the rendezvous runs: {stderr}");
    assert!(
        stdout.contains("paired 77"),
        "the parked receiver woke with the paired payload: {stdout}"
    );
}

#[test]
fn a_rendezvous_answers_in_staged_order_across_a_reparking_sender() {
    // both of the sender's sends park (the fiber re-parks after each
    // wake), and the draining receives answer in staged order — the
    // channel's own queue, FIFO
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](0)
  const _ = nursery {
    spawn {
      ch.send(41)
      ch.send(77)
    }
    spawn { println("drain ${ch.recv().unwrap_or(-1)} ${ch.recv().unwrap_or(-1)}") }
  }
  0
}
"#,
    );
    assert!(status.success(), "the rendezvous runs: {stderr}");
    assert!(
        stdout.contains("drain 41 77"),
        "the staged payloads crossed in park order: {stdout}"
    );
}

#[test]
fn a_rendezvous_record_payload_crosses_whole() {
    // the multi-word span discipline the full-buffer park already
    // owns: the parked send stages its whole record span and the take
    // answers the tag-less total
    let (status, stdout, stderr) = run_source(
        r#"struct pair { a: int, b: int }
fn main() -> int {
  const ch = chan[pair](0)
  const _ = nursery {
    spawn { ch.send(pair { a: 41, b: 59 }) }
    spawn {
      const p = ch.recv().unwrap_or(pair { a: 0, b: 0 })
      println("pair ${p.a} ${p.b}")
    }
  }
  0
}
"#,
    );
    assert!(status.success(), "the multi-word rendezvous runs: {stderr}");
    assert!(
        stdout.contains("pair 41 59"),
        "the staged record span crossed word-for-word: {stdout}"
    );
}

#[test]
fn a_rendezvous_send_with_no_receiver_traps_the_stall_guard() {
    // the rendezvous's own honest degenerate: a send parked on a
    // channel no live fiber serves deadlocks through the stall guard
    // exactly the empty receive's
    let (status, _stdout, stderr) = run_source(
        r"fn main() -> int {
  const ch = chan[int](0)
  ch.send(41)
  0
}
",
    );
    assert_eq!(status.code(), Some(1), "the deadlock traps: {status}");
    assert!(
        stderr.contains("nothing runnable"),
        "the stall guard reports: {stderr}"
    );
}

#[test]
fn the_empty_race_parks_the_rendezvous_answers_channel_into_the_deadlock() {
    // firstof's empty race builds a zero-bound answers channel: the
    // rendezvous bound keeps the construction from trapping, so the one
    // receive parks with no fiber to serve it and the stall guard
    // answers the honest deadlock (the degenerate race)
    let (status, _stdout, stderr) = run_source(
        r"fn main() -> int {
  const x = list[fn() -> int]().firstof().unwrap_or(0)
  x
}
",
    );
    assert_eq!(status.code(), Some(1), "the empty race deadlocks: {status}");
    assert!(
        stderr.contains("nothing runnable"),
        "the stall guard reports: {stderr}"
    );
}

#[test]
fn a_record_payload_crosses_fibers_at_the_element_stride() {
    let (status, stdout, stderr) = run_source(
        r#"struct pair { a: int, b: int }

fn main() -> int {
  const ch = chan[pair](1)
  const _ = nursery {
    spawn { ch.send(pair { a: 3, b: 4 }) }
  }
  const p = ch.recv().unwrap_or(pair { a: 0, b: 0 })
  println("got ${p.a}+${p.b}")
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(
        stdout.contains("got 3+4"),
        "the record payload crossed whole: {stdout}"
    );
}

#[test]
fn a_tuple_payload_crosses_and_destructures() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[(int, string)](1)
  const _ = nursery {
    spawn { ch.send((42, "answer")) }
  }
  const (n, label) = ch.recv().unwrap_or((0, ""))
  println("${label}=${n}")
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(
        stdout.contains("answer=42"),
        "the tuple payload crossed whole: {stdout}"
    );
}

#[test]
fn a_parked_recv_wakes_to_a_multi_word_claim() {
    let (status, stdout, stderr) = run_source(
        r#"struct pair { a: int, b: int }

fn main() -> int {
  const ch = chan[pair](1)
  const _ = nursery {
    spawn {
      const p = ch.recv().unwrap_or(pair { a: 0, b: 0 })
      println("woke ${p.a}+${p.b}")
    }
    spawn { ch.send(pair { a: 5, b: 6 }) }
  }
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(
        stdout.contains("woke 5+6"),
        "the woken recv claimed the whole span: {stdout}"
    );
}

#[test]
fn a_parked_multi_word_send_refills_from_the_drain() {
    let (status, stdout, stderr) = run_source(
        r#"struct pair { a: int, b: int }

fn main() -> int {
  const ch = chan[pair](1)
  const _ = nursery {
    spawn {
      ch.send(pair { a: 1, b: 2 })
      ch.send(pair { a: 3, b: 4 })
    }
    spawn {
      const p = ch.recv().unwrap_or(pair { a: 0, b: 0 })
      const q = ch.recv().unwrap_or(pair { a: 0, b: 0 })
      println("first=${p.a},${p.b} second=${q.a},${q.b}")
    }
  }
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(
        stdout.contains("first=1,2 second=3,4"),
        "both spans crossed in order, the parked one refilled: {stdout}"
    );
}

#[test]
fn a_union_payload_stages_its_whole_member_region() {
    let (status, stdout, stderr) = run_source(
        r#"type slot = int | string

fn main() -> int {
  const ch = chan[slot](2)
  ch.send(11)
  ch.send("twelve")
  const a = ch.recv()
  const b = ch.recv()
  const ok = (a is int && b is string)
  println("ok=${ok}")
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(
        stdout.contains("ok=true"),
        "both members crossed at the union's region span: {stdout}"
    );
}

/// The lifted refusal: a deinit-carrying payload stages with its hook
/// fact — the claim spends at the send (the hook fact rides the minted
/// stamp into the channel) — and the delivered element's hook fires at
/// the receiving binding's death, exactly once.
#[test]
fn a_deinit_carrying_payload_delivers_and_fires_at_the_receivers_death() {
    let (status, stdout, stderr) = run_source(
        r#"struct held: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn main() -> int {
  const ch = chan[held](1)
  const h = held { id: 1 }
  ch.send(h)
  match ch.recv() {
    none => {}
    got => println("got ${got.id}")
  }
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert_eq!(
        stdout, "got 1\nfreed 1\n",
        "the hook fired once, at the receiver's death"
    );
}

/// The never-delivered death: the buffered element's hook fires at the
/// channel's own death door — the sender's claim spent at the send, the
/// buffer holding only its edge count, the fact firing before those
/// counts release.
#[test]
fn a_never_delivered_element_fires_at_the_channels_death() {
    let (status, stdout, stderr) = run_source(
        r#"struct held: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn main() -> int {
  const ch = chan[held](1)
  const h = held { id: 2 }
  ch.send(h)
  println("sent")
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert_eq!(
        stdout, "freed 2\nsent\n",
        "the channel binding's last use is the send, so its death door runs at the send's flush"
    );
}

/// The deadline-cut sender: the wheel answers `timed_out`, the wake's
/// deregistration queues the losing entry's hook fact, and the sender's
/// own next call boundary fires it — the losing value's death never
/// lost to the stale queue entry.
#[test]
fn a_deadline_cut_sender_fires_the_kept_hook() {
    let (status, stdout, stderr) = run_source(
        r#"struct held: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn main() -> int {
  const ch = chan[held](1)
  const fill = held { id: 1 }
  const late = held { id: 9 }
  ch.send(fill)
  ch.send_deadline(50_000_000, late).err((_: timed_out) => 0)
  println("after")
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert!(stdout.contains("after"), "the run completes: {stdout}");
    assert!(
        stdout.contains("freed 1") && stdout.contains("freed 9"),
        "both deaths fire: the delivered filler at its receiver, the deadline loser at the wait's \
         loss: {stdout}"
    );
}

#[test]
fn a_past_deadline_answers_timed_out_at_once() {
    // the deadline bounds only the wait: a servable channel answers the
    // ok span under the same past deadline, a blocked one the failure
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const full = chan[int](1)
  full.send(5)
  const blocked = full.send_deadline(0, 6).err((e) => -1)
  const drained = full.recv_deadline(0).err((e) => -3)
  full.send_deadline(0, 7).err((e) => 0)
  const stocked = full.recv_deadline(0).err((e) => -5)
  const empty = chan[int](1)
  const starved = empty.recv_deadline(0).err((e) => -4)
  println("blocked=${blocked} drained=${drained} stocked=${stocked} starved=${starved}")
  0
}
"#,
    );
    assert!(status.success(), "the at-once answers exit clean: {stderr}");
    assert!(
        stdout.contains("blocked=-1 drained=5 stocked=7 starved=-4"),
        "the past deadline answered each side: {stdout}"
    );
}

#[test]
fn a_deadline_recv_wakes_through_the_win_door_before_its_deadline() {
    // the woken deadline call overlays the two-word ok span at the
    // parked site: the element answers, no failure member
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](1)
  const _ = nursery {
    spawn { println("woke ${ch.recv_deadline(500000000).err((e) => -1)}") }
    spawn { ch.send(7) }
  }
  0
}
"#,
    );
    assert!(status.success(), "the win door exits clean: {stderr}");
    assert!(stdout.contains("woke 7"), "the element answered: {stdout}");
}

#[test]
fn the_timed_out_recv_leaves_the_next_waiter_the_wake() {
    // the loser deregisters from the receiver queue, so the later
    // plain recv still takes the delayed send's wake in order
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](1)
  const _ = nursery {
    spawn { println("loser ${ch.recv_deadline(20000000).err((e) => -1)}") }
    spawn {
      sleep(150000000)
      println("survivor ${ch.recv().unwrap_or(-1)}")
    }
    spawn {
      sleep(250000000)
      ch.send(42)
    }
  }
  0
}
"#,
    );
    assert!(status.success(), "the loser's cut exits clean: {stderr}");
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.is_empty() && *line != "0")
        .collect();
    assert_eq!(
        lines,
        ["loser -1", "survivor 42"],
        "the loser answered the failure span and the survivor took the wake: {stdout}"
    );
}

#[test]
fn the_timed_out_senders_staged_payload_never_crosses() {
    // the loser parks on the full channel staging 11, times out, and a
    // later plain sender's 22 refills the drain in its place
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](1)
  ch.send(5)
  const _ = nursery {
    spawn { println("loser ${ch.send_deadline(20000000, 11).err((e) => -1)}") }
    spawn {
      sleep(150000000)
      ch.send(22)
    }
    spawn {
      sleep(250000000)
      println("drain ${ch.recv().unwrap_or(-1)} ${ch.recv().unwrap_or(-1)}")
    }
  }
  0
}
"#,
    );
    assert!(status.success(), "the drain exits clean: {stderr}");
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.is_empty() && *line != "0")
        .collect();
    assert_eq!(
        lines,
        ["loser -1", "drain 5 22"],
        "the survivor's payload refilled, the loser's 11 never crossed: {stdout}"
    );
}

#[test]
fn a_cut_deadline_loser_keeps_its_deinit_and_leaves_the_queue_clean() {
    // the timer race cuts a sender parked on a deadline send: the kept
    // frame's hook fires at the teardown drain, and the staged entry is
    // gone with the cut — a later rendezvous pair still crosses
    let (status, stdout, stderr) = run_source(
        r#"struct res: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn main() -> () {
  const ch = chan[int](0)
  const held = timeout(20000000, () => {
    const r = res { id: 7 }
    ch.send_deadline(5000000000, r.id).err((e) => 0)
    0
  }).err((e) => -1)
  println("cut ${held}")
  const _ = nursery {
    spawn { ch.send(99) }
    spawn { println("after ${ch.recv().unwrap_or(-1)}") }
  }
}
"#,
    );
    assert!(status.success(), "the cut exits clean: {stderr}");
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.is_empty() && *line != "0")
        .collect();
    assert_eq!(
        lines,
        ["freed 7", "cut -1", "after 99"],
        "the cut loser's deinit fired and the queue pairs the later peers: {stdout}"
    );
}

#[test]
fn the_helper_extraction_propagates_timed_out_through_the_call() {
    // the deadline member composes with `?`, `.err`, and a match arm
    // exactly the timer race's answer shapes
    let (status, stdout, stderr) = run_source(
        r#"fn helper(ch: chan[int], nanos: int) -> int | timed_out {
  ch.recv_deadline(nanos)?
}

fn main() -> () {
  const ch = chan[int](1)
  ch.send(5)
  println("helper ${helper(ch, 0).err((e) => -1)}")
  println("member ${ch.recv_deadline(0).err((e) => -2)}")
  match helper(ch, 0) {
    n => println("match ${n.err((e) => -3)}")
  }
}
"#,
    );
    assert!(
        status.success(),
        "the extraction shapes exit clean: {stderr}"
    );
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.is_empty() && *line != "0")
        .collect();
    assert_eq!(
        lines,
        ["helper 5", "member -2", "match -3"] as [&str; 3],
        "the ok word extracted and the deadline propagated: {stdout}"
    );
}

#[test]
fn a_wider_element_crosses_the_deadline_faces() {
    // the deadline send stages the record's whole span into the buffer,
    // the deadline recv answers it under the ok discriminant (the
    // buffered read), and the past deadline answers the wider union's
    // failure arm
    let (status, stdout, stderr) = run_source(
        r#"struct pair { a: int, b: string }

fn main() -> int {
  const ch = chan[pair](1)
  ch.send_deadline(5000000000, pair { a: 4, b: "by" }).err((e) => 0)
  const p = ch.recv_deadline(5000000000).err((e) => pair { a: 0, b: "" })
  println("got ${p.a} ${p.b}")
  const missed = ch.recv_deadline(0).err((e) => pair { a: -1, b: "miss" })
  println("miss ${missed.a} ${missed.b}")
  0
}
"#,
    );
    assert!(status.success(), "the wider element exits clean: {stderr}");
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.is_empty() && *line != "0")
        .collect();
    assert_eq!(
        lines,
        ["got 4 by", "miss -1 miss"] as [&str; 2],
        "the wider element crossed both deadline faces: {stdout}"
    );
}

#[test]
fn a_wider_element_crosses_the_deadline_recv_win_door() {
    // the parked deadline recv wakes before its deadline: the win door
    // hands the whole element span under the ok discriminant
    let (status, stdout, stderr) = run_source(
        r#"struct pair { a: int, b: string }

fn main() -> int {
  const ch = chan[pair](1)
  const _ = nursery {
    spawn {
      const p = ch.recv_deadline(5000000000).err((e) => pair { a: 0, b: "" })
      println("woke ${p.a} ${p.b}")
    }
    spawn {
      sleep(30000000)
      ch.send(pair { a: 9, b: "win" })
    }
  }
  0
}
"#,
    );
    assert!(status.success(), "the win door exits clean: {stderr}");
    assert!(
        stdout.contains("woke 9 win"),
        "the wider element crossed the win door: {stdout}"
    );
}

/// The deadline twin's lift: a deinit-carrying payload stages with its
/// hook fact through `send_deadline` too — the delivered element fires
/// at the receiving binding's death.
#[test]
fn a_deinit_carrying_payload_delivers_through_the_deadline_send() {
    let (status, stdout, stderr) = run_source(
        r#"struct held: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn main() -> int {
  const ch = chan[held](1)
  const h = held { id: 1 }
  ch.send_deadline(500000000, h).err((e) => 0)
  match ch.recv() {
    none => {}
    got => println("got ${got.id}")
  }
  0
}
"#,
    );
    assert!(status.success(), "the run traps: {stderr}");
    assert_eq!(
        stdout, "got 1\nfreed 1\n",
        "the hook fired once, at the receiver's death"
    );
}

/// The close face: `close` is the channel's terminal fact. The buffered
/// drain serves every element first, then `recv` answers the `none`
/// miss — a drained reader reads the miss exactly when nothing more is
/// coming.
#[test]
fn the_close_drains_the_buffer_then_answers_none() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](2)
  ch.send(5)
  ch.send(7)
  ch.close()
  const a = ch.recv().unwrap_or(-1)
  const b = ch.recv().unwrap_or(-1)
  const c = ch.recv().unwrap_or(-1)
  println("drain ${a} ${b} ${c}")
  0
}
"#,
    );
    assert!(status.success(), "the drain exits clean: {stderr}");
    assert!(
        stdout.contains("drain 5 7 -1"),
        "the buffered elements delivered, then the miss: {stdout}"
    );
}

/// The worker-pool stop (the pair_min shape): two workers park on the
/// rendezvous channel, the pool owner closes after its last send, the
/// close sweep wakes each parked worker with an element or the `none`
/// miss, every worker stops, and the nursery joins — the honest
/// shutdown the plain recv's permanent park could never reach.
#[test]
fn the_close_wakes_the_parked_workers_and_the_pool_joins() {
    let (status, stdout, stderr) = run_source(
        r#"fn worker(ch: chan[int]) -> () {
  while true {
    const h = ch.recv()
    if h is none {
      return
    }
    println("served ${h}")
  }
}

fn main() -> int {
  const ch = chan[int](0)
  const _ = nursery {
    spawn { worker(ch) }
    spawn { worker(ch) }
    ch.send(1)
    ch.send(2)
    ch.close()
  }
  println("joined")
  0
}
"#,
    );
    assert!(status.success(), "the pool joins clean: {stderr}");
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(
        lines.last(),
        Some(&"joined"),
        "the nursery joined after the workers stopped: {stdout}"
    );
    assert_eq!(lines.len(), 3, "each worker served exactly one: {stdout}");
    assert!(
        stdout.contains("served 1") && stdout.contains("served 2"),
        "both payloads crossed before the stop: {stdout}"
    );
}

/// A send landed after the close refuses: the run names the refusal,
/// the staged payload's fact firing at it.
#[test]
fn a_send_after_the_close_refuses() {
    let (status, _stdout, stderr) = run_source(
        r"fn main() -> int {
  const ch = chan[int](1)
  ch.close()
  ch.send(1)
  0
}
",
    );
    assert_eq!(status.code(), Some(1), "the refusal traps: {status}");
    assert!(
        stderr.contains("a send landed on a closed channel"),
        "the refusal names the terminal fact: {stderr}"
    );
}

/// The second close is the idempotent no-op the shared handle's copies
/// observe, and `closed` reads the fact.
#[test]
fn a_double_close_is_the_idempotent_no_op() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](1)
  ch.close()
  const again = ch.close()
  again
  println("closed ${ch.closed()}")
  0
}
"#,
    );
    assert!(status.success(), "the double close exits clean: {stderr}");
    assert!(
        stdout.contains("closed true"),
        "the fact reads through the handle copy: {stdout}"
    );
}

/// The deadline twins answer their cut at once over the closed and
/// drained channel — no park, the cut class standing in for the close
/// the deadline union cannot name — and `closed` is the discriminator
/// a polling worker reads between cuts.
#[test]
fn the_deadline_twins_answer_their_cut_at_once_over_the_closed_channel() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> int {
  const ch = chan[int](1)
  ch.close()
  const got = ch.recv_deadline(5000000000).err((_: timed_out) => -1)
  const sent = ch.send_deadline(5000000000, 5)
  println("cut ${got} refused=${sent is timed_out} closed=${ch.closed()}")
  0
}
"#,
    );
    assert!(status.success(), "the cut answers exit clean: {stderr}");
    assert!(
        stdout.contains("cut -1 refused=true closed=true"),
        "both twins answered at once over the closed channel: {stdout}"
    );
}
