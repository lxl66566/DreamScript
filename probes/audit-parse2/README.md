# audit-parse2 lane probes

Fresh-eyes probes for the parse-audit lane's two lead suspicions. Each file runs
through `ds check` (parse + static check); the doc-run files also render through
`ds doc` (member docs surface on `pub` declarations) and an AST-level throwaway
test asserted the claim slots directly. Every probe below behaved exactly as the
contextual-keyword design and the doc-run attachment rule predict: neither
suspicion is a defect.

## Suspicion 1: `comptime` missing from the `keyword` group rule

Not a defect. `docs/en/design-decisions.md` rules "`mut self` shorthand with
`move` and `comptime` contextual keywords", and grammar.pest's `param_mode`
comment states "`mut` is reserved; `move`/`comptime` are contextual" — the
omission from the `keyword` group is the intended design, with the same shape as
the `move`/`as` precedents. `comptime` stays usable as an ordinary identifier
everywhere except the two flag sites, where the flag claims it greedily and the
refusal is loud.

- `p1_const_binding_named_comptime.ds`: `const comptime = 1` — accepted.
- `p2_for_binding_named_comptime.ds`: `for comptime in xs {}` — refused. The
  `kw_comptime?` flag eats `comptime` (pest's `?` does not backtrack once
  matched), the loop then expects a pattern at `in`, and the refusal is DS1020
  pointing at `in`. This is what the grammar comment "the flag precedes the
  pattern, so a binding cannot be named `comptime`" describes — scoped to the
  for-pattern site, not a global claim.
- `p3_interp_hole_named_comptime.ds`: a local `var comptime` plus the hole
  `"$comptime"` — accepted; the scanner's `$word` simple hole resolves it.
- `p4_param_named_comptime.ds`: `f(comptime: int)` — refused. `param_mode` claims
  `comptime` as the mode flag, then DS1001 "expected one of: an identifier"
  points at the `:`.
- `p5_for_paren_binding_comptime.ds`: `for (comptime, x) in pairs {}` —
  accepted; inside a parenthesized tuple pattern the flag cannot claim it.
- `p6_fn_named_comptime.ds`: a top-level `fn comptime()` and its call —
  accepted.
- `p7_precedent_contextual_keywords.ds`: the precedent control —
  `const move = 1`, `const as = 2` — accepted, same shape.

Residual near-miss (diagnostic wording only, not a parse defect): the DS1020
for `for comptime in xs` renders "`in` is a reserved word" with the reserved-word
note at the `in` token, never naming that the `for comptime` flag consumed the
intended binding name.

## Suspicion 2: member doc-run pool source

Not a defect. `convert/mod.rs::member_docs` draws from the item's deep pool
(`trailing_trivia`), and `convert/expr.rs::block()` does swap in a fresh pool for
nested blocks (`std::mem::take(&mut self.deep)` on entry, restored on exit), so
a member body's comments never reach the enclosing item's pool. The `ds doc`
renderings and a throwaway AST-level test (asserting the claim slots, since
removed with the run) confirmed:

- `p8_struct_field_doc_run.ds`: struct field docs attach; a `pub` render shows
  the doc on `x` alone.
- `p9_trait_member_doc_run.ds`: trait member `fn` docs attach.
- `p10_enum_payload_field_doc_run.ds`: enum payload field docs attach
  (`loud.volume`).
- `p11_impl_body_doc_counterexample.ds`: a `///` line inside the previous impl
  member's body is never claimed as the next member's doc (block pool swap);
  same-line comments between comma-separated members never lead (the
  `starts_own_line` guard in doc.rs, already pinned by the suite's
  `member_docs_follow_the_same_run_rules`).
