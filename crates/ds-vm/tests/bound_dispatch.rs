//! Bound-artifact dispatch fixtures: the VM's bound tier end to end
//! over a real C-ABI cdylib the host's rustc builds at test time. The
//! module installs under its manifest artifact name, a pool
//! `Constant::Bound` callee addresses one export by its enumeration
//! index, and the CALL and CALLT arms marshal the staged words per their
//! own kinds and box the foreign answer per the constant's return word —
//! a pair answer becoming a fresh object on the running fiber's store —
//! the loader's install validation and the honest refusals pinned beside
//! the answers.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_abi::{BoundRet, SlideError};

mod support;
use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass, read, write};
use ds_vm::{
    BoundModule, FrameAnswer, LoadError, ModuleRegistry, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{F64, I64},
        uop::Uop,
    },
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn layout(slots: &[SlotType], params: usize, args: usize) -> FrameLayout {
    FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout")
}

/// The fixture library's file name per platform: the loader-recognized
/// spelling rustc emits for a cdylib.
fn library_name() -> &'static str {
    if cfg!(windows) {
        "dsvm_bound_fixture.dll"
    } else if cfg!(target_os = "macos") {
        "libdsvm_bound_fixture.dylib"
    } else {
        "libdsvm_bound_fixture.so"
    }
}

/// A unique guarded temp dir per tag, removed at the test thread's
/// exit.
fn temp_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-vm-bound-{tag}-"))
}

/// Compiles the fixture cdylib into `dir` and answers its bytes. Cargo
/// sets `RUSTC` for the test binary, so a build failure is a test
/// failure carrying rustc's own stderr — never a silent pass.
fn build_fixture(dir: &Path) -> Vec<u8> {
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let out = dir.join(library_name());
    let built = Command::new(rustc)
        .arg("--edition=2024")
        .arg("--crate-type=cdylib")
        .arg("--crate-name=dsvm_bound_fixture")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/bound_cdylib.rs"
        ))
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap_or_else(|error| panic!("the fixture's rustc runs: {error}"));
    assert!(
        built.status.success(),
        "the fixture cdylib builds (rustc stderr: {})",
        String::from_utf8_lossy(&built.stderr)
    );
    fs::read(&out).expect("the built fixture reads back")
}

/// The fixture build written out for the loader.
fn fixture(tag: &str) -> (Vec<u8>, PathBuf) {
    let dir = temp_dir(tag);
    let bytes = build_fixture(&dir);
    let path = dir.join(library_name());
    (bytes, path)
}

/// Rewrites one export name in the fixture's bytes in place: both the
/// dynamic string table and the symbol table spell the same bytes, so
/// the enumeration reports the new name while the loader resolves no
/// address for it — a PE forwarder into a missing DLL, an ELF name
/// exported at a non-default version, in miniature.
fn rename_export(bytes: &mut [u8], from: &str, to: &str) {
    assert_eq!(
        from.len(),
        to.len(),
        "the rewrite keeps every table offset in place"
    );
    let mut renamed = 0;
    for at in 0..bytes.len() - from.len() {
        if &bytes[at..at + from.len()] == from.as_bytes() {
            bytes[at..at + from.len()].copy_from_slice(to.as_bytes());
            renamed += 1;
        }
    }
    assert!(renamed > 0, "the fixture's bytes spell `{from}`");
}

/// The fixture with `ds_scale` renamed to `ds_alias`: one enumerated
/// export the loader resolves nothing for, beside the exports it does.
fn fixture_with_unresolvable_export(tag: &str) -> (Vec<u8>, PathBuf) {
    let (mut bytes, path) = fixture(tag);
    rename_export(&mut bytes, "ds_scale", "ds_alias");
    fs::write(&path, &bytes).expect("the rewritten fixture writes back");
    (bytes, path)
}

/// Rewrites one export's recorded ELF symbol type in place: a minimal
/// walk over the fixture's own program headers, dynamic table, and
/// dynamic symbol table locates the export's entries, and each defined
/// global function entry's `st_info` type nibble flips to `STT_NOTYPE` —
/// the linker-alias and assembly spelling. The same symbol stays at the
/// same address, still resolving and calling.
#[cfg(target_os = "linux")]
// the walk reads the fixture's own 64-bit fields, trusted rustc output
#[allow(clippy::cast_possible_truncation)]
fn retype_export_to_notype(bytes: &mut [u8], name: &str) {
    fn rd16(bytes: &[u8], at: usize) -> u16 {
        u16::from_le_bytes(bytes[at..at + 2].try_into().expect("two bytes"))
    }

    fn rd32(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
    }

    fn rd64(bytes: &[u8], at: usize) -> u64 {
        u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"))
    }

    assert_eq!(&bytes[0..4], b"\x7fELF", "the fixture is an ELF image");
    let phoff = rd64(bytes, 0x20) as usize;
    let phentsize = usize::from(rd16(bytes, 0x36));
    let phnum = usize::from(rd16(bytes, 0x38));
    // (file offset, virtual address, file size) per PT_LOAD
    let mut loads: Vec<(usize, u64, usize)> = Vec::new();
    let mut dynamic = None;
    for index in 0..phnum {
        let header = phoff + index * phentsize;
        match rd32(bytes, header) {
            1 => {
                let offset = rd64(bytes, header + 8) as usize;
                let vaddr = rd64(bytes, header + 16);
                let filesz = rd64(bytes, header + 32) as usize;
                loads.push((offset, vaddr, filesz));
            },
            2 => dynamic = Some(rd64(bytes, header + 8)),
            _ => {},
        }
    }
    let to_file = |address: u64| -> usize {
        loads
            .iter()
            .find(|&&(_, vaddr, filesz)| {
                address >= vaddr && address < vaddr.saturating_add(filesz as u64)
            })
            .map(|&(offset, vaddr, _)| offset + (address as usize - vaddr as usize))
            .expect("the fixture's dynamic addresses map into its PT_LOAD segments")
    };
    // the PT_DYNAMIC header carries the table's own file offset
    let dynamic = dynamic.expect("the fixture carries a PT_DYNAMIC") as usize;
    let mut strtab = None;
    let mut symtab = None;
    let mut at = dynamic;
    loop {
        let tag = i64::try_from(rd64(bytes, at)).expect("the dynamic tag fits i64");
        let value = rd64(bytes, at + 8);
        match tag {
            0 => break,
            5 => strtab = Some(value),
            6 => symtab = Some(value),
            _ => {},
        }
        at += 16;
    }
    let strtab = to_file(strtab.expect("the fixture carries a DT_STRTAB"));
    let symtab = to_file(symtab.expect("the fixture carries a DT_SYMTAB"));
    // the dynamic symbol table ends at its string table in the fixture's
    // layout, bounding the walk
    let mut retyped = 0;
    let mut entry = symtab;
    while entry + 24 <= strtab {
        let info = bytes[entry + 4];
        let (bind, typ) = (info >> 4, info & 0xf);
        let shndx = rd16(bytes, entry + 6);
        if (bind == 1 || bind == 2) && typ == 2 && shndx != 0 && rd64(bytes, entry + 8) != 0 {
            let name_off = rd32(bytes, entry) as usize;
            let spelled = &bytes[strtab + name_off..strtab + name_off + name.len()];
            if spelled == name.as_bytes() {
                bytes[entry + 4] = 0x10; // STB_GLOBAL | STT_NOTYPE
                retyped += 1;
            }
        }
        entry += 24;
    }
    assert!(
        retyped > 0,
        "the fixture's dynamic symbol table spells `{name}` as a global function"
    );
}

/// The fixture's bound module plus its export enumeration: the order is
/// the table's index space.
fn bound_of(bytes: &[u8], path: &Path) -> (BoundModule, Vec<String>) {
    let library = ds_ffi::Library::open(path).expect("the loader takes the fixture");
    let names = ds_ffi::enumerate(bytes).expect("the export tables read");
    let module = BoundModule::bind(library, bytes).expect("the fixture binds");
    (module, names)
}

/// The fixture's bound module over the same bytes, a second load for a
/// second VM (the loader's reference counting keeps both live).
fn bound_again(bytes: &[u8], path: &Path) -> BoundModule {
    bound_of(bytes, path).0
}

/// One entry module calling a bound symbol: `main` stages every pool
/// constant but the last into the argument area, one word each, and
/// calls (or tail-calls) the last constant — the bound symbol — the
/// answer returning from the overlay slot.
fn call_module(slots: &[SlotType], consts: Vec<Constant>, tail: bool) -> Module {
    let nargs = consts.len() - 1;
    let stage = |body: &mut Vec<Uop>, index: u8, kidx: u16| {
        // an i64 constant stages through KIMM, every other scalar through
        // KCONST (the pool-kind rule the install validation pins)
        if matches!(consts[usize::from(kidx)], Constant::I64(_)) {
            body.push(Uop::Kimm {
                dst: index,
                kidx: k(kidx),
            });
        } else {
            body.push(Uop::Kconst {
                dst: index,
                kidx: k(kidx),
            });
        }
    };
    let mut body = vec![Uop::Funcf {
        frame_slots: u16::try_from(slots.len()).expect("the fixture frame fits u16"),
    }];
    for position in 0..nargs {
        stage(
            &mut body,
            u8::try_from(position).expect("the staged arguments fit u8"),
            u16::try_from(position).expect("the constant index fits u16"),
        );
    }
    let callee = k(u16::try_from(nargs).expect("the constant index fits u16"));
    let nargs = u8::try_from(nargs).expect("the staged arguments fit u8");
    if tail {
        body.push(Uop::Callt { callee, nargs });
    } else {
        body.push(Uop::Call { callee, nargs });
        body.push(Uop::Ret { src: 0 });
    }
    let main =
        Function::new("main", layout(slots, 0, slots.len()), consts, body).expect("valid function");
    Module::new(
        "app",
        TargetClass::Bytecode,
        Hash128::compute(b"bound dispatch source"),
    )
    .with_function(main)
}

/// A VM with the fixture installed as `math` and one module loaded
/// through the dsmod round-trip (the install path the run drives).
fn vm_over(bound: BoundModule, module: &Module) -> Vm {
    let mut registry = ModuleRegistry::new();
    registry.install_bound("math", bound);
    let mut vm = Vm::new(registry);
    vm.install_dsmod(read(&write(module)).expect("the module round-trips"))
        .expect("the module installs");
    vm
}

/// The bound call answers over both call arms: the GP pair marshals, the
/// scalar answer overlaying argument slot 0 for a CALL and riding the
/// reused frame for the tail form.
#[test]
fn a_bound_call_answers_over_call_and_tail() {
    let (bytes, path) = fixture("answer");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_add")
        .expect("the fixture exports ds_add");
    for tail in [false, true] {
        let module = call_module(
            &[I64, I64],
            vec![Constant::I64(20), Constant::I64(22), Constant::Bound {
                module: "math".to_owned(),
                index: u32::try_from(index).expect("the export index fits u32"),
                ret: BoundRet::Int,
                params: Vec::new(),
            }],
            tail,
        );
        let mut vm = vm_over(bound_again(&bytes, &path), &module);
        assert_eq!(
            vm.run("app", "main", &[]),
            Ok(FrameAnswer::one(Value::I64(42))),
            "the bound {} answers",
            if tail { "tail call" } else { "call" }
        );
    }
}

/// The FP pair marshals through the same dispatch, the answer boxed by
/// the constant's return kind.
#[test]
fn the_fp_pair_answers() {
    let (bytes, path) = fixture("fp");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_scale")
        .expect("the fixture exports ds_scale");
    let module = call_module(
        &[F64, F64],
        vec![Constant::F64(1.5), Constant::F64(4.0), Constant::Bound {
            module: "math".to_owned(),
            index: u32::try_from(index).expect("the export index fits u32"),
            ret: BoundRet::Float,
            params: Vec::new(),
        }],
        false,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    assert_eq!(
        vm.run("app", "main", &[]),
        Ok(FrameAnswer::one(Value::F64(6.0))),
        "the FP pair marshals"
    );
}

/// The mixed GP+FP sequence marshals: the bool word rides the GP file
/// and the float the FP file in one call.
#[test]
fn the_mixed_gp_fp_sequence_answers() {
    let (bytes, path) = fixture("mixed");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_gated")
        .expect("the fixture exports ds_gated");
    let module = call_module(
        &[SlotType::Bool, F64],
        vec![Constant::Bool(true), Constant::F64(3.5), Constant::Bound {
            module: "math".to_owned(),
            index: u32::try_from(index).expect("the export index fits u32"),
            ret: BoundRet::Float,
            params: Vec::new(),
        }],
        false,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    assert_eq!(
        vm.run("app", "main", &[]),
        Ok(FrameAnswer::one(Value::F64(3.5))),
        "the mixed sequence marshals"
    );
}

/// A call at the fast-path word boundary answers: four GP words ride
/// the enumerated transmute's widest all-GP arm.
#[test]
fn a_call_at_the_word_boundary_answers_enumerated() {
    let (bytes, path) = fixture("sum4");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_sum4")
        .expect("the fixture exports ds_sum4");
    let module = call_module(
        &[I64, I64, I64, I64],
        vec![
            Constant::I64(1),
            Constant::I64(2),
            Constant::I64(3),
            Constant::I64(4),
            Constant::Bound {
                module: "math".to_owned(),
                index: u32::try_from(index).expect("the export index fits u32"),
                ret: BoundRet::Int,
                params: Vec::new(),
            },
        ],
        false,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    assert_eq!(
        vm.run("app", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(10))),
        "the boundary call marshals"
    );
}

/// The boundary's mixed placement answers: the bool words ride the GP
/// file and the floats the FP file in one four-word call.
#[test]
fn the_mixed_placement_at_the_word_boundary_answers() {
    let (bytes, path) = fixture("pick4");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_pick4")
        .expect("the fixture exports ds_pick4");
    let module = call_module(
        &[SlotType::Bool, F64, SlotType::Bool, F64],
        vec![
            Constant::Bool(true),
            Constant::F64(1.5),
            Constant::Bool(false),
            Constant::F64(2.5),
            Constant::Bound {
                module: "math".to_owned(),
                index: u32::try_from(index).expect("the export index fits u32"),
                ret: BoundRet::Float,
                params: Vec::new(),
            },
        ],
        false,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    assert_eq!(
        vm.run("app", "main", &[]),
        Ok(FrameAnswer::one(Value::F64(1.5))),
        "the boundary's mixed placement marshals"
    );
}

/// A call one word past the fast-path boundary answers through
/// libffi's CIF path: five GP words marshal onto the same bound
/// dispatch.
#[test]
fn a_call_past_the_word_boundary_answers_through_the_cif() {
    let (bytes, path) = fixture("sum5");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_sum5")
        .expect("the fixture exports ds_sum5");
    let module = call_module(
        &[I64, I64, I64, I64, I64],
        vec![
            Constant::I64(1),
            Constant::I64(2),
            Constant::I64(3),
            Constant::I64(4),
            Constant::I64(5),
            Constant::Bound {
                module: "math".to_owned(),
                index: u32::try_from(index).expect("the export index fits u32"),
                ret: BoundRet::Int,
                params: Vec::new(),
            },
        ],
        false,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    assert_eq!(
        vm.run("app", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(15))),
        "the past-boundary call marshals through the CIF path"
    );
}

/// One enumerated export the loader resolves nothing for binds beside
/// the resolvable ones: the artifact installs, its resolvable call
/// answers, and the unresolvable index refuses at its own call site
/// naming the artifact and the symbol — never a transmute of no address.
#[test]
fn an_unresolvable_export_refuses_its_own_call_site_alone() {
    let (bytes, path) = fixture_with_unresolvable_export("unresolvable");
    let names = ds_ffi::enumerate(&bytes).expect("the export tables read");
    assert!(
        names.iter().any(|name| name == "ds_alias"),
        "the rewritten name enumerates (found: {names:?})"
    );
    let library = ds_ffi::Library::open(&path).expect("the loader takes the fixture");
    let bound =
        BoundModule::bind(library, &bytes).expect("the artifact binds its resolvable exports");
    assert_eq!(
        bound.len(),
        names.len(),
        "the unresolvable name keeps its enumeration index"
    );
    let index = |name: &str| {
        u32::try_from(
            names
                .iter()
                .position(|symbol| symbol == name)
                .expect("the fixture enumerates the name"),
        )
        .expect("the export index fits u32")
    };
    let call = |index: u32| {
        call_module(
            &[I64, I64],
            vec![Constant::I64(20), Constant::I64(22), Constant::Bound {
                module: "math".to_owned(),
                index,
                ret: BoundRet::Int,
                params: Vec::new(),
            }],
            false,
        )
    };
    let resolvable = call(index("ds_add"));
    let mut vm = vm_over(bound, &resolvable);
    assert_eq!(
        vm.run("app", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(42))),
        "the resolvable export answers while its neighbour does not resolve"
    );
    let unresolvable = call(index("ds_alias"));
    let mut vm = vm_over(bound_again(&bytes, &path), &unresolvable);
    assert_eq!(
        vm.run("app", "main", &[]),
        Err(Trap::MissingBoundSymbol {
            artifact: "math".to_owned(),
            symbol: "ds_alias".to_owned(),
        }),
        "the unresolvable export refuses only its own call site"
    );
}

/// An export index past the enumeration refuses at install: the loader
/// validates every bound constant against the installed table.
#[test]
fn an_out_of_range_export_index_refuses_the_install() {
    let (bytes, path) = fixture("range");
    let (bound, names) = bound_of(&bytes, &path);
    let past = u32::try_from(names.len()).expect("the enumeration fits u32");
    let module = call_module(
        &[I64, I64],
        vec![Constant::I64(20), Constant::I64(22), Constant::Bound {
            module: "math".to_owned(),
            index: past,
            ret: BoundRet::Int,
            params: Vec::new(),
        }],
        false,
    );
    let mut registry = ModuleRegistry::new();
    registry.install_bound("math", bound);
    let error = ds_vm::loader::install(
        &mut registry,
        read(&write(&module)).expect("the module round-trips"),
    )
    .expect_err("the install refuses the out-of-range index");
    assert!(
        matches!(
            &error,
            LoadError::UnresolvedCallee { module, index, .. }
                if module == "math" && *index == past
        ),
        "the refusal names the artifact and the index ({error:?})"
    );
}

/// A bound constant naming an artifact nothing installed refuses at
/// install, naming the artifact.
#[test]
fn an_uninstalled_artifact_name_refuses_the_install() {
    let (bytes, path) = fixture("uninstalled");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_add")
        .expect("the fixture exports ds_add");
    let module = call_module(
        &[I64, I64],
        vec![Constant::I64(20), Constant::I64(22), Constant::Bound {
            module: "math".to_owned(),
            index: u32::try_from(index).expect("the export index fits u32"),
            ret: BoundRet::Int,
            params: Vec::new(),
        }],
        false,
    );
    let error = ds_vm::loader::install(
        &mut ModuleRegistry::new(),
        read(&write(&module)).expect("the module round-trips"),
    )
    .expect_err("the install refuses the uninstalled artifact");
    assert!(
        matches!(
            &error,
            LoadError::UnresolvedCallee {
                module,
                index: at,
                ..
            } if module == "math" && *at == u32::try_from(index).expect("the export index fits u32")
        ),
        "the refusal names the artifact ({error:?})"
    );
}

/// A unit-returning bound call answers the canonical unit word over
/// both call arms: the absent return word boxes as the `()` value's
/// single I64 word, the empty staging leaving the overlay word to the
/// answer alone.
#[test]
fn a_unit_return_answers_the_unit_word() {
    let (bytes, path) = fixture("unit");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_silent")
        .expect("the fixture exports ds_silent");
    for tail in [false, true] {
        let mut body = vec![Uop::Funcf { frame_slots: 1 }];
        if tail {
            body.push(Uop::Callt {
                callee: k(0),
                nargs: 0,
            });
        } else {
            body.push(Uop::Call {
                callee: k(0),
                nargs: 0,
            });
            body.push(Uop::Ret { src: 0 });
        }
        let main = Function::new(
            "main",
            layout(&[I64], 0, 1),
            vec![Constant::Bound {
                module: "math".to_owned(),
                index: u32::try_from(index).expect("the export index fits u32"),
                ret: BoundRet::Unit,
                params: Vec::new(),
            }],
            body,
        )
        .expect("valid function");
        let module = Module::new(
            "app",
            TargetClass::Bytecode,
            Hash128::compute(b"bound unit source"),
        )
        .with_function(main);
        let mut vm = vm_over(bound_again(&bytes, &path), &module);
        assert_eq!(
            vm.run("app", "main", &[]),
            Ok(FrameAnswer::one(Value::I64(0))),
            "the unit {} answers the canonical unit word",
            if tail { "tail call" } else { "call" }
        );
    }
}

/// A pair answer boxes into a fresh interpreter object: the callee's
/// string pair is copied out after the foreign frame returns, and the
/// answer word names the string the running fiber's store minted under
/// the calling frame's claim.
#[test]
fn a_string_answer_boxes_into_the_interpreter_heap() {
    let (bytes, path) = fixture("text-answer");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_greeting")
        .expect("the fixture exports ds_greeting");
    let module = call_module(
        &[SlotType::Ref],
        vec![Constant::Bound {
            module: "math".to_owned(),
            index: u32::try_from(index).expect("the export index fits u32"),
            ret: BoundRet::Str,
            params: Vec::new(),
        }],
        false,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    let answer = vm
        .run("app", "main", &[])
        .expect("the bound string answer runs");
    let [Value::Ref(word)] = answer.as_slice() else {
        panic!("the answer is one reference word: {:?}", answer.as_slice());
    };
    assert_eq!(
        vm.objects().str_at(word.id()),
        Ok("dream"),
        "the callee's bytes read back as a fresh interpreter string"
    );
}

/// The bytes encoding mints a bytes object beside the string one: the
/// same pair answer class under its own return word.
#[test]
fn a_bytes_answer_boxes_into_the_interpreter_heap() {
    let (bytes, path) = fixture("bytes-answer");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_recipe")
        .expect("the fixture exports ds_recipe");
    let module = call_module(
        &[SlotType::Ref],
        vec![Constant::Bound {
            module: "math".to_owned(),
            index: u32::try_from(index).expect("the export index fits u32"),
            ret: BoundRet::Bytes,
            params: Vec::new(),
        }],
        false,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    let answer = vm
        .run("app", "main", &[])
        .expect("the bound bytes answer runs");
    let [Value::Ref(word)] = answer.as_slice() else {
        panic!("the answer is one reference word: {:?}", answer.as_slice());
    };
    assert_eq!(
        vm.objects().bytes_at(word.id()),
        Ok(&[0x01, 0xff][..]),
        "the callee's buffer reads back as a fresh interpreter bytes object"
    );
}
/// A wide answer rides the call's whole result span: the aggregate's two
/// field words in declaration order, not one boxed word. A root CALLT hands
/// the span back whole, so both fields are readable.
#[test]
fn a_wide_answer_answers_the_field_pair() {
    let (bytes, path) = fixture("wide");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_greeting")
        .expect("the fixture exports ds_greeting");
    let module = call_module(
        &[I64, I64],
        vec![Constant::Bound {
            module: "math".to_owned(),
            index: u32::try_from(index).expect("the export index fits u32"),
            ret: BoundRet::Wide,
            params: Vec::new(),
        }],
        true,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    let answer = vm.run("app", "main", &[]).expect("the wide answer runs");
    let [Value::I64(_ptr), Value::I64(len)] = answer.as_slice() else {
        panic!(
            "the answer is the envelope's two field words: {:?}",
            answer.as_slice()
        );
    };
    assert_eq!(*len, 5, "the pair's length rides the answer's second word");
}

/// A wide answer past the caller's area refuses before the foreign call
/// runs: a CALL sizes off its own staging area, a tail ride one frame in off
/// the original caller's overlay words the reused frame's slots alias.
#[test]
fn a_wide_answer_past_the_caller_area_refuses_pre_invocation() {
    let (bytes, path) = fixture("wide-short");
    let (_, names) = bound_of(&bytes, &path);
    let index = names
        .iter()
        .position(|name| name == "ds_greeting")
        .expect("the fixture exports ds_greeting");
    let bound = Constant::Bound {
        module: "math".to_owned(),
        index: u32::try_from(index).expect("the export index fits u32"),
        ret: BoundRet::Wide,
        params: Vec::new(),
    };
    let module = call_module(&[I64], vec![bound.clone()], false);
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    assert_eq!(
        vm.run("app", "main", &[]),
        Err(Trap::CallLayout(SlideError::StagingTooSmall {
            available: 1,
            needed: 2,
        })),
        "the CALL refuses the answer's second word past its one-word area"
    );
    // a called frame tail-riding the symbol: the answer lands on the
    // original caller's overlay words, whose one-word area the span check
    // refuses before the foreign call runs
    let leaf = Function::new("leaf", layout(&[I64], 0, 1), vec![bound], vec![
        Uop::Funcf { frame_slots: 1 },
        Uop::Callt {
            callee: k(0),
            nargs: 0,
        },
    ])
    .expect("valid function");
    let main = Function::new(
        "main",
        layout(&[I64], 0, 1),
        vec![Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 1,
        }],
        vec![
            Uop::Funcf { frame_slots: 1 },
            Uop::Call {
                callee: k(0),
                nargs: 0,
            },
            Uop::Ret { src: 0 },
        ],
    )
    .expect("valid function");
    let module = Module::new(
        "app",
        TargetClass::Bytecode,
        Hash128::compute(b"bound wide tail source"),
    )
    .with_function(main)
    .with_function(leaf);
    let mut vm = vm_over(bound_again(&bytes, &path), &module);
    assert_eq!(
        vm.run("app", "main", &[]),
        Err(Trap::RetSpanTooWide {
            span: 2,
            caller_area: 1,
        }),
        "the span check refuses the answer past the original caller's area"
    );
}

/// The fixture's data export: the object format records the global's
/// `STT_OBJECT` kind, the enumeration still reports the name, and the
/// bound call over its index refuses naming the symbol and the recorded
/// kind — while its callable neighbour answers in the same artifact.
#[cfg(target_os = "linux")]
#[test]
fn an_object_export_refuses_its_call_site_naming_the_kind() {
    let (bytes, path) = fixture("object-kind");
    let names = ds_ffi::enumerate(&bytes).expect("the export tables read");
    assert!(
        names.iter().any(|name| name == "DS_BOUND_COUNTER"),
        "the data export enumerates (found: {names:?})"
    );
    let rows = ds_ffi::exports(&bytes).expect("the export tables read");
    assert_eq!(
        rows.iter()
            .find(|export| export.name == "DS_BOUND_COUNTER")
            .map(|export| export.kind),
        Some(ds_ffi::ExportKind::Object),
        "the reader records the data kind"
    );
    let library = ds_ffi::Library::open(&path).expect("the loader takes the fixture");
    assert!(
        library.symbol("DS_BOUND_COUNTER").is_some(),
        "the loader resolves the data address exactly like a function"
    );
    let bound = BoundModule::bind(library, &bytes).expect("the artifact binds");
    assert_eq!(
        bound.len(),
        rows.len(),
        "the data export keeps its enumeration index"
    );
    let index = |name: &str| {
        u32::try_from(
            names
                .iter()
                .position(|symbol| symbol == name)
                .expect("the fixture enumerates the name"),
        )
        .expect("the export index fits u32")
    };
    let callable = call_module(
        &[I64, I64],
        vec![Constant::I64(20), Constant::I64(22), Constant::Bound {
            module: "math".to_owned(),
            index: index("ds_add"),
            ret: BoundRet::Int,
            params: Vec::new(),
        }],
        false,
    );
    let mut vm = vm_over(bound, &callable);
    assert_eq!(
        vm.run("app", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(42))),
        "the callable export answers beside the data one"
    );
    let data = call_module(
        &[I64, I64],
        vec![Constant::I64(0), Constant::I64(0), Constant::Bound {
            module: "math".to_owned(),
            index: index("DS_BOUND_COUNTER"),
            ret: BoundRet::Int,
            params: Vec::new(),
        }],
        false,
    );
    let mut vm = vm_over(bound_again(&bytes, &path), &data);
    assert_eq!(
        vm.run("app", "main", &[]),
        Err(Trap::BoundDataSymbol {
            symbol: "DS_BOUND_COUNTER".to_owned(),
            kind: "STT_OBJECT",
        }),
        "the data export refuses its own call site, naming the recorded kind"
    );
}

/// The linker-alias spelling: one exported function whose recorded ELF
/// type reads `STT_NOTYPE` keeps binding and calling — the kind admission
/// accepts the no-signal type on the declaration's own claim, so no
/// legitimately callable symbol gains a refusal.
#[cfg(target_os = "linux")]
#[test]
fn a_notype_alias_keeps_binding_and_calling() {
    let (mut bytes, path) = fixture("notype");
    retype_export_to_notype(&mut bytes, "ds_add");
    fs::write(&path, &bytes).expect("the rewritten fixture writes back");
    let rows = ds_ffi::exports(&bytes).expect("the export tables read");
    assert_eq!(
        rows.iter()
            .find(|export| export.name == "ds_add")
            .map(|export| export.kind),
        Some(ds_ffi::ExportKind::Unknown),
        "the alias's recorded type carries no callable/object fact"
    );
    let (bound, names) = bound_of(&bytes, &path);
    assert!(
        names.iter().any(|name| name == "ds_add"),
        "the alias keeps its enumeration"
    );
    let index = |name: &str| {
        u32::try_from(
            names
                .iter()
                .position(|symbol| symbol == name)
                .expect("the fixture enumerates the name"),
        )
        .expect("the export index fits u32")
    };
    let module = call_module(
        &[I64, I64],
        vec![Constant::I64(20), Constant::I64(22), Constant::Bound {
            module: "math".to_owned(),
            index: index("ds_add"),
            ret: BoundRet::Int,
            params: Vec::new(),
        }],
        false,
    );
    let mut vm = vm_over(bound, &module);
    assert_eq!(
        vm.run("app", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(42))),
        "the alias binds and calls exactly as before"
    );
}
