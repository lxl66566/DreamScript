//! Wall-clock benches over the lowering pipeline: one records-over-lists
//! fixture (the list[record] span channel, this bench's own mirror of
//! `conformance/records_lists.ds` — the conformance file rides the stdlib's
//! linked member bodies, which no package-free bench fixture can compose,
//! so the mirror spells the same channel over the free-function list
//! surface the lowerer plans) through parse, check, and lower separately
//! plus the whole pipeline, so a per-stage regression is attributable.
//!
//! The ambient stub is this bench's own: benches link ds-lower as an
//! external crate and cannot reach the gate's copies, and the stub only
//! has to make the fixture check clean, which the e2e tests pin
//! independently. `lower` takes the checked bundle by reference, so the
//! lower-only entry measures lowering over a warm bundle exactly as the
//! compiler's memoized query path would call it; its parse and check run
//! once inside the untimed setup thunk, and the parse and pipeline
//! entries time their whole body because the body is the measurement.

use std::hint::black_box;

use ds_check::{Analyzed, analyze};
use ds_diag::Files;
use ds_lower::lower;
use ds_mod::Hash128;
use ds_parse::{Ast, parse};

/// The fixture's ambient surface: the primitives and the free-function
/// list reads, pushes, and count the corpus builds against.
const AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub tag none\n",
    "pub struct list[t]\n",
    "pub extern fn println (msg: string) -> ()\n",
    "pub extern fn list_len[t] (xs: list[t]) -> int\n",
    "pub extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
    "pub extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
);

/// The corpus half: whole record spans pushed onto a list, read back
/// through the checked `list_get` with `.ok`/`.err` extraction (a missing
/// index answered on the none side), the field projections summed over
/// the explicit-index walk.
const FIXTURE: &str = concat!(
    "struct part { label: string, qty: int, cents: int }\n",
    "\n",
    "fn cost(p: part) -> int {\n",
    "  p.qty * p.cents\n",
    "}\n",
    "\n",
    "fn part_at(xs: list[part], i: int) -> part {\n",
    "  const cell = list_get(xs, i)\n",
    "  cell.ok((p: part) => p).err((_: none) => part { label: \"none\", qty: 0, cents: 0 })\n",
    "}\n",
    "\n",
    "fn main() -> () {\n",
    "  var xs = list[part]()\n",
    "  list_push(xs, part { label: \"nut\", qty: 4, cents: 9 })\n",
    "  list_push(xs, part { label: \"bolt\", qty: 2, cents: 25 })\n",
    "  list_push(xs, part { label: \"washer\", qty: 8, cents: 3 })\n",
    "  const miss = list_get(xs, 7)\n",
    "  const missing = miss.ok((p: part) => p.label).err((_: none) => \"absent\")\n",
    "  var total = 0\n",
    "  var i = 0\n",
    "  while i < list_len(xs) {\n",
    "    const p = part_at(xs, i)\n",
    "    total += cost(p)\n",
    "    i += 1\n",
    "  }\n",
    "  println(\"count ${list_len(xs)} miss ${missing} total ${total}\")\n",
    "  const first = part_at(xs, 0)\n",
    "  println(\"first ${first.label} ${cost(first)}\")\n",
    "}\n",
);

/// One parsed package: the ambient member first, then the fixture.
fn parsed() -> (Files, Vec<Ast>) {
    let mut files = Files::new();
    let ambient = files.add_source("ambient.ds", AMBIENT);
    let corpus = files.add_source("records_lists.ds", FIXTURE);
    let asts = vec![
        parse(&files, ambient).expect("the ambient parses"),
        parse(&files, corpus).expect("the fixture parses"),
    ];
    (files, asts)
}

fn checked(files: &Files, asts: &[Ast]) -> Analyzed {
    let analyzed = analyze(files, asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the fixture checks clean: {:?}",
        analyzed.checked.diags
    );
    analyzed
}

fn lowered(asts: &[Ast], analyzed: &Analyzed) -> usize {
    let module = lower(
        "records_lists",
        Hash128::compute(FIXTURE.as_bytes()),
        asts,
        analyzed,
    )
    .expect("the fixture lowers");
    black_box(module.functions().len())
}

/// The warm bundle of the lower-only entry: parsed and checked once in
/// untimed setup, so the timed body is the lower call alone.
fn warm_bundle() -> (Vec<Ast>, Analyzed) {
    let (files, asts) = parsed();
    let analyzed = checked(&files, &asts);
    (asts, analyzed)
}

fn main() {
    let registry = tourbillon::RegistryBuilder::new()
        .bench(
            tourbillon::bench_fn("lower/parse", || {
                let (_files, asts) = parsed();
                black_box(asts.iter().map(|ast| ast.blocks.len()).sum::<usize>());
            })
            .group(["lower"]),
        )
        .bench(
            tourbillon::bench_with_setup("lower/check", parsed, |(files, asts)| {
                let analyzed = checked(files, asts);
                black_box(analyzed.checked.expr_types.len());
            })
            .group(["lower"]),
        )
        .bench(
            tourbillon::bench_with_setup("lower/lower", warm_bundle, |(asts, analyzed)| {
                lowered(asts, analyzed);
            })
            .group(["lower"]),
        )
        .bench(
            tourbillon::bench_fn("lower/pipeline", || {
                let (files, asts) = parsed();
                let analyzed = checked(&files, &asts);
                lowered(&asts, &analyzed);
            })
            .group(["lower"]),
        );
    tourbillon::main_with(registry);
}
