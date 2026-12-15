//! The float negation truth card end to end: the unary `-` over floats
//! lowers onto the sign-flip uop (never the `0.0 - x` fold) and answers
//! the IEEE negate in the VM — the signed zero carrying its own sign
//! away, a NaN the sign-flipped word, the nested `--x` its operand, and
//! the block-local const spelling the runtime words.

use ds_abi::uop::Uop;
use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{Lowered, PlacedOp, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const SOURCE: &str = r"
tag int
tag bool
tag float

fn neg(x: float) -> float {
  -x
}
fn neg_zero() -> float {
  -(0.0)
}
fn double() -> float {
  - -2.5
}
fn raw_nan() -> float {
  0.0 / 0.0
}
fn neg_nan() -> float {
  -(0.0 / 0.0)
}
fn folded() -> float {
  const z = -1.5
  z
}
fn values() -> bool {
  neg(1.5) == -1.5 && neg(-2.25) == 2.25 && double() == 2.5
}
fn main() -> bool {
  values() && zero_face()
}
fn zero_face() -> bool {
  neg_zero() == -0.0 && !(neg_zero() == 0.0) && 1.0 / neg_zero() == 0.0 - 1.0 / 0.0
}
";

fn build() -> (Lowered, Vm) {
    let mut files = Files::new();
    let id = files.add_source("float_neg.ds", SOURCE);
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
        "float_neg",
        Hash128::compute(SOURCE.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the probe lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    (lowered, Vm::new(registry))
}

fn f64_of(answer: &FrameAnswer) -> f64 {
    let slice = answer.as_slice();
    let [Value::F64(x)] = slice else {
        panic!("a one-word f64 answer, got {slice:?}");
    };
    *x
}

#[test]
fn the_negation_lowers_onto_the_sign_flip_not_the_subtraction() {
    let (lowered, _) = build();
    let placed = lowered.placed("neg").expect("the neg fn lowers");
    assert!(
        placed
            .iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::NegF64 { .. }))),
        "the neg fn emits the sign-flip uop"
    );
    assert!(
        !placed
            .iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::SubF64 { .. }))),
        "the fold `0.0 - x` never stands in for the negate"
    );
    let zero = lowered.placed("neg_zero").expect("the zero probe lowers");
    assert!(
        zero.iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::NegF64 { .. }))),
        "the `-(0.0)` spell emits the sign-flip uop too"
    );
}

#[test]
fn the_signed_zero_carries_its_own_sign_away() {
    let (_, mut vm) = build();
    let zero = f64_of(&vm.run("float_neg", "neg_zero", &[]).expect("runs"));
    assert_eq!(
        zero.to_bits(),
        (-0.0f64).to_bits(),
        "`-(0.0)` answers the negative zero word"
    );
    assert_eq!(
        vm.run("float_neg", "zero_face", &[]),
        Ok(FrameAnswer::one(Value::Bool(true))),
        "the zero face distinguishes the sign under the bit-structural equality"
    );
}

#[test]
fn the_double_flip_and_the_const_spell_answer_the_operand() {
    let (_, mut vm) = build();
    assert_eq!(
        f64_of(&vm.run("float_neg", "double", &[]).expect("runs")).to_bits(),
        2.5f64.to_bits(),
        "`--2.5` answers its operand"
    );
    assert_eq!(
        f64_of(&vm.run("float_neg", "folded", &[]).expect("runs")).to_bits(),
        (-1.5f64).to_bits(),
        "the block-local const answers the folded word"
    );
    assert_eq!(
        vm.run("float_neg", "values", &[]),
        Ok(FrameAnswer::one(Value::Bool(true))),
        "the value rows answer their IEEE negates"
    );
}

#[test]
fn the_nan_answers_a_still_nan_sign_flipped_word() {
    let (_, mut vm) = build();
    let nan = f64_of(&vm.run("float_neg", "neg_nan", &[]).expect("runs"));
    assert!(nan.is_nan(), "the negate of a NaN stays a NaN");
    // the dividend's own word comes from the VM too: a test-side Rust
    // division may fold to the other NaN sign, so the honest invariant
    // is the flipped word against the VM's own dividend
    let raw = f64_of(&vm.run("float_neg", "raw_nan", &[]).expect("runs"));
    assert!(raw.is_nan());
    assert_ne!(
        nan.to_bits(),
        raw.to_bits(),
        "the sign word flipped under the bit-structural equality"
    );
}
