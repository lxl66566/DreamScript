use super::*;

/// Signature help answers an import-bound callee the session's
/// resolution names nothing for: the linked tier's served line renders
/// as the face — the callable spelling with the export prefix
/// stripped, the `///` run as the documentation — and a callee nothing
/// binds and the resolution cannot name answers nothing.
#[test]
fn signature_help_answers_a_linked_names_face() {
    let mut session = linking_session();
    let file = open(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nfn main() -> int {\n  pick(3)\n}\n",
    );
    // the cursor sits inside the argument list of the import-bound
    // call, on the argument itself
    let help = session
        .signature_help(file, 3, 8)
        .expect("the pass runs")
        .expect("the linked tier answers the import-bound callee");
    assert_eq!(help.signatures.len(), 1, "{help:?}");
    assert_eq!(help.signatures[0].label, "fn pick(n: int) -> int");
    assert_eq!(help.active_signature, Some(0));
    // the `.dsi` carries the rendered line, not the parameter list, so
    // the face carries no parameter entries and no active slot
    assert_eq!(help.active_parameter, None);
    assert_eq!(help.signatures[0].parameters, Some(Vec::new()));
    let Some(lsp::Documentation::MarkupContent(markup)) = help.signatures[0].documentation.clone()
    else {
        panic!("the served doc run rides the face: {help:?}");
    };
    assert_eq!(markup.value, "The identity: the number back, unchanged.");

    // a callee no import row selects and the resolution cannot bind
    // answers nothing: no fabricated face
    let other = open(
        &mut session,
        "other.ds",
        "fn probe() -> int {\n  wander(3)\n}\n",
    );
    let help = session.signature_help(other, 1, 9).expect("the pass runs");
    assert!(help.is_none(), "{help:?}");
}
