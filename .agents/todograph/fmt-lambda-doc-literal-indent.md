---
id: fmt-lambda-doc-literal-indent
description: A lambda's opened parameter list inside a struct literal indents from base 0, not the enclosing statement's indent
status: done
priority: 3
type: task
tags: [fmt]
created_at: 2026-12-04T07:56:59.201469534Z
updated_at: 2026-12-04T10:22:03.113177726Z
done_at: 2026-12-04T10:22:03.113177726Z
---
Found 2026-12-04 in the fmt audit lane while pinning the lambda parameter doc runs. `write_struct_fields` prints every field value at base 0 (the struct literal itself always folds inline), so a multi-line expression inside a literal indents from the statement's base rather than the literal's line:

```ds
fn f() {
  const p = point { f: (
  /// f doc
  x: int
) => x }
}
```

The doc line and the closing `)` sit at column 2 and 0. The same base reaches every multi-line value in a struct literal (an author-broken chain continues at base + 2 = 2 columns instead of the statement's indent + 2). The form is idempotent and comment-budget green, so only a byte-exact fixture sees it. Fix shape: thread the element's base through `write_struct_fields`; the change moves every such line, so re-verify the examples/benchmarks/conformance `ds fmt --check` sweep in the same round.

Fixed in ad137c60: `write_struct_fields` takes the literal's base, so every multi-line value it folds inline (an opened lambda parameter list, a block body, a broken chain) indents from the literal's own line; a tuple element and a nested literal share that base. Pinned byte-exactly by `a_literal_folds_its_multi_line_value_from_its_own_line`, plus the POSITIVE fixture and the generated sweep. Every existing byte pin, the ds-fmt suite, and the `ds fmt --check` examples/benchmarks/conformance sweep stay green (`examples/error_box.ds` already drifted on main: trailing commas in match arms, unrelated).
