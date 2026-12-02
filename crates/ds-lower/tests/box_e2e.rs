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

/// The member read borrows: the answer's reach ends at the enclosing
/// statement, no count moves and no claim registers, so the read itself
/// fires nothing — the container dies at its last use (the read's
/// statement) and fires the held member once.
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
        "res 1 gone\nread 1\n",
    );
}

/// The flat (unguarded) payload's staging is unchanged: the held span,
/// then the two-word stamp — one load of the hook's function-table index
/// and the stamp tag — ahead of the construction call. The op stream is
/// the record taken before the guarded stamp landed on the same path.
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
