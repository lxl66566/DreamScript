//! A deterministic generated-input sweep beside the fixed corpus: seeded
//! assemblies of declarations, comments, blank lines, and `##` separators run
//! through the same acceptance gates (`common::check`). A generated source the
//! grammar refuses is skipped — the sweep generates layouts, never new syntax
//! — while a source that parses must hold every gate. The seed is a constant,
//! so a failure reproduces.

mod common;

use common::check_if_parses;

/// xorshift64: tiny, deterministic, and independent of the host's `HashMap`
/// iteration order.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A value in `0..n`.
    fn below(&mut self, n: usize) -> usize {
        let n = u64::try_from(n).expect("a snippet count fits in 64 bits");
        usize::try_from(self.next() % n).expect("the remainder is below n")
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

/// Complete top-level declarations, one-line and multi-line, with the layouts
/// the formatter chooses between (inline vs open container, chain breaks,
/// bodies with a single statement).
const DECLS: &[&str] = &[
    "tag a",
    "tag b",
    "const one = 1",
    "var n: int = 0",
    "const pair = (a,\n  b)",
    "type t = a | b & c",
    // A zero-argument case-type reference keeps its own parenthesis pair.
    "type e = badnumber() | missing",
    "type st[t] = list[t]",
    "struct point { x: int, y: int }",
    "struct spot {\n  x: int,\n  y: int\n}",
    "struct file: ~Copyable {\n  fd: rawfd,\n  deinit { close(self.fd) }\n}",
    "enum color { red, green(int), blue { shade: int } }",
    "enum shape {\n  point {\n    r: int\n  },\n  none\n}",
    // A bare or tuple case's doc run has no parse-layer slot: the sweep
    // covers the formatter's recovered placement through every gate.
    "enum kind {\n/// A string.\nstring\n/// A pair.\npair(int, string)\n/// A table.\ntable\n}",
    // A one-line payload case's doc run is claimed by its field slots
    // while its print has no site for them: the sweep covers the case's
    // recovered placement through every gate.
    "enum shape {\n/// Center and radius.\npoint { x: int, y: int }\nnone\n}",
    // A multi-line payload case's doc run is held by no field slot (the
    // payload opens on the case's line): the sweep covers the case's
    // recovered placement beside the field's own slot through every gate.
    "enum shape {\n/// Center and radius.\npoint {\n/// x\nx: int,\ny: int\n}\nnone\n}",
    "trait animal {\n  fn speak(self) -> string\n  type food\n}",
    // A tag payload field and a fn parameter carry no doc slot and the
    // folded print has no per-field/parameter site: a doc-carrying payload
    // or signature opens and the sweep covers the recovered placement
    // through every gate.
    "tag t {\n/// the a field\na: int,\n/// the b field\nb: int\n}",
    "fn f(\n/// the a param\na: int,\n/// the b param\nb: int\n) -> int { a }",
    // A block-local `fn`'s and a lambda's parameter doc runs recover from
    // the enclosing statement's deep trivia.
    "fn f() {\n  fn g(\n    /// the x param\n    x: int\n  ) -> int { x }\n  const h = (\n    /// \
     the a param\n    a: int\n  ) => a\n  g(1)\n}",
    // A struct literal folds inline, so a lambda's opened parameter list among
    // its fields indents from the literal's own line.
    "fn f() {\n  const p = point { f: (\n    /// the f field\n    x: int\n  ) => x }\n  const n = \
     outer { inner: point { f: (\n    /// the n field\n    x: int\n  ) => x } }\n}",
    "trait animal {\n  fn speak(\n    /// the name\n    name: string\n  ) -> string\n}",
    "impl json_val for int {\n  fn to_json(self) -> string { \"\" }\n}",
    "impl[t: json_val] json_val for list<t> {\n  fn to_json(self) -> string { \"\" }\n}",
    "extern fn open(path: *const c.char) -> int",
    "import @std/csv (reader)",
    "import acme/pipeline/io as pio",
    "pub(pkg) fn g(x: int) -> int { x }",
    "fn parse(s: string) -> int { 0 }",
    "fn f() { g(x: 1, y: h(c))\n}",
    "fn f() {\n  if a { 1 } else if b { 2 } else { 3 }\n}",
    "fn f() {\n  match x {\n    a | b if g(x) => 1\n    _ => 2\n  }\n}",
    "fn f() {\n  for u in us {\n    g(u)\n  }\n  while n < 3 { n += 1 }\n}",
    "fn f() { s.trim().parse_int().unwrap()\n}",
    // The trailing block's no-parens sugar keeps the parenthesis pair where
    // the bare form would read as a struct literal or a selection would lose
    // its paren call.
    "fn f() {\n  g() { }\n  g() { body }\n  g() { x.y }\n  g() { body }.len()\n  x.show() as fast \
     { 42 }\n}",
    "fn f() {\n  const lens = ws.map(w => w.len())\n    .collect()\n    .len()\n  lens\n}",
    "fn f() {\n  with_file(p, f) { body(f) }\n  defer { cleanup()\n  }\n}",
    "fn f() {\n  const g = (a: int = 0) => a\n  g\n}",
    "fn main() -> () | io_error { 0 }",
    "const s = \"a ${1 + 2} $name b\"",
    "const r = r#\"has \"quotes\" inside\"#",
    "const n = 1_000_000i64",
    "#[derive(hash, show)]\nstruct point { x: int, y: int }",
    // Deep trivia (no attachment slot) in every placement the tail run
    // classifies, plus a comment inside an interpolation hole.
    "const xs = [1, // one\n  2]",
    "const x = g(1, // a\n  // b\n  2)",
    "const x = g(1, // a\n  /* b */ 2)",
    "const x = g(1, /* a */ /* b */ 2)",
    "fn f() { g(1, /* c */ 2) }",
    "const s = \"x ${1 /* hole */ } y\"",
];

/// Comments in every form the grammar carries: line, block, doc, and the
/// `////` separator-comment spelling.
const COMMENTS: &[&str] = &[
    "// one",
    "// two",
    "/* block */",
    "/// doc for the next item",
    "//// section",
    "// trailing",
];

/// One generated file: 1..=6 declarations joined by random blank-line runs,
/// comment lines, and `##` separators.
fn generated(rng: &mut Rng) -> String {
    let mut out = String::new();
    let count = 1 + rng.below(6);
    for i in 0..count {
        if i > 0 {
            if rng.chance(20) {
                out.push_str("\n## part\n");
            }
            let blanks = rng.below(3);
            for _ in 0..blanks {
                out.push('\n');
            }
            if rng.chance(30) {
                out.push_str(COMMENTS[rng.below(COMMENTS.len())]);
                out.push('\n');
                if rng.chance(50) {
                    out.push('\n');
                }
            }
        }
        out.push_str(DECLS[rng.below(DECLS.len())]);
        // A same-line trailing comment rides the declaration's last line.
        if rng.chance(25) {
            out.push_str(" // tail");
        }
        out.push('\n');
    }
    if rng.chance(20) {
        out.push('\n');
        out.push_str(COMMENTS[rng.below(COMMENTS.len())]);
        out.push('\n');
    }
    out
}

#[test]
fn generated_layouts_round_trip() {
    let mut rng = Rng(0x5eed_1234_9abc_def1);
    let mut parsed = 0usize;
    let mut skipped = 0usize;
    for i in 0..400 {
        let src = generated(&mut rng);
        if check_if_parses(&format!("generated[{i}]"), &src) {
            parsed += 1;
        } else {
            skipped += 1;
        }
    }
    // The skip path exists for inputs outside the grammar, not as a way for
    // the generator to degenerate into no-ops.
    assert!(
        parsed >= 380,
        "generated sweep degenerated: {parsed} parsed, {skipped} skipped"
    );
}
