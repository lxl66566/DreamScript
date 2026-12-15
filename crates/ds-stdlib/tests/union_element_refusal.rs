//! The collection members' synthesized answers over a union element: a
//! member body that builds a tuple over its own type variable substitutes
//! the entering site's solved element, and a union there names no single
//! atom for a tuple slot, so `zip`/`enumerate` refuse at the lowering
//! instead of truncating or pairing a stale word. The refusal names the
//! user's own call site, which this pin holds, so a substituted-type
//! refusal cannot quietly report against the ambient again.

use ds_diag::{Files, human};
use ds_lower::{LowerError, lower};
use ds_meta::analyze_owned;
use ds_mod::Hash128;
use ds_parse::parse;
use ds_stdlib::{AMBIENT_FILE, AMBIENT_SOURCE};

/// One probe per member, each zipping or enumerating a list whose
/// element is the `int | none` union, beside the call the refusal names.
const PROBES: [(&str, &str, &str); 2] = [
    (
        "union_zip",
        "type opt = int | none\n\nfn main() -> int {\nvar xs = list[opt]()\nxs.push(1)\nvar ys = \
         list[opt]()\nys.push(2)\nconst pairs = xs.zip(ys)\nprintln(\"${pairs.len()}\")\n0\n}\n",
        "xs.zip(ys)",
    ),
    (
        "union_enumerate",
        "type opt = int | none\n\nfn main() -> int {\nvar xs = list[opt]()\nxs.push(1)\nconst \
         pairs = xs.enumerate()\nprintln(\"${pairs.len()}\")\n0\n}\n",
        "xs.enumerate()",
    ),
];

/// The lowering refusal one probe answers, beside the source text its
/// span names.
fn refusal(name: &str, probe: &str) -> (LowerError, String) {
    let mut files = Files::new();
    let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let id = files.add_source(name, probe);
    let asts = vec![
        std::sync::Arc::new(parse(&files, ambient).expect("the ambient parses")),
        std::sync::Arc::new(parse(&files, id).expect("the probe parses")),
    ];
    let analyzed = analyze_owned(&files, asts, &[]);
    assert!(
        analyzed.checked.diags.is_empty(),
        "{}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let err = lower(
        name,
        Hash128::compute(probe.as_bytes()),
        &analyzed.asts,
        &analyzed,
    )
    .err()
    .expect("the union element refuses at the lowering");
    let span = err.span().expect("the refusal names a site");
    assert_eq!(
        span.file, id,
        "{name}: the refusal names the probe file, not the ambient"
    );
    (
        err,
        probe[span.start as usize..span.end as usize].to_owned(),
    )
}

#[test]
fn a_tuple_over_a_union_element_refuses_instead_of_pairing_a_word() {
    for (name, probe, call) in PROBES {
        let (err, named) = refusal(name, probe);
        let LowerError::Unsupported { what, reason, .. } = err else {
            panic!("{name}: the class is the runtime-contract refusal, got {err}");
        };
        assert_eq!(what, "a substituted type", "{name}: the refused what");
        assert!(
            reason.contains("tuple element's solved type is a union"),
            "{name}: the reason names the union element: {reason}"
        );
        assert_eq!(named, call, "{name}: the refusal names the call site");
    }
}
