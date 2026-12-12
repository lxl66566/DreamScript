//! The cancel placement gate's checker pins: a `cancel` call the script
//! entry reaches with no nursery frame above it refuses at the call's own
//! span (the run would trap with the never-resumed nursery trap), while
//! every legal shape — the spawned body's own sites, a lambda or
//! block-local `fn` body the walk cannot pin, and a plain fn the entry
//! never reaches — stays clean. The walk mirrors the lowering's
//! containment chain: a plain path callee runs on the calling fiber, so a
//! cancel inside it rides the entry's path.

use ds_check::{check_cancel_placement, type_of};
use ds_diag::Files;

/// Analyzes the ambient core plus one script probe (the entry reading,
/// whose top-level statements fold into the synthesized `main`) and
/// renders the placement gate's diagnostics as one `CODE message` line
/// per refusal.
fn placement_of(source: &str) -> Vec<String> {
    let mut files = Files::new();
    let ambient = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_CORE_SOURCE);
    let probe = files.add_source("probe.ds", source);
    let ambient = ds_parse::parse(&files, ambient).expect("the ambient parses");
    let probe = match ds_parse::parse_script(&files, probe) {
        Ok(ast) => ast,
        Err(diags) => panic!("the probe does not parse: {diags:?}"),
    };
    let analyzed = type_of::analyze(&files, &[ambient, probe]);
    check_cancel_placement(&analyzed)
        .iter()
        .map(|diag| format!("{} {}", diag.code.as_str(), diag.message))
        .collect()
}

#[test]
fn a_top_level_cancel_refuses_at_its_own_span() {
    // the card's repro: a contained payload rides the script boundary
    // union, so the payload gate stays quiet and this gate is the one
    // diagnostic the check verb reports
    let diags = placement_of("cancel(net_err::timeout)\n");
    assert_eq!(diags.len(), 1, "one placement refusal: {diags:?}");
    assert!(
        diags[0].starts_with("DS2064") && diags[0].contains("runs on the script entry's own fiber"),
        "the refusal names the placement at the call's own span: {}",
        diags[0]
    );
    // the nursery block's joiner keeps the entry's own fiber: the block
    // gives the call no boundary to answer, so the gate keeps its reach
    assert_eq!(
        placement_of("nursery {\n  cancel(net_err::timeout)\n}\n").len(),
        1
    );
    // control flow between the entry and the call changes no fiber
    assert_eq!(
        placement_of("if true {\n  cancel(net_err::timeout)\n}\n").len(),
        1
    );
    assert_eq!(
        placement_of("for i in 0..1 {\n  cancel(net_err::timeout)\n}\n").len(),
        1
    );
}

#[test]
fn a_callee_mediated_cancel_refuses_at_its_own_span() {
    // the entry's path follows plain callees: main -> g -> h, the cancel
    // inside h refuses at h's own site, the reach cites the entry
    let diags = placement_of(
        "fn h() -> net_err | none {\n  cancel(net_err::timeout)\n  none\n}\nfn g() -> net_err | \
         none {\n  h()\n}\nfn main() {\n  g()\n}\n",
    );
    assert_eq!(diags.len(), 1, "one placement refusal: {diags:?}");
    assert!(
        diags[0].starts_with("DS2064") && diags[0].contains("runs on the script entry's own fiber"),
        "the refusal names the site inside the callee: {}",
        diags[0]
    );
}

#[test]
fn a_spawned_body_s_cancel_answers_its_own_boundary() {
    // the child's fiber dies into the enclosing nursery's join: the sites
    // under a spawned body stay out of the gate, directly or through a
    // plain callee
    assert_eq!(
        placement_of(
            "fn h() -> net_err | none {\n  cancel(net_err::timeout)\n  none\n}\nfn main() {\n  \
             nursery {\n    spawn {\n      h()\n    }\n  }\n}\n",
        ),
        Vec::<String>::new(),
    );
    assert_eq!(
        placement_of(
            "fn main() {\n  nursery {\n    spawn {\n      cancel(net_err::timeout)\n }\n  }\n}\n"
        ),
        Vec::<String>::new(),
    );
}

#[test]
fn a_lambda_or_block_fn_body_stays_out_of_the_gate() {
    // a lambda's fiber is not decidable at this walk: the escape
    // combination keeps the status quo, never a refusal
    assert_eq!(
        placement_of(
            "fn main() {\n  const f = () => cancel(net_err::timeout)\n  nursery {\n    spawn \
             {\n      f()\n    }\n  }\n}\n",
        ),
        Vec::<String>::new(),
    );
    // a block-local fn body is its own frame for the same reason
    assert_eq!(
        placement_of(
            "fn main() {\n  fn h() -> net_err | none {\n    cancel(net_err::timeout)\n    none\n  \
             }\n  nursery {\n    spawn {\n      h()\n    }\n  }\n}\n",
        ),
        Vec::<String>::new(),
    );
}

#[test]
fn a_cancel_the_entry_never_reaches_stays_clean() {
    // a plain fn holding a cancel no entry path reaches checks clean: the
    // gate refuses nothing the walk cannot prove the entry runs
    assert_eq!(
        placement_of(
            "fn h() -> net_err | none {\n  cancel(net_err::timeout)\n  none\n}\nfn main() {\n  \
             println(\"clean\")\n}\n",
        ),
        Vec::<String>::new(),
    );
}

#[test]
fn a_site_the_payload_gate_already_refused_stays_quiet() {
    // the payload gate's membership refusal at the same call is the root
    // cause: the placement gate repeats nothing beside it
    assert_eq!(
        placement_of("enum my_err { boom }\ncancel(my_err::boom)\n"),
        Vec::<String>::new(),
    );
}
