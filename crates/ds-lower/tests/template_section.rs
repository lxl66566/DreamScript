//! The templates section end to end at the producer: each declared free
//! generic fn holds no function-table entry, so the module carries the
//! derive-expanded body tree beside the lowered instances a dependent
//! package re-instantiates from. The rows are a pure function of the
//! trees — two lowerings of the same source write identical bytes — and
//! the tree decodes back to the declared lambda at its own span, never a
//! summary the replay would have to trust.

use ds_diag::{Files, human};
use ds_lower::{Lowered, lower};
use ds_meta::analyze_owned;
use ds_mod::{Hash128, read, write};
use ds_parse::{Expr, ItemKind, Pattern, parse};

const SOURCE: &str = concat!(
    "tag int\n",
    "\n",
    "fn twice[t] (x: t) -> t {\n",
    "  x\n",
    "}\n",
    "\n",
    "fn plain (x: int) -> int {\n",
    "  x\n",
    "}\n",
    "\n",
    "fn main () -> int {\n",
    "  7\n",
    "}\n",
);

/// Parse -> check -> lower; panics with the rendered diagnostics when an
/// earlier stage refuses.
fn lower_probe(source: &str) -> Lowered {
    let mut files = Files::new();
    let id = files.add_source("template_probe.ds", source);
    let asts = vec![std::sync::Arc::new(
        parse(&files, id).expect("the probe parses"),
    )];
    let analyzed = analyze_owned(&files, asts, &[]);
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
    lower(
        "template_probe",
        Hash128::compute(source.as_bytes()),
        &analyzed.asts[..],
        &analyzed,
    )
    .expect("the probe lowers")
}

/// The declared free generic fn's lambda in the parsed tree: the node
/// the template's tree must decode to.
fn declared_lambda(source: &str) -> Expr {
    let mut files = Files::new();
    let id = files.add_source("template_probe.ds", source);
    let ast = parse(&files, id).expect("the probe parses");
    for block in &ast.blocks {
        for item in &block.items {
            let ItemKind::Local(local) = &item.kind else {
                continue;
            };
            let Pattern::Binding { name, .. } = &local.pat else {
                continue;
            };
            if name.name == "twice" {
                return local.init.clone();
            }
        }
    }
    panic!("the probe declares `twice`");
}

#[test]
fn a_free_generic_fn_rides_the_module_as_its_tree() {
    let lowered = lower_probe(SOURCE);
    let module = lowered.module();
    assert_eq!(module.templates().len(), 1, "one row per generic body");
    let row = &module.templates()[0];
    assert_eq!(row.name, "twice");
    assert_eq!(row.file, "template_probe.ds");
    assert!(
        !row.records.is_empty(),
        "the body's checked records ride beside its tree"
    );
    // The generic body holds no table entry of its own (no site enters
    // it here), so the template is the only place the body survives.
    assert!(lowered.function_index("twice").is_none());
    assert!(lowered.function_index("plain").is_some());
    // The tree is the declared lambda at its own span: the replay walks
    // the producer's own tree, never a summary of it.
    let decoded: Expr = postcard::from_bytes(&row.tree).expect("the template tree decodes");
    let declared = declared_lambda(SOURCE);
    assert_eq!(decoded.span(), declared.span());
    let Expr::Lambda { params, .. } = &decoded else {
        panic!("a template is the generic body's lambda, got {decoded:?}");
    };
    assert_eq!(params.len(), 1);
    assert_eq!(params[0].name.name, "x");
}

#[test]
fn the_templates_are_a_pure_function_of_the_trees() {
    let first = write(lower_probe(SOURCE).module());
    let second = write(lower_probe(SOURCE).module());
    assert_eq!(first, second, "two lowerings must write identical bytes");
    let module = read(&first).expect("the module round-trips");
    assert_eq!(
        write(&module),
        first,
        "the section must be byte-stable across the read"
    );
    assert_eq!(module.templates().len(), 1);
}

#[test]
fn a_module_without_generic_bodies_carries_no_rows() {
    let source = concat!(
        "tag int\n",
        "\n",
        "fn plain (x: int) -> int {\n  x\n}\n",
        "\n",
        "fn main () -> int {\n  7\n}\n"
    );
    assert_eq!(lower_probe(source).module().templates().len(), 0);
}

/// The probe the ambient-composed compile lowers beside the ambient's
/// own declarations.
const AMBIENT_PROBE: &str = concat!(
    "fn twice[t] (x: t) -> t {\n",
    "  x\n",
    "}\n",
    "\n",
    "fn main () -> int {\n",
    "  7\n",
    "}\n",
);

/// The ambient member composed in: its own generic bodies (`scan`,
/// `select_race`) ride every script-mode module as rows, so the bundle's
/// encoder runs over them too. The pin is a fixpoint: each row's bytes
/// decode onto the universe that minted them and re-encode identically.
#[test]
fn the_ambient_generic_bodies_records_are_a_fixpoint() {
    let mut files = Files::new();
    let ambient = files.add_source("ambient.ds", ds_stdlib::AMBIENT_SOURCE);
    // The ambient declares the primitive tags itself, so the probe beside
    // it spells no tag of its own.
    let id = files.add_source("template_probe.ds", AMBIENT_PROBE);
    let asts = vec![
        std::sync::Arc::new(parse(&files, ambient).expect("the ambient parses")),
        std::sync::Arc::new(parse(&files, id).expect("the probe parses")),
    ];
    let analyzed = analyze_owned(&files, asts, &[]);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the ambient and the probe check clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        "template_probe",
        Hash128::compute(AMBIENT_PROBE.as_bytes()),
        &analyzed.asts[..],
        &analyzed,
    )
    .expect("the probe lowers");
    let mut names: Vec<&str> = lowered
        .module()
        .templates()
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, [
        "par_map",
        "par_reduce",
        "scan",
        "select_race",
        "twice"
    ]);
    let mut universe = analyzed.decls.universe.clone();
    for row in lowered.module().templates() {
        assert!(
            !row.records.is_empty(),
            "every row carries its body's checked records: {}",
            row.name
        );
        let decoded = ds_dsi::decode_records(
            &row.records,
            &mut universe,
            &analyzed.package,
            &analyzed.decls.instances,
            None,
        )
        .unwrap_or_else(|error| panic!("{}'s records decode: {error}", row.name));
        let again = ds_dsi::encode_body_records(
            &decoded,
            &universe,
            &analyzed.package,
            &analyzed.decls.instances,
        );
        assert_eq!(again, row.records, "{}'s bundle is a fixpoint", row.name);
    }
}
