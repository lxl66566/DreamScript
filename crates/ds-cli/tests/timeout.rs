//! The timer race through `ds run`: the deadline is an answered failure — the io taxonomy's
//! own `timed_out` member riding the classed fallible native span —
//! so `?` and `.err` extract it and every race exits 0, the timeout
//! trap retired. What the fixtures pin:
//!
//! - the real deadline: a parked racer cut at its deadline, the `.err` fallback answering, the
//!   racer's own line absent.
//! - the past deadline: `timeout(0, ...)` answers the failure at once, no racer line.
//! - a looping racer that parks each iteration is cut at its deadline, and so is a never-parking
//!   one: the interpreter's back-edge deadline poll answers where no wheel door reaches.
//! - the cut racer's kept deinits fire at the teardown drain in the scope-exit order.
//! - the answer shapes: a string answer adopted whole off the overlay word; a `?`-propagating
//!   helper whose tail rides the operand's own union.
//! - the racer's own nursery: a thunk joining a block nursery is cut with its slow child, the
//!   child's line staying absent; the racer's own `cancel` crosses the block boundary as the
//!   payloaded cut, and a sibling's `cancel` cuts the racer with its deinit firing while the block
//!   answers the sibling's tag.
//! - a racer parked on an empty channel cut at the deadline; a nested race answering inside the
//!   outer deadline.
//! - the wider answer spans crossing whole: a two-field record winner (a `Ref` word beside a
//!   scalar), a tuple winner, and a multi-atom winner (the racer's own enum span adopting into the
//!   call's result union verbatim); the deadline arm answering over the wider union with the cut
//!   loser's kept deinit firing.
//! - the multi-atom answer carrying a deinit member adopts across the race, the hook firing once at
//!   the caller's arm; a plain deinit answer type and a bare tail call to the race refuse at the
//!   call's lowering with DS4009.
//! - `.err` over the adopted multi-atom union keeps the kept deinit member's words and claim under
//!   both kept spellings (the two-kept-member re-span arms and the collapsed single-member read),
//!   `.ok` keeps the mirror, and the two doors answer over the adopted union: the win door's kept
//!   member and the deadline door's handler answer each read their own field with the hook once.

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
    support::shared_dir("ds-cli-timeout-cache-")
}

/// Writes `source` to a scratch file and runs it, answering (status,
/// stdout, stderr).
fn run_source(source: &str) -> (std::process::ExitStatus, String, String) {
    let dir = support::guarded_dir("ds-cli-timeout-src-");
    let path = dir.join("timeout_main.ds");
    fs::write(&path, source).expect("scratch source writes");
    let out = ds().arg("run").arg(&path).output().expect("ds run spawns");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_real_deadline_cuts_a_parked_racer_and_the_err_fallback_answers() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const held = timeout(20000000) {
    sleep(2000000000)
    println("racer ran on")
    9
  }.err((e) => -1)
  println("cut ${held}")
}
"#,
    );
    assert!(
        status.success(),
        "the handled deadline exits clean: {stderr}"
    );
    assert!(stdout.contains("cut -1"), "the fallback answered: {stdout}");
    assert!(
        !stdout.contains("racer ran on"),
        "the racer never ran: {stdout}"
    );
}

#[test]
fn the_past_deadline_answers_at_once_with_no_racer() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const at_once = timeout(0) {
    println("racer ran")
    9
  }.err((e) => -1)
  println("at once ${at_once}")
}
"#,
    );
    assert!(
        status.success(),
        "the at-once deadline exits clean: {stderr}"
    );
    assert!(
        stdout.contains("at once -1"),
        "the failure answered at once: {stdout}"
    );
    assert!(!stdout.contains("racer ran"), "no racer ever ran: {stdout}");
}

#[test]
fn the_deadline_cuts_a_parking_looper() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const held = timeout(20000000) {
    var j = 0
    while j < 100000000 {
      j += 1
      sleep(1)
    }
    j
  }.err((e) => -1)
  println("cut ${held}")
}
"#,
    );
    assert!(status.success(), "the looper's cut exits clean: {stderr}");
    assert!(
        stdout.contains("cut -1"),
        "the parking looper was cut: {stdout}"
    );
}

#[test]
fn the_deadline_cuts_a_never_parking_looper() {
    // a body that never parks: the wheel fires only when no fiber is
    // runnable, so the cut answers through the interpreter's back-edge
    // deadline poll (the drive never spins past its own deadline)
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const held = timeout(20000000) {
    var j = 0
    while j >= 0 {
      j += 1
    }
    j
  }.err((e) => -1)
  println("cut ${held}")
}
"#,
    );
    assert!(status.success(), "the spinner's cut exits clean: {stderr}");
    assert!(
        stdout.contains("cut -1"),
        "the never-parking looper was cut: {stdout}"
    );
}

#[test]
fn the_cut_racer_drops_its_kept_values_innermost_first() {
    let (status, stdout, stderr) = run_source(
        r#"struct res: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn main() -> () {
  const held = timeout(20000000) {
    const outer = res { id: 2 }
    const inner = res { id: 3 }
    sleep(2000000000)
    println("racer ran on")
    outer.id + inner.id
  }.err((e) => -1)
  println("cut ${held}")
}
"#,
    );
    assert!(status.success(), "the teardown drain exits clean: {stderr}");
    assert!(
        stdout.contains("cut -1"),
        "the cut racer answered the fallback: {stdout}"
    );
    let freed = stdout
        .lines()
        .filter(|line| line.starts_with("freed "))
        .collect::<Vec<_>>();
    assert_eq!(
        freed,
        ["freed 2", "freed 3"],
        "the cut racer's kept values dropped in the scope-exit order: {stdout}"
    );
}

#[test]
fn the_answer_shapes_adopt_a_string_and_a_helper_propagates() {
    let (status, stdout, stderr) = run_source(
        r#"fn helper() -> int | timed_out {
  timeout(500000000, () => 5)?
}

fn main() -> () {
  const held = timeout(500000000, () => "owned").err((e) => "cut")
  println("held ${held}")
  println("helper ${helper().err((e) => -1)}")
}
"#,
    );
    assert!(status.success(), "the answer shapes exit clean: {stderr}");
    assert!(
        stdout.contains("held owned") && stdout.contains("helper 5"),
        "the string adopted and the helper's `?` answered: {stdout}"
    );
}

#[test]
fn the_racers_own_nursery_is_torn_down_at_the_cut() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const held = timeout(20000000) {
    nursery {
      spawn {
        sleep(10000000)
        println("child quick")
      }
      spawn {
        sleep(2000000000)
        println("child never")
      }
    }
  }.err((e) => -1)
  println("cut ${held}")
}
"#,
    );
    assert!(
        status.success(),
        "the racer's teardown exits clean: {stderr}"
    );
    assert!(stdout.contains("cut -1"), "the racer was cut: {stdout}");
    assert!(
        !stdout.contains("child never"),
        "the slow child never ran on: {stdout}"
    );
}

#[test]
fn the_racers_cancel_crosses_the_block_boundary() {
    let (status, stdout, stderr) = run_source(
        r#"tag bail

fn thunk() -> bail {
  cancel(bail)
  bail
}

fn raced() -> bail | int {
  const ys = nursery {
    spawn {
      const v = timeout(500000000, thunk).err((e) => 0)
      println("race answered ${v}")
    }
  }
  ys.len()
}

fn main() -> () {
  match raced() {
    bail => println("racer cancelled")
    n => println("won ${n}")
  }
}
"#,
    );
    assert!(status.success(), "the racer's cancel exits clean: {stderr}");
    assert!(
        stdout.contains("racer cancelled"),
        "the racer's own cancel crossed the block boundary as the payloaded cut: {stdout}"
    );
}

#[test]
fn the_sibling_cancel_cuts_the_racer_and_fires_its_deinit() {
    let (status, stdout, stderr) = run_source(
        r#"struct res: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

tag bail

fn main() -> () {
  match raced() {
    bail => println("owner cancelled")
    n => println("won ${n}")
  }
}

fn raced() -> bail | int {
  const ys = nursery {
    spawn {
      timeout(500000000, () => {
        const held = res { id: 2 }
        sleep(5000000000)
        println("racer ran on")
        held.id
      }).err((e) => 0)
    }
    spawn {
      sleep(30000000)
      cancel(bail)
    }
  }
  ys.len()
}
"#,
    );
    assert!(status.success(), "the sibling cancel exits clean: {stderr}");
    assert!(
        stdout.contains("owner cancelled"),
        "the block answered the sibling's tag: {stdout}"
    );
    assert!(
        stdout.contains("freed 2"),
        "the cut racer's deinit fired: {stdout}"
    );
    assert!(
        !stdout.contains("racer ran on"),
        "the racer never ran on: {stdout}"
    );
}

#[test]
fn a_racer_parked_on_an_empty_channel_is_cut_at_the_deadline() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const ch = chan[int](1)
  const held = timeout(20000000, () => ch.recv().unwrap_or(-1)).err((e) => -1)
  println("cut ${held}")
}
"#,
    );
    assert!(status.success(), "the parked racer exits clean: {stderr}");
    assert!(
        stdout.contains("cut -1"),
        "the chan-parked racer was cut: {stdout}"
    );
}

#[test]
fn the_nested_race_answers_inside_the_outer_deadline() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const held = timeout(500000000, () => {
    timeout(500000000, () => {
      sleep(10000000)
      7
    }).err((e) => 0)
  }).err((e) => -1)
  println("nested ${held}")
}
"#,
    );
    assert!(status.success(), "the nested race exits clean: {stderr}");
    assert!(
        stdout.contains("nested 7"),
        "the inner race answered inside the outer deadline: {stdout}"
    );
}

#[test]
fn a_wider_answer_crosses_whole_off_the_winner() {
    // the winner's whole answer span rides the ok discriminant: the
    // record's `Ref` word claims across to the caller beside its scalar
    let (status, stdout, stderr) = run_source(
        r#"struct wide { a: string, b: int }

fn widened() -> wide {
  wide { a: "hey", b: 42 }
}

fn main() -> () {
  const held = timeout(500000000, widened).err((e) => wide { a: "", b: 0 })
  println("w ${held.a} ${held.b}")
}
"#,
    );
    assert!(status.success(), "the wider answer exits clean: {stderr}");
    assert!(
        stdout.contains("w hey 42"),
        "the record winner crossed whole: {stdout}"
    );
}

#[test]
fn a_tuple_winner_crosses_whole() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const held = timeout(500000000, () => (7, "seven")).err((e) => (0, "none"))
  const (n, s) = held
  println("t ${n} ${s}")
}
"#,
    );
    assert!(status.success(), "the tuple winner exits clean: {stderr}");
    assert!(
        stdout.contains("t 7 seven"),
        "the tuple winner crossed whole: {stdout}"
    );
}

#[test]
fn a_multi_atom_winner_adopts_its_enum_span_verbatim() {
    // the racer answers its own enum value, whose tag-and-region layout
    // the call's result union shares member for member, so the whole
    // span adopts with no re-span. The second case spells `txt`, not
    // `text`: the std raw-text face trait owns that name in the merged
    // ambient, and a same-named case refuses with DS2005
    let (status, stdout, stderr) = run_source(
        r#"enum shaped { num { n: int }, txt { s: string } }

fn pick() -> shaped {
  num(7)
}

fn main() -> () {
  const held = timeout(500000000, pick)
  match held {
    num(n) => println("num ${n}")
    txt(s) => println("txt ${s}")
    timed_out => println("timeout")
  }
}
"#,
    );
    assert!(
        status.success(),
        "the multi-atom winner exits clean: {stderr}"
    );
    assert!(
        stdout.contains("num 7"),
        "the enum winner adopted verbatim: {stdout}"
    );
}

#[test]
fn the_deadline_arm_answers_over_a_wider_union_with_the_losers_deinit_firing() {
    // the cut loser's kept deinit fires while the call's wider union
    // takes the failure span: the fallback answers, the winner type's
    // dead words staying behind the tag
    let (status, stdout, stderr) = run_source(
        r#"struct res: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

struct wide { a: string, b: int }

fn main() -> () {
  const held = timeout(20000000, () => {
    const r = res { id: 3 }
    sleep(2000000000)
    println("racer ran on")
    wide { a: "late", b: 0 }
  }).err((e) => wide { a: "cut", b: -1 })
  println("w ${held.a} ${held.b}")
}
"#,
    );
    assert!(
        status.success(),
        "the wider deadline arm exits clean: {stderr}"
    );
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.is_empty() && *line != "0")
        .collect();
    assert_eq!(
        lines,
        ["freed 3", "w cut -1"] as [&str; 2],
        "the loser's deinit fired and the fallback answered over the wider union: {stdout}"
    );
}

/// A single-atom deinit-carrying answer crosses the race: the racer's own
/// exit spends the claim with the words, the join's registration arms the
/// receiver's hook, and the un-taken arm's fallback never lives.
#[test]
fn a_deinit_carrying_answer_crosses_the_race() {
    let (status, stdout, stderr) = run_source(
        r#"struct held: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn widened() -> held {
  held { id: 1 }
}

fn main() -> () {
  const got = timeout(500000000, widened).err((e) => held { id: 0 })
  println("g ${got.id}")
}
"#,
    );
    assert!(
        status.success(),
        "the deinit-carrying answer lowers: {stderr}"
    );
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        ["freed 1", "g 1"] as [&str; 2],
        "the winner's hook fired once and the un-taken arm's fallback never lived: {stdout}"
    );
}

/// A multi-atom answer carrying a deinit member adopts across the race:
/// the winner's own tagged span copies verbatim, the hand-off carried
/// its claim, and the hook fires once at the caller's arm.
#[test]
fn a_guarded_multi_atom_answer_adopts_across_the_race() {
    let (status, stdout, stderr) = run_source(
        r#"struct held: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn widened() -> held | string {
  held { id: 1 }
}

fn main() -> () {
  const got = timeout(500000000, widened)
  match got {
    timed_out => println("cut")
    held { id } => println("held ${id}")
    s => println("g ${s}")
  }
  println("end")
}
"#,
    );
    assert!(status.success(), "the adopted answer exits clean: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        ["held 1", "freed 1", "end"] as [&str; 3],
        "the winner's member adopted and the hook fired once at the arm: {stdout}"
    );
}

#[test]
fn the_bare_tail_call_refuses_at_the_calls_lowering() {
    let (status, stdout, stderr) = run_source(
        r#"fn quick() -> int {
  41
}

fn tailed(nanos: int) -> int | timed_out {
  timeout(nanos, quick)
}

fn main() -> () {
  const v = tailed(0).err((e) => 0)
  println("tail ${v}")
}
"#,
    );
    assert!(!status.success(), "the bare tail refuses: {stdout}");
    assert!(
        stderr.contains("a tail call to a fallible native"),
        "the refusal names its reason: {stderr}"
    );
}

/// `.err` over the race's adopted multi-atom union keeps the kept
/// members' words and claims under both kept spellings: a two-kept-
/// member answer (the deinit struct beside a bare enum member, the
/// handler answering the bare member) re-spans each kept arm behind
/// its matched tag, and the collapsed single-member answer (the
/// handler answering the deinit struct itself) extracts the member's
/// payload — the kept value reads its own field and its hook fires
/// once at its death.
#[test]
fn an_err_handler_over_the_adopted_union_keeps_the_deinit_member() {
    let (status, stdout, stderr) = run_source(
        r#"struct res: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

enum oops {
  boom
}

fn maybe(n: int) -> res | oops {
  if n > 0 {
    res { id: n }
  } else {
    boom
  }
}

fn main() -> () {
  const r = timeout(500000000, () => maybe(7)).err((_: timed_out) => boom)
  if r is res {
    println("kept ${r.id}")
  } else {
    println("mapped")
  }
  const b = timeout(500000000, () => maybe(-2)).err((_: timed_out) => boom)
  if b is oops {
    println("bare kept")
  }
  const g = timeout(500000000, () => maybe(3)).err((e) => res { id: 0 })
  println("bare read ${g.id}")
}
"#,
    );
    assert!(status.success(), "the adopted answers exit clean: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        ["kept 7", "bare kept", "freed 7", "freed 3", "bare read 3"] as [&str; 5],
        "each kept member read its own value and each hook fired once: {stdout}"
    );
}

/// The two doors answer over the adopted union with a claim-carrying
/// handler: the win door adopts the racer's own union span (the kept
/// deinit member's words crossing whole), the deadline door answers
/// the handler's own deinit value over the cut racer, and the `.ok`
/// mirror keeps the deinit member in its remainder — each answer
/// reads its own field with its hook firing once.
#[test]
fn the_err_and_ok_answers_over_the_adopted_union_cover_both_doors() {
    let (status, stdout, stderr) = run_source(
        r#"struct res: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

tag oops

fn maybe(n: int) -> res | oops {
  if n > 0 {
    res { id: n }
  } else {
    oops
  }
}

fn main() -> () {
  const late = timeout(20000000, () => {
    sleep(2000000000)
    println("racer ran on")
    maybe(7)
  }).err((e) => res { id: 9 })
  println("late ${late.id}")
  const quick = timeout(500000000, () => maybe(5)).err((e) => res { id: 9 })
  println("quick ${quick.id}")
  const kept = timeout(500000000, () => maybe(11)).ok((_: oops) => -1)
  if kept is res {
    println("ok kept ${kept.id}")
  } else {
    println("ok mapped")
  }
}
"#,
    );
    assert!(status.success(), "the door answers exit clean: {stderr}");
    assert!(
        !stdout.contains("racer ran on"),
        "the late racer was cut: {stdout}"
    );
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        [
            "late 9",
            "quick 5",
            "freed 9",
            "freed 5",
            "freed 11",
            "ok kept 11"
        ] as [&str; 6],
        "both doors and the mirror answered their own values, each hook once: {stdout}"
    );
}

#[test]
fn the_deadline_cuts_a_tail_call_looping_racer() {
    // a racer whose loop is one self tail call per iteration: no
    // backward branch and no park anywhere, so neither the wheel nor
    // the back-edge poll ever meets it — the transfer's own observation
    // answers the deadline, one quanta of transfers bounding the cut
    let (status, stdout, stderr) = run_source(
        r#"fn spin(n: int) -> int {
  spin(n + 1)
}

fn main() -> () {
  const r = timeout(200000000) {
    const v = spin(0)
    v
  }.err((e) => -1)
  println("raced ${r}")
}
"#,
    );
    assert!(
        status.success(),
        "the handled deadline exits clean: {stderr}"
    );
    assert!(
        stdout.contains("raced -1"),
        "the deadline answered: {stdout}"
    );
}

#[test]
fn the_nursery_cancel_cuts_a_tail_call_looping_child() {
    // the cancelling child runs (and dies) first, so the flag stands
    // before the tail-recursive child's drive starts: the cut lands at
    // the child's tail transfer — the block answers the payload, the
    // spinning body never runs on, and the run never hangs
    let (status, stdout, stderr) = run_source(
        r#"tag bail

fn spin(n: int) -> int {
  spin(n + 1)
}

fn raced() -> bail | int {
  const ys = nursery {
    spawn { cancel(bail) }
    spawn {
      const v = spin(0)
      println("child done ${v}")
    }
  }
  ys.len()
}

fn main() -> () {
  match raced() {
    bail => println("cancelled: tail loop was cut")
    n => println("won ${n}")
  }
}
"#,
    );
    assert!(status.success(), "the cancel cut exits clean: {stderr}");
    assert!(
        stdout.contains("cancelled: tail loop was cut"),
        "the block answered the payload: {stdout}"
    );
    assert!(
        !stdout.contains("child done"),
        "the spinning child never ran on: {stdout}"
    );
}

#[test]
fn the_deadline_cuts_a_generic_dispatch_tail_loop() {
    // a trait member whose loop edge is the CALLTG dispatch itself (a
    // member self-call through the trait site): the same transfer
    // observation the plain tail call answers, deadline included
    let (status, stdout, stderr) = run_source(
        r#"trait goer { fn go(self, n: int) -> int }

struct m {}

impl goer for m {
  fn go(self, n: int) -> int {
    self.go(n + 1)
  }
}

fn main() -> () {
  const r = timeout(200000000) {
    const v = m {}.go(0)
    v
  }.err((e) => -1)
  println("raced ${r}")
}
"#,
    );
    assert!(
        status.success(),
        "the handled deadline exits clean: {stderr}"
    );
    assert!(
        stdout.contains("raced -1"),
        "the deadline answered: {stdout}"
    );
}

#[test]
fn the_deadline_cuts_a_generic_impl_one_body_tail_loop() {
    // the generic impl's ONE body re-enters through the dispatch per
    // iteration — the loop edge is still the CALLTG transfer, the same
    // observation cutting it
    let (status, stdout, stderr) = run_source(
        r#"trait goer { fn go(self, n: int) -> int }

struct cellrow { v: int }

impl goer for cellrow {
  fn go(self, n: int) -> int {
    if n <= 0 { 0 } else { self.go(n - 1) }
  }
}

struct wrap[t: goer] { inner: t }

impl[t: goer] goer for wrap[t] {
  fn go(self, n: int) -> int {
    self.go(n + 1)
  }
}

fn main() -> () {
  const r = timeout(200000000) {
    const w: wrap[wrap[cellrow]] = wrap { inner: wrap { inner: cellrow { v: 0 } } }
    const v = w.go(0)
    v
  }.err((e) => -1)
  println("raced ${r}")
}
"#,
    );
    assert!(
        status.success(),
        "the handled deadline exits clean: {stderr}"
    );
    assert!(
        stdout.contains("raced -1"),
        "the deadline answered: {stdout}"
    );
}

#[test]
fn the_nursery_cancel_cuts_a_generic_dispatch_tail_loop() {
    // the cancelling child runs first, so the flag stands before the
    // tail-recursive child's drive starts: the cut lands at the
    // child's CALLTG transfer, the block answers the payload
    let (status, stdout, stderr) = run_source(
        r#"tag bail

trait goer { fn go(self, n: int) -> int }

struct m {}

impl goer for m {
  fn go(self, n: int) -> int {
    self.go(n + 1)
  }
}

fn raced() -> bail | int {
  const ys = nursery {
    spawn { cancel(bail) }
    spawn {
      const v = m {}.go(0)
      println("child done ${v}")
    }
  }
  ys.len()
}

fn main() -> () {
  match raced() {
    bail => println("cancelled: generic tail loop was cut")
    n => println("won ${n}")
  }
}
"#,
    );
    assert!(status.success(), "the cancel cut exits clean: {stderr}");
    assert!(
        stdout.contains("cancelled: generic tail loop was cut"),
        "the block answered the payload: {stdout}"
    );
    assert!(
        !stdout.contains("child done"),
        "the spinning child never ran on: {stdout}"
    );
}

/// The starvation pin (review finding #17): a CPU-bound sibling starved
/// the single-thread drive so a 1 ms cancel surfaced only after the
/// spinner's whole turn — the review measured 21.9 s on a longer spin.
/// The fairness turn ceiling ends the spinner's turn at the cadence
/// while a wait stands, so the race answer lands within the deadline
/// plus a bounded number of turn ceilings, before the spinner's own
/// work completes. The spinner is never cancelled: its work still
/// lands, and repeated runs answer byte-identically.
#[test]
fn the_deadline_answers_while_a_sibling_spins() {
    let source = r#"fn main() -> () {
  const ys = nursery {
    spawn {
      const v = timeout(1000000, () => {
        sleep(2000000000)
        7
      }).err((e) => -1)
      println("race answered ${v}")
    }
    spawn {
      var j = 0
      while j < 20000000 {
        j += 1
      }
      println("spin done ${j}")
    }
  }
  println("joined ${ys.len()}")
}
"#;
    let (status, stdout, stderr) = run_source(source);
    assert!(
        status.success(),
        "the starved sibling's race exits clean: {stderr}"
    );
    let race_at = stdout
        .find("race answered -1")
        .expect("the race answered the deadline");
    let spin_at = stdout
        .find("spin done 20000000")
        .expect("the spinner's own work still landed");
    assert!(
        race_at < spin_at,
        "the cancel surfaced before the spinner's turn ended: {stdout}"
    );
    assert!(
        stdout.contains("joined 2"),
        "both children joined: {stdout}"
    );
    // the same budget = the same behavior: repeated runs byte-identical
    let (_, stdout_again, _) = run_source(source);
    assert_eq!(
        stdout, stdout_again,
        "repeated runs answer byte-identically"
    );
}

/// The executor seam's own shape: the block body parks at its race while
/// a spawned sibling still stands Ready, so the executor's continuation
/// (not the sweep) drives the spinner — the same turn ceiling requeues
/// it behind the woken owner, and the answer again precedes the spin.
#[test]
fn the_deadline_answers_while_the_executor_spins_a_child() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const ys = nursery {
    spawn {
      var j = 0
      while j < 20000000 {
        j += 1
      }
      println("spin done ${j}")
    }
    const mid = timeout(1000000, () => {
      sleep(2000000000)
      7
    }).err((e) => -1)
    println("race answered ${mid}")
  }
  println("joined ${ys.len()}")
}
"#,
    );
    assert!(
        status.success(),
        "the executor-driven spinner's race exits clean: {stderr}"
    );
    let race_at = stdout
        .find("race answered -1")
        .expect("the race answered the deadline");
    let spin_at = stdout
        .find("spin done 20000000")
        .expect("the spinner's own work still landed");
    assert!(
        race_at < spin_at,
        "the cancel surfaced before the spinner's turn ended: {stdout}"
    );
    assert!(
        stdout.contains("joined 1"),
        "the one child joined: {stdout}"
    );
}
