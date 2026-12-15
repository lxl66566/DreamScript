//! The borrow witness's fixtures: a native body freeing its own staged
//! word dies loudly at the dec-death funnel, and the clean twins' windows
//! push and flush balanced - the post-call dec is the flush-correctness
//! witness (a leaked row entry would fire it), the duplicate staging pins
//! multiplicity. Only compiled with `--features diag`.

use super::*;
use crate::{
    abi::{ConstIdx, FrameLayout, Inst, RcOp, SlotType, uop::Uop},
    module::{ModuleRegistry, ModuleVersion},
    native::{NativeFunction, NativeResult, OutputSink},
    program::{Const, ConstFuncRef, FunctionDef, assemble},
    vm::{FrameAnswer, Vm},
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "diagwitness".into(),
        func: index,
    })
}

/// The misuse shape the witness names: the body frees the word its call
/// staged - exactly the dangling-borrow dec the compile-time placement
/// can never emit.
fn dangle(heaps: &mut Heaps, _out: &mut OutputSink, args: &[Value]) -> Result<NativeResult, Trap> {
    if let Value::Ref(word) = args[0] {
        heaps.dec(word)?;
    }
    Ok(NativeResult::Word(Value::I64(0)))
}

/// The clean twin: a body that touches no count, so the window's row
/// must come back empty at the flush. The native row's fn type carries
/// the Result, so the constant answer keeps the wrap.
#[allow(clippy::unnecessary_wraps)]
fn innocent(
    _heaps: &mut Heaps,
    _out: &mut OutputSink,
    _args: &[Value],
) -> Result<NativeResult, Trap> {
    Ok(NativeResult::Word(Value::I64(0)))
}

/// The witness table: `dangle` (index 0) misuses its staged word,
/// `innocent` (index 1) stages one word cleanly, `innocent2` (index 2)
/// stages the same word twice.
fn witness_registry() -> ModuleRegistry {
    let row = |name: &'static str,
               params: &'static [SlotType],
               body: fn(&mut Heaps, &mut OutputSink, &[Value]) -> Result<NativeResult, Trap>|
     -> NativeFunction {
        NativeFunction {
            name,
            params,
            variadic: false,
            refused: None,
            result_words: 1,
            control: None,
            channel: None,
            timer: None,
            cell: None,
            list: None,
            map: None,
            arena: None,
            func: body,
        }
    };
    let mut reg = ModuleRegistry::new();
    reg.install_native("diagwitness", vec![
        row("dangle", &[SlotType::Ref], dangle),
        row("innocent", &[SlotType::Ref], innocent),
        row("innocent2", &[SlotType::Ref, SlotType::Ref], innocent),
    ]);
    reg
}

fn def(name: &str, slots: &[SlotType], params: usize, args: usize, body: &[Inst]) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool: Vec::new(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// The firing shape: the staged word enters the row at the staging, the
/// body's dec frees it, and the funnel asserts before cascading - the
/// dangling borrow the placement proof alone used to cover silently.
#[test]
fn a_native_body_freeing_its_staged_word_dies_at_the_funnel() {
    let fire = def("fire", &[SlotType::Ref, SlotType::Raw], 0, 1, &[
        Uop::Funcf { frame_slots: 2 }.into(),
        Uop::Kstr { dst: 0, kidx: k(0) }.into(),
        // a count-owning word: the intern row's pin would hold a KSTR
        // claim's dec above zero, so the staged word is a fresh concat
        Uop::StrCat {
            dst: 1,
            lhs: 0,
            rhs: 0,
        }
        .into(),
        Uop::Call {
            callee: k(1),
            nargs: 1,
        }
        .into(),
    ]);
    let mut fire = fire;
    fire.pool = vec![Const::Str("doomed".into()), builtin(0)];
    let mut reg = witness_registry();
    reg.install(ModuleVersion::new("dw", vec![fire]).expect("valid fixture module"));
    let mut vm = Vm::new(reg);
    let message = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = vm.run("dw", "fire", &[]);
    }))
    .expect_err("the dangling body must panic, not answer");
    let text = message
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            message
                .downcast_ref::<&'static str>()
                .map(|s| (*s).to_owned())
        })
        .expect("the funnel assert panics with a string message");
    assert!(
        text.contains("open native-call borrow window"),
        "the panic names the witness, got: {text}"
    );
}

/// The clean twin: the innocent body's window stages the word, the flush
/// empties the row, and the frame's own dec after the call runs clean -
/// the exact pairing a leaked row entry would break.
#[test]
fn a_clean_window_flushes_and_the_post_call_dec_runs_green() {
    let clean = def("clean", &[SlotType::Ref, SlotType::Raw], 0, 1, &[
        Uop::Funcf { frame_slots: 2 }.into(),
        Uop::Kstr { dst: 0, kidx: k(0) }.into(),
        Uop::Mov { dst: 1, src: 0 }.into(),
        Uop::Call {
            callee: k(1),
            nargs: 1,
        }
        .into(),
        // the flush already emptied the row: the frame's claim decs at
        // leisure, its death meeting no open window
        RcOp::Dec { src: 0 }.into(),
        Uop::Ret { src: 1 }.into(),
    ]);
    let mut clean = clean;
    clean.pool = vec![Const::Str("shared".into()), builtin(1)];
    let mut reg = witness_registry();
    reg.install(ModuleVersion::new("dw", vec![clean]).expect("valid fixture module"));
    let mut vm = Vm::new(reg);
    assert_eq!(
        vm.run("dw", "clean", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the staged word rode the window and the flush left nothing behind"
    );
    assert!(
        vm.objects().is_empty(),
        "the staged claim and the window's word all dropped"
    );
}

/// A word staged twice at one call (`f(s, s)`): the row carries both
/// entries and the flush removes both, so the post-call dec stays green.
#[test]
fn a_duplicate_staging_flushes_both_row_entries() {
    let dup = def(
        "dup",
        &[SlotType::Ref, SlotType::Raw, SlotType::Raw],
        0,
        2,
        &[
            Uop::Funcf { frame_slots: 3 }.into(),
            Uop::Kstr { dst: 0, kidx: k(0) }.into(),
            Uop::Mov { dst: 1, src: 0 }.into(),
            Uop::Mov { dst: 2, src: 0 }.into(),
            Uop::Call {
                callee: k(1),
                nargs: 2,
            }
            .into(),
            RcOp::Dec { src: 0 }.into(),
            Uop::Ret { src: 1 }.into(),
        ],
    );
    let mut dup = dup;
    dup.pool = vec![Const::Str("shared".into()), builtin(2)];
    let mut reg = witness_registry();
    reg.install(ModuleVersion::new("dw", vec![dup]).expect("valid fixture module"));
    let mut vm = Vm::new(reg);
    assert_eq!(
        vm.run("dw", "dup", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "both entries flushed"
    );
    assert!(vm.objects().is_empty(), "the heap drains");
}
