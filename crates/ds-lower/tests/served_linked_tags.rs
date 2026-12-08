//! The unserved fallback's id space over a linked graph: a consumer
//! whose compile registers an ambient member first beside a linked
//! import must give the ambient's tag atoms the same ids whether the
//! ambient's bodies splice from a served artifact or lower fresh. The
//! linked modules' code immediates froze their own ambient id space,
//! and the linked rows seed this compile's table before any body
//! mints — so a fresh walk that started past those reservations would
//! displace every ambient atom's id, and a union word crossing from a
//! linked module (constructed under the producer's frozen ids) would
//! compare against the wrong id and silently mis-dispatch at the
//! consumer's match. The pin drives one producer and one consumer
//! through both modes: the two modules must be byte-identical and the
//! crossed ambient member must arm the consumer's own case.

use std::sync::Arc;

use ds_diag::{Diagnostic, Files};
use ds_lower::{
    ComptimeValues, Lowered, Served, lower, lower_ambient, lower_library, lower_with_served,
};
use ds_mod::{Hash128, read, write};
use ds_vm::{ModuleRegistry, Platform, Vm, loader, native};

/// The ambient member's text: the scalars, a crossing union the
/// producer's answer names, and one body whose walk mints the union's
/// case ids ahead of any linked member's own atoms — the ambient-first
/// mint order every module of the graph must reproduce.
const AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "\n",
    "pub enum miss { ma, mb }\n",
    "\n",
    "pub extern fn println (s: string) -> ()\n",
    "\n",
    "pub fn dec (m: miss) -> int {\n",
    "  match m {\n",
    "    ma => 11,\n",
    "    mb => 22,\n",
    "  }\n",
    "}\n",
);

/// The producer's text: an enum of its own and one answer crossing the
/// seam as the union of its own case and the ambient's.
const PRODUCER: &str = concat!(
    "pub enum cell { on, off }\n",
    "\n",
    "pub fn make (v: int) -> cell | miss {\n",
    "  if v > 0 { cell::on } else { miss::ma }\n",
    "}\n",
);

/// The consumer's text: both crossings matched at the case level — the
/// ambient case `ma` by name (the arm a displaced id would skip, the
/// binder catching the producer's word instead) and the producer's own
/// case through the binder (the keyed linked row, which must keep
/// arming under the fixed allocation too).
const CONSUMER: &str = concat!(
    "import @lib (cell, on, off, make)\n",
    "\n",
    "fn main() -> int {\n",
    "  match make(0) {\n",
    "    ma => println(\"ma-arm\"),\n",
    "    mb => println(\"mb-arm\"),\n",
    "    other => println(\"binder-arm\"),\n",
    "  }\n",
    "  match make(1) {\n",
    "    ma => println(\"ma-arm\"),\n",
    "    mb => println(\"mb-arm\"),\n",
    "    other => println(\"binder-arm\"),\n",
    "  }\n",
    "  0\n",
    "}\n",
);

/// One parsed tree under its own file, answering the file's id.
fn tree(files: &mut Files, name: &str, text: &str) -> (Arc<ds_parse::Ast>, ds_diag::FileId) {
    let id = files.add_source(name, text);
    let ast = Arc::new(ds_parse::parse(files, id).expect("the source parses"));
    (ast, id)
}

/// The ambient's own artifact: the ambient member analyzed and lowered
/// alone, the shape a checked-in ambient dsmod carries.
fn ambient_served() -> Served {
    let mut files = Files::new();
    let (ambient, _) = tree(&mut files, "ambient.ds", AMBIENT);
    let analyzed = ds_check::type_of::analyze(&files, std::slice::from_ref(&ambient));
    assert!(
        analyzed.checked.diags.is_empty(),
        "the ambient member checks clean"
    );
    let lowered = lower_ambient(
        "ambient",
        Hash128::compute(AMBIENT.as_bytes()),
        std::slice::from_ref(&ambient),
        &analyzed,
    )
    .expect("the ambient member lowers");
    Served {
        tags: lowered.module().tags().to_vec(),
        functions: lowered.module().functions().to_vec(),
        spans: lowered.module().pc_spans().cloned(),
    }
}

/// The producer's compiled module over the same ambient registration
/// the consumer carries, with its whole tag table (the ambient rows
/// plus its own) riding out as the linked surface's rows.
fn producer_module(surface_tags: &mut Vec<ds_mod::MemberTag>) -> ds_mod::Module {
    let mut files = Files::new();
    let (ambient, _) = tree(&mut files, "ambient.ds", AMBIENT);
    let (producer, _) = tree(&mut files, "lib.ds", PRODUCER);
    let asts = [ambient, producer];
    let analyzed = ds_check::type_of::analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the producer checks clean: {:?}",
        analyzed.checked.diags
    );
    let lowered = lower_library(
        "lib",
        Hash128::compute(PRODUCER.as_bytes()),
        &asts,
        &analyzed,
        None,
        None,
        &ComptimeValues::default(),
    )
    .expect("the producer lowers");
    let module = lowered.module();
    *surface_tags = module.tags().to_vec();
    let bytes = write(module);
    let read_back = read(&bytes).expect("the producer module round-trips");
    read_back
        .functions()
        .iter()
        .position(|f| f.name() == "make")
        .expect("the written module keeps the answer fn");
    read_back
}

/// Builds the consumer over the linked surface and lowers it in one
/// mode: `served` splices the ambient's artifact bodies, the fresh
/// baseline lowers them here — the two paths a stale checked-in
/// artifact splits. Answers the lowered consumer beside the producer's
/// module for the install.
fn consumer_lowered(
    served: Option<Served>,
    producer: &ds_mod::Module,
    surface_tags: &[ds_mod::MemberTag],
) -> Lowered {
    let mut files = Files::new();
    let (ambient, _) = tree(&mut files, "ambient.ds", AMBIENT);
    let (consumer, cid) = tree(&mut files, "consumer.ds", CONSUMER);
    let at = ds_diag::Span::new(cid, 1, 1);
    let name_type = |name: &str| ds_parse::Type::Path {
        span: at,
        path: ds_parse::Path {
            span: at,
            segments: vec![ds_parse::Ident {
                span: at,
                name: name.to_owned(),
            }],
        },
        args: Vec::new(),
        delim: ds_parse::Delim::Bracket,
    };
    let make_index = producer
        .functions()
        .iter()
        .position(|f| f.name() == "make")
        .and_then(|index| u32::try_from(index).ok())
        .expect("the written producer names its answer fn");
    let entry = |name: &str, kind: ds_check::ForeignKind, sig: Option<ds_check::FnSig>| {
        ds_check::ForeignEntry {
            name: name.to_owned(),
            vis: ds_check::Vis::Pub,
            kind,
            generic: false,
            defaulted: false,
            decl_span: at,
            sig: sig.map(Arc::new),
            row: ds_check::EffectRow::default(),
            caps: 0,
            value: None,
            ty: None,
            link: 0,
            origin: None,
            via: None,
            func: None,
            std: false,
        }
    };
    let unit_case = || ds_check::import::CasePayload::Unit;
    let case_entry = |name: &str| {
        let mut entry = entry(name, ds_check::ForeignKind::Type, None);
        entry.ty = Some(Arc::new(ds_check::TypeFact::Case(
            ds_check::import::CaseFact {
                enum_name: "cell".to_owned(),
                payload: unit_case(),
            },
        )));
        entry
    };
    let mut cell = entry("cell", ds_check::ForeignKind::Type, None);
    cell.ty = Some(Arc::new(ds_check::TypeFact::Enum {
        cases: vec![
            ds_check::import::TypeCase {
                name: "on".to_owned(),
                payload: unit_case(),
            },
            ds_check::import::TypeCase {
                name: "off".to_owned(),
                payload: unit_case(),
            },
        ],
        linear: false,
    }));
    let mut make = entry("make", ds_check::ForeignKind::Fn, None);
    make.sig = Some(Arc::new(ds_check::FnSig {
        generics: Vec::new(),
        params: vec![ds_check::decls::ParamSig {
            name: "v".to_owned(),
            span: at,
            mode: ds_parse::ParamMode::Borrow,
            ty: Some(name_type("int")),
            default: None,
        }],
        ret: Some(ds_parse::Type::Union {
            span: at,
            left: Box::new(name_type("cell")),
            right: Box::new(name_type("miss")),
        }),
        bind: None,
    }));
    make.func = Some(make_index);
    let surface = ds_check::MemberSurface {
        templates: Vec::new(),
        tags: surface_tags.to_vec(),
        impls: Vec::new(),
        inherent: Vec::new(),
        entries: vec![cell, case_entry("on"), case_entry("off"), make],
    };
    let mut imports = ds_check::ImportGraph::new();
    for item in consumer.blocks.iter().flat_map(|block| block.items.iter()) {
        if let ds_parse::ItemKind::Import(import) = &item.kind {
            imports.add(
                import.span,
                ds_check::ImportSurface::Linked(surface.clone()),
            );
        }
    }
    imports.set_link_order(vec!["lib".to_owned()]);
    let (package, resolutions, diags) =
        ds_check::resolve_package_linked(&[Arc::clone(&ambient), Arc::clone(&consumer)], &imports);
    assert!(diags.is_empty(), "the linked resolution is clean");
    let analyzed = ds_check::type_of::analyze_resolved(
        &files,
        vec![Arc::clone(&ambient), Arc::clone(&consumer)].into(),
        package.into(),
        resolutions.into(),
        Vec::<Diagnostic>::new(),
        Arc::default(),
    );
    assert!(
        analyzed.checked.diags.is_empty(),
        "the consumer checks clean: {:?}",
        analyzed.checked.diags
    );
    let asts = [ambient, consumer];
    let values = ComptimeValues::default();
    let lowered = match served {
        Some(served) => lower_with_served(
            "consumer",
            Hash128::compute(CONSUMER.as_bytes()),
            &asts,
            &analyzed,
            served,
            None,
            &values,
        )
        .expect("the served consumer lowers"),
        None => lower(
            "consumer",
            Hash128::compute(CONSUMER.as_bytes()),
            &asts,
            &analyzed,
        )
        .expect("the fresh consumer lowers"),
    };
    lowered.with_deps(vec![ds_mod::Dep {
        name: "lib".to_owned(),
        content_hash: Hash128::compute(PRODUCER.as_bytes()),
    }])
}

/// Runs one consumer module beside the producer, answering the captured
/// stdout of `main`.
fn run_consumer(producer: &ds_mod::Module, consumer: &Lowered) -> Vec<u8> {
    let bytes = write(consumer.module());
    let module = read(&bytes).expect("the consumer module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, producer.clone()).expect("the producer installs");
    loader::install(&mut registry, module).expect("the consumer installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    vm.run("consumer", "main", &[]).expect("the consumer runs");
    vm.captured_output().to_vec()
}

/// The fallback and the served splice answer byte-identical modules
/// over a linked graph, and both runs arm the consumer's own ambient
/// case on the producer's crossed word — the ambient's ids from zero
/// below the linked reservations, in either mode.
#[test]
fn the_fallback_reproduces_the_served_id_space_over_linked_rows() {
    const GOLDEN: &[u8] = b"ma-arm\nbinder-arm\n";

    let mut surface_tags = Vec::new();
    let producer = producer_module(&mut surface_tags);
    assert!(
        surface_tags
            .iter()
            .any(|row| row.name == "ma" || row.name == "mb"),
        "the producer's table carries the ambient's own rows"
    );

    let served = consumer_lowered(Some(ambient_served()), &producer, &surface_tags);
    let fresh = consumer_lowered(None, &producer, &surface_tags);
    assert!(
        served.spliced() > 0,
        "the served consumer splices the ambient's bodies"
    );
    assert_eq!(fresh.spliced(), 0, "the fresh baseline splices nothing");
    assert_eq!(
        write(served.module()),
        write(fresh.module()),
        "the fallback must reproduce the served splice's module over a linked graph"
    );

    // the ambient case's id is the same fact in all three tables: the
    // producer's frozen artifact and both consumer modules
    let ambient_row = |rows: &[ds_mod::MemberTag]| {
        rows.iter()
            .find(|row| row.name == "ma")
            .unwrap_or_else(|| panic!("the table names ma"))
            .id
    };
    let producer_ma = ambient_row(producer.tags());
    let served_ma = ambient_row(served.module().tags());
    let fresh_ma = ambient_row(fresh.module().tags());
    assert_eq!(producer_ma, served_ma, "the splice seeds the ambient id");
    assert_eq!(
        producer_ma, fresh_ma,
        "the fresh walk mints the ambient's ids below the linked reservations"
    );

    assert_eq!(run_consumer(&producer, &served), GOLDEN);
    assert_eq!(
        run_consumer(&producer, &fresh),
        GOLDEN,
        "the crossed ambient word arms the consumer's own case in the fallback too"
    );
}
