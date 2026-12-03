//! The bound extern's C-ABI seam: a call into a bound artifact
//! resolves through the package graph's artifacts fold — the exported
//! symbol tables the lowering validates against — with every out-of-slice
//! shape refusing at the seam and naming it: a missing artifact entry,
//! a symbol the library does not export, and every signature outside the
//! marshaling slice (wider aggregate parameters, a wider aggregate
//! return, generics, an inferred parameter). The clean shapes — the
//! scalar words, a string or bytes parameter's pair, a string or bytes
//! return's answered pair, a unit return's absent word, an opaque handle
//! and the nominal struct wrapping one — lower to the pool constant the
//! VM's bound tier dispatches, the C-word arity riding past the fast-path
//! envelope through libffi's CIF path.

use std::sync::Arc;

use ds_abi::BoundRet;
use ds_check::{Analyzed, ImportGraph};
use ds_diag::{Files, human};
use ds_lower::{LowerError, lower};
use ds_meta::analyze_owned_linked;
use ds_mod::{Constant, Hash128};
use ds_parse::Ast;

/// The fixture artifact's exported symbols, enumeration order.
const MATH_SYMBOLS: &[&str] = &["ds_add", "ds_clamp", "ds_scale", "ds_close"];

/// Parses and checks the probe against the graph's artifact fold,
/// asserting the source checks clean first (the refusals under test are
/// the lowerer's seam, never the checker's).
fn checked(source: &str, artifacts: &[(&str, &[&str])]) -> (Vec<Arc<Ast>>, Analyzed) {
    let mut files = Files::new();
    let id = files.add_source("probe.ds", source);
    let asts = vec![Arc::new(
        ds_parse::parse(&files, id).expect("the probe parses"),
    )];
    let mut imports = ImportGraph::new();
    for (name, symbols) in artifacts {
        imports.add_artifact(
            name,
            symbols.iter().map(|symbol| (*symbol).to_owned()).collect(),
        );
    }
    let analyzed = analyze_owned_linked(&files, asts.clone(), &[false], &imports);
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
    (asts, analyzed)
}

/// Lowers the probe, answering the error.
fn lower_probe(
    source: &str,
    artifacts: &[(&str, &[&str])],
) -> Result<ds_lower::Lowered, LowerError> {
    let (asts, analyzed) = checked(source, artifacts);
    lower(
        "probe",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    )
}

/// One probe's refusal: the error names the extern and the reason names
/// the seam.
fn refusal(source: &str, artifacts: &[(&str, &[&str])], needle: &str) {
    let error = lower_probe(source, artifacts)
        .map(|_| panic!("the probe refuses"))
        .unwrap_err();
    let LowerError::ForeignBind { name, reason, .. } = &error else {
        panic!("the refusal rides the C-ABI seam: {error}");
    };
    assert_eq!(name, "ds_add", "the refusal names the extern");
    assert!(
        reason.contains(needle),
        "the refusal names the seam (got: {reason})"
    );
}

/// The clean scalar shape lowers: the pool constant addresses the symbol
/// by its enumeration index with the return's scalar word.
#[test]
fn a_scalar_signature_lowers_to_the_bound_constant() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "ds_add(20, 22)\n",
        "}\n",
    );
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    let bound = lowered
        .module()
        .functions()
        .iter()
        .flat_map(|function| function.constants().iter())
        .find(|constant| matches!(constant, Constant::Bound { .. }))
        .expect("the call site's pool carries the bound constant");
    assert_eq!(
        bound,
        &Constant::Bound {
            module: "math".to_owned(),
            index: 0,
            ret: BoundRet::Int,
        },
        "the constant addresses ds_add at its enumeration index with the scalar return"
    );
}

/// A graph that declares no such artifact entry refuses, naming the
/// entry and the package fold — the graphless and wrong-name shapes
/// alike.
#[test]
fn a_missing_artifact_entry_refuses() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "ds_add(20, 22)\n",
        "}\n",
    );
    refusal(source, &[], "declares no [artifacts] entry `math`");
    refusal(
        source,
        &[("other", MATH_SYMBOLS)],
        "declares no [artifacts] entry `math`",
    );
}

/// A symbol the library does not export refuses, naming the spelling.
#[test]
fn a_missing_symbol_refuses() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "ds_add(20, 22)\n",
        "}\n",
    );
    refusal(
        source,
        &[("math", &["ds_answer", "ds_clamp"])],
        "exports no `ds_add`",
    );
}

/// A string parameter lowers: the argument's Ref word stages under the
/// native borrow window and the VM stage marshals it as the call-scoped
/// (pointer, length) pair, the constant carrying the scalar return
/// alone.
#[test]
fn a_string_parameter_lowers() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: string, right: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "ds_add(\"x\", 22)\n",
        "}\n",
    );
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    let bound = lowered
        .module()
        .functions()
        .iter()
        .flat_map(|function| function.constants().iter())
        .find(|constant| matches!(constant, Constant::Bound { .. }))
        .expect("the call site's pool carries the bound constant");
    assert_eq!(
        bound,
        &Constant::Bound {
            module: "math".to_owned(),
            index: 0,
            ret: BoundRet::Int,
        },
        "the pair parameter needs no payload of its own: the staged word's own kind marshals it"
    );
}

/// A bytes parameter lowers at the same seam: the staged Ref word
/// marshals per its own store kind, exactly the string parameter's
/// shape.
#[test]
fn a_bytes_parameter_lowers() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: bytes, right: int) -> int\n",
        "\n",
        "fn main (b: bytes) -> int {\n",
        "ds_add(b, 22)\n",
        "}\n",
    );
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Int,
                }),
        "the bytes parameter's call site lowers the bound constant"
    );
}

/// A unit return lowers onto the absent word: the pool constant spells
/// the return `Unit`, the VM boxing the foreign void as the canonical
/// unit word.
#[test]
fn a_unit_return_lowers_to_the_absent_word() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int, right: int)\n",
        "\n",
        "fn main() {\n",
        "ds_add(20, 22)\n",
        "}\n",
    );
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Unit,
                }),
        "the absent return word rides the pool constant's Unit spelling"
    );
}

/// A string return lowers onto the pair encoding: the pool constant
/// spells the return `Str`, the VM copying the callee's bytes into a
/// fresh interpreter string at the copy-out, after the foreign frame
/// returned.
#[test]
fn a_string_return_lowers_to_the_pair_encoding() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int) -> string\n",
        "\n",
        "fn main() -> string {\n",
        "ds_add(1)\n",
        "}\n",
    );
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Str,
                }),
        "the pair return rides the pool constant's Str spelling"
    );
}

/// A bytes return lowers at the same seam, its own encoding beside the
/// string one so the VM mints a bytes object.
#[test]
fn a_bytes_return_lowers_to_the_pair_encoding() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int) -> bytes\n",
        "\n",
        "fn main () -> bytes {\n",
        "ds_add(1)\n",
        "}\n",
    );
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Bytes,
                }),
        "the bytes pair return rides the pool constant's Bytes spelling"
    );
}

/// A return outside the marshaling slice refuses: a wider aggregate
/// answer names the seam, the slice carrying one scalar word, a pair, one
/// handle word, or none.
#[test]
fn an_aggregate_return_refuses() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int) -> (int, int)\n",
        "\n",
        "fn main () -> (int, int) {\n",
        "ds_add(1)\n",
        "}\n",
    );
    refusal(
        source,
        &[("math", MATH_SYMBOLS)],
        "a wider aggregate return is the ownership round's own",
    );
}

/// The opaque handle's prelude: a `~Copyable` struct with one `int`
/// field and its `deinit`, the shape the C-ABI face stages as one key
/// word.
const HANDLE_PRELUDE: &str = concat!(
    "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n",
    "trait Copyable { }\n\n",
    "struct handle: ~Copyable {\n  key: int\n  deinit { ds_close(self.key) }\n}\n",
    "extern \"math\" fn ds_close (key: int)\n",
);

/// An opaque handle return lowers onto the one-word encoding: the pool
/// constant spells the return `Int`, the receiving binding taking the
/// resource over.
#[test]
fn a_handle_return_lowers_to_the_key_word() {
    let source = format!(
        "{HANDLE_PRELUDE}extern \"math\" fn ds_add () -> handle\n\nfn main () {{\nconst h = \
         ds_add()\n}}\n"
    );
    let lowered = lower_probe(&source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Int,
                }),
        "the handle return rides the pool constant's one GP word"
    );
}

/// An opaque handle parameter lowers: the binding keeps the claim and
/// the value stages its one key word, the C side reading it as a
/// borrow.
#[test]
fn a_handle_parameter_lowers() {
    let source = format!(
        "{HANDLE_PRELUDE}extern \"math\" fn ds_clamp () -> handle\nextern \"math\" fn ds_add (h: \
         handle, right: int) -> int\n\nfn main () -> int {{\nconst h = ds_clamp()\nconst v = \
         ds_add(h, 1)\nv\n}}\n"
    );
    let lowered = lower_probe(&source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Int,
                }),
        "the borrowed handle stages one word into the call"
    );
}

/// A consuming handle parameter lowers onto the same one key word: the
/// staged claim spends at the call — the foreign side owns the close —
/// and the wire shape carries no mode of its own.
#[test]
fn a_moved_handle_parameter_lowers() {
    let source = format!(
        "{HANDLE_PRELUDE}extern \"math\" fn ds_clamp () -> handle\nextern \"math\" fn ds_add \
         (move h: handle) -> int\n\nfn main () -> int {{\nconst h = ds_clamp()\nconst v = \
         ds_add(h)\nv\n}}\n"
    );
    let lowered = lower_probe(&source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Int,
                }),
        "the consuming hand-off stages the borrowed shape's one key word"
    );
}

/// A nominal struct whose only field is an opaque handle spans that
/// handle's one key word: returning it rides the same one-word encoding
/// and the field's claim is the value's, so the receiving binding's death
/// closes the handle exactly once.
#[test]
fn a_handle_wrapping_aggregate_return_lowers_to_the_key_word() {
    let source = format!(
        "{HANDLE_PRELUDE}struct wrap {{ h: handle }}\nextern \"math\" fn ds_add () -> wrap\n\nfn \
         main () {{\nconst w = ds_add()\n}}\n"
    );
    let lowered = lower_probe(&source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Int,
                }),
        "the wrapped handle rides the pool constant's one GP word"
    );
}

/// The wrapping aggregate as a parameter lowers at the same seam: the
/// value stages the handle's one key word and a borrow keeps the passing
/// binding's claim.
#[test]
fn a_handle_wrapping_aggregate_parameter_lowers() {
    let source = format!(
        "{HANDLE_PRELUDE}struct wrap {{ h: handle }}\nextern \"math\" fn ds_clamp () -> \
         wrap\nextern \"math\" fn ds_add (w: wrap, right: int) -> int\n\nfn main () -> int \
         {{\nconst w = ds_clamp()\nconst v = ds_add(w, 1)\nv\n}}\n"
    );
    let lowered = lower_probe(&source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Int,
                }),
        "the wrapped handle stages its one key word into the call"
    );
}

/// A consumed wrapping aggregate lowers onto the same one key word: the
/// value's field claim spends at the call, the foreign side owning the
/// close.
#[test]
fn a_moved_handle_wrapping_aggregate_parameter_lowers() {
    let source = format!(
        "{HANDLE_PRELUDE}struct wrap {{ h: handle }}\nextern \"math\" fn ds_clamp () -> \
         wrap\nextern \"math\" fn ds_add (move w: wrap) -> int\n\nfn main () -> int {{\nconst w = \
         ds_clamp()\nconst v = ds_add(w)\nv\n}}\n"
    );
    let lowered = lower_probe(&source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    assert!(
        lowered
            .module()
            .functions()
            .iter()
            .flat_map(|function| function.constants().iter())
            .any(|constant| *constant
                == Constant::Bound {
                    module: "math".to_owned(),
                    index: 0,
                    ret: BoundRet::Int,
                }),
        "the consumed aggregate stages the same one key word"
    );
}

/// A wider aggregate stays outside the slice: the one-word envelope is
/// what the handle encoding serves, so a second field refuses at the
/// same seam.
#[test]
fn a_wider_aggregate_parameter_refuses() {
    let source = format!(
        "{HANDLE_PRELUDE}struct wide {{ h: handle, extra: int }}\nextern \"math\" fn ds_clamp () \
         -> handle\nextern \"math\" fn ds_add (w: wide) -> int\n\nfn main () -> int {{\nconst h = \
         ds_clamp()\nconst w = wide {{ h: h, extra: 1 }}\nds_add(w)\n}}\n"
    );
    refusal(
        &source,
        &[("math", MATH_SYMBOLS)],
        "wider aggregate marshaling is the ownership round's own",
    );
}

/// A wider aggregate return refuses at the same seam: a second word has
/// no return encoding the marshaling slice spells.
#[test]
fn a_wider_aggregate_return_refuses() {
    let source = format!(
        "{HANDLE_PRELUDE}struct wide {{ h: handle, extra: int }}\nextern \"math\" fn ds_add () -> \
         wide\n\nfn main () -> wide {{\nds_add()\n}}\n"
    );
    refusal(
        &source,
        &[("math", MATH_SYMBOLS)],
        "a wider aggregate return is the ownership round's own",
    );
}

/// A generic bound extern refuses: a C symbol has no generic body.
#[test]
fn a_generic_signature_refuses() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add[t] (left: t, right: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "ds_add(20, 22)\n",
        "}\n",
    );
    refusal(
        source,
        &[("math", MATH_SYMBOLS)],
        "no generic body; the signature must be monomorphic",
    );
}

/// One probe's bound constant: ds_add lowering at its enumeration
/// index with the scalar return word.
fn bound_constant_lowers(source: &str) {
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    let bound = lowered
        .module()
        .functions()
        .iter()
        .flat_map(|function| function.constants().iter())
        .find(|constant| matches!(constant, Constant::Bound { .. }))
        .expect("the call site's pool carries the bound constant");
    assert_eq!(
        bound,
        &Constant::Bound {
            module: "math".to_owned(),
            index: 0,
            ret: BoundRet::Int,
        },
        "the constant addresses ds_add at its enumeration index with the scalar return"
    );
}

/// The fast-path envelope's own width lowers: four scalar parameters
/// stage four C words exactly, the enumerated transmute serving the
/// call.
#[test]
fn a_signature_at_the_fast_path_width_lowers() {
    bound_constant_lowers(concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (a: int, b: int, c: int, d: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "ds_add(1, 2, 3, 4)\n",
        "}\n",
    ));
}

/// A signature past the fast-path width lowers: five scalar parameters
/// stage five C words, libffi's CIF path serving the call at run time.
#[test]
fn a_signature_past_the_fast_path_width_lowers() {
    bound_constant_lowers(concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (a: int, b: int, c: int, d: int, e: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "ds_add(1, 2, 3, 4, 5)\n",
        "}\n",
    ));
}

/// The width counts C words, not parameters: three parameters whose two
/// pairs stage five C words lower the same, each pair staging its
/// (pointer, length) words at the call.
#[test]
fn a_pair_staged_signature_past_the_fast_path_width_lowers() {
    bound_constant_lowers(concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (a: string, b: string, c: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "ds_add(\"a\", \"b\", 1)\n",
        "}\n",
    ));
}

/// A bound extern referenced as a callable value refuses: the fn-value
/// seam mints no word for a foreign address, so the slice serves calls
/// alone — the extern's own refusal riding the general function-value
/// seam.
#[test]
fn a_bound_extern_as_a_callable_value_refuses() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "\n",
        "fn apply (f: fn (int, int) -> int, a: int, b: int) -> int { f(a, b) }\n",
        "\n",
        "fn main() -> int {\n",
        "apply(ds_add, 20, 22)\n",
        "}\n",
    );
    let error = lower_probe(source, &[("math", MATH_SYMBOLS)])
        .map(|_| panic!("the probe refuses"))
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("a function value is outside the M3 runtime contract"),
        "the refusal names the fn-value seam (got: {error})"
    );
}
