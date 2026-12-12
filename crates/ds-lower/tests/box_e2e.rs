//! The owning container over a guarded union payload: the held value's
//! claim rides the container as a hook fact, and a union member's claim
//! stages the guarded stamp — one packed tag word per union nesting
//! level beside the member's argument window — so the fire doors test
//! the payload's tag word before the hook runs: the member arm fires
//! exactly once at the container's death, the store's replaced value,
//! the error arm of the same box type fires nothing anywhere, and the
//! member read borrows (no count moved, no claim registered, no fire).
//! The flat payload's staging stays the two-word stamp it was.

use ds_abi::{
    ConstIdx,
    uop::{Inst, RcOp, Uop},
};
use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read_checked, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const ATOMS: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag io_err\n",
    "trait Copyable { }\n",
    "struct box[t]\n",
    "extern fn box_new[t] (x: t) -> box[t]\n",
    "extern fn box_get[t] (b: box[t]) -> t\n",
    "extern fn box_read[t] (b: box[t]) -> t\n",
    "extern fn box_set[t] (b: mut box[t], move x: t) -> box[t]\n",
    "impl[t] box[t] {\n",
    "  fn get (self) -> t\n",
    "  fn set (mut self, move x: t) -> box[t]\n",
    "}\n",
    "extern fn println (msg: string) -> ()\n",
    "struct res: ~Copyable {\n",
    "  id: int\n",
    "  deinit { println(\"res ${self.id} gone\") }\n",
    "}\n",
    "struct tagged: ~Copyable {\n",
    "  label: string\n",
    "  id: int\n",
    "  deinit { println(\"tagged ${self.id} gone\") }\n",
    "}\n",
    "struct oops {\n",
    "  note: string\n",
    "}\n",
    "type outcome = res | oops\n",
);

/// The declared preamble plus one body.
fn source(body: &str) -> String {
    format!("{ATOMS}{body}")
}

/// Runs one source end to end: parse -> check -> lower -> write -> read
/// back -> install -> run, asserting the check is clean so failures are
/// the lowerer's or the VM's.
fn run_source(name: &str, src: &str) -> (Vm, Result<FrameAnswer, ds_vm::Trap>) {
    let mut files = Files::new();
    let id = files.add_source("box_probe.ds", src);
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
    let lowered = lower(name, Hash128::compute(src.as_bytes()), &asts, &analyzed)
        .expect("the guarded payload lowers");
    let bytes = write(lowered.module());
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

/// One acceptance: the source runs to zero, prints the golden bytes, and
/// drains the heap (the fired hook's held counts release before the
/// hook, the dec-to-alloc pairing balanced).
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

/// One refusal probe: the source must check clean, and lowering must
/// report the named seam.
fn refused(src: &str, needle: &str) {
    let mut files = Files::new();
    let id = files.add_source("box_refusal.ds", src);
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
        "box_refusal",
        Hash128::compute(src.as_bytes()),
        &asts,
        &analyzed,
    ) else {
        panic!("the probe refuses at lowering")
    };
    assert!(
        error.to_string().contains(needle),
        "the refusal names the seam: {error}"
    );
}

/// The member arm fires once at the container's death: the claim spent
/// at the construction, the payload's tag word holding at the fire, and
/// the hook's argument span the member's own word.
#[test]
fn a_guarded_member_payload_fires_once_at_the_containers_death() {
    acceptance(
        "box_guarded_death",
        &source(
            r#"
fn main() -> int {
  const h: outcome = res { id: 1 }
  const b = box[outcome](h)
  println("boxed")
  0
}
"#,
        ),
        "boxed\nres 1 gone\n",
    );
}

/// The error arm of the same box type never fires: the fire door's tag
/// test misses and the held string's count releases alone at the death.
#[test]
fn an_error_arm_payload_never_fires_any_hook() {
    acceptance(
        "box_guarded_error",
        &source(
            r#"
fn main() -> int {
  const e: outcome = oops { note: "boom" }
  const b = box[outcome](e)
  println("boxed")
  0
}
"#,
        ),
        "boxed\n",
    );
}

/// The store fires the replaced value's fact before the incoming one
/// arms: the first member fires at the store, the second at the
/// container's death.
#[test]
fn the_store_fires_the_replaced_guarded_value() {
    acceptance(
        "box_guarded_store",
        &source(
            r#"
fn main() -> int {
  const h: outcome = res { id: 1 }
  const b = box[outcome](h)
  const h2: outcome = res { id: 2 }
  b.set(h2)
  println("set")
  0
}
"#,
        ),
        "res 1 gone\nset\nres 2 gone\n",
    );
}

/// A binding the store consumed refuses the later construction at the
/// check: the store's own signature moves the payload, so the second
/// use reads the dead binding (DS3001) — the no-second-fact staging is
/// unreachable for the store's door.
#[test]
fn a_spent_bindings_second_use_refuses_at_the_check() {
    check_refused(
        &source(
            r#"
fn main() -> int {
  const r = res { id: 1 }
  const b = box[res](res { id: 0 })
  b.set(r)
  println("one")
  const c = box[res](r)
  println("two")
  0
}
"#,
        ),
        "DS3001",
    );
}

/// The member read borrows: the answer's reach ends at the enclosing
/// statement, no count moves and no claim registers, so the read itself
/// fires nothing — the container stays alive past the read and fires the
/// held member once at its own scope end.
#[test]
fn the_guarded_member_read_borrows() {
    acceptance(
        "box_guarded_read",
        &source(
            r#"
fn main() -> int {
  const h: outcome = res { id: 1 }
  const b = box[outcome](h)
  const seen = match b.get() {
    res { id } => id,
    oops { note } => 0 - 1,
  }
  println("read ${seen}")
  0
}
"#,
        ),
        "read 1\nres 1 gone\n",
    );
}

/// The flat (unguarded) payload's staging is unchanged: the held span,
/// then the two-word stamp — one load of the hook's function-table index
/// and the stamp tag — ahead of the construction call. The op stream is
/// the one the flat path staged before the guarded stamp took it.
#[test]
fn the_flat_payload_stages_the_same_words() {
    let src = source(
        r#"
fn main() -> int {
  const r = res { id: 1 }
  const b = box[res](r)
  println("boxed")
  0
}
"#,
    );
    let mut files = Files::new();
    let id = files.add_source("box_flat.ds", &src);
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
    let lowered = lower(
        "box_flat",
        Hash128::compute(src.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the flat payload lowers");
    let bytes = write(lowered.module());
    let module = read_checked(&bytes, src.as_bytes()).expect("the module round-trips");
    let main =
        &module.functions()[lowered.function_index("main").expect("the entry planned") as usize];
    let body = main
        .code()
        .iter()
        .copied()
        .enumerate()
        .map(|(pc, word)| {
            let pc = u32::try_from(pc).expect("the body fits the pc space");
            Inst::decode(pc, word).expect("the body decodes")
        })
        .collect::<Vec<_>>();
    assert_eq!(
        body,
        vec![
            Uop::Funcf { frame_slots: 10 }.into(),
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(1),
            }
            .into(),
            Uop::Mov { dst: 0, src: 1 }.into(),
            Uop::TagNew { dst: 2, tag: 247 }.into(),
            // the held span staged for the construction
            Uop::Mov { dst: 7, src: 0 }.into(),
            Uop::TagNew { dst: 2, tag: 246 }.into(),
            // the flat stamp: the hook's index beside the stamp tag
            Uop::Kimm {
                dst: 8,
                kidx: ConstIdx(2),
            }
            .into(),
            Uop::TagNew {
                dst: 9,
                tag: ds_abi::native::HOOK_STAMP,
            }
            .into(),
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 3,
            }
            .into(),
            Uop::Mov { dst: 3, src: 7 }.into(),
            Uop::KstrBorrow {
                dst: 4,
                kidx: ConstIdx(4),
            }
            .into(),
            Uop::Mov { dst: 7, src: 4 }.into(),
            Uop::Call {
                callee: ConstIdx(5),
                nargs: 1,
            }
            .into(),
            Uop::Mov { dst: 5, src: 7 }.into(),
            Uop::Kimm {
                dst: 6,
                kidx: ConstIdx(2),
            }
            .into(),
            RcOp::Dec { src: 3 }.into(),
            Uop::Ret { src: 6 }.into(),
        ],
        "the flat payload's staged stamp words drifted"
    );
}

/// A flat claim anchored inside the payload span refuses at lowering:
/// the box's flat stamp names the payload's whole span as its argument
/// window, so a claim anchored at an inner word (a sibling field ahead
/// of it) or a whole-span claim narrower than the payload has no door
/// at the fire — the whole-span rule the channel send already enforces.
#[test]
fn a_mid_span_flat_claim_in_a_box_refuses() {
    refused(
        &source(concat!(
            "struct wrap {\n",
            "  n: int\n",
            "  c: res\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const w = wrap { n: 1, c: res { id: 2 } }\n",
            "  const b = box[wrap](w)\n",
            "  println(\"boxed\")\n",
            "  0\n",
            "}\n",
        )),
        "a claim anchored inside the span needs the guarded stamp's window encoding",
    );
    refused(
        &source(concat!(
            "struct half {\n",
            "  c: res\n",
            "  n: int\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const h = half { c: res { id: 3 }, n: 4 }\n",
            "  const b = box[half](h)\n",
            "  println(\"boxed\")\n",
            "  0\n",
            "}\n",
        )),
        "a claim anchored inside the span needs the guarded stamp's window encoding",
    );
}

/// A one-word claimed read answers inside a helper frame whose widest
/// call site is the read itself: the borrowed answer spans exactly the
/// held value's one word, so the site's one-slot overlay area receives
/// it — no wider sibling call is needed to mask the site.
#[test]
fn a_one_word_claimed_read_answers_in_a_helper_frame() {
    acceptance(
        "box_one_word_helper_read",
        &source(
            r#"
fn read_id(b: box[res]) -> int {
  const k = b.get()
  k.id
}

fn main() -> int {
  const b = box[res](res { id: 1 })
  println("read ${read_id(b)}")
  0
}
"#,
        ),
        "res 1 gone\nread 1\n",
    );
}

/// A scalar-word held value read into a const fires the hook exactly
/// once: the answer carries no claim of its own even over plain scalar
/// words, so the const aliases the held words borrowed and the
/// container's own fact is the only fire, at the container's scope end.
#[test]
fn a_scalar_word_held_value_read_into_a_const_fires_once() {
    acceptance(
        "box_scalar_const_read",
        &source(
            r#"
fn main() -> int {
  const b = box[res](res { id: 7 })
  const k = b.get()
  println("got ${k.id}")
  0
}
"#,
        ),
        "got 7\nres 7 gone\n",
    );
}

/// A Ref-word held value read into a const fires the hook exactly once
/// beside its held string's count: the container's death at its scope
/// end releases the held words, the const's alias ending with the
/// statement.
#[test]
fn a_ref_word_held_value_read_into_a_const_fires_once() {
    acceptance(
        "box_ref_const_read",
        &source(
            r#"
fn main() -> int {
  const b = box[tagged](tagged { label: "x", id: 9 })
  const k = b.get()
  println("got ${k.id}")
  0
}
"#,
        ),
        "got 9\ntagged 9 gone\n",
    );
}

/// A claimed held value read twice through `get()` stays alive across
/// both reads and fires its hook once at the container's death: the
/// borrowed read stages the receiver without moving its count, so
/// neither read is a fire door and the container's own scope end is.
#[test]
fn a_claimed_held_value_read_twice_fires_once_at_the_containers_death() {
    acceptance(
        "box_read_twice",
        &source(
            r#"
fn main() -> int {
  const b = box[res](res { id: 7 })
  println("one ${b.get().id}")
  println("between")
  println("two ${b.get().id}")
  println("end")
  0
}
"#,
        ),
        "one 7\nbetween\ntwo 7\nend\nres 7 gone\n",
    );
}

/// The const over a claimed read validates the borrowed answer later and
/// still fires the hook once, at the container's death: the const
/// aliases the answer without anchoring a claim of its own.
#[test]
fn a_const_over_a_claimed_read_validates_before_the_fire() {
    acceptance(
        "box_const_validated_read",
        &source(
            r#"
fn main() -> int {
  const h: outcome = res { id: 1 }
  const b = box[outcome](h)
  const k = b.get()
  const seen = match k {
    res { id } => id,
    oops { note } => 0 - 1,
  }
  println("read ${seen}")
  0
}
"#,
        ),
        "read 1\nres 1 gone\n",
    );
}

/// The store and the container's death stay the firing doors beside a
/// borrowed read: the replaced value fires once at the store, the read
/// fires nothing, and the held value fires once at the container's
/// death.
#[test]
fn the_store_and_death_doors_fire_once_beside_a_borrowed_read() {
    acceptance(
        "box_read_between_doors",
        &source(
            r#"
fn main() -> int {
  const b = box[res](res { id: 1 })
  b.set(res { id: 2 })
  println("read ${b.get().id}")
  println("after")
  0
}
"#,
        ),
        "res 1 gone\nread 2\nafter\nres 2 gone\n",
    );
}

/// A var binding over a claimed read refuses: the var claims a counted
/// share of the borrowed answer, a second claim beside the container's
/// own — the copy-out-of-a-borrow contract.
#[test]
fn a_var_binding_over_a_claimed_read_refuses_at_the_check() {
    // the check/lower lift: the reach extension refuses at the
    // binding's own span, the lowering door staying the backstop
    let mut files = Files::new();
    let id = files.add_source(
        "box_refusal.ds",
        &source(
            r#"
fn main() -> int {
  const b = box[res](res { id: 7 })
  var k = b.get()
  println("got ${k.id}")
  0
}
"#,
        ),
    );
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    let rendered = analyzed
        .checked
        .diags
        .iter()
        .map(|diag| human(diag, &files))
        .collect::<String>();
    assert!(
        rendered.contains("the box's copied-out answer is a borrow"),
        "the check refuses the reach extension: {rendered}"
    );
}

/// The box store's copy-before-write door refuses a shared-count receiver
/// whose held value carries a claim, so a callee over the caller's own
/// binding answers `ClaimCopy` — the refused store's staged value fact
/// fires at that refusal (its claim spent at the staging), the held
/// value's at the container's own death.
#[test]
fn a_claimed_box_refuses_the_copy_before_write() {
    let (mut vm, got) = run_source(
        "deinit_box_dup_store",
        &source(concat!(
            "fn store(b: box[res]) -> int {\n",
            "  b.set(res { id: 2 })\n",
            "  0\n",
            "}\n",
            "fn main() -> int {\n",
            "  var b = box[res](res { id: 1 })\n",
            "  const a = store(b)\n",
            "  const c = store(b)\n",
            "  println(\"stored ${a} ${c}\")\n",
            "  0\n",
            "}\n",
        )),
    );
    let Err(trap) = got else {
        panic!("the claimed box's copy-before-write refuses")
    };
    let ds_vm::Trap::ClaimCopy { obj: _ } = trap else {
        panic!("the refusal names the copy rule: {trap:?}")
    };
    vm.release_interrupted(ds_vm::FIBER_ROOT);
    assert_eq!(
        String::from_utf8_lossy(vm.captured_output()),
        "res 2 gone\nres 1 gone\n",
        "the refused value's fact fires at the refusal, the held value's at the container's death"
    );
}
