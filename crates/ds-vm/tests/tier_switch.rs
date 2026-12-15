//! The tier switch's pins: the load path builds the ds-jit SSA and the
//! word-1 writer's compiled entries only behind the switch, flips each
//! covered function's entry descriptor at install, and answers tier-1
//! identically in both switch states — a module the lowering or the
//! writer refuses stores nothing and never refuses the load, its
//! descriptors stay interpreted, and the switch-off install compiles
//! nothing at all.

use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
use ds_vm::{
    FrameAnswer, ModuleRegistry, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, Fn, I64, Raw, Ref},
        Tier,
        uop::Uop,
    },
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn layout(slots: &[SlotType], params: usize, args: usize) -> FrameLayout {
    FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout")
}

/// The canonical parity fixture: every word kind it uses is inside the
/// lowering's covered set (constants, typed arithmetic and comparisons,
/// branches, plain and tail calls, returns), so the whole module lowers.
/// The overlay words are the mixed spelling — each stages an i64
/// argument and receives the callee's Bool answer — so they carry Raw,
/// the kind the staged word and the answer share honestly.
fn parity(depth: i64) -> Module {
    let even = Function::new(
        "even",
        layout(&[I64, Bool, I64, Raw], 1, 1),
        vec![
            Constant::I64(0),
            Constant::I64(1),
            Constant::Bool(true),
            Constant::FuncRef {
                key: FuncRefKey::Dep(0), // enclosing module: odd, table index 1
                func: 1,
            },
        ],
        vec![
            Uop::Funcf { frame_slots: 4 },
            Uop::Kimm { dst: 2, kidx: k(0) },
            Uop::EqI64 {
                dst: 1,
                lhs: 0,
                rhs: 2,
            },
            Uop::Jmpif { cond: 1, target: 7 },
            Uop::Kimm { dst: 2, kidx: k(1) },
            Uop::SubI64 {
                dst: 3,
                lhs: 0,
                rhs: 2,
            },
            Uop::Callt {
                callee: k(3),
                nargs: 1,
            },
            Uop::Kconst { dst: 1, kidx: k(2) },
            Uop::Ret { src: 1 },
        ],
    )
    .expect("valid function");
    let odd = Function::new(
        "odd",
        layout(&[I64, Bool, I64, Raw], 1, 1),
        vec![
            Constant::I64(0),
            Constant::I64(1),
            Constant::Bool(false),
            Constant::FuncRef {
                key: FuncRefKey::Dep(0), // enclosing module: even, table index 0
                func: 0,
            },
        ],
        vec![
            Uop::Funcf { frame_slots: 4 },
            Uop::Kimm { dst: 2, kidx: k(0) },
            Uop::EqI64 {
                dst: 1,
                lhs: 0,
                rhs: 2,
            },
            Uop::Jmpif { cond: 1, target: 7 },
            Uop::Kimm { dst: 2, kidx: k(1) },
            Uop::SubI64 {
                dst: 3,
                lhs: 0,
                rhs: 2,
            },
            Uop::Callt {
                callee: k(3),
                nargs: 1,
            },
            Uop::Kconst { dst: 1, kidx: k(2) },
            Uop::Ret { src: 1 },
        ],
    )
    .expect("valid function");
    let main = Function::new(
        "main",
        layout(&[Raw], 0, 1),
        vec![Constant::I64(depth), Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 1 },
            Uop::Kimm { dst: 0, kidx: k(0) }, // stage the depth
            Uop::Call {
                callee: k(1),
                nargs: 1,
            },
            Uop::Halt { slot: 0 }, // the returned bool overlays the staged word
        ],
    )
    .expect("valid function");
    Module::new(
        "mut",
        TargetClass::Bytecode,
        Hash128::compute(b"parity source"),
    )
    .with_function(even)
    .with_function(odd)
    .with_function(main)
}

/// Switch off (the default): the install stores no lowering and tier 1
/// answers. Every pre-existing ds-vm test runs in this state, which is
/// the byte-identical proof.
#[test]
fn the_switch_stays_off_by_default() {
    let mut vm = Vm::new(ModuleRegistry::new());
    let row = vm.install_dsmod(parity(4)).expect("module installs");
    let version = vm.registry().version(row).expect("the row is live");
    assert!(version.lowering().is_none(), "no switch, no lowering");
    assert_eq!(
        vm.run("mut", "main", &[]),
        Ok(FrameAnswer::one(Value::Bool(true)))
    );
}

/// Switch on, covered body: the lowering rides the installed version in
/// table order, and the mutual tail-call chain stays interpreted — a
/// cycle of distinct functions is the one covered body shape the writer
/// compiles none of — so tier-1 answers are unchanged.
#[test]
fn the_switch_builds_the_ssa_for_a_covered_body() {
    let mut vm = Vm::new(ModuleRegistry::new());
    vm.enable_tier2();
    let row = vm.install_dsmod(parity(4)).expect("module installs");
    let version = vm.registry().version(row).expect("the row is live");
    let lowered = version.lowering().expect("the covered module lowers");
    assert_eq!(lowered.name, "mut");
    assert_eq!(lowered.index_of("even"), Some(0));
    assert_eq!(lowered.index_of("odd"), Some(1));
    assert_eq!(lowered.functions.len(), 3);
    for f in version.functions() {
        assert_eq!(f.entry.tier(), Tier::Interpreted, "word 1 stays null");
        assert_eq!(
            f.entry.resolve(),
            f.entry.tier1_prologue(),
            "resolution still routes through word 0"
        );
    }
    assert_eq!(
        vm.run("mut", "main", &[]),
        Ok(FrameAnswer::one(Value::Bool(true)))
    );
    assert_eq!(
        vm.run("mut", "even", &[Value::I64(5)]),
        Ok(FrameAnswer::one(Value::Bool(false)))
    );
}

/// Switch on, refused body: the overlay word no path writes reads as
/// the lowering's own refusal, so the function's slot in the version's
/// map stays empty with its face recorded — the refusal is storage absence,
/// never a load refusal or a behavior change, and the same body answers
/// identically in both switch states.
#[test]
fn a_refused_body_stores_an_empty_slot_and_answers_tier1() {
    let refused = || {
        let main = Function::new(
            "main",
            layout(&[Fn, Ref, I64], 0, 1),
            vec![
                Constant::I64(42),
                // the mint the closure new reads: the module's own entry
                Constant::FuncRef {
                    key: FuncRefKey::Dep(0),
                    func: 0,
                },
            ],
            vec![
                Uop::Funcf { frame_slots: 3 },
                Uop::Kconst { dst: 0, kidx: k(1) },
                Uop::Mov { dst: 2, src: 2 }, // the overlay read: the face
                Uop::Kimm { dst: 2, kidx: k(0) },
                Uop::Halt { slot: 2 },
            ],
        )
        .expect("valid function");
        Module::new(
            "refused",
            TargetClass::Bytecode,
            Hash128::compute(b"refused"),
        )
        .with_function(main)
    };
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(refused()).expect("module installs");
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(refused())
        .expect("the refusal is not a load refusal");
    let version = on.registry().version(row).expect("the row is live");
    let lowered = version
        .lowering()
        .expect("the switch builds the per-function map");
    assert!(lowered.function(0).is_none(), "a refused body lowers not");
    assert_eq!(
        lowered.refusals[0],
        Some(ds_jit::LowerError::UndefSlotRead { pc: 2, slot: 2 }),
        "the slot records the refusal's face"
    );
    let answer = Ok(FrameAnswer::one(Value::I64(42)));
    assert_eq!(off.run("refused", "main", &[]), answer);
    assert_eq!(on.run("refused", "main", &[]), answer);
}

/// The word-1 covered shape: an entry function that CALLs a leaf the
/// writer covers (constants, wrapping arithmetic, a comparison branch),
/// and the same leaf tail-feeding a plain return path.
fn covered_pair() -> Module {
    let leaf = Function::new(
        "leaf",
        layout(&[I64, I64, I64, I64, Bool, I64, I64, I64], 2, 2),
        vec![Constant::I64(100), Constant::I64(1), Constant::I64(-7)],
        vec![
            Uop::Funcf { frame_slots: 8 },
            Uop::Kimm { dst: 3, kidx: k(0) },
            Uop::WrapMulI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            },
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            },
            Uop::BitXorI64 {
                dst: 2,
                lhs: 2,
                rhs: 1,
            },
            Uop::LtI64 {
                dst: 4,
                lhs: 2,
                rhs: 3,
            },
            Uop::JmpifNot {
                cond: 4,
                target: 10,
            },
            Uop::Kimm { dst: 5, kidx: k(1) },
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            },
            Uop::Jmp { target: 11 },
            Uop::Kimm { dst: 5, kidx: k(2) },
            Uop::WrapSubI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            },
            Uop::Ret { src: 2 },
        ],
    )
    .expect("valid function");
    let entry = Function::new(
        "entry",
        layout(&[I64, I64, I64, I64, I64], 2, 2),
        vec![Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 5 },
            Uop::Mov { dst: 3, src: 0 },
            Uop::Mov { dst: 4, src: 1 },
            Uop::Call {
                callee: k(0),
                nargs: 2,
            },
            Uop::Mov { dst: 2, src: 3 },
            Uop::Ret { src: 2 },
        ],
    )
    .expect("valid function");
    Module::new(
        "covered",
        TargetClass::Bytecode,
        Hash128::compute(b"covered"),
    )
    .with_function(leaf)
    .with_function(entry)
}

/// The word-1 flip: behind the switch both descriptors of the covered
/// pair flip at install — the leaf, and the plain caller over it (its one
/// call names the covered leaf, so its page reaches the leaf's page
/// through the pasted call) — one way each, and the drive answers exactly
/// the tier-1 answer.
#[test]
fn the_word1_flip_lands_once_and_answers_tier1() {
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(covered_pair()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let leaf = &version.functions()[0];
    if ds_jit::word1::available() {
        assert_eq!(leaf.entry.tier(), Tier::Compiled, "the covered leaf flips");
        assert_eq!(
            leaf.entry.resolve(),
            leaf.entry.tier2_code(),
            "resolution routes through word 1"
        );
        // the flip is one way: a second attempt on the flipped
        // descriptor refuses with a nonzero pointer, and the
        // descriptor keeps its own word
        let again = leaf.entry.try_compile(1);
        assert_eq!(
            again,
            Err(ds_vm::abi::TierFlipError::AlreadyCompiled),
            "the flip never repeats"
        );
        let facts = version.word1(0).expect("the facts row rode the flip");
        assert_eq!(facts.answer, I64);
        assert!(facts.scratch <= ds_jit::word1::SCRATCH_SLOTS);
    } else {
        assert_eq!(leaf.entry.tier(), Tier::Interpreted, "no stencils, no flip");
    }
    let entry = &version.functions()[1];
    if ds_jit::word1::available() {
        assert_eq!(
            entry.entry.tier(),
            Tier::Compiled,
            "a calling body over a covered callee flips too"
        );
        let facts = version
            .word1(1)
            .expect("the caller's facts row rode the flip");
        assert_eq!(facts.answer, I64);
        // the caller's window holds its own words plus the callee's
        // scratch, both inside the seam's one buffer
        assert!(facts.scratch > 5, "the window carries the callee region");
        assert!(facts.scratch <= ds_jit::word1::SCRATCH_SLOTS);
    } else {
        assert_eq!(
            entry.entry.tier(),
            Tier::Interpreted,
            "no stencils, no flip"
        );
        assert!(version.word1(1).is_none(), "no row without a flip");
    }
    // ((3*5 + 100) ^ 5) - (-7) = 125; the taken arm's +1 and the join's
    // -1 cancel, so ((-2*9 + 100) ^ 9) answers 91
    assert_eq!(
        on.run("covered", "entry", &[Value::I64(3), Value::I64(5)]),
        Ok(FrameAnswer::one(Value::I64(125)))
    );
    assert_eq!(
        on.run("covered", "entry", &[Value::I64(-2), Value::I64(9)]),
        Ok(FrameAnswer::one(Value::I64(91)))
    );
}

/// The switch-off install compiles nothing: the same covered shape
/// keeps every descriptor interpreted and answers the same.
#[test]
fn the_switch_off_install_never_flips() {
    let mut off = Vm::new(ModuleRegistry::new());
    let row = off.install_dsmod(covered_pair()).expect("module installs");
    let version = off.registry().version(row).expect("the row is live");
    for f in version.functions() {
        assert_eq!(f.entry.tier(), Tier::Interpreted, "no switch, no flip");
        assert!(
            version
                .word1(u32::try_from(f.entry.tier1_prologue()).expect("index"))
                .is_none()
        );
    }
    assert_eq!(
        off.run("covered", "entry", &[Value::I64(3), Value::I64(5)]),
        Ok(FrameAnswer::one(Value::I64(125)))
    );
}

/// A body the lowering accepts but the writer refuses — a mutual
/// tail-call chain, a cycle of distinct functions the writer compiles
/// none of, so no chain rides the host stack past the interpreter's
/// limit — stores the lowering, compiles nothing, and flips nothing.
#[test]
fn a_writer_refusal_stores_nothing_and_answers_tier1() {
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(parity(4)).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    assert!(
        version.lowering().is_some(),
        "the mutual tail-call chain lowers"
    );
    for f in version.functions() {
        assert_eq!(
            f.entry.tier(),
            Tier::Interpreted,
            "a call cycle stays the interpreter's"
        );
        let idx = u32::try_from(f.entry.tier1_prologue()).expect("index");
        assert!(version.word1(idx).is_none(), "no row without a flip");
    }
    assert_eq!(
        on.run("mut", "even", &[Value::I64(5)]),
        Ok(FrameAnswer::one(Value::Bool(false)))
    );
}

/// The context word's seam leg: a borrowed string leaf answers through
/// the compiled path — the seam builds the heap context on its own frame,
/// stamps the record's seventh word, and the flipped callee's shim reads
/// exactly that context, so both switch states answer identically. This
/// is the string face's first tier pin: without the stamp the shim would
/// deref whatever the scratch array held.
fn string_pair() -> Module {
    let leaf = Function::new(
        "leaf",
        layout(&[Ref, Ref, Bool], 0, 0),
        vec![
            Constant::Str("abc".to_owned()),
            Constant::Str("abc".to_owned()),
        ],
        vec![
            Uop::Funcf { frame_slots: 3 },          // 0
            Uop::KstrBorrow { dst: 0, kidx: k(0) }, // 1
            Uop::KstrBorrow { dst: 1, kidx: k(1) }, // 2
            Uop::EqStr {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: T
            Uop::Ret { src: 2 },                    // 4
        ],
    )
    .expect("valid function");
    // main stays interpreted (the halt is outside the writer's shapes):
    // its call enters the compiled leaf through the seam, which stamps
    // the context
    let main = Function::new(
        "main",
        layout(&[Bool], 0, 1),
        vec![Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 1 }, // 0
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // 1
            Uop::Halt { slot: 0 },         // 2: the answer overlays the staged word
        ],
    )
    .expect("valid function");
    Module::new(
        "strpair",
        TargetClass::Bytecode,
        Hash128::compute(b"strpair"),
    )
    .with_function(leaf)
    .with_function(main)
}

#[test]
fn the_word1_context_rides_the_seam_and_answers_tier1() {
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(string_pair()).expect("module installs");
    let off_answer = off
        .run("strpair", "main", &[])
        .expect("the off drive answers");
    assert_eq!(off_answer, FrameAnswer::one(Value::Bool(true)));

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(string_pair()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    if ds_jit::word1::available() {
        let leaf = &version.functions()[0];
        assert_eq!(leaf.entry.tier(), Tier::Compiled, "the borrowed leaf flips");
        let facts = version
            .word1(0)
            .expect("the leaf's facts row rode the flip");
        assert_eq!(
            facts.answer, Bool,
            "the borrow-load body answers a bool here"
        );
        assert!(facts.scratch <= ds_jit::word1::SCRATCH_SLOTS);
    }
    let on_answer = on
        .run("strpair", "main", &[])
        .expect("the on drive answers");
    assert_eq!(
        on_answer, off_answer,
        "the tier states agree through the context route"
    );
}

/// Switch on, deps walk: the root and every installed dependency carry
/// their lowerings, exactly like a directly installed module.
#[test]
fn the_switch_rides_the_deps_walk() {
    let leaf = |name: &str| {
        let answer = Function::new(
            "answer",
            layout(&[I64], 0, 0),
            vec![Constant::I64(1)],
            vec![
                Uop::Funcf { frame_slots: 1 },
                Uop::Kimm { dst: 0, kidx: k(0) },
                Uop::Ret { src: 0 },
            ],
        )
        .expect("valid function");
        Module::new(
            name,
            TargetClass::Bytecode,
            Hash128::compute(name.as_bytes()),
        )
        .with_function(answer)
    };
    let root = leaf("root").with_dep("leaf", Hash128::compute(b"leaf"));
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    on.load(root, |name, _| Some(leaf(name)))
        .expect("the walk installs");
    for name in ["root", "leaf"] {
        let lowered = on
            .registry()
            .current_version(name)
            .expect("installed")
            .lowering();
        assert!(lowered.is_some(), "{name} lowered behind the switch");
    }
}

/// The count-move seam leg: the placed RC word over a borrowed word runs
/// through the compiled page's RC shim, and the heap's count is asserted
/// before and after through the objects seam — both switch states. The
/// host's claim holds the object past the run and the intern pin releases
/// at the root's death, so the shim's inc is the one count that survives:
/// one before the run, two after, the same number the interpreted arm
/// leaves.
fn rc_move_module() -> Module {
    let leaf = Function::new(
        "rcmove",
        layout(&[Ref, I64], 0, 0),
        vec![Constant::Str("x".to_owned()), Constant::I64(7)],
        vec![
            Uop::Funcf { frame_slots: 2 }.into(), // 0
            Uop::KstrBorrow { dst: 0, kidx: k(0) }.into(), /* 1: the pinned
                                                   * canonical word */
            ds_vm::abi::Inst::Rc(ds_vm::abi::uop::RcOp::Inc { src: 0 }), // 2: the count in
            Uop::Kimm { dst: 1, kidx: k(1) }.into(),                     // 3
            Uop::Ret { src: 1 }.into(),                                  // 4
        ],
    )
    .expect("valid function");
    let main = Function::new(
        "main",
        layout(&[I64], 0, 1),
        vec![Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 1 }, // 0
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // 1
            Uop::Halt { slot: 0 },         // 2: the answer overlays the staged word
        ],
    )
    .expect("valid function");
    Module::new("rcmove", TargetClass::Bytecode, Hash128::compute(b"rcmove"))
        .with_function(leaf)
        .with_function(main)
}

#[test]
fn the_compiled_rc_shim_moves_the_count_the_interpreted_arm_moves() {
    // tier 1 first: the same numbers the compiled arm must answer
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(rc_move_module())
        .expect("module installs");
    let off_text = off.intern_str("x"); // the host's claim: the count at one
    let Value::Ref(off_id) = off_text else {
        panic!("an interned string ref")
    };
    assert_eq!(
        off.objects().rc_at(off_id.id()),
        Ok(2),
        "the host claim plus the row's pin before the run"
    );
    assert_eq!(
        off.run("rcmove", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(7)))
    );
    assert_eq!(
        off.objects().rc_at(off_id.id()),
        Ok(2),
        "the interpreted inc survived the run, the pin released at the root's death door"
    );

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(rc_move_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    if ds_jit::word1::available() {
        let leaf = &version.functions()[0];
        assert_eq!(
            leaf.entry.tier(),
            Tier::Compiled,
            "the count-move leaf flips"
        );
        let facts = version
            .word1(0)
            .expect("the leaf's facts row rode the flip");
        assert_eq!(facts.answer, I64);
        assert!(facts.scratch <= ds_jit::word1::SCRATCH_SLOTS);
    }
    let on_text = on.intern_str("x");
    let Value::Ref(on_id) = on_text else {
        panic!("an interned string ref")
    };
    assert_eq!(
        on.objects().rc_at(on_id.id()),
        Ok(2),
        "the host claim plus the row's pin before the run"
    );
    assert_eq!(
        on.run("rcmove", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(7)))
    );
    assert_eq!(
        on.objects().rc_at(on_id.id()),
        Ok(2),
        "the shim's inc survived the run: it moved through the context, the pin released at the \
         door"
    );
}

/// The concatenation's claims-seam leg: the compiled page's concat shim
/// interns the joined bytes and spends the produced row's claim on the
/// running fiber's ledger — the count the producer owns — and the row
/// releases exactly at the owner's death door (the next run's reset, the
/// ledger drain), the same numbers the interpreted arm leaves.
fn concat_claim_module() -> Module {
    let leaf = Function::new(
        "catmove",
        layout(&[Ref, Ref, Ref, I64], 0, 0),
        vec![
            Constant::Str("ab".to_owned()),
            Constant::Str("cd".to_owned()),
            Constant::I64(7),
        ],
        vec![
            Uop::Funcf { frame_slots: 4 },          // 0
            Uop::KstrBorrow { dst: 0, kidx: k(0) }, // 1: the pinned canonical word
            Uop::KstrBorrow { dst: 1, kidx: k(1) }, // 2
            Uop::StrCat {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: the fresh row, the producer's claim
            Uop::Kimm { dst: 3, kidx: k(2) },       // 4
            Uop::Ret { src: 3 },                    // 5
        ],
    )
    .expect("valid function");
    let main = Function::new(
        "main",
        layout(&[I64], 0, 1),
        vec![Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 1 }, // 0
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // 1
            Uop::Halt { slot: 0 },         // 2: the answer overlays the staged word
        ],
    )
    .expect("valid function");
    // a scalar entry that allocates nothing: its run's reset door is the
    // death walk that releases the previous drive's kept claims
    let main2 = Function::new("main2", layout(&[I64], 0, 1), vec![Constant::I64(0)], vec![
        Uop::Funcf { frame_slots: 1 },    // 0
        Uop::Kimm { dst: 0, kidx: k(0) }, // 1
        Uop::Halt { slot: 0 },            // 2
    ])
    .expect("valid function");
    Module::new("concat", TargetClass::Bytecode, Hash128::compute(b"concat"))
        .with_function(leaf)
        .with_function(main)
        .with_function(main2)
}

#[test]
fn the_compiled_concat_claims_the_row_the_interpreted_arm_claims() {
    // tier 1 first: the same numbers the compiled arm must answer
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(concat_claim_module())
        .expect("module installs");
    let off_answer = off
        .run("concat", "main", &[])
        .expect("the off drive answers");
    assert_eq!(off_answer, FrameAnswer::one(Value::I64(7)));
    // the produced row lives past the run on the producer's claim alone
    // (the completed root's death released the borrow pins; the ledger
    // claim is the one count that survives it)
    assert_eq!(
        off.objects().len(),
        1,
        "the one produced row is the store's only live object"
    );
    assert_eq!(
        off.objects().rc_at(2),
        Ok(1),
        "the producer's claim is the row's whole count"
    );
    // the owner's death door: the next run's reset drains the ledger and
    // releases the pins, and the produced row frees with the constants
    let off_reset = off
        .run("concat", "main2", &[])
        .expect("the reset drive answers");
    assert_eq!(off_reset, FrameAnswer::one(Value::I64(0)));
    assert!(
        off.objects().is_empty(),
        "the produced row released at the owner's death door: {} live",
        off.objects().len()
    );

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(concat_claim_module())
        .expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    if ds_jit::word1::available() {
        let leaf = &version.functions()[0];
        assert_eq!(leaf.entry.tier(), Tier::Compiled, "the concat leaf flips");
        let facts = version
            .word1(0)
            .expect("the leaf's facts row rode the flip");
        assert_eq!(facts.answer, I64);
        assert!(facts.scratch <= ds_jit::word1::SCRATCH_SLOTS);
    }
    let on_answer = on.run("concat", "main", &[]).expect("the on drive answers");
    assert_eq!(on_answer, FrameAnswer::one(Value::I64(7)));
    assert_eq!(
        on.objects().len(),
        1,
        "the shim's row is the one produced object, the pins already released"
    );
    assert_eq!(
        on.objects().rc_at(2),
        Ok(1),
        "the shim spent the claim: the row's count is the producer's own"
    );
    let on_reset = on
        .run("concat", "main2", &[])
        .expect("the reset drive answers");
    assert_eq!(on_reset, FrameAnswer::one(Value::I64(0)));
    assert!(
        on.objects().is_empty(),
        "the shim's claim released at the owner's death door: {} live",
        on.objects().len()
    );
}

/// The claiming load's claims-seam leg: the compiled page's claiming
/// intern interns the pool text on the running fiber's store and enters
/// the produced word's claim on the running fiber's ledger row — the
/// interpreter's own claiming arm — and the row releases exactly at the
/// owner's death door (the next run's reset, the ledger drain), the same
/// numbers the interpreted arm leaves.
fn claim_load_module() -> Module {
    let leaf = Function::new(
        "claimmove",
        layout(&[Ref, I64], 0, 0),
        vec![Constant::Str("ab".to_owned()), Constant::I64(7)],
        vec![
            Uop::Funcf { frame_slots: 2 },    // 0
            Uop::Kstr { dst: 0, kidx: k(0) }, // 1: the claim shape
            Uop::Kimm { dst: 1, kidx: k(1) }, // 2
            Uop::Ret { src: 1 },              // 3
        ],
    )
    .expect("valid function");
    let main = Function::new(
        "main",
        layout(&[I64], 0, 1),
        vec![Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 1 }, // 0
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // 1
            Uop::Halt { slot: 0 },         // 2: the answer overlays the staged word
        ],
    )
    .expect("valid function");
    // a scalar entry that allocates nothing: its run's reset door is the
    // death walk that releases the previous drive's kept claims
    let main2 = Function::new("main2", layout(&[I64], 0, 1), vec![Constant::I64(0)], vec![
        Uop::Funcf { frame_slots: 1 },    // 0
        Uop::Kimm { dst: 0, kidx: k(0) }, // 1
        Uop::Halt { slot: 0 },            // 2
    ])
    .expect("valid function");
    Module::new(
        "claimload",
        TargetClass::Bytecode,
        Hash128::compute(b"claimload"),
    )
    .with_function(leaf)
    .with_function(main)
    .with_function(main2)
}

#[test]
fn the_compiled_claim_load_claims_the_row_the_interpreted_arm_claims() {
    // tier 1 first: the same numbers the compiled arm must answer
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(claim_load_module())
        .expect("module installs");
    let off_answer = off
        .run("claimload", "main", &[])
        .expect("the off drive answers");
    assert_eq!(off_answer, FrameAnswer::one(Value::I64(7)));
    // the claimed row lives past the run on the load's claim alone (the
    // claim intern is unpinned, so no borrow pin outlives the completed
    // root's death door)
    assert_eq!(
        off.objects().len(),
        1,
        "the one claimed row is the store's only live object"
    );
    assert_eq!(
        off.objects().rc_at(0),
        Ok(1),
        "the load's claim is the row's whole count"
    );
    // the owner's death door: the next run's reset drains the ledger and
    // the unpinned row frees
    let off_reset = off
        .run("claimload", "main2", &[])
        .expect("the reset drive answers");
    assert_eq!(off_reset, FrameAnswer::one(Value::I64(0)));
    assert!(
        off.objects().is_empty(),
        "the claim released at the owner's death door: {} live",
        off.objects().len()
    );

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(claim_load_module())
        .expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    if ds_jit::word1::available() {
        let leaf = &version.functions()[0];
        assert_eq!(leaf.entry.tier(), Tier::Compiled, "the claim leaf flips");
        let facts = version
            .word1(0)
            .expect("the leaf's facts row rode the flip");
        assert_eq!(facts.answer, I64);
        assert!(facts.scratch <= ds_jit::word1::SCRATCH_SLOTS);
    }
    let on_answer = on
        .run("claimload", "main", &[])
        .expect("the on drive answers");
    assert_eq!(on_answer, FrameAnswer::one(Value::I64(7)));
    assert_eq!(
        on.objects().len(),
        1,
        "the shim's row is the one claimed object, the pins already released"
    );
    assert_eq!(
        on.objects().rc_at(0),
        Ok(1),
        "the shim entered the claim: the row's count is the load's own"
    );
    let on_reset = on
        .run("claimload", "main2", &[])
        .expect("the reset drive answers");
    assert_eq!(on_reset, FrameAnswer::one(Value::I64(0)));
    assert!(
        on.objects().is_empty(),
        "the shim's claim released at the owner's death door: {} live",
        on.objects().len()
    );
}

/// The callable rows' module: the ord pair's page carries the staged
/// comparator as a baked mint and re-enters it through the hosted seam —
/// the whole covered chain (the comparator leaf, the ord caller, and the
/// driver over it) flips at install, and the run answers the tier-1
/// answer through the seam. The comparator answers a constant negative
/// ordering, so `max` selects the second span and `min` the first:
/// `2 * max + min = 2 * 5 + 7 = 17`.
#[test]
fn the_callable_row_flip_answers_tier1() {
    fn callable_module() -> Module {
        let ord = Function::new(
            "ord",
            layout(&[I64, I64, I64], 2, 1),
            vec![Constant::I64(-1)],
            vec![
                Uop::Funcf { frame_slots: 3 },
                Uop::Kimm { dst: 2, kidx: k(0) },
                Uop::Ret { src: 2 },
            ],
        )
        .expect("valid function");
        let pick = Function::new(
            "pick",
            layout(&[I64, I64, I64, Raw, Raw, Raw], 2, 3),
            vec![
                Constant::NativeCall {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: ds_abi::native::BUILTIN_MAX,
                    answer: vec![I64],
                },
                Constant::NativeCall {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: ds_abi::native::BUILTIN_MIN,
                    answer: vec![I64],
                },
                Constant::FuncRef {
                    key: FuncRefKey::Dep(0),
                    func: 0,
                },
            ],
            vec![
                Uop::Funcf { frame_slots: 6 },
                Uop::Mov { dst: 3, src: 0 },
                Uop::Mov { dst: 4, src: 1 },
                Uop::Kconst { dst: 5, kidx: k(2) },
                Uop::Callg {
                    callee: k(0),
                    nargs: 3,
                },
                Uop::AddI64 {
                    dst: 2,
                    lhs: 3,
                    rhs: 3,
                },
                Uop::Mov { dst: 3, src: 0 },
                Uop::Mov { dst: 4, src: 1 },
                Uop::Kconst { dst: 5, kidx: k(2) },
                Uop::Callg {
                    callee: k(1),
                    nargs: 3,
                },
                Uop::AddI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 3,
                },
                Uop::Ret { src: 2 },
            ],
        )
        .expect("valid function");
        let entry = Function::new(
            "entry",
            layout(&[I64, I64, I64, Raw, Raw], 2, 2),
            vec![Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 1,
            }],
            vec![
                Uop::Funcf { frame_slots: 5 },
                Uop::Mov { dst: 3, src: 0 },
                Uop::Mov { dst: 4, src: 1 },
                Uop::Call {
                    callee: k(0),
                    nargs: 2,
                },
                Uop::Mov { dst: 2, src: 3 },
                Uop::AddI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 2,
                },
                Uop::Ret { src: 2 },
            ],
        )
        .expect("valid function");
        Module::new(
            "callable",
            TargetClass::Bytecode,
            Hash128::compute(b"callable"),
        )
        .with_function(ord)
        .with_function(pick)
        .with_function(entry)
    }
    let mut off = Vm::new(ModuleRegistry::new());
    let _row_off = off
        .install_dsmod(callable_module())
        .expect("module installs");
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(callable_module())
        .expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    if ds_jit::word1::available() {
        for (index, name) in [(0usize, "ord"), (1, "pick"), (2, "entry")] {
            let f = &version.functions()[index];
            assert_eq!(
                f.entry.tier(),
                Tier::Compiled,
                "{name}: the covered chain's body flips"
            );
        }
    } else {
        for index in 0..3 {
            assert_eq!(
                version.functions()[index].entry.tier(),
                Tier::Interpreted,
                "no stencils, no flip"
            );
        }
    }
    // the comparator's ordering is a constant, so the selections are
    // positional: `max` always takes the second span and `min` the
    // first — pick(a, b) answers 2 * b + a, the entry's fold doubling it
    assert_eq!(
        on.run("callable", "entry", &[Value::I64(7), Value::I64(5)]),
        Ok(FrameAnswer::one(Value::I64(34)))
    );
    assert_eq!(
        on.run("callable", "entry", &[Value::I64(5), Value::I64(7)]),
        Ok(FrameAnswer::one(Value::I64(38)))
    );
}
// The partial-install pins: a real module shape whose functions split —
// one covered body, one body the lowering refuses, one caller that names
// the refused one — rides the per-function map. The covered function
// flips, the refused pair stays interpreted, the cross-boundary calls
// answer exactly tier 1's, and a trap under a compiled callee renders the
// mixed frame chain (one page row, one interpreted frame) tier 1 renders.

/// The mixed module: `leaf(x) = x * 3 + 1` lowers and compiles,
/// `refused(_)` carries the CLOSURE_NEW face and lowers not at pass 2,
/// `opaque` carries the NoAnswerPath face and lowers not at pass 1, and
/// `main` names all three — its call to the pass-1-refused one has no
/// answer kinds to stage from, so the caller's own lowering refuses with
/// the callee cascade.
fn mixed_module() -> Module {
    let leaf = Function::new(
        "leaf",
        layout(&[I64, I64, I64], 1, 1),
        vec![Constant::I64(3), Constant::I64(1)],
        vec![
            Uop::Funcf { frame_slots: 3 },    // 0
            Uop::Kimm { dst: 2, kidx: k(0) }, // 1
            Uop::WrapMulI64 {
                dst: 1,
                lhs: 0,
                rhs: 2,
            }, // 2
            Uop::Kimm { dst: 2, kidx: k(1) }, // 3
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 1,
                rhs: 2,
            }, // 4
            Uop::Ret { src: 2 },              // 5
        ],
    )
    .expect("valid function");
    let refused = Function::new(
        "refused",
        layout(&[I64, Fn, Ref, I64], 1, 1),
        vec![
            Constant::I64(7),
            // the mint the closure new reads: the refused body itself
            Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 1,
            },
        ],
        vec![
            Uop::Funcf { frame_slots: 4 },      // 0
            Uop::Kconst { dst: 1, kidx: k(1) }, // 1: the Fn word
            Uop::Mov { dst: 0, src: 3 },        // 2: the overlay read, the face
            Uop::Kimm { dst: 3, kidx: k(0) },   // 3
            Uop::Ret { src: 3 },                // 4
        ],
    )
    .expect("valid function");
    // a pass-1 refusal: the body never answers, so the answer width the
    // lowering fixes per function has no source
    let opaque = Function::new(
        "opaque",
        layout(&[I64, I64], 1, 1),
        vec![Constant::I64(0)],
        vec![Uop::Funcf { frame_slots: 2 }, Uop::Kimm {
            dst: 0,
            kidx: k(0),
        }],
    )
    .expect("valid function");
    let main = Function::new(
        "main",
        // the one outgoing-argument slot is the overlay every call stages
        // into and every answer lands on
        layout(&[I64, I64, Bool, Raw], 0, 1),
        vec![
            Constant::Bool(false),
            Constant::I64(5),
            Constant::I64(9),
            Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 0,
            },
            Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 1,
            },
            Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 2,
            },
        ],
        vec![
            Uop::Funcf { frame_slots: 4 },        // 0
            Uop::Kconst { dst: 2, kidx: k(0) },   // 1: false
            Uop::JmpifNot { cond: 2, target: 6 }, // 2: never taken
            Uop::Kimm { dst: 3, kidx: k(1) },     // 3: (skipped) stage
            Uop::Call {
                callee: k(5),
                nargs: 1,
            }, // 4: (skipped) the unlowered callee
            Uop::Mov { dst: 1, src: 3 },          // 5: (skipped)
            Uop::Kimm { dst: 3, kidx: k(1) },     // 6: stage 5
            Uop::Call {
                callee: k(3),
                nargs: 1,
            }, // 7: the covered leaf
            Uop::Mov { dst: 0, src: 3 },          // 8: leaf's answer
            Uop::Kimm { dst: 3, kidx: k(2) },     // 9: stage 9
            Uop::Call {
                callee: k(4),
                nargs: 1,
            }, // 10: the refused body
            Uop::Mov { dst: 1, src: 3 },          // 11: refused's answer
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 1,
            }, // 12
            Uop::Halt { slot: 0 },                // 13
        ],
    )
    .expect("valid function");
    Module::new("mixed", TargetClass::Bytecode, Hash128::compute(b"mixed"))
        .with_function(leaf)
        .with_function(refused)
        .with_function(opaque)
        .with_function(main)
}

#[test]
fn a_mixed_module_flips_its_covered_function_and_answers_tier1() {
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(mixed_module()).expect("module installs");
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(mixed_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let lowered = version
        .lowering()
        .expect("the switch builds the per-function map");
    assert!(lowered.function(0).is_some(), "the covered leaf lowers");
    assert!(
        lowered.function(1).is_none(),
        "the overlay-read body lowers not"
    );
    assert!(lowered.function(2).is_none(), "the pass-1 face lowers not");
    assert!(
        lowered.function(3).is_none(),
        "a caller over an unlowered callee lowers not"
    );
    assert_eq!(
        lowered.refusals[1],
        Some(ds_jit::LowerError::UndefSlotRead { pc: 2, slot: 3 }),
        "the refused body's own face"
    );
    assert_eq!(
        lowered.refusals[2],
        Some(ds_jit::LowerError::NoAnswerPath {
            name: "opaque".to_owned(),
        }),
        "the pass-1 face"
    );
    assert!(
        matches!(
            lowered.refusals[3],
            Some(ds_jit::LowerError::CalleeUnlowered { .. })
        ),
        "the caller's face names the call site"
    );
    if ds_jit::word1::available() {
        assert_eq!(
            version.functions()[0].entry.tier(),
            Tier::Compiled,
            "the covered leaf flips alone"
        );
        assert_eq!(
            version.functions()[1].entry.tier(),
            Tier::Interpreted,
            "the refused body stays interpreted"
        );
        assert_eq!(
            version.functions()[3].entry.tier(),
            Tier::Interpreted,
            "the caller stays interpreted"
        );
        assert!(version.word1(0).is_some());
        for index in [1usize, 2, 3] {
            assert!(
                version
                    .word1(u32::try_from(index).expect("index"))
                    .is_none(),
                "no row without a flip"
            );
        }
    }
    // leaf(5) = 16, refused(9) = 7, 16 + 7 = 23 — the interpreted main's
    // call into the compiled leaf rides the seam, its call into the
    // refused body rides the interpreted push
    let answer = Ok(FrameAnswer::one(Value::I64(23)));
    assert_eq!(off.run("mixed", "main", &[]), answer);
    assert_eq!(on.run("mixed", "main", &[]), answer);
}

/// The trap leg over the same mixed shape: `boom(x, y) = x / y` lowers
/// and compiles (the divide-by-zero edge is a covered trap), the entry
/// names it and stays interpreted (its HALT is outside the writer's
/// shapes), and the zero divisor traps under the page. Both tiers raise
/// the same trap and render the same mixed frame chain — the page's row
/// above the interpreted entry frame.
fn mixed_trap_module() -> Module {
    let boom = Function::new(
        "boom",
        layout(&[I64, I64, I64, I64, I64], 2, 2),
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::DivI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            Uop::Ret { src: 2 },           // 2
        ],
    )
    .expect("valid function");
    let main = Function::new(
        "main",
        layout(&[I64, I64, Raw, Raw], 0, 2),
        vec![Constant::I64(6), Constant::I64(0), Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 4 },    // 0
            Uop::Kimm { dst: 2, kidx: k(0) }, // 1: stage x
            Uop::Kimm { dst: 3, kidx: k(1) }, // 2: stage y
            Uop::Call {
                callee: k(2),
                nargs: 2,
            }, // 3: the compiled callee
            Uop::Halt { slot: 2 },            // 4
        ],
    )
    .expect("valid function");
    Module::new(
        "mixedtrap",
        TargetClass::Bytecode,
        Hash128::compute(b"mixedtrap"),
    )
    .with_function(boom)
    .with_function(main)
}

#[test]
fn a_mixed_boundary_trap_renders_the_mixed_frame_chain() {
    let drive = |tier2: bool| -> (Trap, Vec<(String, String, String)>) {
        let mut vm = Vm::new(ModuleRegistry::new());
        if tier2 {
            vm.enable_tier2();
        }
        vm.install_dsmod(mixed_trap_module())
            .expect("module installs");
        let trap = vm.run("mixedtrap", "main", &[]).expect_err("zero divisor");
        let frames = vm
            .backtrace()
            .into_iter()
            .map(|frame| {
                (
                    frame.module.clone(),
                    frame.func.clone(),
                    format!("{:?}", frame.pc),
                )
            })
            .collect();
        (trap, frames)
    };
    let (off_trap, off_frames) = drive(false);
    let (on_trap, on_frames) = drive(true);
    assert_eq!(off_trap, on_trap, "the tiers raise the same trap");
    assert_eq!(
        off_trap,
        Trap::DivideByZero,
        "the page's checked divide raises the interpreted trap"
    );
    assert_eq!(off_frames, on_frames, "the mixed frame chain renders alike");
    assert_eq!(
        on_frames.len(),
        2,
        "one page row above one interpreted frame"
    );
}
