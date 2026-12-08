//! The producer side of an alias-spelled impl end to end: a producer
//! whose impl spells its trait through a local type alias collects its
//! impl-row member link fact under the trait the chain resolves to, so
//! a consumer linking the surface dispatches the impl's member body —
//! never refusing DS2013 for want of the instance the raw alias
//! spelling once left behind.

use std::sync::Arc;

use ds_diag::{Diagnostic, Files, human};
use ds_lower::{Lowered, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const PRODUCER: &str = concat!(
    "tag int\n",
    "struct pair {\n",
    "  a: int,\n",
    "}\n",
    "trait sizing {\n",
    "  fn size(self) -> int\n",
    "}\n",
    "type spelled = sizing\n",
    "impl spelled for pair {\n",
    "  fn size(self) -> int {\n",
    "    self.a * 2\n",
    "  }\n",
    "}\n",
    "fn main() -> int {\n",
    "  0\n",
    "}\n",
);

const CONSUMER: &str = concat!(
    "tag int\n",
    "import @lib (pair, sizing)\n",
    "\n",
    "fn main() -> int {\n",
    "  const made = pair { a: 21 }\n",
    "  made.size()\n",
    "}\n",
);

// The analysis surface owns the package behind an Arc: the checked
// tables stay host-side inside one thread, so the Arc is the API's own
// stable handle, never a thread share.
#[allow(clippy::arc_with_non_send_sync)]
fn shared_package(package: ds_check::resolve::Package) -> Arc<ds_check::resolve::Package> {
    Arc::new(package)
}

/// Checks one producer compile clean.
fn analyzed(source: &str) -> (Files, Arc<ds_parse::Ast>, ds_check::type_of::Analyzed) {
    let mut files = Files::new();
    let id = files.add_source("lib.ds", source);
    let ast = Arc::new(parse(&files, id).expect("the producer parses"));
    let analyzed = ds_check::type_of::analyze(&files, std::slice::from_ref(&ast));
    assert!(
        analyzed.checked.diags.is_empty(),
        "the producer checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    (files, ast, analyzed)
}

/// Lowers the producer module and collects its member link rows the
/// same walk a package run serves: the trait and struct facts first,
/// then the impl rows over them.
fn producer_rows(
    analyzed: &ds_check::type_of::Analyzed,
    lowered: &Lowered,
) -> ds_check::MemberSurface {
    let facts = ds_check::TypeFact::member_facts(
        analyzed,
        0,
        lowered.carried_default_bodies(),
        lowered.functions(),
    );
    let eligible: std::collections::HashSet<ds_check::DefId> = facts.keys().copied().collect();
    let impls = ds_check::import::ImplFact::member_facts(
        analyzed,
        0,
        lowered.functions(),
        &eligible,
        &facts,
        lowered.exercised(),
    );
    assert_eq!(
        impls.len(),
        1,
        "the alias-spelled impl crosses one member link row"
    );
    assert_eq!(
        impls[0].trait_name, "sizing",
        "the row rides under the trait the alias chain resolves to"
    );
    let entry = |name: &str| {
        let def = analyzed
            .package
            .lookup_type(name)
            .unwrap_or_else(|| panic!("{name} crossed"));
        let at = ds_diag::Span::new(ds_diag::FileId::new(0), 1, 1);
        ds_check::ForeignEntry {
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
            ty: Some(Arc::clone(&facts[&def])),
            link: 0,
            func: None,
            std: false,
        }
    };
    ds_check::MemberSurface {
        templates: Vec::new(),
        tags: Vec::new(),
        impls,
        inherent: Vec::new(),
        entries: vec![entry("pair"), entry("sizing")],
    }
}

/// Compiles the consumer over the producer's collected surface and
/// installs both modules into one VM.
fn build_vm() -> Vm {
    let (_pfiles, past, panalyzed) = analyzed(PRODUCER);
    let plowered = lower(
        "lib",
        Hash128::compute(PRODUCER.as_bytes()),
        std::slice::from_ref(&past),
        &panalyzed,
    )
    .expect("the producer lowers");
    let surface = producer_rows(&panalyzed, &plowered);
    let pbytes = write(plowered.module());
    let pmodule = read(&pbytes).expect("the producer module round-trips");

    let mut files = Files::new();
    let id = files.add_source("alias_impl_probe.ds", CONSUMER);
    let ast = Arc::new(parse(&files, id).expect("the consumer parses"));
    let mut imports = ds_check::ImportGraph::new();
    for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
        if let ds_parse::ItemKind::Import(import) = &item.kind {
            imports.add(
                import.span,
                ds_check::ImportSurface::Linked(surface.clone()),
            );
        }
    }
    imports.set_link_order(vec!["lib".to_owned()]);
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
        "the consumer dispatches without refusing DS2013: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        "alias_impl",
        Hash128::compute(CONSUMER.as_bytes()),
        std::slice::from_ref(&ast),
        &analyzed,
    )
    .expect("the consumer lowers");
    let lowered = lowered.with_deps(vec![ds_mod::Dep {
        name: "lib".to_owned(),
        content_hash: Hash128::compute(PRODUCER.as_bytes()),
    }]);
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the consumer module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, pmodule).expect("the producer installs");
    loader::install(&mut registry, module).expect("the consumer installs");
    Vm::new(registry)
}

/// The consumer's call site over the linked type dispatches through the
/// linked impl member body: the alias-spelled impl's row crossed under
/// the trait's own name, the instance declared from it, and the
/// dispatch answers the linked body's arithmetic.
#[test]
fn an_alias_spelled_producer_impl_dispatches_in_the_consumer() {
    let mut vm = build_vm();
    assert_eq!(
        vm.run("alias_impl", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(42))),
        "the dispatched member answers the linked body"
    );
}
