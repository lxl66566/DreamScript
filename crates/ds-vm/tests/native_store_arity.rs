//! The dispatcher's variadic arity gate over the hooked list stores: a
//! staging shorter than the row's named word count refuses at the call
//! site, so the store bodies read their named prefix unconditionally.

use ds_vm::{
    Const, ConstFuncRef, FunctionDef, ModuleRegistry, ModuleVersion, Trap, Vm,
    abi::{
        ConstIdx, FrameLayout,
        SlotType::{I64, Ref},
        native::{BUILTIN_LIST_INSERT, BUILTIN_LIST_SET, BUILTIN_MODULE},
        uop::Uop,
    },
    assemble, native,
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

/// The one entry: stage the list word and the index word, then CALL the
/// store row with that two-word span — the third named word never staged.
fn short_store_call(row: u32) -> ModuleVersion {
    let entry = FunctionDef {
        name: "main".into(),
        layout: FrameLayout::new(vec![Ref, I64], 0, 2).expect("valid fixture layout"),
        pool: vec![
            Const::Str("xs".into()),
            Const::I64(0),
            Const::FuncRef(ConstFuncRef::Named {
                module: BUILTIN_MODULE.into(),
                func: row,
            }),
        ],
        code: assemble(&[
            Uop::Funcf { frame_slots: 2 },
            Uop::Kstr { dst: 0, kidx: k(0) },
            Uop::Kimm { dst: 1, kidx: k(1) },
            Uop::Call {
                callee: k(2),
                nargs: 2,
            },
            Uop::Ret { src: 0 },
        ])
        .expect("fixture body encodes"),
    };
    ModuleVersion::new("app", vec![entry]).expect("valid app module")
}

/// The rows name three words apiece (`list_set`'s element starts at the
/// third), and the variadic gate demands at least the named count, so a
/// two-word staging answers the same `ArityMismatch` with or without a
/// check inside the body.
#[test]
fn a_store_span_short_of_its_named_words_refuses_at_the_site() {
    let table = native::builtin_module();
    for row in [BUILTIN_LIST_SET, BUILTIN_LIST_INSERT] {
        let store = &table[row as usize];
        assert!(
            store.variadic,
            "{}: the element span stages variadic",
            store.name
        );
        assert_eq!(
            store.params.len(),
            3,
            "{}: the named words the site gate demands",
            store.name
        );
        let mut reg = ModuleRegistry::new();
        reg.install_native(BUILTIN_MODULE, native::builtin_module());
        reg.install(short_store_call(row));
        let mut vm = Vm::new(reg);
        assert_eq!(
            vm.run("app", "main", &[]),
            Err(Trap::ArityMismatch {
                expected: 3,
                given: 2,
            }),
            "{}: the site gate answers the short span",
            store.name
        );
    }
}
