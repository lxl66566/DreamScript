// The parser's positive fixture corpus, spelled once. `parse_suite.rs`
// includes this file and expands every entry into a named parse test; the
// formatter's mirror (`crates/ds-fmt/tests/common/mod.rs`) includes the
// same file and expands the same entries into its fixture corpus, so a
// parser positive cannot land without passing the formatter gates.

positive_fixtures! {
    // ===== braces, newline termination, trailing commas =====

    empty_file => "",
    whitespace_only => "  \n\n\t\n",
    crlf_line_endings => "const a = 1\r\nconst b = 2\r\n",
    trailing_commas => "fn f(a: int,\n  b: int,\n) -> int { g(a, b,) }\n",
    if_is_an_expression => "fn f() { const x = if c { 1 } else { 2 }\n x\n}\n",
    else_if_chain => "fn f() {\nif a { 1 } else if b { 2 } else { 3 }\n}\n",
    block_closes_statement => "fn f(x: int) -> int { x }\n",
    empty_blocks => "fn f() { }\nfn h() -> int { 0 }\n",
    one_block_no_separators => "tag a\ntag b\n",
    separator_blocks => "tag a\n##\ntag b\n##\ntag c\n",
    separator_with_text => "tag a\n## section: types\ntag b\n",
    trailing_separator => "tag a\n##\n",
    consecutive_separators => "##\n##\ntag a\n",
    leading_separator_then_item => "##\nconst b = 2\n",
    separator_wrapped_file => "##\ntag a\n##\ntag b\n##\n",

    // ===== bindings, const-arrow functions, annotations, returns =====

    const_binding => "const one = 1\n",
    var_binding_typed => "var n: int = 0\n",
    const_arrow_fn => "fn parse_age(s: string) -> int | parse_error { s.len() }\n",
    arrow_fn_blockless_body => "fn f() { const g = (a: int, b: int) => a + b\n g\n}\n",
    bare_lambda_param => "fn f() { const lens = ws.map(w => w.len()).collect()\n lens\n}\n",
    recursion_in_own_body => "fn loop(n: int) -> int { loop(n)\n}\n",
    early_return_with_value => "fn f() { return badport { got: -1 }\n}\n",
    bare_return => "fn f() { return\n}\n",
    break_continue => "fn f() {\nwhile c { break }\nwhile c { continue }\n}\n",
    typed_tuple_destructure => "fn f() { const (a, b) = xs.partition((r) => r is pe)\n a\n}\n",
    assignment_and_compound => "fn f() {\nvar t = 0\nt += 1\nt -= 2\nt *= 3\nt /= 4\nt %= 5\nt <<= 1\nt >>= 1\nt\n}\n",
    while_loop => "fn f() {\nvar n = 0\nwhile n < 3 { n += 1 }\nn\n}\n",
    for_plain => "fn f() {\nfor u in us { g(u) }\nfor i in 0..n { g(i) }\nfor i in 0..=n { g(i) }\n}\n",
    for_parenthesized => "fn f() {\nfor (u in us) println(\"u ${u.n}\")\n}\n",
    trailing_lambda_call => "fn f() { with_file(p, f) { body(f) }\n}\n",
    trailing_lambda_no_parens => "fn f() { g() { 42 }\n}\n",
    fn_type_annotation => "fn with_file(p: string, body: fn(file) -> int) -> int { body }\n",

    // ===== UFCS and paths =====

    trait_qualified_call => "fn f() { ord::compare(a, b)\n}\n",
    ufcs_dot_call => "fn f() { xs.push(1)\n}\n",
    method_chain => "fn f() { s.trim().parse_int().unwrap()\n}\n",
    field_access => "fn f() { p.x + p.y\n}\n",
    index => "fn f() { xs[0]\n}\n",
    postfix_try => "fn f() { read(path)?\n g(read(path)?)?\n}\n",

    // ===== pattern matching =====

    match_guard_or => "fn f() {\nmatch x { a | b if g(x) => 1, _ => 2, }\n}\n",
    match_tuple_wild => "fn f() {\nmatch (a, b.first()) { (_, e) => 1, (0, _) => 2, (t, _) => t, }\n}\n",
    match_binding_with_type => "fn f() {\nmatch e { b: badport => g(b.got), _ => 0, }\n}\n",
    match_case_patterns => "fn f() {\nmatch x { badnumber(s) => s, missing() => \"\", unit_case => 0, }\n}\n",
    match_struct_pattern => "fn f() {\nmatch p { point { x, y: yy } => x + yy, }\n}\n",
    match_literal_patterns => "fn f() {\nmatch x { 1 => 1, -2 => 2, 1.5 => 3, 'c' => 4, b'x' => 5, true => 6, \"s\" => 7, _ => 0, }\n}\n",
    match_blocks_as_arms => "fn f() {\nmatch x { a => { g(a) }, _ => { 0 }, }\n}\n",

    // ===== guard-tail collision =====

    guard_parenthesized_expression_parses => "fn f(x: int, m: int) -> int {\nmatch x { _ if (x > m) => 1, _ => 2 }\n}\n",
    guard_call_tail_parses => "fn f(x: int) -> int {\nmatch x { _ if x > f(m) => 1, _ => 2 }\n}\n",
    guard_operator_tail_parses => "fn f(x: int, m: int) -> int {\nmatch x { _ if x > m + 1 => 1, _ => 2 }\n}\n",
    guard_is_tail_parses => "fn f() {\nmatch x { b if b is bad_port => 1, _ => 2 }\n}\n",
    bare_lambda_in_non_guard_position_parses => "fn f(h: fn(int) -> int) -> int { h(m => m + 1) }\n",

    // ===== named arguments and literal-only defaults =====

    named_arg_values_are_expressions => "fn f() { g(x: a + b, y: h(c))\n}\n",
    named_args_trailing_comma => "fn f() { g(x: 1,)\n}\n",
    fn_default_arguments => "fn f(a: int = 0, b: string = \"s\", c: float = -1.5) -> int { a }\n",
    lambda_default_arguments => "fn f() { const g = (a: int = 0) => a\n g\n}\n",
    trait_member_default => "trait t {\nfn g(a: int = 0) -> int\n}\n",

    // ===== frozen operator set =====

    arithmetic_ops => "fn f() { a + b +% c - d -% e * f *% g / h % i\n}\n",
    shift_ops => "fn f() { a << 2 >> 3\n}\n",
    comparison_ops => "fn f() { a == b\n a != c\n a < d\n a <= e\n a > f\n a >= g\n}\n",
    logical_ops => "fn f() { a && b || !c\n}\n",
    bitwise_ops => "fn f() { a & b | c ^ d\n}\n",
    wrapping_negate => "fn f() { -%a + -b + -% -%c\n}\n",
    is_narrowing => "fn f() { pv is int && pv is not_a_keyword\n}\n",
    in_operator => "fn f() { x in 0..10\n y in xs\n}\n",
    ranges => "fn f() { g(0..n)\n g(0..=n)\n}\n",

    // ===== strings, chars, numbers =====

    interpolation_holes => "const s = \"a ${1 + 2} $name b\"\n",
    interpolation_nested_strings => "const s = \"a ${ \"inner ${deep}\" } b\"\n",
    interpolation_in_call => "fn f() { println(\"user ${u.name} total $t\")\n}\n",
    interpolation_hole_operator_continues => "const s = \"a ${x +\n 1} b\"\n",
    interpolation_hole_keyword_continues => "const s = \"a ${x in\n xs} b\"\n",
    interpolation_hole_dot_continues => "const s = \"a ${x\n  .f()} b\"\n",
    interpolation_hole_bracket_interior => "const s = \"a ${g(x,\n y)} b\"\n",
    interpolation_hole_pointer_mode_continues => "const s = \"a ${x is *const\n int} b\"\n",
    interpolation_hole_block_comment_crosses => "const s = \"a ${x /* a\n b */} b\"\n",
    escaped_dollar_and_escapes => "const s = \"\\$literal \\n \\t \\r \\0 \\\\ \\\" \\u{1F600}\"\n",
    raw_zero_hash => "const s = r\"no $interp \\n here\"\n",
    raw_one_hash => "const s = r#\"has \"quotes\" inside\"#\n",
    raw_escalation => "const s = r###\"deeper \"## hash\"###\n",
    char_literals => "const c = 'x'\nconst n = '\\n'\nconst u = '\\u{65}'\nconst q = '\\''\n",
    byte_literals => "const b = b'x'\nconst n = b'\\n'\nconst q = b'\\''\nconst s = b'\\\\'\nconst u = b'\\u{7f}'\nconst z = b'\\0'\n",
    int_suffixes => "const a = 1_000_000i64\nconst b = 42u8\nconst c = 0xFFi64\nconst d = 0b1010_1010u8\nconst e = 0o777i32\nconst f = 0i64\n",
    float_suffixes => "const a = 2.0f32\nconst b = 1e5\nconst c = 1.0e-5f64\nconst d = 2.5\n",
    range_not_float => "fn f() { g(1..5)\n}\n",

    // ===== optionals and type expressions =====

    optional_annotations => "fn f(a: int?, b: list<int>?, c: (a | b)?) -> t? { a }\n",
    type_set_algebra => "type t = a | b & c - d\n",
    negation => "struct f: ~Copyable { fd: int }\ntype t = circle & ~shadowed\n",
    fn_types => "type h = fn(a: int) -> int\n",
    // The fn-type slot is a type positionally: a spelled signature in the
    // slot list parses everywhere a fn type goes, not just the bare
    // idents the shared binder rule historically allowed.
    fn_type_router_slots => "fn route(h: fn(req, map[string, string]) -> resp) -> resp { h }\n",
    fn_type_spelled_slot_positions => "struct router { h: fn(req, map[string, string]) -> resp }\ntype handler = fn(req, map[string, string]) -> resp\nfn factory() -> fn(req, map[string, string]) -> resp { route }\nenum ev { made(fn(req, map[string, string]) -> resp), none }\nfn f() {\nconst fallback: fn(req, map[string, string]) -> resp = route\nconst fs = list[fn(req, map[string, string]) -> resp]()\nconst m = map[string, fn(req, map[string, string]) -> resp]()\n}\n",
    fn_type_spelled_slot_shapes => "type h1 = fn(fn(req) -> resp) -> resp\ntype h2 = fn(f: fn(req) -> resp, table[req, list[resp]]) -> resp\ntype h3 = fn(pkg::req, (req, resp), *const req, req | none, req?) -> resp\n",
    fn_type_slot_trailing_comma => "type h = fn(req, resp,) -> int\n",
    fn_type_ctor_args => "fn f() { const fns = list[fn(int) -> int]()\n const m = map[string, fn(int) -> int]()\n const n = list[list[fn() -> int]]()\n}\n",
    fn_type_annotation_positions => "struct handler { f: fn(int) -> int, pending: list[fn(int) -> int] }\nenum ev { made(fn(int) -> int), none }\nfn gen[t: fn(int) -> int](x: t) -> t { x }\nfn f(g: fn(int) -> int) -> fn(int) -> int {\nconst a: fn(int) -> int = g\nvar b: fn(int) -> int = g\nmatch g {\n  h: fn(int) -> int => ()\n}\nif g is fn(int) -> int { g }\n}\n",
    unit_type => "fn main() -> () | io_error { 0 }\n",
    case_type_refs => "type e = badnumber(string) | missingfield(string)\n",
    enum_decl => "enum color { red, green(int), blue { shade: int } }\n",
    tag_decl => "tag timeout\ntag missing\n",

    // ===== declarations: traits, impls, generics, comptime, extern, imports =====

    trait_with_default_body => "trait animal { fn speak(self) -> string { \"\" }\n type food\n}\n",
    trait_impl => "impl json_val for int { fn to_json(self) -> string { \"\" }\n}\n",
    named_trait_impl => "impl json_val for int as fast { fn to_json(self) -> string { \"\" }\n}\n",
    named_impl_multiline_body => "impl json_val for int as fast\n{ fn to_json(self) -> string { \"\" }\n}\n",
    call_instance_selection => "fn f(x: int) -> int { x.show() as fast\n}\n",
    call_selection_then_binary => "fn f(x: int) -> int { x.show() as fast + 1\n}\n",
    qualified_selection => "fn f(x: int) -> int { show::text(x) as fast\n}\n",
    conditional_impl => "impl[t: json_val] json_val for list<t> { fn to_json(self) -> string { \"\" }\n}\n",
    inherent_impl => "impl[t: ~Copyable] stack<t> {\n  fn push(mut self, x: t) { self.items = cons(x, self.items) }\n}\n",
    generic_struct => "struct pair[k, v] { key: k, val: v }\n",
    generic_alias => "type st[t] = list<t>\n",
    derive_attribute => "#[derive(hash, show)]\nstruct point { x: int, y: int }\n",
    comptime_param => "fn schema(comptime T: type) -> string { \"\" }\n",
    extern_fn => "extern fn open(path: *const c.char) -> int\nextern fn close(fd: *mut int) -> int\n",
    extern_dotted_types => "extern fn sqlite3_open(p: *const c.char) -> (handle | c.int)\n",
    struct_supers_and_deinit => "struct file: ~Copyable {\n  fd: rawfd,\n  deinit { close(self.fd) }\n}\n",
    struct_without_body => "struct dog: animal\n",
    imports => "import @std/csv (reader)\nimport acme/pipeline/schema (row, parse_row)\nimport acme/pipeline/io as pio\nimport acme/pipeline/fs if os == \"windows\"\n",
    pub_import => "pub import acme/pipeline/api (parse_row as parse)\n",
    visibility => "pub fn f(x: int) -> int { x }\npub(pkg) fn g(x: int) -> int { x }\npub const c = 1\n",
    nursery_spawn_defer => "fn f() {\nnursery {\n  for u in us {\n    spawn { g(u) }\n  }\n}\ndefer { cleanup()\n}\n}\n",
    keyword_field_names => "fn f() { g(x.type)\n}\n",

    // member lists: commas and newlines both separate members

    trait_members_comma_separated => "trait t {\nfn f(a: int) -> int,\nfn g(a: int) -> int,\n}\n",
    impl_members_comma_separated => "impl u {\nfn f() -> int { 0 },\nfn g(a: int) -> int { a },\n}\n",
    members_mix_commas_and_newlines => "trait t {\nfn f() -> int,\nfn g() -> int\n}\n",

    // ===== formatter-side shapes =====
    // Composed on the formatter side (several have hand-written parse
    // tests beside them); they ride the shared corpus so both gates
    // keep one list.
    comptime_for_loops => "fn f() {\nfor comptime u in us { g(u) }\nfor comptime (u in us) println(\"u ${u.n}\")\n}\n",
    // The trailing block's no-parens sugar keeps the parenthesis pair where
    // the bare form would read as a struct literal or a selection would
    // lose its paren call.
    trailing_lambda_call_shapes => "fn f() {\ng() { }\ng() { body }\ng() { x.y }\ng() { body }.len()\nx.show() as fast { 42 }\n}\n",
    fn_type_implicit_param_types => "type h = fn(req, map[string, string]) -> resp\n",
    fn_type_nested_param_types => "type deep = fn(f: fn(req) -> resp, table[req, list[resp]]) -> resp\n",
    fn_type_named_and_implicit_params => "type slots = fn(req, x: int) -> int\n",
    enum_cases_unit_and_none => "type e = badnumber() | missing\n",
    instance_selection_in_zero_param_fn => "fn f() { x.show() as fast\n}\n",
    selection_then_binary_zero_param_fn => "fn f() { x.show() as fast + 1\n}\n",
    ufcs_selection_qualified_path => "fn f() { ord::compare(a, b) as stable\n}\n",
    match_arms_newline_separated => "fn f() {\nmatch x {\na => 1\nb => 2\n}\n}\n",
    pattern_shape_regression_corpus => "const one = 1\nconst (a, b) = pair\nfn f(x) -> () {\n  match x {\n    p | q => p,\n    (c, d) => c,\n    _ => x,\n  }\n}\n",
    doc_runs_attached_and_loose => "/// parses one row\nfn parse(s: string) -> int { 0 }\n/// loose\n\nfn other() -> int { 1 }\n",
    doc_runs_in_member_slots_and_separator_form => "//// helpers\n/// the trait\ntrait animal {\n/// speaks\nfn speak(self) -> string\n}\nenum shape {\npoint {\n/// radius\nr: int\n}\n}\nstruct spot {\n/// x\nx: int\n}\nimpl animal for spot {\n/// the impl\nfn speak(self) -> string { \"\" }\n}\n",
    doc_run_on_bare_case => "enum kind {\n/// A string.\nstring\n/// A table.\ntable\n}\n",
    doc_run_on_one_line_payload_case => "enum shape {\n/// Center and radius.\npoint { x: int, y: int }\nnone\n}\n",
    doc_run_on_multiline_payload_case => "enum shape {\n/// Center and radius.\npoint {\n/// x\nx: int,\ny: int\n}\nnone\n}\n",
    doc_runs_on_block_fn_and_lambda_params => "fn f() {\nfn g(\n/// the x param\nx: int\n) -> int { x }\nconst h = (\n/// the a param\n      a: int\n) => a\n}\nfn f() {\n  const p = point { f: (\n    /// the f field\n    x: int\n  ) => x }\n  const t = ((\n    /// the t item\n    a: int\n  ) => a, 1)\n  const n = outer { inner: point { f: (\n    /// the n field\n    x: int\n  ) => x } }\n}\n",
}
