//! The script-entry cancel placement refusal: `cancel` kills the running
//! fiber, and a nursery boundary answers only a spawned child's death — a
//! site the script entry reaches with no spawned body between runs straight
//! into the never-resumed nursery trap. The walk covers the entry's own
//! path: every `main` root's body plus every same-package plain callee it
//! reaches, the chain the lowering's containment proof follows for the
//! spawn direction. A site inside a spawned body answers its own boundary
//! and stays out; a lambda or a block-local `fn` body is its own frame whose
//! fiber the walk cannot pin, so it stays out too. A `nursery` block's body
//! keeps the joiner's own fiber, so the walk continues through it.

use ds_diag::{Diagnostic, ErrorCode, LabelStyle, Span};
use ds_parse::{BlockExpr, Expr, ItemKind, StmtKind, StrPart};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{
    import::ForeignKind,
    pattern::pattern_binders,
    resolve::{DefId, Package, Res, Resolutions},
    type_of::Analyzed,
};

/// Refuses every `cancel` call the script entry reaches with no nursery
/// frame above it: the run would trap with the never-resumed nursery trap
/// whatever the input. Clean programs (every cancel reached only from a
/// spawned body, or through a frame the walk cannot pin) answer nothing.
#[must_use]
pub fn check_cancel_placement(analyzed: &Analyzed) -> Vec<Diagnostic> {
    let index = Index::new(analyzed);
    index.run()
}

/// One entry root: the `main` body the walk starts from, and the item span
/// the callee-mediated refusals cite as the reach's start.
struct Root<'a> {
    /// The root item's span (`the script entry reaches here`).
    span: Span,
    /// The body's lambda: a written `fn main` and the script fold's
    /// synthesized `main` are the same shape, one binding of one lambda.
    lambda: &'a Expr,
}

/// One refused site: the call's own span, and whether the walk reached it
/// through a followed callee (the reach's secondary label cites the root).
struct Site {
    call: Span,
    reached: bool,
}

/// The pass's read-only substrate: per-file resolution tables, definition
/// bodies (a bodied fn is one binding of one lambda), the entry roots, and
/// the primary spans the body passes already reported at.
struct Index<'a> {
    package: &'a Package,
    resolutions: &'a [Resolutions],
    /// Tree position by file id, so a use span reads its own file's table.
    files: FxHashMap<u32, usize>,
    /// Every definition's body: `None` for a bodiless extern or signature,
    /// `Some` for a bodied fn's binding initializer (its lambda).
    bodies: FxHashMap<DefId, Option<&'a Expr>>,
    roots: Vec<Root<'a>>,
    /// Per file, the sorted `(start, end)` of every Type-class error the
    /// body passes already reported at a primary label: a cancel site under
    /// one repeats that report's root cause (the payload gate's refusal, a
    /// poisoned operand's cascade), so this pass stays quiet there.
    reported: Vec<Vec<(u32, u32)>>,
}

impl<'a> Index<'a> {
    fn new(analyzed: &'a Analyzed) -> Self {
        let mut this = Self {
            package: &analyzed.package,
            resolutions: &analyzed.resolutions,
            files: FxHashMap::default(),
            bodies: FxHashMap::default(),
            roots: Vec::new(),
            reported: Vec::new(),
        };
        for (position, ast) in analyzed.asts.iter().enumerate() {
            this.files.insert(ast.file.as_u32(), position);
        }
        for block in analyzed.asts.iter().flat_map(|ast| ast.blocks.iter()) {
            for item in &block.items {
                this.register_item(item);
            }
        }
        for diag in analyzed.check_diags() {
            if diag.severity != ds_diag::Severity::Error
                || diag.code.class() != ds_diag::ErrorClass::Type
            {
                continue;
            }
            for label in &diag.labels {
                if label.style != LabelStyle::Primary {
                    continue;
                }
                let file = label.span.file.as_u32() as usize;
                if this.reported.len() <= file {
                    this.reported.resize(file + 1, Vec::new());
                }
                this.reported[file].push((label.span.start, label.span.end));
            }
        }
        for spans in &mut this.reported {
            spans.sort_unstable();
        }
        this
    }

    /// One item's records: definition bodies for every binding (a bodied fn
    /// converts to one binding of one lambda, its walkable body the
    /// lambda's own block), and the `main` entry roots.
    fn register_item(&mut self, item: &'a ds_parse::Item) {
        match &item.kind {
            ItemKind::Local(local) => {
                let body = match &local.init {
                    Expr::Lambda { .. } => Some(&local.init),
                    // a computed initializer is no callable body: the walk
                    // cannot pin the fiber it runs on
                    _ => None,
                };
                for (_, name) in pattern_binders(&local.pat) {
                    let Some(def) = self.package.lookup_value(name) else {
                        continue;
                    };
                    self.bodies.insert(def, body);
                    // the run entry roots the walk: the written or folded
                    // `main`, and the test fold's synthesized `$test_main`
                    // (a composed test's entry walks its own refusals)
                    if (name == "main" || ds_parse::is_test_entry_main(name))
                        && let Some(lambda) = body
                    {
                        self.roots.push(Root {
                            span: item.span,
                            lambda,
                        });
                    }
                }
            },
            // a top-level bodiless signature and an extern carry no body
            ItemKind::Fn(f) | ItemKind::ExternFn(f) => {
                if let Some(def) = self.package.lookup_value(&f.name.name) {
                    self.bodies.insert(def, None);
                }
            },
            ItemKind::Import(_)
            | ItemKind::Struct(_)
            | ItemKind::Enum(_)
            | ItemKind::Tag(_)
            | ItemKind::TypeAlias(_)
            | ItemKind::Trait(_)
            | ItemKind::Impl(_)
            | ItemKind::Platform(_) => {},
        }
    }

    /// The resolution recorded at a use span, under its own file's table.
    fn res_of(&self, span: Span) -> Option<&'a Res> {
        let position = self.files.get(&span.file.as_u32()).copied()?;
        self.resolutions.get(position)?.get(span)
    }

    /// Whether a use span names a `cancel` the lowerer routes to the
    /// cancel seam: the resolved definition's name, bodiless in this
    /// package (the ambient's own extern; a bodied same-named fn is a real
    /// call and a resolver collision anyway) or a std-linked foreign fn.
    fn routes_to_cancel(&self, use_span: Span) -> bool {
        let Some(Res::Def(def)) = self.res_of(use_span) else {
            return false;
        };
        if self.package.def(*def).name != "cancel" {
            return false;
        }
        match self.package.foreign().get(def) {
            Some(entry) => entry.std && entry.kind == ForeignKind::Fn,
            None => matches!(self.bodies.get(def), Some(None)),
        }
    }

    fn run(&self) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        for root in &self.roots {
            let mut seen = FxHashSet::default();
            let mut sites = Vec::new();
            self.hunt_body(root.lambda, false, &mut seen, &mut sites);
            for site in sites {
                if self.reported_at(site.call) {
                    continue;
                }
                let mut diagnostic = Diagnostic::error(
                    ErrorCode::CancelOutsideNursery,
                    "this `cancel` runs on the script entry's own fiber: no nursery frame arrives \
                     above the call on the entry's path, so the run traps (a nursery ended by its \
                     cancel discipline instead of a clean join); cancellation is nursery-scoped — \
                     reach the call from a `nursery` block's spawned child",
                )
                .with_primary(site.call, "cancel outside a nursery's reach");
                if site.reached {
                    diagnostic =
                        diagnostic.with_secondary(root.span, "the script entry reaches this call");
                }
                diags.push(diagnostic);
            }
        }
        diags.sort_by_key(|diag| {
            diag.labels
                .iter()
                .find(|label| label.style == LabelStyle::Primary)
                .map_or((u32::MAX, u32::MAX), |label| {
                    (label.span.file.as_u32(), label.span.start)
                })
        });
        diags
    }

    /// Whether a Type-class primary already covers the site: the refusal
    /// would repeat a root cause the body passes named (the payload gate's
    /// membership refusal at the same call, or one under its operand).
    fn reported_at(&self, at: Span) -> bool {
        let Some(spans) = self.reported.get(at.file.as_u32() as usize) else {
            return false;
        };
        let from = spans.partition_point(|&(start, _)| start < at.start);
        spans[from..]
            .iter()
            .take_while(|&&(start, _)| start <= at.end)
            .any(|&(_, end)| end <= at.end)
    }

    /// One bodied fn's body: the lambda's block walks statement-wise, a
    /// bare tail expression walks as itself.
    fn hunt_body(
        &self,
        lambda: &'a Expr,
        reached: bool,
        seen: &mut FxHashSet<Span>,
        sites: &mut Vec<Site>,
    ) {
        let Expr::Lambda { body, .. } = lambda else {
            return;
        };
        match &**body {
            Expr::Block(block) => self.hunt_block(block, reached, seen, sites),
            tail => self.hunt_expr(tail, reached, seen, sites),
        }
    }

    /// One block's statements on the entry's path: a block-local `fn` body
    /// is its own frame and stays out, every other statement keeps the
    /// walk's fiber.
    fn hunt_block(
        &self,
        block: &'a BlockExpr,
        reached: bool,
        seen: &mut FxHashSet<Span>,
        sites: &mut Vec<Site>,
    ) {
        for stmt in &block.stmts {
            match &stmt.kind {
                StmtKind::Local(local) => self.hunt_expr(&local.init, reached, seen, sites),
                // the block-local fn's own frame: the fiber it runs on is
                // not decidable here (a spawned body can call it)
                StmtKind::Fn(_) => {},
                StmtKind::Expr(expr) => self.hunt_expr(expr, reached, seen, sites),
            }
        }
    }

    /// One expression on the entry's path. Spawned bodies answer their own
    /// boundary and lambdas name no fiber, so both stay out; a nursery
    /// block's joiner keeps this fiber, so the walk continues through it.
    /// A plain path callee's body runs on the calling fiber — the same
    /// chain the lowering's containment walk follows — so the walk follows
    /// it once per body (the visited set cuts recursion).
    fn hunt_expr(
        &self,
        e: &'a Expr,
        reached: bool,
        seen: &mut FxHashSet<Span>,
        sites: &mut Vec<Site>,
    ) {
        // a spawned body runs as its own fiber: every cancel under it
        // answers the enclosing nursery's boundary, never this gate. A
        // lambda's body is its own frame: the fiber it runs on is not
        // decidable at this walk (a spawned body or a handler can call
        // it), so the sites under it stay out either way.
        if matches!(e, Expr::Spawn { .. } | Expr::Lambda { .. }) {
            return;
        }
        #[allow(clippy::match_same_arms)] // the skips' one shape, read at the guard above
        match e {
            Expr::Call { callee, args, trailing, .. } => {
                if let Expr::Path { path, .. } = &**callee
                    && path.segments.len() == 1
                    && args.len() == 1
                    && self.routes_to_cancel(path.segments[0].span)
                {
                    sites.push(Site {
                        call: e.span(),
                        reached,
                    });
                }
                // the callee's body runs on this frame's fiber: its own
                // cancel sites ride the entry's path too
                if let Expr::Path { path, .. } = &**callee
                    && path.segments.len() == 1
                    && let Some(Res::Def(def)) = self.res_of(path.segments[0].span)
                    && let Some(Some(lambda)) = self.bodies.get(def)
                    && seen.insert(lambda.span())
                {
                    self.hunt_body(lambda, true, seen, sites);
                }
                self.hunt_expr(callee, reached, seen, sites);
                for arg in args {
                    self.hunt_expr(&arg.value, reached, seen, sites);
                }
                if let Some(tail) = trailing {
                    self.hunt_expr(tail, reached, seen, sites);
                }
            },
            // the joiner's own fiber runs the nursery body and the defer
            // body: a cancel under either keeps this gate's reach
            Expr::Nursery { body, .. } | Expr::Defer { body, .. } => {
                self.hunt_block(body, reached, seen, sites);
            },
            Expr::Block(block) => self.hunt_block(block, reached, seen, sites),
            Expr::Paren { inner, .. }
            | Expr::Unary { expr: inner, .. }
            | Expr::Is { expr: inner, .. }
            | Expr::Try { expr: inner, .. } => self.hunt_expr(inner, reached, seen, sites),
            Expr::Binary { left, right, .. }
            | Expr::Range { start: left, end: right, .. }
            | Expr::Assign { left, right, .. } => {
                self.hunt_expr(left, reached, seen, sites);
                self.hunt_expr(right, reached, seen, sites);
            },
            Expr::Str { parts, .. } => {
                for part in parts {
                    if let StrPart::Expr { expr, .. } = part {
                        self.hunt_expr(expr, reached, seen, sites);
                    }
                }
            },
            Expr::Field { recv, .. } => self.hunt_expr(recv, reached, seen, sites),
            Expr::FieldKey { recv, name, .. } => {
                self.hunt_expr(recv, reached, seen, sites);
                self.hunt_expr(name, reached, seen, sites);
            },
            Expr::Index { recv, index, .. } => {
                self.hunt_expr(recv, reached, seen, sites);
                self.hunt_expr(index, reached, seen, sites);
            },
            Expr::MapApply { key, value, .. } => {
                self.hunt_expr(key, reached, seen, sites);
                self.hunt_expr(value, reached, seen, sites);
            },
            Expr::Struct { fields, .. } => {
                for (_, value) in fields {
                    if let Some(value) = value {
                        self.hunt_expr(value, reached, seen, sites);
                    }
                }
            },
            Expr::Tuple { items, .. } | Expr::List { items, .. } => {
                for item in items {
                    self.hunt_expr(item, reached, seen, sites);
                }
            },
            Expr::If { cond, then, else_, .. } => {
                self.hunt_expr(cond, reached, seen, sites);
                self.hunt_block(then, reached, seen, sites);
                if let Some(else_) = else_ {
                    self.hunt_expr(else_, reached, seen, sites);
                }
            },
            Expr::Match { scrutinee, arms, .. } => {
                self.hunt_expr(scrutinee, reached, seen, sites);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.hunt_expr(guard, reached, seen, sites);
                    }
                    self.hunt_expr(&arm.body, reached, seen, sites);
                }
            },
            Expr::While { cond, body, .. } => {
                self.hunt_expr(cond, reached, seen, sites);
                self.hunt_block(body, reached, seen, sites);
            },
            Expr::For { iter, body, .. } => {
                self.hunt_expr(iter, reached, seen, sites);
                self.hunt_expr(body, reached, seen, sites);
            },
            Expr::Return { expr, .. } => {
                if let Some(expr) = expr {
                    self.hunt_expr(expr, reached, seen, sites);
                }
            },
            // the skips above returned; a leaf names no nested walk
            Expr::Spawn { .. } | Expr::Lambda { .. } => {},
            Expr::Literal { .. }
            | Expr::RawStr { .. }
            | Expr::Path { .. }
            | Expr::FnType { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            // a conversion placeholder cancels nothing
            | Expr::Invalid(_) => {},
        }
    }
}
