//! The bound extern's C-ABI seam: a call into a bound artifact
//! resolves through the package graph's artifacts fold — the exported
//! symbol tables the lowering validates against — with every out-of-slice
//! shape refusing at the seam and naming it: a missing artifact entry,
//! a symbol the library does not export, and every signature outside the
//! marshaling slice (an aggregate past the two-eightbyte envelope, a
//! wider aggregate return, generics, an inferred parameter). The clean
//! shapes — the scalar words, a string or bytes parameter's pair, a
//! string or bytes return's answered pair, a unit return's absent word,
//! an opaque handle and the nominal structs whose fields are all GP
//! words within the envelope — lower to the pool constant the VM's bound
//! tier dispatches, the C-word arity riding past the fast-path envelope
//! through libffi's CIF path.

use std::sync::Arc;

use ds_abi::{BoundParam, BoundRet, ConstIdx, Inst, Uop};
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
            params: Vec::new(),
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
            params: Vec::new(),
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
                    params: Vec::new(),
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
                    params: Vec::new(),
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
                    params: Vec::new(),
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
                    params: Vec::new(),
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
        "hidden-return-pointer tier's own",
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
                    params: Vec::new(),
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
                    params: Vec::new(),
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
                    params: Vec::new(),
                }),
        "the consuming hand-off stages the borrowed shape's one key word"
    );
}

/// A borrowed handle argument in tail position lowers in place: the
/// root frame ends in the plain CALL, the post-call flush, and the
/// return, so the frame-exit claim fires after the C side has read the
/// key — the transfer form's pre-call claim fire no longer owns the
/// position.
#[test]
fn a_borrowed_handle_argument_in_tail_position_lowers_in_place() {
    let source = format!(
        "{HANDLE_PRELUDE}extern \"math\" fn ds_clamp () -> handle\nextern \"math\" fn ds_add (h: \
         handle, right: int) -> int\n\nfn main () -> int {{\nconst h = ds_clamp()\nds_add(h, \
         1)\n}}\n"
    );
    let lowered = lower_probe(&source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    let main = lowered
        .module()
        .functions()
        .iter()
        .find(|function| function.name() == "main")
        .expect("the module carries the entry");
    let insts: Vec<Inst> = main
        .code()
        .iter()
        .enumerate()
        .map(|(pc, word)| {
            Inst::decode(u32::try_from(pc).expect("pc fits u32"), *word)
                .expect("ds-mod validated every word")
        })
        .collect();
    assert!(
        insts
            .iter()
            .any(|inst| matches!(inst, Inst::Uop(Uop::Call { .. }))),
        "the borrowed tail stages the ordinary CALL"
    );
    assert!(
        !insts
            .iter()
            .any(|inst| matches!(inst, Inst::Uop(Uop::Callt { .. }))),
        "the borrowed tail takes no frame-reuse transfer"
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
                    params: Vec::new(),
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
                    params: Vec::new(),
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
                    params: Vec::new(),
                }),
        "the consumed aggregate stages the same one key word"
    );
}

/// A wider aggregate whose fields are all GP words crosses positionally:
/// the handle field's key word and the scalar field's word stage as two
/// GP entries, the field's own claim riding its staged position — the
/// handle at the span base spends at its own word, and the scalar
/// carries nothing.
#[test]
fn a_wider_gp_aggregate_parameter_lowers() {
    let source = format!(
        "{HANDLE_PRELUDE}struct wide {{ h: handle, extra: int }}\nextern \"math\" fn ds_clamp () \
         -> handle\nextern \"math\" fn ds_add (w: wide, right: int) -> int\n\nfn main () -> int \
         {{\nconst h = ds_clamp()\nconst w = wide {{ h: h, extra: 1 }}\nconst v = ds_add(w, \
         1)\nv\n}}\n"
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
                    params: vec![BoundParam::WideAggregate, BoundParam::Words],
                }),
        "the wide aggregate's two GP field words stage positionally into the call"
    );
}

/// The wider aggregate's consuming parameter lowers at the same seam:
/// the staged claim spends at the handle field's own word offset, the
/// foreign side owning the close.
#[test]
fn a_moved_wider_gp_aggregate_parameter_lowers() {
    let source = format!(
        "{HANDLE_PRELUDE}struct wide {{ h: handle, extra: int }}\nextern \"math\" fn ds_clamp () \
         -> handle\nextern \"math\" fn ds_add (move w: wide) -> int\n\nfn main () -> int \
         {{\nconst h = ds_clamp()\nconst w = wide {{ h: h, extra: 1 }}\nconst v = \
         ds_add(w)\nv\n}}\n"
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
                    params: vec![BoundParam::WideAggregate],
                }),
        "the consumed wide aggregate stages its field words, the claim at its own anchor"
    );
}

/// The all-scalar case crosses at the same seam: a nominal struct whose
/// fields are plain `int` words stages them positionally with no claim
/// story at all.
#[test]
fn an_all_scalar_aggregate_parameter_lowers() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "struct pt { x: int, y: int }\n",
        "extern \"math\" fn ds_add (p: pt, right: int) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "const p = pt { x: 1, y: 2 }\n",
        "ds_add(p, 3)\n",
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
                    params: vec![BoundParam::WideAggregate, BoundParam::Words],
                }),
        "the all-scalar aggregate's two words stage positionally into the call"
    );
}

/// An aggregate past the two-eightbyte envelope stays outside the slice:
/// a third GP word rides the C memory-class tier, refused at
/// the same seam.
#[test]
fn an_aggregate_past_the_envelope_parameter_refuses() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "struct triple { a: int, b: int, c: int }\n",
        "extern \"math\" fn ds_add (t: triple) -> int\n",
        "\n",
        "fn main() -> int {\n",
        "const t = triple { a: 1, b: 2, c: 3 }\n",
        "ds_add(t)\n",
        "}\n",
    );
    refusal(
        source,
        &[("math", MATH_SYMBOLS)],
        "past the two-eightbyte envelope",
    );
}

/// A wider aggregate's return rides the wide encoding: the two GP field
/// words answer in the envelope's register pair, the pool constant
/// spelling the return `Wide` and the field claims landing on the
/// receiving span (the handle field's claim its own word's).
#[test]
fn a_wider_gp_aggregate_return_lowers_to_the_wide_word() {
    let source = format!(
        "{HANDLE_PRELUDE}struct wide {{ h: handle, extra: int }}\nextern \"math\" fn ds_add () -> \
         wide\n\nfn main () {{\nconst w = ds_add()\n}}\n"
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
                    ret: BoundRet::Wide,
                    params: Vec::new(),
                }),
        "the wide aggregate's two field words ride the pool constant's wide spelling"
    );
}

/// The all-scalar case answers at the same seam: a nominal struct of two
/// plain `int` fields returns over the wide encoding with no claim story
/// at all.
#[test]
fn an_all_scalar_aggregate_return_lowers_to_the_wide_word() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "struct pt { x: int, y: int }\n",
        "extern \"math\" fn ds_add () -> pt\n",
        "\n",
        "fn main () {\n",
        "const p = ds_add()\n",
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
                    ret: BoundRet::Wide,
                    params: Vec::new(),
                }),
        "the all-scalar aggregate's return rides the wide spelling"
    );
}

/// A return past the two-eightbyte envelope refuses: a third GP word
/// rides the C hidden-return-pointer tier, refused at the
/// same seam.
#[test]
fn an_aggregate_past_the_envelope_return_refuses() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "struct triple { a: int, b: int, c: int }\n",
        "extern \"math\" fn ds_add () -> triple\n",
        "\n",
        "fn main () -> triple {\n",
        "ds_add()\n",
        "}\n",
    );
    refusal(
        source,
        &[("math", MATH_SYMBOLS)],
        "hidden-return-pointer tier's own",
    );
}

/// A union parameter refuses permanently: the C ABI spells no
/// cross-language tag convention, so the bodied-wrapper idiom (a bodied
/// fn wrapping the plain extern, owning the tag and the guarded claim)
/// is the supported composition — the refusal names the rule, never a
/// round that might land it.
#[test]
fn a_union_parameter_refuses_permanently() {
    let source = format!(
        "{HANDLE_PRELUDE}tag io_err\nextern \"math\" fn ds_clamp () -> handle\nextern \"math\" fn \
         ds_add (h: handle | io_err, right: int) -> int\n\nfn main () -> int {{\nconst h = \
         ds_clamp()\nds_add(h, 1)\n}}\n"
    );
    refusal(
        &source,
        &[("math", MATH_SYMBOLS)],
        "a union parameter refuses permanently",
    );
}

/// A union return (the `?` containment included) refuses permanently at
/// the same seam, naming the rule and the demand-gated reopen path.
#[test]
fn a_union_return_refuses_permanently() {
    let source = format!(
        "{HANDLE_PRELUDE}extern \"math\" fn ds_add (left: int) -> handle?\n\nfn main () {{\nconst \
         u = ds_add(1)\n}}\n"
    );
    refusal(
        &source,
        &[("math", MATH_SYMBOLS)],
        "a union return refuses permanently",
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
        "a C symbol has no generic body, permanently",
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
            params: Vec::new(),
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

/// A bound extern referenced as a callable value lands: the plan-time
/// stub mint — one synthetic entry per extern whose whole body is the
/// one bound CALL — answers the value sites with a plain function word,
/// so the fn-typed parameter accepts the bound extern and a call
/// through the word runs the bound seam's own gates. Two sites over one
/// extern share the one record, both words naming it.
#[test]
fn a_bound_extern_as_a_callable_value_lands_as_the_shared_one_call_stub() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "\n",
        "fn apply (f: fn (int, int) -> int, a: int, b: int) -> int { f(a, b) }\n",
        "\n",
        "fn twice () -> int {\n",
        "  const g = ds_add\n",
        "  apply(g, 1, 2)\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "apply(ds_add, 20, 22) + twice()\n",
        "}\n",
    );
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    let module = lowered.module();
    // the stub: one synthetic entry over the extern, its whole body the
    // one bound CALL (the pool constant spelling the seam)
    let stubs: Vec<_> = module
        .functions()
        .iter()
        .filter(|function| function.name() == "ds_add$stub")
        .collect();
    assert_eq!(stubs.len(), 1, "two value sites share the one stub record");
    let stub = stubs[0];
    assert!(
        stub.constants().iter().any(|constant| *constant
            == Constant::Bound {
                module: "math".to_owned(),
                index: 0,
                ret: BoundRet::Int,
                params: Vec::new(),
            }),
        "the stub's whole body is the one bound CALL"
    );
    // the value words: plain function words over the enclosing module,
    // both naming the shared record
    let (at, _) = module
        .functions()
        .iter()
        .enumerate()
        .find(|(_, function)| function.name() == "ds_add$stub")
        .expect("the stub sits in the table");
    let index = u32::try_from(at).expect("the stub index fits u32");
    let words = module
        .functions()
        .iter()
        .flat_map(|function| function.constants().iter())
        .filter(|constant| {
            matches!(
                constant,
                Constant::FuncRef { func, .. } if *func == index
            )
        })
        .count();
    assert_eq!(words, 2, "both value stages name the shared stub");
}

/// The handle family's exported symbols, enumeration order.
const HANDLE_SYMBOLS: &[&str] = &[
    "ds_open_handle",
    "ds_use_handle",
    "ds_consume_handle",
    "ds_close_handle",
    "ds_closed",
];

/// The claim fixture's head: the opaque handle and the extern family
/// the claim pins read through.
const CLAIM_HEAD: &str = concat!(
    "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n",
    "trait Copyable { }\n\n",
    "struct fixture_handle: ~Copyable {\n",
    "  key: int\n",
    "  deinit { ds_close_handle(self.key) }\n",
    "}\n",
    "\n",
    "extern \"math\" fn ds_open_handle () -> fixture_handle\n",
    "extern \"math\" fn ds_use_handle (h: fixture_handle) -> int\n",
    "extern \"math\" fn ds_consume_handle (move h: fixture_handle) -> int\n",
    "extern \"math\" fn ds_close_handle (key: int)\n",
    "extern \"math\" fn ds_closed () -> int\n",
    "\n",
);

/// A claim-carrying parameter crosses the callable-value seam: the
/// bound stub reads its extern's declared modes (the skeleton lambda
/// names none), so a `move` handle's spend rides the staging into the
/// stub frame and a borrowed handle keeps the passing binding's claim —
/// both lower where the erased fn type once refused them.
#[test]
fn a_claim_carrying_parameter_crosses_the_callable_value_stub() {
    let consuming = format!(
        "{CLAIM_HEAD}fn main () -> int {{\n  const h = ds_open_handle()\n  const g = \
         ds_consume_handle\n  g(h)\n}}\n"
    );
    let borrowed = format!(
        "{CLAIM_HEAD}fn main () -> int {{\n  const h = ds_open_handle()\n  const g = \
         ds_use_handle\n  g(h)\n}}\n"
    );
    for (source, extern_name, mode) in [
        (&consuming, "ds_consume_handle", "move"),
        (&borrowed, "ds_use_handle", "borrow"),
    ] {
        let lowered = lower_probe(source, &[("math", HANDLE_SYMBOLS)]).unwrap_or_else(|error| {
            panic!("the {mode} parameter lowers through the stub: {error}")
        });
        let stub = format!("{extern_name}$stub");
        assert!(
            lowered
                .module()
                .functions()
                .iter()
                .any(|function| function.name() == stub),
            "the value use mints the extern's stub"
        );
    }
}

/// A claim-carrying argument behind a fn-typed parameter stays refused:
/// the parameter's fn type erases the mode, so the affine pass borrows
/// the argument and no staging fact can promise the callee's
/// disposition. The stub serves the value word's own frame, where the
/// extern's declared modes are readable.
#[test]
fn an_erased_fn_parameter_keeps_the_claim_refusal() {
    let source = format!(
        "{CLAIM_HEAD}fn apply (f: fn (fixture_handle) -> int, h: fixture_handle) -> int {{ f(h) \
         }}\n\nfn main () -> int {{\n  const h = ds_open_handle()\n  apply(ds_consume_handle, \
         h)\n}}\n"
    );
    let error = lower_probe(&source, &[("math", HANDLE_SYMBOLS)])
        .map(|_| panic!("the erased fn parameter refuses"))
        .unwrap_err();
    let LowerError::Unsupported { what, reason, .. } = &error else {
        panic!("the refusal rides the callable-value gate: {error}");
    };
    assert_eq!(*what, "a deinit-carrying argument at a callable value");
    assert!(
        reason.contains("the callable's fn type erases the parameter mode"),
        "the refusal names the erasure (got: {reason})"
    );
}

/// The real lowered stub's body for the scalar pair: the entry word's
/// five frame slots, the two parameter Movs, the one bound CALL over
/// pool constant zero, the copy-out Mov, and the Ret — the shape the
/// pooled-contract fixtures hand-assemble, pinned here against the
/// lowerer's own output.
#[test]
fn the_stub_body_is_the_param_movs_one_bound_call_and_the_copy_out() {
    let source = concat!(
        "tag int\ntag bool\ntag float\ntag byte\ntag string\ntag bytes\n\n",
        "extern \"math\" fn ds_add (left: int, right: int) -> int\n",
        "\n",
        "fn apply (f: fn (int, int) -> int, a: int, b: int) -> int { f(a, b) }\n",
        "\n",
        "fn main () -> int {\n",
        "  const g = ds_add\n",
        "  g(20, 22)\n",
        "}\n",
    );
    let lowered = lower_probe(source, &[("math", MATH_SYMBOLS)]).expect("the probe lowers");
    let stub = lowered
        .module()
        .functions()
        .iter()
        .find(|function| function.name() == "ds_add$stub")
        .expect("the value use mints the stub");
    let insts: Vec<Inst> = stub
        .code()
        .iter()
        .enumerate()
        .map(|(pc, word)| {
            Inst::decode(u32::try_from(pc).expect("pc fits u32"), *word)
                .expect("ds-mod validated every word")
        })
        .collect();
    assert_eq!(
        insts,
        vec![
            Inst::Uop(Uop::Funcf { frame_slots: 5 }),
            Inst::Uop(Uop::Mov { dst: 3, src: 0 }),
            Inst::Uop(Uop::Mov { dst: 4, src: 1 }),
            Inst::Uop(Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }),
            Inst::Uop(Uop::Mov { dst: 2, src: 3 }),
            Inst::Uop(Uop::Ret { src: 2 }),
        ],
        "the stub's whole body is the staged params, the one bound CALL, the copy-out",
    );
}
