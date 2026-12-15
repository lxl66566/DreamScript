//! The real-module differential leg: a benchmark kernel compiled through
//! the real `ds run` chain installs through the dsmod load door in both
//! tier states, and every drive must answer identically — the answer
//! words, the printed bytes, and the store's liveness. Every other
//! differential fixture in the suite is hand-minted, so this leg is the
//! one that exercises the compiler-minted pool spellings (world-face
//! callees, interpolated strings, the entry layout the planner picks)
//! against the tier switch.
//!
//! The tier-2 install is the granular one: the lowering is per function,
//! so the mixed map lands whatever the faces refuse. Under the coverage
//! the writer carries today, the merged module's std face partly
//! compiles — the scalar leaves (the int clone leaf among them) flip
//! their descriptors' pages — and the kernel's `fib` flips with them:
//! its plain self cycle is the one recursion the writer admits, each
//! level riding the guarded hop until the depth gate trips to the
//! interpreted drive (a bound fib's drives never cross; the trip has
//! its own legs elsewhere). `main` flips too: the scalar show rows
//! admit the interpolation's `str_int`, and the covered platform tail
//! serves the trailing `println`, so the whole entry rides one page.
//! The drives therefore ride compiled pages on tier 2 — the fib entries
//! whole, the main entry whole — and the leg pins exactly that: the
//! compilable pages really flip, a flip never outruns its lowering,
//! main's page rides the entry seam, and the answers, the golden bytes,
//! and the liveness match tier 1 word for word (the mixed-module
//! contract the granularity door is built on).

//! A second leg rides the maps kernel: the map-member surface whose named
//! face the tier-2 slices unlocked (the map make/set rows first, then the
//! frame-close arena concat's boundary bracket over the trailing
//! interpolation). It pins main's whole page — the lowering refusal-free
//! at its slot, the compiled facts carrying the boundary bracket — and
//! the golden's bytes answered identically behind the switch.

use ds_pins::kernel_chain;
use ds_vm::{ModuleRegistry, Platform, Value, Vm, abi::Tier};

/// The kernel the leg rides: naive recursive fib, call overhead per call.
const KERNEL: &str = "fib";

/// The compiled chain's module name: the kernel's stem, the name `ds
/// run` installs a script under.
const MODULE: &str = "fib";

/// The `fib` matrix the both-tier drives walk, Fibonacci's own values:
/// each entry runs on both tiers and must answer the pinned value
/// everywhere.
const FIB_ARGS: &[(i64, i64)] = &[
    (0, 0),
    (1, 1),
    (2, 1),
    (3, 2),
    (10, 55),
    (20, 6_765),
    (25, 75_025),
];

/// The std-face leaf the engaged assertion names: a default-derivation
/// clone the writer compiles wherever the stencil target verifies.
const COMPILED_LEAF: &str = "clone#int#clone";

/// Installs the kernel module in one tier state: the run path's own
/// order, the platform ahead of the module so the loader validates the
/// world call sites against the served ops. The tier ask arms at VM
/// creation — the timing the CLI's `--tier2` flag rides — because the
/// switch reads when the loader builds the module. The install consumes
/// the module, so each tier state compiles the deterministic chain
/// afresh.
fn install_kernel(kernel: &str, tier2: bool) -> Vm {
    let module = kernel_chain::compiled(kernel, &kernel_chain::source(kernel));
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::std());
    let mut vm = Vm::new(registry);
    vm.set_cycle_collection(false);
    vm.capture_output();
    if tier2 {
        vm.enable_tier2();
    }
    vm.install_dsmod(module)
        .expect("the kernel module installs");
    vm
}

fn install(tier2: bool) -> Vm {
    install_kernel(KERNEL, tier2)
}

/// Runs one entry and answers the frame's words.
fn drive_module(vm: &mut Vm, module: &str, entry: &str, args: &[Value]) -> Vec<Value> {
    vm.run(module, entry, args)
        .unwrap_or_else(|trap| panic!("{module}.{entry} traps: {trap:?}"))
        .as_slice()
        .to_vec()
}

fn drive(vm: &mut Vm, entry: &str, args: &[Value]) -> Vec<Value> {
    drive_module(vm, MODULE, entry, args)
}

/// The both-tier differential over the real kernel module: every drive
/// answers the pinned words on both tiers, the printed bytes match the
/// committed golden, and the store stays clean everywhere. The tier-2
/// side additionally pins the mixed install — the descriptor flips the
/// writer owes, the interpretations it must keep, and the kernel's own
/// refusal faces. The kernel's own `main` drive (fib(34), ten million
/// interpreted calls) rides an optimized profile.
#[test]
fn the_real_kernel_module_answers_identically_behind_the_tier_switch() {
    let golden = kernel_chain::golden_line(KERNEL);

    // tier 1: the interpreted baseline the differential compares against
    let mut off = install(false);
    let off_version = off
        .registry()
        .current_version(MODULE)
        .expect("the tier-1 install lands");
    assert!(
        off_version.lowering().is_none(),
        "tier 1 builds no lowering"
    );
    for (n, want) in FIB_ARGS {
        let got = drive(&mut off, "fib", &[Value::I64(*n)]);
        assert_eq!(got, vec![Value::I64(*want)], "fib({n}) drifts on tier 1");
    }

    // tier 2: the same records behind the switch
    let mut on = install(true);
    let on_version = on
        .registry()
        .current_version(MODULE)
        .expect("the tier-2 install lands");
    let lowered = on_version
        .lowering()
        .expect("the tier-2 load builds the partial lowering");
    // the kernel's own functions on their recorded faces: all three
    // lower, `fib`'s page flips (the guarded self cycle) and `main`'s
    // rides the entry seam (the show rows admit the interpolation, the
    // covered platform tail serves the println)
    let fib_idx = lowered
        .index_of("fib")
        .expect("the kernel's fib lowers to SSA");
    assert!(
        lowered.refusals[fib_idx as usize].is_none(),
        "fib's own lowering stands"
    );
    let (main_pos, _) = on_version
        .functions()
        .iter()
        .enumerate()
        .find(|(_, function)| function.name == "main")
        .expect("main rides the module table");
    assert!(
        lowered.refusals[main_pos].is_none(),
        "main's own lowering stands"
    );
    assert!(
        on_version
            .word1(u32::try_from(main_pos).expect("main rides the table"))
            .is_some(),
        "main's page flips: the show rows admit the interpolation"
    );
    // the mixed install: the std face's compilable leaves really flip, a
    // flip never outruns its lowering, and the kernel's own refusal face
    // never appears among the compiled
    let mut flipped: Vec<&str> = Vec::new();
    for (pos, function) in on_version.functions().iter().enumerate() {
        if function.entry.tier() == Tier::Compiled {
            assert!(
                lowered.functions[pos].is_some(),
                "{}: a descriptor never flips past a refused lowering",
                function.name
            );
            flipped.push(function.name.as_str());
        }
    }
    if ds_jit::word1::available() {
        assert!(
            flipped.contains(&COMPILED_LEAF),
            "{COMPILED_LEAF}: the std face's compilable leaves flip their pages"
        );
        assert!(
            flipped.contains(&"fib"),
            "fib: the guarded self cycle flips its page"
        );
        assert!(
            on_version.word1(fib_idx).is_some(),
            "fib's flip carries the writer's facts"
        );
    } else {
        assert!(
            flipped.is_empty(),
            "off the stencil target every descriptor stays interpreted"
        );
    }
    if ds_jit::word1::available() {
        assert!(
            flipped.contains(&"main"),
            "main: the interpolation's page rides the entry seam"
        );
    }
    for (n, want) in FIB_ARGS {
        let got = drive(&mut on, "fib", &[Value::I64(*n)]);
        assert_eq!(got, vec![Value::I64(*want)], "fib({n}) drifts on tier 2");
    }

    // the kernel's own entry: fib(34) through the interpolation and the
    // world call, the golden's carrier. A dev-profile interpreter pays
    // the full call tree too dearly for a suite run, so the release
    // profile drives it.
    if cfg!(debug_assertions) {
        eprintln!("real_module_diff: the main drive rides an optimized profile");
        return;
    }
    // the entry answers its own completion word; the golden line rides
    // the captured output, the drive's real payload
    let off_answer = drive(&mut off, "main", &[]);
    let on_answer = drive(&mut on, "main", &[]);
    assert_eq!(off_answer, on_answer, "the tiers disagree on main");
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        golden,
        "the tier-1 drive prints the golden line"
    );
    assert_eq!(
        String::from_utf8_lossy(on.captured_output()).trim_end(),
        golden,
        "the tier-2 drive prints the golden line"
    );
    // the print's string stays live past the drive with the collector
    // off; the tiers must at least agree on the liveness they leave
    assert_eq!(
        off.objects().len(),
        on.objects().len(),
        "the tiers disagree on the drive's leftover liveness"
    );
}

/// The maps kernel the second leg rides: the map make/set/get/len member
/// rows over interpolated string keys, the kernel whose named face the
/// slices unlocked (the map rows landed, then the frame-close boundary
/// bracket admitted the trailing interpolation's unbracketed concats).
const MAPS_KERNEL: &str = "maps";
const MAPS_MODULE: &str = "maps";

/// The maps kernel's both-tier differential: main lowers whole (its slot
/// refusal-free, every row its body names covered), its page flips with
/// the frame-close boundary bracket in its facts, and the switch-off and
/// switch-on drives answer the same words, print the golden's bytes, and
/// leave the same liveness.
#[test]
fn the_maps_kernel_main_flips_whole_and_answers_identically() {
    let golden = kernel_chain::golden_line(MAPS_KERNEL);

    // tier 1: the interpreted baseline, the switch-off drive
    let mut off = install_kernel(MAPS_KERNEL, false);
    let off_version = off
        .registry()
        .current_version(MAPS_MODULE)
        .expect("the tier-1 install lands");
    assert!(
        off_version.lowering().is_none(),
        "tier 1 builds no lowering"
    );

    // tier 2: the same records behind the switch
    let mut on = install_kernel(MAPS_KERNEL, true);
    let on_version = on
        .registry()
        .current_version(MAPS_MODULE)
        .expect("the tier-2 install lands");
    let lowered = on_version
        .lowering()
        .expect("the tier-2 load builds the partial lowering");
    let (main_pos, _) = on_version
        .functions()
        .iter()
        .enumerate()
        .find(|(_, function)| function.name == "main")
        .expect("main rides the module table");
    assert!(
        lowered.refusals[main_pos].is_none(),
        "main lowers whole: no uncovered face stands in its body"
    );
    let facts = on_version
        .word1(u32::try_from(main_pos).expect("main rides the table"))
        .expect("main's page flips: every row its body names is covered");
    assert_eq!(
        facts.answer,
        ds_abi::SlotType::I64,
        "main's boundary answers the unit word"
    );
    assert_eq!(facts.words, 1, "main answers one word");
    assert!(
        facts.boundary.is_some(),
        "main's page carries the frame-close boundary bracket: the trailing interpolation's \
         unbracketed concats"
    );
    // the mixed install's invariant: a flip never outruns its lowering
    for (pos, function) in on_version.functions().iter().enumerate() {
        if function.entry.tier() == Tier::Compiled {
            assert!(
                lowered.functions[pos].is_some(),
                "{}: a descriptor never flips past a refused lowering",
                function.name
            );
        }
    }

    // the drives: the golden's bytes on both tiers, the answers equal,
    // the leftover liveness equal
    let off_answer = drive_module(&mut off, MAPS_MODULE, "main", &[]);
    let on_answer = drive_module(&mut on, MAPS_MODULE, "main", &[]);
    assert_eq!(off_answer, on_answer, "the tiers disagree on main");
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        golden,
        "the switch-off drive prints the golden line"
    );
    assert_eq!(
        String::from_utf8_lossy(on.captured_output()).trim_end(),
        golden,
        "the switch-on drive prints the golden line"
    );
    assert_eq!(
        off.objects().len(),
        on.objects().len(),
        "the tiers disagree on the drive's leftover liveness"
    );
}

/// The strings kernel's golden-parity leg: the kernel whose flipped
/// helpers ride the checked/fallible str rows' marshal (the substring
/// window answer and the parse_int span over the tag-test joins). Both
/// tiers drive the real `ds run` chain's module and must print the
/// committed golden byte for byte; the tier-2 side pins the helper the
/// face rode (`view_slice`, the substring cut over the checked window)
/// really flipping, so the marshal's marshaler can never go stale
/// silently.
#[test]
fn the_strings_kernel_answers_the_golden_on_both_tiers() {
    const KERNEL: &str = "strings";
    const MODULE: &str = "strings";
    let golden = kernel_chain::golden_line(KERNEL);

    let mut off = install_kernel(KERNEL, false);
    let off_answer = drive_module(&mut off, MODULE, "main", &[]);
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        golden,
        "the tier-1 drive prints the committed golden"
    );

    let mut on = install_kernel(KERNEL, true);
    let on_version = on
        .registry()
        .current_version(MODULE)
        .expect("the tier-2 install lands");
    if ds_jit::word1::available() {
        let lowered = on_version
            .lowering()
            .expect("the tier-2 load builds the partial lowering");
        let (pos, _) = on_version
            .functions()
            .iter()
            .enumerate()
            .find(|(_, function)| function.name == "view_slice")
            .expect("view_slice rides the module table");
        assert!(
            lowered.refusals[pos].is_none(),
            "view_slice's own lowering stands"
        );
        let pos = u32::try_from(pos).expect("the table fits u32");
        assert!(
            on_version.word1(pos).is_some(),
            "view_slice's page flips: the covered str rows serve its sites"
        );
    }
    let on_answer = drive_module(&mut on, MODULE, "main", &[]);
    assert_eq!(off_answer, on_answer, "the tiers disagree on main");
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        golden,
        "the tier-1 drive prints the committed golden"
    );
    assert_eq!(
        String::from_utf8_lossy(on.captured_output()).trim_end(),
        golden,
        "the tier-2 drive prints the committed golden"
    );
}

/// The nursery kernel's leg: the spawn/join cycle main whose boundary
/// seam's answer width the site-span landing solved. It pins main,
/// `deep`, and the spawned grandchild lowering whole at their slots —
/// the checked boundary row's span rides its pool record — and each
/// body's page still refusing at the writer by one name: the boundary
/// row parks its caller and no call-out row serves it. `deep`'s ERR
/// exit types by the dispatch mark (the delivered member's flat span
/// heads with the member's tag), so its answer-kind fold joins and the
/// parking row names the face the answer-kind conflict named before.
/// Both tiers print the committed golden, and the drives answer equal
/// words behind the switch.
#[test]
fn the_nursery_kernel_main_lowers_whole_and_refuses_the_parking_row() {
    const KERNEL: &str = "nursery";
    const MODULE: &str = "nursery";
    let golden = kernel_chain::golden_line(KERNEL);

    let mut off = install_kernel(KERNEL, false);
    let off_answer = drive_module(&mut off, MODULE, "main", &[]);
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        golden,
        "the tier-1 drive prints the committed golden"
    );

    let mut on = install_kernel(KERNEL, true);
    let on_version = on
        .registry()
        .current_version(MODULE)
        .expect("the tier-2 install lands");
    if ds_jit::word1::available() {
        let lowered = on_version
            .lowering()
            .expect("the tier-2 load builds the partial lowering");
        let version_functions = on_version.functions();
        for name in ["main", "deep", "deep$0"] {
            let (pos, _) = version_functions
                .iter()
                .enumerate()
                .find(|(_, function)| function.name == *name)
                .unwrap_or_else(|| panic!("{name} rides the module table"));
            assert!(
                lowered.refusals[pos].is_none(),
                "{name} lowers whole: the boundary's site span rides its pool record"
            );
            let why = ds_jit::word1::compile(
                lowered.functions[pos].as_ref().expect("the body lowered"),
                u32::try_from(pos).expect("the table fits u32"),
                0,
            )
            .expect_err("the parking row keeps every body interpreted");
            assert_eq!(
                format!("{why:?}"),
                "Instruction",
                "{name}'s face is the parking boundary row: deep's ERR exit types by the                  dispatch mark, so the answer-kind fold joins and the row names the face"
            );
            let pos = u32::try_from(pos).expect("the table fits u32");
            assert!(
                on_version.word1(pos).is_none(),
                "{name}'s page stays interpreted: the parking boundary row refuses the writer"
            );
        }
    }
    let on_answer = drive_module(&mut on, MODULE, "main", &[]);
    assert_eq!(off_answer, on_answer, "the tiers disagree on main");
    assert_eq!(
        String::from_utf8_lossy(on.captured_output()).trim_end(),
        golden,
        "the tier-2 drive prints the committed golden"
    );
}
