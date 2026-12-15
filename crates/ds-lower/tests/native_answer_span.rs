//! The native call answer spans: a row whose answer width only the call site
//! sizes (the tag-less total, the borrowed total, the keyed fallible span,
//! the checked read) carries that span beside its pool entry, so a record
//! consumer reads the width the row table can only floor. A row whose table
//! states the width has no span to carry.

use ds_abi::SlotType;
use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Constant, Hash128};
use ds_parse::parse;

/// The ambient the probes share: the arena's reference pair, the list, and the
/// timer race over the rows whose answer widths are call-site facts.
const ATOMS: &str = concat!(
    "tag int\n",
    "tag bool\n",
    "tag timed_out\n",
    "struct arena[t]\n",
    "struct ref[t]\n",
    "struct list[t]\n",
    "extern fn arena_new[t] () -> arena[t]\n",
    "extern fn arena_insert[t] (a: mut arena[t], x: t) -> int\n",
    "extern fn arena_ref[t] (a: arena[t], h: int) -> ref[t]\n",
    "extern fn ref_deref[t] (r: ref[t]) -> t\n",
    "extern fn list_new[t] () -> list[t]\n",
    "extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
    "extern fn list_partition[t] (xs: list[t], f: fn(t) -> bool) -> (list[t], list[t])\n",
    "extern fn timeout[t] (nanos: int, thunk: fn() -> t) -> t | timed_out\n",
);

/// One probe's source over the shared declarations.
fn source(body: &str) -> String {
    format!("{ATOMS}{body}")
}

/// Lowers one probe and answers every pool entry a NativeCall tag carries:
/// the row's table index beside the answer span.
fn carried_spans(body: &str) -> Vec<(u32, Vec<SlotType>)> {
    let src = source(body);
    let mut files = Files::new();
    let id = files.add_source("answer_span_probe.ds", &src);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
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
    let lowered = lower(
        "answer_span_probe",
        Hash128::compute(src.as_bytes()),
        &asts,
        &analyzed,
    )
    .unwrap_or_else(|err| panic!("the probe lowers: {err}"));
    lowered
        .module()
        .functions()
        .iter()
        .flat_map(|func| func.constants().iter())
        .filter_map(|constant| match constant {
            Constant::NativeCall { func, answer, .. } => Some((*func, answer.clone())),
            _ => None,
        })
        .collect()
}

/// The tag-less total: `arena_ref` answers the reference's own two-word span.
#[test]
fn the_tagless_total_carries_its_solved_answer_span() {
    let spans = carried_spans(
        "fn main () -> int {\n  var a = arena[int]()\n  const h = arena_insert(a, 41)\n  const r \
         = arena_ref(a, h)\n  0\n}\n",
    );
    assert!(
        spans.contains(&(ds_abi::native::BUILTIN_ARENA_REF, vec![
            SlotType::I64,
            SlotType::I64
        ])),
        "the reference's answer span rides its pool entry: {spans:?}"
    );
}

/// The borrowed total: `ref_deref` carries the element's own span.
#[test]
fn the_borrowed_total_carries_its_solved_answer_span() {
    let spans = carried_spans(
        "fn main () -> int {\n  var a = arena[int]()\n  const h = arena_insert(a, 41)\n  const r \
         = arena_ref(a, h)\n  ref_deref(r)\n  0\n}\n",
    );
    assert!(
        spans.contains(&(ds_abi::native::BUILTIN_REF_DEREF, vec![SlotType::I64])),
        "the borrowed answer's span rides its pool entry: {spans:?}"
    );
}

/// The keyed fallible span: `timeout` answers the discriminant plus the
/// success member's words.
#[test]
fn the_keyed_fallible_span_carries_its_solved_answer_span() {
    let spans = carried_spans(
        "fn main () -> int {\n  const r = timeout(5, () => 7)\n  match r { timed_out => 0, v => v \
         }\n}\n",
    );
    assert!(
        spans.contains(&(ds_abi::native::BUILTIN_TIMEOUT, vec![
            SlotType::Tag,
            SlotType::I64
        ])),
        "the keyed answer's span rides its pool entry: {spans:?}"
    );
}

/// A generic row's tag-less total: the partition answers its two list refs.
#[test]
fn the_generic_tagless_total_carries_its_solved_answer_span() {
    let spans = carried_spans(
        "fn main () -> int {\n  var xs = list[int]()\n  const p = list_partition(xs, (x: int) => \
         x > 0)\n  0\n}\n",
    );
    assert!(
        spans.contains(&(ds_abi::native::BUILTIN_PARTITION, vec![
            SlotType::Ref,
            SlotType::Ref
        ])),
        "the partition's answer span rides its pool entry: {spans:?}"
    );
}

/// The checked read: `list_get` over an int list answers the ok/none
/// span, the ok payload the element's own word — the site solves the
/// whole width, so the span rides the pool entry.
#[test]
fn the_checked_read_carries_its_solved_answer_span() {
    let spans = carried_spans(
        "fn main () -> int {\n  var xs = list[int]()\n  const v = list_get(xs, 0)\n  0\n}\n",
    );
    assert!(
        spans.contains(&(ds_abi::native::BUILTIN_LIST_GET, vec![
            SlotType::Tag,
            SlotType::I64
        ])),
        "the checked read's solved span rides its pool entry: {spans:?}"
    );
}

/// The nursery boundary seam: the join pools the boundary row's site
/// span (the discriminant plus the answers list's `Ref`) — the producer
/// solved the width at the seam, so a record consumer reads it instead
/// of refusing.
#[test]
fn the_nursery_boundary_seam_carries_its_solved_answer_span() {
    let spans = carried_spans(
        "fn main () -> int {\n  const got = nursery {\n    spawn { 7 }\n  }\n  0\n}\n",
    );
    assert!(
        spans.contains(&(ds_abi::native::BUILTIN_NURSERY_BOUNDARY, vec![
            SlotType::Tag,
            SlotType::Ref
        ])),
        "the boundary's site span rides its pool entry: {spans:?}"
    );
}

/// The for-in fetch: the per-iteration `list_get` stages the element's
/// own ok/none span beside the pool entry — the site fact, not the
/// row's floor.
#[test]
fn the_for_in_fetch_carries_its_solved_answer_span() {
    let spans = carried_spans(
        "fn main () -> int {\n  var xs = list[int]()\n  var sum = 0\n  for x in xs {\n    sum          += x\n  }\n  0\n}\n",
    );
    assert!(
        spans.contains(&(ds_abi::native::BUILTIN_LIST_GET, vec![
            SlotType::Tag,
            SlotType::I64
        ])),
        "the fetch's span rides its pool entry: {spans:?}"
    );
}

/// A row whose table states the answer width carries no span: `list_new`
/// answers one `Ref` word by its own row.
#[test]
fn a_table_sized_answer_carries_no_span() {
    let spans = carried_spans("fn main () -> int {\n  var xs = list[int]()\n  0\n}\n");
    assert!(
        spans
            .iter()
            .all(|(func, _)| *func != ds_abi::native::BUILTIN_LIST_NEW),
        "a table-sized row carries no answer span: {spans:?}"
    );
}
