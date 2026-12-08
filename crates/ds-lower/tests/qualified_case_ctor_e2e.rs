//! The qualified linked-case construction end to end: a producer
//! surface exposing an enum with a unit case and a struct-payloaded
//! case, a consumer constructing the payloaded case through the
//! qualified call form (`tone::loud(n: ...)`) and the unit case as a
//! value (`tone::quiet`), narrowing with the `is` test, and matching
//! the qualified-constructed value through the qualified arm — checks
//! clean over the linked rows, lowers, round-trips through the ds-mod
//! writer and reader, installs into the VM, and runs with the exact
//! golden stdout.

use std::sync::Arc;

use ds_check::import::{ScalarWord, TypeField, TypeWord};
use ds_diag::{Diagnostic, Files, human};
use ds_lower::{Lowered, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// The consumer: the linked enum head selected, the payloaded case
/// constructed through the qualified call form, the unit case taken
/// as a value, and both narrowed through the qualified spellings.
const SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "extern fn println (s: string) -> ()\n",
    "import @lib (tone)\n",
    "\n",
    "fn main() -> int {\n",
    "  const silent: tone = tone::quiet\n",
    "  const made: tone = tone::loud(n: 7)\n",
    "  const flag = if silent is tone::quiet { 1 } else { 0 }\n",
    "  const picked = match made {\n",
    "    tone::loud { n } => n,\n",
    "    other => 0,\n",
    "  }\n",
    "  println(\"${flag} ${picked}\")\n",
    "  flag + picked\n",
    "}\n",
);

// The analysis surface owns the package behind an Arc: the checked
// tables stay host-side inside one thread, so the Arc is the API's own
// stable handle, never a thread share.
#[allow(clippy::arc_with_non_send_sync)]
fn shared_package(package: ds_check::resolve::Package) -> Arc<ds_check::resolve::Package> {
    Arc::new(package)
}

/// Builds the module once per test VM: parse -> link over the member
/// surface -> check -> lower -> write -> read back -> install. Both
/// native tables must precede the loader's install (pool FuncRefs
/// validate against installed tables); the std platform table is this
/// test's to provide, as any platform host must.
fn build_vm() -> (Vm, Lowered) {
    let mut files = Files::new();
    let id = files.add_source("qualified_case_ctor_probe.ds", SOURCE);
    let ast = Arc::new(parse(&files, id).expect("the source parses"));
    let at = ds_diag::Span::new(id, 1, 1);
    let ty_entry = |name: &str, ty: ds_check::TypeFact| ds_check::ForeignEntry {
        name: name.to_owned(),
        origin: None,
        via: None,
        vis: ds_check::Vis::Pub,
        kind: ds_check::ForeignKind::Type,
        generic: false,
        defaulted: false,
        decl_span: at,
        sig: None,
        row: ds_check::EffectRow::default(),
        caps: 0,
        value: None,
        ty: Some(Arc::new(ty)),
        link: 0,
        func: None,
        std: false,
    };
    let unit = ds_check::import::CasePayload::Unit;
    let loud_payload = ds_check::import::CasePayload::Struct(vec![TypeField {
        name: "n".to_owned(),
        word: TypeWord::Scalar(ScalarWord::Int),
    }]);
    let case_fact = |payload: &ds_check::import::CasePayload| {
        ds_check::TypeFact::Case(ds_check::import::CaseFact {
            enum_name: "tone".to_owned(),
            payload: payload.clone(),
        })
    };
    let surface = ds_check::MemberSurface {
        templates: Vec::new(),
        tags: Vec::new(),
        impls: Vec::new(),
        inherent: Vec::new(),
        entries: vec![
            ty_entry("tone", ds_check::TypeFact::Enum {
                cases: vec![
                    ds_check::import::TypeCase {
                        name: "quiet".to_owned(),
                        payload: unit.clone(),
                    },
                    ds_check::import::TypeCase {
                        name: "loud".to_owned(),
                        payload: loud_payload.clone(),
                    },
                ],
                linear: false,
            }),
            ty_entry("quiet", case_fact(&unit)),
            ty_entry("loud", case_fact(&loud_payload)),
        ],
    };
    let mut imports = ds_check::ImportGraph::new();
    for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
        if let ds_parse::ItemKind::Import(import) = &item.kind {
            imports.add(
                import.span,
                ds_check::ImportSurface::Linked(surface.clone()),
            );
        }
    }
    let (package, resolutions, _diags) =
        ds_check::resolve_package_linked(&[Arc::clone(&ast)], &imports);
    let analyzed = ds_check::type_of::analyze_resolved(
        &files,
        std::slice::from_ref(&ast).into(),
        shared_package(package),
        resolutions.into(),
        Vec::<Diagnostic>::new(),
        Arc::default(),
    );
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
        "qualified_case_ctor",
        Hash128::compute(SOURCE.as_bytes()),
        std::slice::from_ref(&ast),
        &analyzed,
    )
    .expect("the probe lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    (Vm::new(registry), lowered)
}

/// The qualified spellings run end to end: the unit case taken as a
/// value narrows through the `is` test, the payloaded case constructed
/// through the qualified call form matches through the qualified arm
/// and answers its payload.
#[test]
fn qualified_linked_case_construction_runs() {
    let (mut vm, _) = build_vm();
    vm.capture_output();
    assert_eq!(
        vm.run("qualified_case_ctor", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(8))),
        "the is test and the qualified arm both answer over the qualified-constructed values"
    );
    assert_eq!(
        vm.captured_output(),
        b"1 7\n",
        "the qualified unit value narrows and the qualified payload answers"
    );
}
