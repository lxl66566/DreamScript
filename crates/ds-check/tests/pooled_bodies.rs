//! The pooled-body refusal pins: the fork-join combinators' element bodies
//! refuse the members a pooled drive cannot serve on a worker — the
//! sibling-addressing fiber control natives and the world surface —
//! unconditionally, so legality never depends on the host's pool opt-in
//! and the worker-side divergences are unreachable from the source
//! surface. Every probe declares the fork seam externs the engine routes
//! by name (the pooled library spellings stay off the user surface) and
//! rides the shrunk ambient core beside them.

use ds_check::{check_pooled_bodies, type_of};
use ds_diag::{ErrorCode, Files};

/// The map seam's extern spelling, one probe line.
const FORK_MAP: &str = "extern fn fork_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n";

/// The fold seam's extern spelling, one probe line.
const FORK_REDUCE: &str =
    "extern fn fork_reduce[t] (xs: list[t], init: t, f: fn(t, t) -> t) -> t\n";

/// Analyzes the ambient core plus one test member and returns the pooled
/// refusal's diagnostics.
fn pooled_of(source: &str) -> Vec<ds_diag::Diagnostic> {
    let mut files = Files::new();
    let ambient = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_CORE_SOURCE);
    let member = files.add_source("pooled_probe.ds", source);
    let ambient = ds_parse::parse(&files, ambient).expect("the ambient parses");
    let member = match ds_parse::parse(&files, member) {
        Ok(ast) => ast,
        Err(diags) => panic!("the probe does not parse: {diags:?}"),
    };
    let analyzed = type_of::analyze(&files, &[ambient, member]);
    check_pooled_bodies(&analyzed, ds_stdlib::declared_rows())
}

/// Analyzes the ambient core plus one test member whose import binds a
/// hand-built linked surface — one entry per (name, parameter
/// names, solved row) fixture — and returns the pooled refusal's
/// diagnostics: a linked callee's carried row is the only fact the hunt
/// holds.
fn pooled_linked_of(
    source: &str,
    fixture: &[(&str, &[&str], ds_check::EffectRow)],
) -> Vec<ds_diag::Diagnostic> {
    let mut files = Files::new();
    let ambient_file = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_CORE_SOURCE);
    let member_file = files.add_source("pooled_linked_probe.ds", source);
    let ambient = ds_parse::parse(&files, ambient_file).expect("the ambient parses");
    let member = match ds_parse::parse(&files, member_file) {
        Ok(ast) => ast,
        Err(diags) => panic!("the probe does not parse: {diags:?}"),
    };
    let entries: Vec<ds_check::ForeignEntry> = fixture
        .iter()
        .map(|(name, params, row)| linked_fn(name, params, member_file, *row))
        .collect();
    let mut imports = ds_check::ImportGraph::new();
    for item in member.blocks.iter().flat_map(|block| block.items.iter()) {
        if let ds_parse::ItemKind::Import(import) = &item.kind {
            imports.add(
                import.span,
                ds_check::ImportSurface::Linked(ds_check::MemberSurface {
                    templates: Vec::new(),
                    tags: Vec::new(),
                    impls: Vec::new(),
                    inherent: Vec::new(),
                    entries: entries.clone(),
                }),
            );
        }
    }
    let (package, resolutions, _) =
        ds_check::resolve_package_linked(&[&ambient, &member], &imports);
    let analyzed = type_of::analyze_resolved(
        &files,
        vec![std::sync::Arc::new(ambient), std::sync::Arc::new(member)].into(),
        package.into(),
        resolutions.into(),
        Vec::new(),
        std::sync::Arc::default(),
    );
    check_pooled_bodies(&analyzed, ds_stdlib::declared_rows())
}

/// One linked import entry: a pub fn of `name` over int parameters with
/// the given solved row, the shape the pooled judgment reads off the
/// link surface.
fn linked_fn(
    name: &str,
    params: &[&str],
    file: ds_diag::FileId,
    row: ds_check::EffectRow,
) -> ds_check::ForeignEntry {
    let at = ds_diag::Span::new(
        file,
        1,
        u32::try_from(name.len()).expect("fixture name fits a span"),
    );
    ds_check::ForeignEntry {
        name: name.to_owned(),
        vis: ds_check::Vis::Pub,
        kind: ds_check::ForeignKind::Fn,
        generic: false,
        defaulted: false,
        decl_span: at,
        sig: Some(std::sync::Arc::new(ds_check::FnSig {
            generics: Vec::new(),
            params: params
                .iter()
                .map(|param| ds_check::decls::ParamSig {
                    name: (*param).to_owned(),
                    span: at,
                    mode: ds_parse::ParamMode::Borrow,
                    ty: Some(int_type(at)),
                    default: None,
                })
                .collect(),
            ret: Some(int_type(at)),
            bind: None,
        })),
        row,
        caps: 0,
        value: None,
        ty: None,
        link: 0,
        origin: None,
        via: None,
        func: Some(0),
        std: false,
    }
}

/// The written `int` type at a span, a fixture signature's parameter and
/// return.
fn int_type(span: ds_diag::Span) -> ds_parse::Type {
    ds_parse::Type::Path {
        span,
        path: ds_parse::Path {
            span,
            segments: vec![ds_parse::Ident {
                span,
                name: "int".to_owned(),
            }],
        },
        args: Vec::new(),
        delim: ds_parse::Delim::Bracket,
    }
}

/// The refusal's codes, one per class.
fn codes(diags: &[ds_diag::Diagnostic]) -> Vec<ErrorCode> {
    diags.iter().map(|diag| diag.code).collect()
}

#[test]
fn a_clean_callable_refuses_nothing() {
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn main() -> list[int] {{\n  const xs = [1, 2, 3]\n  const doubled = \
         xs.fork_map((x: int) => x * 2)\n  doubled\n}}\n",
    ));
    assert!(
        diags.is_empty(),
        "a clean element body checks clean: {diags:?}"
    );
}

#[test]
fn a_named_clean_callable_refuses_nothing() {
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn both(x: int) -> (int, int) {{\n  (x * 2, x * 3)\n}}\n\nfn main() -> \
         list[(int, int)] {{\n  const xs = [1, 2, 3]\n  xs.fork_map(both)\n}}\n",
    ));
    assert!(
        diags.is_empty(),
        "a named clean callable checks clean: {diags:?}"
    );
}

#[test]
fn a_resume_native_inside_a_pooled_body_refuses() {
    let diags = pooled_of(&format!(
        "extern fn fiber_resume (id: int, v: int) -> int\n{FORK_MAP}\nfn main() -> list[int] \
         {{\n  const xs = [1, 2]\n  xs.fork_map((x: int) => fiber_resume(x, 0))\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledControlNative]);
}

#[test]
fn a_foreign_nursery_join_inside_a_pooled_body_refuses() {
    let diags = pooled_of(&format!(
        "extern fn nursery_join (id: int) -> int\n{FORK_MAP}\nfn main() -> list[int] {{\n  const \
         xs = [1, 2]\n  xs.fork_map((x: int) => nursery_join(x))\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledControlNative]);
}

#[test]
fn a_world_call_inside_a_pooled_body_refuses() {
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn main() -> list[int] {{\n  const xs = [1, 2]\n  xs.fork_map((x: int) => \
         {{\n    println(\"elem\")\n    x\n  }})\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn the_fold_callable_refuses_like_the_map_callable() {
    let diags = pooled_of(&format!(
        "{FORK_REDUCE}\nfn main() -> int {{\n  const xs = [1, 2]\n  xs.fork_reduce(0, (a: int, b: \
         int) => {{\n    read_file(\"x\")\n    a + b\n  }})\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn a_world_call_through_a_helper_fn_refuses() {
    // The offense sits inside the helper's body; the pooled body reaches
    // it through the call.
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn log(x: int) -> int {{\n  println(\"elem\")\n  x\n}}\n\nfn main() -> \
         list[int] {{\n  const xs = [1, 2]\n  xs.fork_map((x: int) => log(x))\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn a_control_native_through_a_named_callable_refuses() {
    let diags = pooled_of(&format!(
        "extern fn fiber_resume (id: int, v: int) -> int\n{FORK_MAP}\nfn resumer(x: int) -> int \
         {{\n  fiber_resume(x, 0)\n}}\n\nfn main() -> list[int] {{\n  const xs = [1, 2]\n  \
         xs.fork_map(resumer)\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledControlNative]);
}

#[test]
fn a_control_native_through_a_local_callable_refuses() {
    let diags = pooled_of(&format!(
        "extern fn nursery_join (id: int) -> int\n{FORK_MAP}\nfn main() -> list[int] {{\n  const \
         xs = [1, 2]\n  const g = (x: int) => nursery_join(x)\n  xs.fork_map(g)\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledControlNative]);
}

#[test]
fn a_nested_combinator_lambda_inside_a_pooled_body_refuses_the_same() {
    // A hosted combinator's element lambda runs inside the pooled
    // child's extent, so its body hunts with the callable's own.
    let diags = pooled_of(&format!(
        "extern fn fiber_resume (id: int, v: int) -> int\n{FORK_MAP}\nfn main() -> \
         list[list[int]] {{\n  const xs = [1, 2]\n  xs.fork_map((x: int) => [x].map((y: int) => \
         fiber_resume(y, 0)))\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledControlNative]);
}

#[test]
fn a_parenthesized_call_spelling_refuses_the_same() {
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn main() -> list[int] {{\n  const xs = [1, 2]\n  (fork_map(xs, (x: int) => \
         {{\n    write_file(\"p\", \"x\")\n    x\n  }}))\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn the_same_members_outside_pooled_bodies_stay_legal() {
    // The refusal scopes to the pooled-body seam: the identical members
    // in a plain body keep their sequential-drive legality.
    let diags = pooled_of(
        "extern fn fiber_resume (id: int, v: int) -> int\n\nfn main() -> int {\n  const xs = [1, \
         2]\n  const mapped = xs.map((x: int) => fiber_resume(x, 0))\n  println(\"done\")\n  \
         mapped.first().ok((x: int) => x).err((_: none) => -1)\n}\n",
    );
    assert!(
        diags.is_empty(),
        "outside the seam the members stay legal: {diags:?}"
    );
}

#[test]
fn a_bodied_shadow_of_a_control_native_name_stays_legal() {
    // A bodied fn of the native's name plans local and never routes to
    // the native, so it carries no divergence.
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn fiber_resume(id: int, v: int) -> int {{\n  id + v\n}}\n\nfn main() -> \
         list[int] {{\n  const xs = [1, 2]\n  xs.fork_map((x: int) => fiber_resume(x, 0))\n}}\n",
    ));
    assert!(
        diags.is_empty(),
        "a local body of the name pools legally: {diags:?}"
    );
}

#[test]
fn a_pooled_call_inside_a_struct_deinit_block_refuses() {
    // A deinit block runs at the value's death site, so a pooled call
    // written there is a site the scan must reach.
    let body = concat!(
        "struct file: ~Copyable {\n",
        "  fd: int\n",
        "  deinit {\n",
        "    const xs = [1, 2]\n",
        "    const ys = xs.fork_map((x: int) => {\n",
        "      println(\"teardown\")\n",
        "      x\n",
        "    })\n",
        "    println(\"${ys.len()}\")\n",
        "  }\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const f = file { fd: 1 }\n",
        "  f.fd\n",
        "}\n",
    );
    let diags = pooled_of(&format!("{FORK_MAP}\n{body}"));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn a_fn_value_passed_to_a_hosted_combinator_refuses_like_the_lambda() {
    // A named helper a hosted combinator receives as a value
    // (`[x].filter(helper)`) runs its body inside the child's extent, so
    // the plain-path spelling refuses exactly like the lambda spelling.
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn helper(x: int) -> bool {{\n  println(\"h\")\n  true\n}}\n\nfn main() -> \
         list[int] {{\n  const xs = [1, 2]\n  xs.fork_map((x: int) => {{\n    const zs = \
         [x].filter(helper)\n    x\n  }})\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn an_alias_chain_of_any_depth_still_refuses() {
    // The chase follows a local alias chain through a visited set, so no
    // depth truncates the reach (this chain runs past the old cap of
    // eight hops, which once let the world helper escape silently).
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn helper(x: int) -> int {{\n  println(\"h\")\n  x\n}}\n\nfn main() -> \
         list[int] {{\n  const a0 = helper\n  const a1 = a0\n  const a2 = a1\n  const a3 = a2\n  \
         const a4 = a3\n  const a5 = a4\n  const a6 = a5\n  const a7 = a6\n  const a8 = a7\n  \
         const a9 = a8\n  const a10 = a9\n  const a11 = a10\n  const xs = [1, 2]\n  \
         xs.fork_map(a11)\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn a_linked_world_callee_inside_a_pooled_body_refuses() {
    // The linked callee's body lives in the linked module, so the row
    // its link surface carries judges it — the same fact the comptime
    // fence reads.
    let diags = pooled_linked_of(
        &format!(
            "import @dep (shout)\n{FORK_MAP}\nfn main() -> list[int] {{\n  const xs = [1, 2]\n  \
             xs.fork_map((x: int) => shout(x))\n}}\n",
        ),
        &[(
            "shout",
            &["n"],
            ds_check::EffectRow::of(ds_check::Effect::World),
        )],
    );
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn a_linked_control_native_inside_a_pooled_body_refuses() {
    // A linked fn entry named for a control native routes to the native
    // exactly as a local extern spelling does, so the pooled body
    // refuses it by entry name.
    let diags = pooled_linked_of(
        &format!(
            "import @dep (fiber_resume)\n{FORK_MAP}\nfn main() -> list[int] {{\n  const xs = [1, \
             2]\n  xs.fork_map((x: int) => fiber_resume(x, 0))\n}}\n",
        ),
        &[("fiber_resume", &["id", "v"], ds_check::EffectRow::PURE)],
    );
    assert_eq!(codes(&diags), vec![ErrorCode::PooledControlNative]);
}

#[test]
fn a_linked_clean_callee_inside_a_pooled_body_stays_legal() {
    // A pure-row linked callee pools legally: the carried row refuses
    // only the diverging members.
    let diags = pooled_linked_of(
        &format!(
            "import @dep (bump)\n{FORK_MAP}\nfn main() -> list[int] {{\n  const xs = [1, 2]\n  \
             xs.fork_map((x: int) => bump(x))\n}}\n",
        ),
        &[("bump", &["n"], ds_check::EffectRow::PURE)],
    );
    assert!(
        diags.is_empty(),
        "a pure linked callee pools legally: {diags:?}"
    );
}

#[test]
fn a_confined_entry_refuses_the_fork_site() {
    // the callable's parameter is the child's entry word: a checked
    // reference there crosses a fiber boundary (the word would name a
    // foreign store's arena in the child), whatever drive runs the frame
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn take(x: ref[int]) -> int {{ x.deref() }}\n\nfn main() -> list[int] {{\n  \
         const xs = list[ref[int]]()\n  xs.fork_map(take)\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
    assert!(
        diags[0]
            .message
            .contains("the entry of a `fork_map` child carries a checked reference"),
        "the refusal names the entry seam: {}",
        diags[0].message
    );
}

#[test]
fn a_confined_cell_entry_refuses_the_fork_site() {
    // the shared cell shares the discipline: its domain is its owning
    // fiber, the entry word would name a foreign store's object
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn take(c: cell[int]) -> int {{ c.get() }}\n\nfn main() -> list[int] {{\n  \
         const xs = list[cell[int]]()\n  xs.fork_map(take)\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
    assert!(
        diags[0]
            .message
            .contains("the entry of a `fork_map` child carries a shared cell"),
        "the refusal names the cell: {}",
        diags[0].message
    );
}

#[test]
fn a_confined_answer_refuses_the_fork_site() {
    // the callable's answer is the join's delivery: a checked reference
    // minted child-side would deliver a word naming the child's own
    // store to the joining one
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn main() -> int {{\n  const a = arena[int]()\n  const xs = [1, 2]\n  const \
         rs = xs.fork_map((x: int) => a.ref(x))\n  rs.len()\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
    assert!(
        diags[0]
            .message
            .contains("the answer of a `fork_map` child carries a checked reference"),
        "the refusal names the answer seam: {}",
        diags[0].message
    );
}

#[test]
fn a_confined_struct_entry_refuses_transitively() {
    // the walk runs transitively: a struct whose field mentions a
    // checked reference confines the whole word
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nstruct held {{ r: ref[int] }}\nfn take(h: held) -> int {{ 0 }}\n\nfn main() \
         -> list[int] {{\n  const xs = list[held]()\n  xs.fork_map(take)\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
}

#[test]
fn an_unconfined_site_stays_clean_beside_the_refusal() {
    // the arena word itself is not confined: an arena-typed entry (the
    // container every reference names) crosses like any counted word
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn take(a: arena[int], x: int) -> int {{ a.len() }}\n\nfn main() -> int {{\n  \
         const xs = [1, 2]\n  xs.fork_map((x: int) => x)\n  0\n}}\n",
    ));
    assert!(
        diags.is_empty(),
        "an unconfined site checks clean: {diags:?}"
    );
}

/// Analyzes the merged ambient composition (the bodied members
/// included — the @std surface every entry session composes) plus one
/// test member, and returns the pooled refusal's diagnostics: the
/// route the surface spellings take, the pooled site resolved to the
/// bodied member's identity.
fn pooled_merged_of(source: &str) -> Vec<ds_diag::Diagnostic> {
    let mut files = Files::new();
    let ambient = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE);
    let member = files.add_source("pooled_surface_probe.ds", source);
    let ambient = ds_parse::parse(&files, ambient).expect("the ambient parses");
    let member = match ds_parse::parse(&files, member) {
        Ok(ast) => ast,
        Err(diags) => panic!("the probe does not parse: {diags:?}"),
    };
    let analyzed = type_of::analyze(&files, &[ambient, member]);
    check_pooled_bodies(&analyzed, ds_stdlib::declared_rows())
}

#[test]
fn a_confined_cell_capture_refuses_the_fork_site() {
    // a lambda callable's capture block stages past the element's
    // arguments into every child's entry frame: a shared cell in it
    // crosses like an entry word would, so the site refuses
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn main() -> int {{\n  const c = cell[int](5)\n  const xs = [1, 2]\n           const ys = xs.fork_map((x: int) => x + c.get())\n  ys.len()\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
    assert!(
        diags[0]
            .message
            .contains("a capture of a `fork_map` child carries a shared cell"),
        "the refusal names the capture seam and the cell: {}",
        diags[0].message
    );
}

#[test]
fn a_confined_reference_capture_refuses_the_fork_site() {
    // the checked reference shares the capture discipline: the word's
    // domain is its arena's owning fiber
    let diags = pooled_of(&format!(
                "{FORK_MAP}\nfn main() -> int {{\n  const a = arena[int]()\n  const r = \
                 a.ref(1)\n           const xs = [1, 2]\n  const ys = xs.fork_map((x: int) => x + \
                 r.deref())\n           ys.len()\n}}\n",
            ));
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
    assert!(
        diags[0]
            .message
            .contains("a capture of a `fork_map` child carries a checked reference"),
        "the refusal names the capture seam and the reference: {}",
        diags[0].message
    );
}

#[test]
fn a_confined_capture_through_a_named_alias_refuses() {
    // the callable's local alias chain reaches the lambda, so the
    // attribution follows the same chase the body hunt runs
    let diags = pooled_of(&format!(
                "{FORK_MAP}\nfn main() -> int {{\n  const c = cell[int](5)\n  const g = (x: int) \
                 => x          + c.get()\n  const xs = [1, 2]\n  const ys = xs.fork_map(g)\n  \
                 ys.len()\n}}\n",
            ));
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
}

#[test]
fn a_nested_lambda_capture_of_the_outer_binding_refuses() {
    // a nested lambda's use of an enclosing binding stages through the
    // callable's own capture block, so the lexical containment puts it
    // in the outer capture set
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn main() -> int {{\n  const c = cell[int](5)\n  const xs = [1, 2]\n           const ys = xs.fork_map((x: int) => {{\n    const f = () => c.get()\n    x + f()\n           }})\n  ys.len()\n}}\n",
    ));
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
}

#[test]
fn a_clean_capture_stays_legal() {
    // a scalar capture crosses like any counted word: the pooled site
    // checks clean
    let diags = pooled_of(&format!(
                "{FORK_MAP}\nfn main() -> int {{\n  const bias = 3\n  const xs = [1, 2]\n  const \
                 ys          = xs.fork_map((x: int) => x + bias)\n  ys.len()\n}}\n",
            ));
    assert!(diags.is_empty(), "a clean capture checks clean: {diags:?}");
}

#[test]
fn a_binder_inside_the_lambda_stays_clean() {
    // a cell constructed inside the callable's body lives in the
    // child's own frame: the binder sits inside the lambda's span, so
    // it is no capture and the site stays legal
    let diags = pooled_of(&format!(
        "{FORK_MAP}\nfn main() -> int {{\n  const xs = [1, 2]\n  const ys =          \
         xs.fork_map((x: int) => {{\n    const c = cell[int](x)\n    c.get()\n  }})\n  \
         ys.len()\n}}\n",
    ));
    assert!(
        diags.is_empty(),
        "an inner binding is no capture: {diags:?}"
    );
}

#[test]
fn the_pooled_surface_spelling_refuses_a_confined_capture() {
    // the merged ambient composes the bodied pair, so the surface
    // spelling is a pooled site: its capture confinement refuses
    // naming the member
    let diags = pooled_merged_of(
        "fn main() -> int {\n  const c = cell[int](5)\n  const xs = [1, 2]\n  const ys = \
         xs.par_map((x: int) => x + c.get())\n  ys.len()\n}\n",
    );
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
    assert!(
        diags[0]
            .message
            .contains("a capture of a `par_map` child carries a shared cell"),
        "the refusal names the surface spelling: {}",
        diags[0].message
    );
}

#[test]
fn the_pooled_surface_spelling_refuses_a_confined_entry() {
    // the entry seam rides the surface spelling too: a checked
    // reference parameter through `par_map` refuses like the private
    // seam spelling
    let diags = pooled_merged_of(
        "fn take(x: ref[int]) -> int { x.deref() }\n\nfn main() -> int {\n  const xs = \
         list[ref[int]]()\n  const ys = xs.par_map(take)\n  ys.len()\n}\n",
    );
    assert_eq!(codes(&diags), vec![ErrorCode::ReferenceAcrossFiber]);
    assert!(
        diags[0]
            .message
            .contains("the entry of a `par_map` child carries a checked reference"),
        "the refusal names the entry seam on the surface spelling: {}",
        diags[0].message
    );
}

#[test]
fn a_world_call_inside_a_pooled_surface_body_refuses() {
    // the pooled-body refusal hunts through the bodied member's site
    // exactly as through the seam spelling
    let diags = pooled_merged_of(
        "fn main() -> int {\n  const xs = [1, 2]\n  const ys = xs.par_map((x: int) => {\n    \
         println(\"elem\")\n    x\n  })\n  ys.len()\n}\n",
    );
    assert_eq!(codes(&diags), vec![ErrorCode::PooledWorldCall]);
}

#[test]
fn the_pooled_surface_answers_a_clean_site() {
    // the pair's legality: clean map and fold sites over the surface
    // spellings check clean
    let diags =
        pooled_merged_of(
            "fn main() -> int {\n  const xs = [1, 2, 3]\n  const ys = xs.par_map((x: int) => x * \
             2)\n  xs.par_reduce(0, (a: int, b: int) => a + b) + ys.len()\n}\n",
        );
    assert!(
        diags.is_empty(),
        "clean surface sites check clean: {diags:?}"
    );
}
