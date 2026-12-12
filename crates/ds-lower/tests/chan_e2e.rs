//! The channel's deinit hook fact end to end: a deinit-carrying payload
//! stages with its claim spent at the send — the hook fact (the payload's
//! synthesized `$deinit`, the sending module's index) rides the minted
//! stamp into the channel, beside the buffer's edge counts, owning no
//! count and no ledger row — and fires at whichever door ends the
//! element's wait in a loss. Delivery keeps today's adopt path (the
//! receiver's own registration owns the hook); a buffered element the
//! channel never delivers fires as the buffer's own death door; a parked
//! sender cut at the cancel fires from the lease sweep; a deadline-cut
//! sender fires from the wake's deregistration. A guarded union member
//! payload rides the guarded stamp — the payload's tag word naming the
//! member at the fire doors, the hook staging the member's own words —
//! so the error arm of the same channel type fires nothing at any door.
//! A claim a second union guards stages one member word per nesting
//! level and the doors test every level's tag word, so a nested union
//! payload fires once on its member arm and never on either error arm.
//! The payload seam is spelling-stable: a member-typed wide payload
//! stages at the send through the payload's union widen in every
//! checker-clean spelling — the inline construction, an un-annotated
//! binding, an annotated one, the captured channel's send included —
//! the claim re-derived from the widened span so the fact carries the
//! member band, while the handle itself copies: a captured channel
//! sends and receives inside one child whatever payload class it
//! carries.

use std::fmt::Write as _;

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::Hash128;
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const ATOMS: &str = concat!(
    "tag int\n",
    "tag string\n",
    "enum io_err {\n",
    "  timed_out\n",
    "}\n",
    "trait Copyable { }\n",
    "enum net_err {\n",
    "  timeout\n",
    "  refused\n",
    "}\n",
    "struct chan[t]\n",
    "extern fn chan_new[t] (cap: int) -> chan[t]\n",
    "extern fn chan_send[t] (ch: chan[t], move x: t) -> ()\n",
    "extern fn chan_recv[t] (ch: chan[t]) -> t | none\n",
    "extern fn chan_send_deadline[t] (ch: chan[t], nanos: int, move x: t) -> () | \
     io_err::timed_out\n",
    "extern fn chan_recv_deadline[t] (ch: chan[t], nanos: int) -> t | io_err::timed_out\n",
    "extern fn println (msg: string) -> ()\n",
    "extern fn str_int (x: int) -> string\n",
    "struct list[t]\n",
    "extern fn list_len[t] (xs: list[t]) -> int\n",
    "extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
    "extern fn cancel[t] (e: t) -> ()\n",
    "\n",
    "impl[t] chan[t] {\n",
    "  fn send (self, move x: t) -> ()\n",
    "  fn recv (self) -> t | none\n",
    "  fn send_deadline (self, nanos: int, move x: t) -> () | io_err::timed_out\n",
    "  fn recv_deadline (self, nanos: int) -> t | io_err::timed_out\n",
    "}\n",
    "\n",
    "struct held: ~Copyable {\n",
    "  id: int\n",
    "  deinit { println(\"dying ${self.id}\") }\n",
    "}\n",
    "\n",
    "struct res: ~Copyable {\n",
    "  id: int\n",
    "  deinit { println(\"res ${self.id} gone\") }\n",
    "}\n",
    "\n",
    "struct oops {\n",
    "  note: string\n",
    "}\n",
    "\n",
    "type outcome = res | oops\n",
    "\n",
);

/// The declared preamble plus one body.
fn source(body: &str) -> String {
    format!("{ATOMS}{body}")
}

/// A payload whose member holds a union of its own: the member's claim
/// crosses the outer union's tag word and the field union's.
const NESTED: &str = concat!(
    "struct pairing {\n",
    "  inner: res | oops\n",
    "}\n",
    "\n",
    "type nested = pairing | oops\n",
    "\n",
);

/// The declared preamble plus the two-guard payload declarations and one
/// body.
fn nested(body: &str) -> String {
    format!("{ATOMS}{NESTED}{body}")
}

/// Runs one source end to end: parse -> check -> lower -> install -> run,
/// asserting the check and the lower are clean so failures are the VM's.
fn run_source(name: &str, src: &str) -> (Vm, Result<FrameAnswer, ds_vm::Trap>) {
    let mut files = Files::new();
    let id = files.add_source("chan_probe.ds", src);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the probe checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lin = ds_check::linearity_check(
        &asts,
        &analyzed.package,
        &analyzed.resolutions,
        &analyzed.decls,
        &analyzed.checked,
    );
    assert!(
        lin.diags.is_empty(),
        "the probe walks linear: {}",
        lin.diags.iter().fold(String::new(), |mut out, diag| {
            let _ = writeln!(out, "{diag:?}");
            out
        })
    );
    let lowered = lower(name, Hash128::compute(src.as_bytes()), &asts, &analyzed)
        .expect("the deinit-carrying send lowers");
    let bytes = ds_mod::write(lowered.module());
    let module = ds_mod::read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    let result = vm.run(name, "main", &[]);
    (vm, result)
}

/// One check refusal: the affine pass refuses the source outright (the
/// consumed spelling's own diagnostic), so no lowering exists to probe.
fn check_refused(src: &str, needle: &str) {
    let mut files = Files::new();
    let id = files.add_source("refusal_probe.ds", src);
    let asts = [parse(&files, id).expect("the probe parses")];
    let (_, lin) = ds_check::linearity::check(&files, &asts);
    let rendered = lin
        .diags
        .iter()
        .map(|diag| human(diag, &files))
        .collect::<String>();
    assert!(
        rendered.contains(needle),
        "the probe refuses at the check: {rendered}"
    );
}

/// One acceptance: the source runs to the expected unit result, prints
/// the golden bytes, and drains the heap (the fired hooks' counts
/// release through the fire doors, the dec-to-alloc pairing balanced).
fn acceptance(name: &str, src: &str, stdout: &str) {
    let (vm, got) = run_source(name, src);
    assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
    assert_eq!(vm.captured_output(), stdout.as_bytes(), "the golden stdout");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// One refusal probe: the source must check clean, and lowering must
/// report the named seam.
fn refused(src: &str, needle: &str) {
    let mut files = Files::new();
    let id = files.add_source("refusal_probe.ds", src);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the probe checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let Err(error) = lower(
        "refusal_probe",
        Hash128::compute(src.as_bytes()),
        &asts,
        &analyzed,
    ) else {
        panic!("the probe refuses at lowering")
    };
    let ds_lower::LowerError::Unsupported { .. } = &error else {
        panic!("the refusal is Unsupported, got {error:?}")
    };
    assert!(
        error.to_string().contains(needle),
        "the refusal names the seam: {error}"
    );
}

/// Delivery: the buffered hand-off answers the receiving binding, whose
/// own registration owns the hook — the deinit fires exactly once, at
/// the receiver's death. The sender's claim spent at the send (the
/// binding's scope end fires nothing), so no second fire ever rides the
/// send path.
#[test]
fn a_delivered_payload_fires_at_the_receivers_death() {
    acceptance(
        "chan_delivered",
        &source(
            r#"
fn main() -> int {
  const ch = chan[held](1)
  const h = held { id: 1 }
  ch.send(h)
  const got = ch.recv()
  match got {
    none => {}
    got => println("got ${got.id}")
  }
  0
}
"#,
        ),
        "got 1\ndying 1\n",
    );
}

/// Buffered delivery beside a never-delivered twin: the delivered
/// element's fact row pops with it (the receiver's registration owns
/// the hook), the unmatched element's fact fires at the channel's own
/// death — one fire each, no second fire riding the buffer.
#[test]
fn a_buffered_element_delivers_and_the_unmatched_one_fires_at_the_buffers_death() {
    acceptance(
        "chan_buffered",
        &source(
            r#"
fn main() -> int {
  const ch = chan[held](2)
  const a = held { id: 1 }
  const b = held { id: 2 }
  ch.send(a)
  ch.send(b)
  const got = ch.recv()
  match got {
    none => {}
    got => println("got ${got.id}")
  }
  0
}
"#,
        ),
        "dying 2\ngot 1\ndying 1\n",
    );
}

/// A buffered element the channel never delivers fires at the channel's
/// own death: the channel binding's last use is the send, so the
/// channel's death door runs at the send's flush and the fire drains at
/// the very next call boundary — the sender's claim spent at the send,
/// the buffer holding only its edge count, the fact firing before those
/// counts release.
#[test]
fn a_never_delivered_element_fires_at_the_channels_death() {
    acceptance(
        "chan_never_delivered",
        &source(
            r#"
fn main() -> int {
  const ch = chan[held](1)
  const h = held { id: 3 }
  ch.send(h)
  println("sent")
  0
}
"#,
        ),
        "dying 3\nsent\n",
    );
}

/// A spent binding's second send refuses at the check: the send's own
/// signature moves the payload, so the walk records the move at the
/// first send and the second store reads the dead binding (DS3001) —
/// the no-second-fact staging is unreachable for the send's own door.
#[test]
fn a_spent_bindings_second_send_refuses_at_the_check() {
    check_refused(
        &source(
            r#"
fn main() -> int {
  const ch = chan[held](2)
  const r = held { id: 1 }
  ch.send(r)
  println("one")
  ch.send(r)
  println("two")
  0
}
"#,
        ),
        "DS3001",
    );
}

/// A buffered payload whose span carries a `Ref` word: the fire door
/// hands the hook its argument span, the synthesized `$deinit` borrows
/// its `self`, so the door spends the drive's argument hand-off itself —
/// the label string dies with the payload and the heap drains.
#[test]
fn a_ref_word_payload_fires_and_releases_its_label_at_the_buffered_death() {
    acceptance(
        "chan_ref_word_payload",
        &source(
            r#"
struct wordy: ~Copyable {
  label: string
  deinit { println("wordy ${self.label}") }
}

fn main() -> int {
  const ch = chan[wordy](1)
  const w = wordy { label: "alpha" }
  ch.send(w)
  println("sent")
  0
}
"#,
        ),
        "wordy alpha\nsent\n",
    );
}

/// A parked sender cut at the cancel fires the kept hook from the lease
/// sweep: the queued span is the innermost value's death, its hook
/// reading objects the drain has not released yet. The canceller's
/// failure unions out through main's return, so the acceptance reads
/// the golden stdout and the heap drain alone.
#[test]
fn a_cut_parked_sender_fires_the_kept_hook() {
    let (vm, got) = run_source(
        "chan_cut_sender",
        &source(
            r#"
fn main() -> int | net_err {
  const ch = chan[held](0)
  const joined = nursery {
    spawn { cancel(timeout) }
    spawn {
      const h = held { id: 7 }
      ch.send(h)
      0
    }
  }
  println("joined ${list_len(joined)}")
  0
}
"#,
        ),
    );
    // the canceller's failure unions out through main's return: the
    // answer is the failure span (the timeout member's tag plus the
    // payload word), the run clean
    assert!(
        matches!(
            &got,
            Ok(FrameAnswer::Words { head, n: 2 }) if head[0] == Value::Tag(1)
        ),
        "the failure span answers: {got:?}"
    );
    assert_eq!(vm.captured_output(), "dying 7\n".as_bytes());
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// The buffered drop never double-fires: a channel whose element
/// delivered keeps no fact (the row popped with the element), so the
/// channel's own death fires nothing extra.
#[test]
fn a_drained_channel_drops_silently() {
    acceptance(
        "chan_drained",
        &source(
            r#"
fn main() -> int {
  const ch = chan[held](1)
  const h = held { id: 5 }
  ch.send(h)
  const got = ch.recv()
  match got {
    none => {}
    got => println("got ${got.id}")
  }
  0
}
"#,
        ),
        "got 5\ndying 5\n",
    );
}

/// Delivery of a guarded member payload: the sent `res | oops` value
/// carries the member arm, the recv's own registration adopts the claim
/// (the guard testing the answer's tag word at the receiver's death),
/// and the hook fires exactly once — the sender's claim spent at the
/// send, so no second fire rides the send path.
#[test]
fn a_guarded_member_payload_fires_once_at_the_receivers_death() {
    acceptance(
        "chan_guarded_delivered",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  const h: outcome = res { id: 1 }
  ch.send(h)
  const got = ch.recv()
  match got {
    none => {}
    res { id } => println("got ${id}")
    oops { note } => println("oops ${note}")
  }
  0
}
"#,
        ),
        "got 1\nres 1 gone\n",
    );
}

/// The error arm of the same channel type never fires: the payload
/// carries the error member, so every door's guard test misses and no
/// hook runs anywhere — the delivery answers the error's own words,
/// the counts releasing at the receiver's scope end.
#[test]
fn an_error_arm_payload_never_fires_any_hook() {
    acceptance(
        "chan_guarded_error_delivered",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  const e: outcome = oops { note: "boom" }
  ch.send(e)
  const got = ch.recv()
  match got {
    none => {}
    res { id } => println("got ${id}")
    oops { note } => println("oops ${note}")
  }
  0
}
"#,
        ),
        "oops boom\n",
    );
}

/// A never-delivered guarded element fires at the channel's own death:
/// the fact's guard test reads the buffered payload's tag word at the
/// fire, so the member arm fires once and the buffer's edge counts
/// release behind the hook.
#[test]
fn a_never_delivered_guarded_element_fires_at_the_channels_death() {
    acceptance(
        "chan_guarded_never_delivered",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  const h: outcome = res { id: 3 }
  ch.send(h)
  println("sent")
  0
}
"#,
        ),
        "res 3 gone\nsent\n",
    );
}

/// A never-delivered error-arm element releases silently: the channel's
/// death door tests the guard, misses, and releases the held edge counts
/// alone — the error's string count dies with its dec, no hook anywhere.
#[test]
fn a_never_delivered_error_arm_releases_silently() {
    acceptance(
        "chan_guarded_error_death",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  const e: outcome = oops { note: "boom" }
  ch.send(e)
  println("sent")
  0
}
"#,
        ),
        "sent\n",
    );
}

/// A parked sender carrying the guarded member arm, cut at the cancel:
/// the lease sweep takes the entry and the teardown drive fires the
/// kept fact once — the guard test reading the queued span's tag word.
#[test]
fn a_cut_parked_sender_fires_the_guarded_hook() {
    let (vm, got) = run_source(
        "chan_guarded_cut_sender",
        &source(
            r#"
fn main() -> int | net_err {
  const ch = chan[outcome](0)
  const joined = nursery {
    spawn { cancel(timeout) }
    spawn {
      const h: outcome = res { id: 7 }
      ch.send(h)
      0
    }
  }
  println("joined ${list_len(joined)}")
  0
}
"#,
        ),
    );
    assert!(
        matches!(
            &got,
            Ok(FrameAnswer::Words { head, n: 2 }) if head[0] == Value::Tag(1)
        ),
        "the failure span answers: {got:?}"
    );
    assert_eq!(vm.captured_output(), "res 7 gone\n".as_bytes());
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A parked sender carrying the error arm, cut at the cancel: the sweep
/// takes the entry, the guard test misses, and no hook fires — the
/// queued span's counts were the parked frame's own, released by the
/// drain.
#[test]
fn a_cut_parked_sender_on_the_error_arm_fires_nothing() {
    let (vm, got) = run_source(
        "chan_guarded_cut_error",
        &source(
            r#"
fn main() -> int | net_err {
  const ch = chan[outcome](0)
  const joined = nursery {
    spawn { cancel(timeout) }
    spawn {
      const e: outcome = oops { note: "boom" }
      ch.send(e)
      0
    }
  }
  println("joined ${list_len(joined)}")
  0
}
"#,
        ),
    );
    assert!(
        matches!(
            &got,
            Ok(FrameAnswer::Words { head, n: 2 }) if head[0] == Value::Tag(1)
        ),
        "the failure span answers: {got:?}"
    );
    assert_eq!(vm.captured_output(), "".as_bytes());
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// The deadline twins' own doors: a `send_deadline` parked on the
/// rendezvous expires at the wheel, the removed entry's fact queuing a
/// fire that drains at the next dispatch boundary — the guard test
/// firing the member arm's hook exactly once — while a deadline send
/// that deposits delivers through the deadline recv's ok answer, the
/// receiver's registration adopting the claim at the widened union.
#[test]
fn a_deadline_cut_sender_fires_and_a_deadline_recv_delivers() {
    acceptance(
        "chan_guarded_deadline",
        &source(
            r#"
fn main() -> int {
  const cut = chan[outcome](0)
  const h: outcome = res { id: 9 }
  cut.send_deadline(50000000, h)
  println("cut")
  const live = chan[outcome](1)
  const m: outcome = res { id: 4 }
  live.send_deadline(5000000000, m)
  const got = live.recv_deadline(5000000000)
  match got {
    res { id } => println("got ${id}")
    oops { note } => println("oops ${note}")
    timed_out => println("never")
  }
  0
}
"#,
        ),
        "res 9 gone\ncut\ngot 4\nres 4 gone\n",
    );
}

/// A payload whose deinit-carrying field sits at the payload base (the
/// payload spans exactly the claimed value): the flat stamp names the
/// whole payload as its argument window, so delivery adopts the claim at
/// the receiver's death and a never-delivered element fires at the
/// channel's death, each exactly once.
#[test]
fn a_payload_field_claim_delivers_and_fires_once() {
    let pair = concat!("struct pair {\n", "  inner: res\n", "}\n", "\n",);
    acceptance(
        "chan_payload_field_delivered",
        &source(&format!(
            "{pair}fn main() -> int {{\n  const ch = chan[pair](1)\n  ch.send(pair {{ inner: res \
             {{ id: 1 }} }})\n  const got = ch.recv()\n  match got {{\n    none => {{}}\n    p => \
             println(\"got ${{p.inner.id}}\")\n  }}\n  0\n}}\n"
        )),
        "got 1\nres 1 gone\n",
    );
    acceptance(
        "chan_payload_field_never_delivered",
        &source(&format!(
            "{pair}fn main() -> int {{\n  const ch = chan[pair](1)\n  ch.send(pair {{ inner: res \
             {{ id: 3 }} }})\n  println(\"sent\")\n  0\n}}\n"
        )),
        "res 3 gone\nsent\n",
    );
}

/// The flat stamp cannot name a claim anchored inside the payload: a
/// payload with a sibling field beside the deinit-carrying one refuses
/// at the send — the guarded stamp's window encoding owns that shape.
#[test]
fn a_nested_channel_payload_claim_refuses() {
    refused(
        &source(
            r#"
struct pair {
  n: int
  inner: res
}

fn main() -> int {
  const ch = chan[pair](1)
  ch.send(pair { n: 7, inner: res { id: 4 } })
  println("sent")
  0
}
"#,
        ),
        "a deinit-carrying payload's nested claim",
    );
}

/// A member-typed wide payload stages at the send through the payload's
/// union widen: the checker types the construction as its member atom,
/// whose span is the payload alone, so the element slot re-spans it into
/// the channel's union span and re-derives the claim there — the
/// construction's claim spends inside the widen, the destination's
/// registration arms the member's anchor. The inline construction and
/// the un-annotated binding stage identically, and the delivered
/// element's hook fires once at the receiver's death.
#[test]
fn a_member_typed_wide_payload_stages_at_the_staging_span() {
    acceptance(
        "chan_member_inline",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  ch.send(res { id: 2 })
  const got = ch.recv()
  match got {
    none => {}
    res { id } => println("got ${id}")
    oops { note } => println("oops ${note}")
  }
  0
}
"#,
        ),
        "got 2\nres 2 gone\n",
    );
    acceptance(
        "chan_member_unannotated",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  const h = res { id: 2 }
  ch.send(h)
  const got = ch.recv()
  match got {
    none => {}
    res { id } => println("got ${id}")
    oops { note } => println("oops ${note}")
  }
  0
}
"#,
        ),
        "got 2\nres 2 gone\n",
    );
}

/// A case construction at the send stages through the same union widen:
/// `gu::picked(..)` types as its case atom, whose span is the payload
/// alone, so the element slot widens it into `chan[gu]`'s span and the
/// minted fact carries the member's guard band. Delivery fires the
/// member's hook exactly once — the same bytes the annotated twin stages.
#[test]
fn a_case_construction_at_the_send_fires_its_hook_once() {
    acceptance(
        "chan_case_construction",
        &source(
            r#"
enum gu { picked(res), empty }

fn main() -> int {
  const ch = chan[gu](1)
  ch.send(gu::picked(res { id: 9 }))
  const got = ch.recv()
  match got {
    none => {}
    picked(r) => println("got ${r.id}")
    empty => println("empty")
  }
  0
}
"#,
        ),
        "got 9\nres 9 gone\n",
    );
}

/// The captured channel's send widens the same way: a spawned child's
/// single use of an outer channel binding rides the capture's own
/// acquire (the non-copyable handle moves into the child), and its
/// inline member payload stages through the union widen — the buffered
/// element's hook fires once at the channel's death.
#[test]
fn a_captured_channel_sends_a_member_payload() {
    acceptance(
        "chan_captured_member",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  const joined = nursery {
    spawn {
      ch.send(res { id: 2 })
      0
    }
  }
  println("joined ${list_len(joined)}")
  0
}
"#,
        ),
        "joined 1\nres 2 gone\n",
    );
}

/// The member payload stages across the send spellings: a `move`
/// parameter's hand-off, a tail-position send, a payload a call answers
/// as the union, and a channel whose element is the payload type itself
/// (no widen). Each fires the hook once at its own death door.
#[test]
fn the_member_payload_stages_across_the_send_spellings() {
    acceptance(
        "chan_move_param",
        &source(
            r#"
fn pass(ch: chan[outcome], move p: outcome) {
  ch.send(p)
}

fn main() -> int {
  const ch = chan[outcome](2)
  const a: outcome = res { id: 1 }
  pass(ch, a)
  const got = ch.recv()
  match got {
    none => {}
    res { id } => println("got ${id}")
    oops { note } => println("oops ${note}")
  }
  0
}
"#,
        ),
        "got 1\nres 1 gone\n",
    );
    acceptance(
        "chan_tail_send",
        &source(
            r#"
fn tail_send(ch: chan[outcome]) -> () {
  ch.send(res { id: 7 })
}

fn main() -> int {
  const ch = chan[outcome](2)
  tail_send(ch)
  const got = ch.recv()
  match got {
    none => {}
    res { id } => println("got ${id}")
    oops { note } => println("oops ${note}")
  }
  0
}
"#,
        ),
        "got 7\nres 7 gone\n",
    );
    acceptance(
        "chan_call_answer",
        &source(
            r#"
fn pick() -> outcome {
  res { id: 5 }
}

fn main() -> int {
  const ch = chan[outcome](2)
  ch.send(pick())
  const got = ch.recv()
  match got {
    none => {}
    res { id } => println("got ${id}")
    oops { note } => println("oops ${note}")
  }
  0
}
"#,
        ),
        "got 5\nres 5 gone\n",
    );
    acceptance(
        "chan_element_literal",
        &source(
            r#"
fn main() -> int {
  const ch = chan[res](2)
  ch.send(res { id: 3 })
  const got = ch.recv()
  match got {
    none => {}
    got => println("got ${got.id}")
  }
  0
}
"#,
        ),
        "got 3\nres 3 gone\n",
    );
}

/// The one-claim belt survives the widen: a payload union carrying
/// several deinit members leaves the send no member's hook to stage, so
/// the widened span reports the ambiguity instead of minting one
/// member's fact for the other.
#[test]
fn a_multi_member_payload_union_refuses_at_the_send() {
    refused(
        &source(
            r"
type outcome2 = res | held | oops

fn main() -> int {
  const ch = chan[outcome2](1)
  ch.send(res { id: 2 })
  0
}
",
        ),
        "the payload's union widen reports several deinit members",
    );
}

/// The captured channel lowers once the payload's place stages: an
/// annotated union binding inside the child stages the guarded stamp
/// from the capture's own acquired handle, and the single use delivers
/// with the hook firing once — the capture discipline, never the send
/// staging, is what the captured spelling adds.
#[test]
fn a_captured_channel_delivers_an_annotated_payload() {
    acceptance(
        "chan_captured_annotated",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  const joined = nursery {
    spawn {
      const h: outcome = res { id: 2 }
      ch.send(h)
      0
    }
  }
  println("joined ${list_len(joined)}")
  0
}
"#,
        ),
        "joined 1\nres 2 gone\n",
    );
}

/// A captured channel's send-then-recv inside one child is the shared-handle
/// shape: `chan[t]` is one `Ref` word into a heap object the fibers share, so
/// the capture copies the handle whatever payload class it carries and the
/// second in-child use stands. The payload class here is the deinit-carrying
/// union staged through an annotated binding — the payload stages through
/// the binding's union widen, and the delivered payload's hook fires once.
#[test]
fn a_captured_channels_send_then_recv_runs_inside_one_child() {
    acceptance(
        "chan_captured_roundtrip",
        &source(
            r#"
fn main() -> int {
  const ch = chan[outcome](1)
  const joined = nursery {
    spawn {
      const h: outcome = res { id: 2 }
      ch.send(h)
      const got = ch.recv()
      match got {
        none => {}
        res { id } => println("got ${id}")
        oops { note } => println("oops ${note}")
      }
      0
    }
  }
  println("joined ${list_len(joined)}")
  0
}
"#,
        ),
        "got 2\nres 2 gone\njoined 1\n",
    );
}

/// A payload type whose member holds a nested union field claims under
/// two guards — the outer member's tag and the field union's own — so
/// the guarded stamp stages one member word per nesting level. The
/// delivery still fires once at the receiver's death, every level's tag
/// word tested at the fire.
#[test]
fn a_nested_union_payload_fires_once_at_the_receivers_death() {
    acceptance(
        "chan_nested_delivered",
        &nested(
            r#"
fn main() -> int {
  const ch = chan[nested](1)
  const u: nested = pairing { inner: res { id: 4 } }
  ch.send(u)
  const got = ch.recv()
  match got {
    none => {}
    pairing { inner } => match inner {
      res { id } => println("got ${id}")
      oops { note } => println("inner oops ${note}")
    }
    oops { note } => println("outer oops ${note}")
  }
  0
}
"#,
        ),
        "got 4\nres 4 gone\n",
    );
}

/// Either error arm of the two-guard payload fires nothing: the outer
/// member's tag word and the inner union's own tag word are both
/// tested at every door, and a miss on either releases the held counts
/// alone. The outer arm never reaches the inner test and the inner arm
/// misses the second level.
#[test]
fn a_nested_union_payloads_error_arms_fire_nothing() {
    acceptance(
        "chan_nested_outer_error",
        &nested(
            r#"
fn main() -> int {
  const ch = chan[nested](1)
  const e: nested = oops { note: "boom" }
  ch.send(e)
  println("sent")
  0
}
"#,
        ),
        "sent\n",
    );
    acceptance(
        "chan_nested_inner_error",
        &nested(
            r#"
fn main() -> int {
  const ch = chan[nested](1)
  const u: nested = pairing { inner: oops { note: "inner" } }
  ch.send(u)
  const got = ch.recv()
  match got {
    none => {}
    pairing { inner } => match inner {
      res { id } => println("got ${id}")
      oops { note } => println("inner oops ${note}")
    }
    oops { note } => println("outer oops ${note}")
  }
  0
}
"#,
        ),
        "inner oops inner\n",
    );
}

/// A never-delivered two-guard element fires at the channel's own death:
/// the buffer's fire door tests both levels and fires the member arm's
/// hook once.
#[test]
fn a_never_delivered_nested_payload_fires_at_the_channels_death() {
    acceptance(
        "chan_nested_never_delivered",
        &nested(
            r#"
fn main() -> int {
  const ch = chan[nested](1)
  const u: nested = pairing { inner: res { id: 3 } }
  ch.send(u)
  println("sent")
  0
}
"#,
        ),
        "res 3 gone\nsent\n",
    );
}

/// A parked sender carrying the two-guard payload, cut at the cancel:
/// the lease sweep takes the entry and the teardown drive fires the kept
/// fact once, both levels' tag words read on the queued span.
#[test]
fn a_cut_parked_sender_fires_the_nested_hook() {
    let (vm, got) = run_source(
        "chan_nested_cut_sender",
        &nested(
            r#"
fn main() -> int | net_err {
  const ch = chan[nested](0)
  const joined = nursery {
    spawn { cancel(timeout) }
    spawn {
      const h: nested = pairing { inner: res { id: 7 } }
      ch.send(h)
      0
    }
  }
  println("joined ${list_len(joined)}")
  0
}
"#,
        ),
    );
    assert!(
        matches!(
            &got,
            Ok(FrameAnswer::Words { head, n: 2 }) if head[0] == Value::Tag(1)
        ),
        "the failure span answers: {got:?}"
    );
    assert_eq!(vm.captured_output(), "res 7 gone\n".as_bytes());
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// The deadline twin of the two-guard payload: the parked send expires
/// at the wheel and the removed entry's fact fires both levels' test
/// once, while a deadline send that deposits delivers through the
/// deadline recv's ok answer.
#[test]
fn a_deadline_cut_sender_fires_the_nested_hook() {
    acceptance(
        "chan_nested_deadline",
        &nested(
            r#"
fn main() -> int {
  const cut = chan[nested](0)
  const h: nested = pairing { inner: res { id: 9 } }
  cut.send_deadline(50000000, h)
  println("cut")
  const live = chan[nested](1)
  const m: nested = pairing { inner: res { id: 4 } }
  live.send_deadline(5000000000, m)
  const got = live.recv_deadline(5000000000)
  match got {
    pairing { inner } => match inner {
      res { id } => println("got ${id}")
      oops { note } => println("inner oops ${note}")
    }
    oops { note } => println("outer oops ${note}")
    timed_out => println("never")
  }
  0
}
"#,
        ),
        "res 9 gone\ncut\ngot 4\nres 4 gone\n",
    );
}
