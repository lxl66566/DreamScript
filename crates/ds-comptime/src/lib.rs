//! # ds-comptime: the comptime evaluator
//!
//! Comptime-marked calls evaluate at compile time as ordinary code on the
//! same uop VM: the evaluator lowers the package's comptime functions into
//! one slice module ([`ds_lower::lower_comptime_slice`]), installs it into
//! a fresh fenced VM, and drives each call site's arguments through it,
//! recording the answers the runtime lowering embeds at the call sites
//! ([`ds_lower::ComptimeValues`]).
//!
//! The fence is the admission plus the install seam: an ordinary runtime
//! callee admits by its own solved effect row — an empty row and a row of
//! `trap` alone admit the callee's body into the slice (trap is
//! deterministic and never the fence's business, a hit trap surfacing as
//! the comptime call's own compile error from the fenced run), every other
//! row refusing with `ComptimeCalleeRefusal` naming the comptime function,
//! the callee, and the call. A generic callee admits the same way: its
//! per-shape instances plan into the slice at the entering call sites
//! exactly as the runtime module plans them, the call sites inside
//! comptime bodies always naming concrete shapes. A member call admits
//! when the solved dispatch names an own-package impl body — the body
//! joins the walk and the slice's plan set. The kept boundary is the
//! dep side: a member whose body lives in a linked package, a dispatch
//! entering a trait's declared default body, and a dispatch that resolves
//! at run over a type variable (the runtime-evidence form) refuse — the
//! fenced VM installs no dep module and plans no runtime dispatch. An
//! interpolation hole's implicit `show` dispatch keeps the lowering's
//! belt refusal, so the fence refuses it ahead of the slice. The
//! registry still serves the package's platform name with an empty
//! provides list and the comptime reflection natives under their
//! reserved module, so a world-touching call the rows cannot attribute
//! refuses at the slice's install — a compile error naming the
//! capability, never a runtime trap (`ComptimeFenceRefusal`). The pure
//! builtin core serves everything else the lowered subset reaches.
//!
//! The dep-side const evaluation rides the same fence: a linked package's
//! exported computed consts (a `pub` data const whose initializer is no
//! plain literal) plan their initializers into the evaluation slice as
//! zero-parameter bodies, the fenced run answers each one's value, and the
//! embedded answer becomes the const's link fact — the consumer reads the
//! const as its value exactly like a plain one, and a reach the fence
//! refuses, a trap, or a runaway refuses the producer's artifact build
//! naming the const. An initializer that reads another exported const
//! evaluates one dependency level at a time: the read substitutes the
//! fact the earlier level solved, so it never becomes a call through the
//! other site's body and never a runtime read.
//!
//! Reflection is static over tags-as-data: the evaluator projects the
//! checker's declaration tables into the VM's reflection store (one field
//! record per declared field, one case record per declared enum case —
//! name, type index, tag name), the `fields`/`type_name` natives answer
//! from it, and nothing of it reaches a runtime module.

use std::collections::HashMap;

use ds_check::{Analyzed, DefId, DotRes, Res, Ty, TypeExpr, TypeId};
use ds_diag::{Diagnostic, ErrorCode, Span};
use ds_lower::{ComptimeConst, ComptimeValues};
use ds_mod::Hash128;
use ds_parse::{
    Ast, BlockExpr, CallArg, Expr, FnDecl, Item, ItemKind, ParamMode, Path, Stmt, StmtKind,
    StrPart, TraitMember,
};
use ds_vm::{
    ModuleBuildError, ModuleRegistry, Value, Vm,
    comptime::{COMPTIME_MODULE, ComptimeField, ComptimeType},
    loader::LoadError,
    platform::Platform,
};

mod admission;

use admission::Admission;

/// One fenced run's step budget — the one call site's wall, beside the
/// compile-wide pool `COMPTIME_TOTAL_STEPS` draws down across sites —
/// one step per decoded instruction: 2^28. Measured on the debug CLI, a
/// 10^7-iteration comptime build loop
/// (~7e7 steps) evaluates in ~3 s, so the budget holds ~3.8x that step
/// count while a runaway fenced run answers in ~14 s instead of hanging.
const COMPTIME_FUEL: u64 = 1 << 28;

/// The fenced run's object-heap cap, in payload words (one per `Value` a
/// payload holds; a string's or a bytes payload's bytes at one word per
/// `Value`). The worst case a step budget admits is one allocated word per
/// decoded step, so `COMPTIME_FUEL` steps allow 2^28 words — 4 GiB at the
/// 16-byte word — from a single site, the compiler's own OOM. The fence
/// charges a 64th of it: 2^22 words, 64 MiB, which a legitimate comptime
/// body stays far below (a million-element list is 8 MiB), while a body
/// that grows a payload every iteration (a list grown in place, a string
/// doubled by concatenation) refuses here instead of exhausting memory.
const COMPTIME_HEAP_WORDS: u64 = COMPTIME_FUEL / 64;

/// The compile's total comptime step pool, drawn down across every site
/// one evaluation drives: 64 calls' worth of the per-site budget. The
/// per-site budget alone bounds one call, so N runaway bodies cost N
/// refusals' wall time and nothing bounded the whole drive; the pool
/// bounds it. A site's charge — its own wall, capped at what the pool
/// still holds — draws the pool down by the steps the run actually
/// spends, and a site the pool cannot charge in full whose run then
/// runs dry, or a site left with no charge at all, refuses the whole
/// compile at that site in the same voice the per-site refusal uses
/// with the total fact stated. 64 full-budget sites is generous
/// headroom over any realistic derive set, so a legitimate multi-site
/// compile never touches the wall.
const COMPTIME_TOTAL_STEPS: u64 = 64 * COMPTIME_FUEL;

/// One evaluation drive's budgets: the fence charges the one site's
/// step wall and the object-heap word cap beside the compile-wide pool
/// the sites draw down together. The pool survives the drive's own
/// shape (the comptime loop's one VM, the const drive's per-level VM
/// rebuilds), so every site of one evaluation spends against one
/// total. The explicit-budget entries let a pin drive low values; the
/// production entries charge `COMPTIME_HEAP_WORDS`,
/// `COMPTIME_FUEL`, and `COMPTIME_TOTAL_STEPS`.
struct Budgets {
    /// The one fenced run's object-heap word cap (`0` leaves the heap
    /// unbounded).
    heap_words: u64,
    /// The one site's step wall.
    site_steps: u64,
    /// The pool's total: the fact the pool refusal states.
    total_steps: u64,
    /// What the pool still holds.
    pool_left: u64,
}

impl Budgets {
    fn new(heap_words: u64, site_steps: u64, total_steps: u64) -> Self {
        Self {
            heap_words,
            site_steps,
            total_steps,
            pool_left: total_steps,
        }
    }

    /// The charge one site draws: its own wall, capped at what the pool
    /// still holds. A zero charge refuses the compile before the site
    /// runs — no steps remain to drive it with.
    fn charge(&self) -> u64 {
        self.site_steps.min(self.pool_left)
    }

    /// Draws the pool down by the steps one charged run spent: the
    /// charge minus what the drive never consumed, so a site answering
    /// well inside its charge costs the pool only what it ran. The
    /// subtraction saturates: a run the entry door refused before any
    /// step decoded can leave a leftover count past its own charge, and
    /// the pool only ever draws down.
    fn spend(&mut self, charge: u64, unconsumed: u64) {
        self.pool_left = self
            .pool_left
            .saturating_sub(charge.saturating_sub(unconsumed));
    }

    /// Whether the pool, not the site's own wall, cut a dry run off:
    /// the charge sat below the site's wall.
    fn pool_cut(&self, charge: u64) -> bool {
        charge < self.site_steps
    }
}

/// Evaluates every comptime call in the package: the answers keyed by
/// each call's span, or the diagnostics that refuse the evaluation. The
/// `module_name` and `source_hash` are the runtime module's own — the
/// slice is the same package's comptime half. `effects` is the
/// package's solved effect rows, the same computation the caller's
/// platform check read (ambient externs carry their declared rows
/// there), so the fence's admission reads the one row source of truth.
///
/// # Errors
///
/// One diagnostic per honest refusal: a runtime callee the fence
/// refuses (a row beyond pure and `trap`, a linked body, a default-body
/// dispatch, a runtime-evidence dispatch), a world-touching call the
/// rows cannot attribute (the install seam), an argument shape it
/// cannot stage, a result it cannot embed, or a trap the fenced run
/// raised.
pub fn evaluate<T>(
    module_name: &str,
    source_hash: Hash128,
    asts: &[T],
    analyzed: &Analyzed,
    effects: &ds_check::Effects,
) -> Result<ComptimeValues, Vec<Diagnostic>>
where
    T: std::borrow::Borrow<Ast>,
{
    evaluate_with_budgets(
        module_name,
        source_hash,
        asts,
        analyzed,
        effects,
        COMPTIME_HEAP_WORDS,
        COMPTIME_FUEL,
        COMPTIME_TOTAL_STEPS,
    )
}

/// [`evaluate`] under an explicit object-heap word cap: the production
/// entry charges `COMPTIME_HEAP_WORDS`, and the parameter lets a pin
/// drive a low cap so the heap refusal is reachable without materializing
/// the production bound.
pub fn evaluate_with_heap_cap<T>(
    module_name: &str,
    source_hash: Hash128,
    asts: &[T],
    analyzed: &Analyzed,
    effects: &ds_check::Effects,
    heap_words: u64,
) -> Result<ComptimeValues, Vec<Diagnostic>>
where
    T: std::borrow::Borrow<Ast>,
{
    evaluate_with_budgets(
        module_name,
        source_hash,
        asts,
        analyzed,
        effects,
        heap_words,
        COMPTIME_FUEL,
        COMPTIME_TOTAL_STEPS,
    )
}

/// [`evaluate`] under explicit budgets: the object-heap word cap, the
/// one call's step budget, and the compile-wide step pool the drive
/// draws down across its sites. The production entry charges
/// `COMPTIME_HEAP_WORDS`, `COMPTIME_FUEL`, and
/// `COMPTIME_TOTAL_STEPS`; the explicit form lets a pin reach the
/// pool's wall in bounded time instead of the production walls.
///
/// # Errors
///
/// The same refusals [`evaluate`] answers, plus the pool's own: a call
/// the pool cannot charge in full whose run then runs dry — or a call
/// left with no charge at all — refuses the whole evaluation at that
/// call, naming it, instead of driving one more site.
#[allow(clippy::too_many_arguments)] // each knob is one distinct budget the fence charges
pub fn evaluate_with_budgets<T>(
    module_name: &str,
    source_hash: Hash128,
    asts: &[T],
    analyzed: &Analyzed,
    effects: &ds_check::Effects,
    heap_words: u64,
    site_steps: u64,
    total_steps: u64,
) -> Result<ComptimeValues, Vec<Diagnostic>>
where
    T: std::borrow::Borrow<Ast>,
{
    let sites = collect_sites(asts, analyzed);
    if sites.is_empty() {
        return Ok(ComptimeValues::default());
    }
    let fns = comptime_functions(asts, analyzed);
    let mut admission = Admission::new(asts, analyzed, effects, &[]);
    if let Some(diagnostic) = admission.check(&fns) {
        return Err(vec![diagnostic]);
    }
    let mut reflection = Reflection::new(analyzed);
    let slice = ds_lower::lower_comptime_slice(
        module_name,
        source_hash,
        asts,
        analyzed,
        admission.admitted(),
        &[],
        &ds_check::IdTable::default(),
        admission.slice_members(),
    )
    .map_err(|error| {
        let diagnostic = Diagnostic::error(
            ErrorCode::ComptimeEvalRefusal,
            format!("the comptime functions do not lower: {error}"),
        );
        match error.span() {
            Some(span) => {
                vec![diagnostic.with_primary(span, "outside the comptime slice's contract")]
            },
            None => vec![diagnostic],
        }
    })?;
    // the fenced VM exists before the staging: a scalar comptime
    // parameter stages a plain literal word, and a string literal
    // argument interns into the VM's root heap (the host-facing staging
    // discipline). The fence is still the install seam below — the
    // platform name serves nothing, so a world call in the slice refuses
    // at the slice's own install.
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::new(ds_lower::platform_name(asts), &[]));
    registry.install_native(COMPTIME_MODULE, ds_vm::comptime::comptime_module());
    let mut vm = Vm::new(registry);
    // the fence's builtin row: the world-touching builtin core rows
    // drop out of the fenced VM's table, so the slice's load refuses
    // them as compile errors
    vm.install_native_module(
        ds_vm::native::BUILTIN_MODULE,
        ds_vm::comptime::fenced_builtin_module(),
    );
    // Phase one registers every site's arguments (and their field
    // closures) into the reflection table BEFORE the table reaches the
    // VM — the natives answer from the installed snapshot, so a later
    // registration would be invisible to the runs.
    let mut staged_sites = Vec::with_capacity(sites.len());
    let mut diags = Vec::new();
    for site in &sites {
        let params = analyzed
            .decls
            .fns
            .get(&site.def)
            .map(|sig| sig.params.clone())
            .unwrap_or_default();
        let mut staged = Vec::with_capacity(site.args.len());
        let mut broken = None;
        if site.args.len() != params.len() {
            broken = Some(
                "a comptime call stages one plain argument per parameter; an omitted or defaulted \
                 parameter refuses here"
                    .to_owned(),
            );
        }
        for (param, arg) in params.iter().zip(&site.args) {
            match reflection.stage(&mut vm, param.ty.as_ref(), arg) {
                Ok(value) => staged.push(value),
                Err(message) => {
                    broken = Some(message);
                    break;
                },
            }
        }
        if let Some(message) = broken {
            diags.push(
                Diagnostic::error(ErrorCode::ComptimeEvalRefusal, message)
                    .with_primary(site.span, "the comptime call's argument"),
            );
            continue;
        }
        staged_sites.push((site, staged));
    }
    if !diags.is_empty() {
        return Err(diags);
    }
    let guard = ds_vm::comptime::set_reflection(reflection.table_mut());
    let install = vm.install_dsmod(slice.into_module());
    if let Err(error) = install {
        drop(guard);
        return Err(vec![fence_load_refusal(&error, &FenceVoice::Comptime {
            module: module_name,
            fns: &fns,
            sites: &sites,
        })]);
    }
    let mut values = ComptimeValues::default();
    let mut budgets = Budgets::new(heap_words, site_steps, total_steps);
    for (site, staged) in staged_sites {
        let Some(function) = fns.iter().find(|f| f.def == site.def) else {
            // a bodiless `fn` signature: the callee rows comptime at the
            // check, but the collection holds no body for it, so the call
            // refuses at this door instead of vanishing past the evaluator
            let callee = analyzed.package.def(site.def);
            diags.push(
                Diagnostic::error(
                    ErrorCode::ComptimeEvalRefusal,
                    format!(
                        "the comptime call reaches `{}`, a bodiless `fn` signature; the evaluator \
                         drives only the bodies of declared comptime functions, so the call \
                         refuses here",
                        callee.name
                    ),
                )
                .with_primary(site.span, "the comptime call")
                .with_secondary(callee.span, "the callee"),
            );
            continue;
        };
        let charge = budgets.charge();
        if charge == 0 {
            diags.push(comptime_pool_refusal(site.span, &budgets));
            break;
        }
        let answer = vm.run_with_budget(
            module_name,
            &function.name,
            &staged,
            charge,
            budgets.heap_words,
        );
        budgets.spend(charge, vm.last_fuel_left());
        match answer {
            Ok(answer) => {
                // the call's own checked type gates the embed (the runtime
                // lowering stages each element literal from it); the host
                // seam answers the span whole, so every word reaches here
                let call_ty = analyzed.checked.expr_types.get(&site.span).map(|v| v.ty);
                match embed(answer.as_slice(), call_ty, analyzed, &vm, EmbedSite::Call) {
                    Ok(constant) => values.insert(site.span, constant),
                    Err(message) => diags.push(
                        Diagnostic::error(ErrorCode::ComptimeEvalRefusal, message)
                            .with_primary(site.span, "the comptime call's answer"),
                    ),
                }
            },
            Err(trap) => {
                // the budget's refusal names the runaway shape, so the
                // message reads the same on every host
                if matches!(trap, ds_vm::Trap::OutOfFuel) {
                    if budgets.pool_cut(charge) {
                        // the pool, not the site, cut this run off: the
                        // whole compile refuses at this call
                        diags.push(comptime_pool_refusal(site.span, &budgets));
                        break;
                    }
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ComptimeEvalRefusal,
                            format!(
                                "the comptime evaluation ran past its {}-step budget: a pure fn's \
                                 non-terminating loop or recursion never answers on its own",
                                budgets.site_steps
                            ),
                        )
                        .with_primary(site.span, "the comptime call"),
                    );
                } else if let ds_vm::Trap::OutOfHeap { words, cap } = trap {
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ComptimeEvalRefusal,
                            format!(
                                "the comptime evaluation materialized {words} payload words, past \
                                 its {cap}-word object-heap budget: a pure fn's loop that grows a \
                                 payload every iteration (a list grown in place, a string \
                                 concatenated onto itself) allocates without bound"
                            ),
                        )
                        .with_primary(site.span, "the comptime call"),
                    );
                } else {
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::ComptimeEvalRefusal,
                            format!("the comptime evaluation {}", trap_text(&trap)),
                        )
                        .with_primary(site.span, "the comptime call"),
                    );
                }
            },
        }
    }
    drop(guard);
    if diags.is_empty() { Ok(values) } else { Err(diags) }
}

/// Evaluates the package's exported computed consts — the dep-side half
/// of the const link facts: every `pub` data const of a member file
/// past the ambient band whose initializer is no plain literal plans its
/// initializer into the same evaluation slice the comptime path lowers,
/// the fenced VM answers each site's value, and the embedded answer
/// becomes the const's [`ConstFact`](ds_check::ConstFact) — the consumer
/// reads the const as its value exactly like a plain one. The answers
/// keep the plain fact's own vocabulary (the scalar words and a
/// homogeneous list over one scalar word); everything else — a tuple, a
/// nested answer — refuses here, honestly, the same vocabulary line the
/// literal fact holds. The sites evaluate in dependency order — one slice
/// lowering per level of the graph their initializers' local const reads
/// induce — so a read substitutes the fact an earlier level solved; a
/// read ring refuses [`ErrorCode::LinkedConstCycle`] naming it.
/// `ambient_files` is the compile's ambient band: the ambient's own
/// definitions never export. The fenced run charges `COMPTIME_HEAP_WORDS`,
/// the same object-heap word cap the comptime path's production entry
/// charges.
///
/// # Errors
///
/// One diagnostic per honest refusal, each naming the const: a reach
/// the fence refuses (an impure row, a generic or member or unmanageable
/// callee, a deinit-carrying construction), a slice the initializer does
/// not lower into, a trap or runaway the fenced run raised, an answer
/// outside the vocabulary, or a read ring. The refusals land at the
/// producer's artifact build, never a silent drop or a consumer-side
/// mystery.
pub fn evaluate_consts<T>(
    module_name: &str,
    source_hash: Hash128,
    asts: &[T],
    analyzed: &Analyzed,
    effects: &ds_check::Effects,
    ambient_files: usize,
) -> Result<HashMap<DefId, ds_check::ConstFact>, Vec<Diagnostic>>
where
    T: std::borrow::Borrow<Ast>,
{
    evaluate_consts_with_budgets(
        module_name,
        source_hash,
        asts,
        analyzed,
        effects,
        ambient_files,
        COMPTIME_HEAP_WORDS,
        COMPTIME_FUEL,
        COMPTIME_TOTAL_STEPS,
    )
}

/// [`evaluate_consts`] under an explicit object-heap word cap: the
/// production entry charges `COMPTIME_HEAP_WORDS`, and the parameter
/// lets a pin drive a low cap so an initializer's heap refusal is
/// reachable without materializing the production bound.
pub fn evaluate_consts_with_heap_cap<T>(
    module_name: &str,
    source_hash: Hash128,
    asts: &[T],
    analyzed: &Analyzed,
    effects: &ds_check::Effects,
    ambient_files: usize,
    heap_words: u64,
) -> Result<HashMap<DefId, ds_check::ConstFact>, Vec<Diagnostic>>
where
    T: std::borrow::Borrow<Ast>,
{
    evaluate_consts_with_budgets(
        module_name,
        source_hash,
        asts,
        analyzed,
        effects,
        ambient_files,
        heap_words,
        COMPTIME_FUEL,
        COMPTIME_TOTAL_STEPS,
    )
}

/// [`evaluate_consts`] under explicit budgets: the object-heap word
/// cap, the one initializer's step budget, and the compile-wide step
/// pool the evaluation draws down across its sites — the same pool
/// shape the comptime call drive charges. The production entry charges
/// `COMPTIME_HEAP_WORDS`, `COMPTIME_FUEL`, and
/// `COMPTIME_TOTAL_STEPS`; the explicit form lets a pin reach the
/// pool's wall in bounded time.
///
/// # Errors
///
/// The same refusals [`evaluate_consts`] answers, plus the pool's own:
/// an initializer the pool cannot charge in full whose run then runs
/// dry — or one left with no charge at all — refuses the whole
/// evaluation at that const, naming it, instead of evaluating one more.
#[allow(clippy::too_many_arguments)] // each knob is one distinct budget the fence charges
pub fn evaluate_consts_with_budgets<T>(
    module_name: &str,
    source_hash: Hash128,
    asts: &[T],
    analyzed: &Analyzed,
    effects: &ds_check::Effects,
    ambient_files: usize,
    heap_words: u64,
    site_steps: u64,
    total_steps: u64,
) -> Result<HashMap<DefId, ds_check::ConstFact>, Vec<Diagnostic>>
where
    T: std::borrow::Borrow<Ast>,
{
    let sites = collect_const_sites(asts, analyzed, ambient_files);
    if sites.is_empty() {
        return Ok(HashMap::default());
    }
    let mut admission = Admission::new(asts, analyzed, effects, &sites);
    if let Some(diagnostic) = admission.check(&comptime_functions(asts, analyzed)) {
        return Err(vec![diagnostic]);
    }
    let levels = match const_dependency_levels(&sites) {
        Ok(levels) => levels,
        Err(cycle) => return Err(vec![cycle]),
    };
    let members = admission.slice_members().to_vec();
    // the facts the slice substitutes: a local plain literal's own fact
    // stands from its initializer, and every level adds the sites it
    // answers
    let mut facts = local_const_facts(analyzed);
    let mut diags = Vec::new();
    let mut reflection = Reflection::new(analyzed);
    let guard = ds_vm::comptime::set_reflection(reflection.table_mut());
    // the compile-wide pool the levels draw down together: it survives
    // the per-level slice and VM rebuilds, so every initializer of one
    // evaluation spends against one total
    let mut budgets = Budgets::new(heap_words, site_steps, total_steps);
    // one slice lowering per dependency level: every fact a level's
    // initializers read is already solved when that level lowers, so no
    // body ever reads an unanswered site
    for level in &levels {
        let consts: Vec<DefId> = level.iter().map(|&index| sites[index].def).collect();
        let slice = ds_lower::lower_comptime_slice(
            module_name,
            source_hash,
            asts,
            analyzed,
            admission.admitted(),
            &consts,
            &facts,
            &members,
        )
        .map_err(|error| vec![slice_refusal(&error, &sites)])?;
        // the fenced VM the comptime path drives: the platform name serves
        // nothing (a world call in a slice refuses at its own install) and
        // the comptime reflection natives ride their reserved module
        let mut registry = ModuleRegistry::new();
        registry.install_platform(Platform::new(ds_lower::platform_name(asts), &[]));
        registry.install_native(COMPTIME_MODULE, ds_vm::comptime::comptime_module());
        let mut vm = Vm::new(registry);
        vm.install_native_module(
            ds_vm::native::BUILTIN_MODULE,
            ds_vm::comptime::fenced_builtin_module(),
        );
        if let Err(error) = vm.install_dsmod(slice.into_module()) {
            return Err(vec![fence_load_refusal(&error, &FenceVoice::Const(&sites))]);
        }
        for &index in level {
            if !run_const_site(
                &sites[index],
                &mut vm,
                module_name,
                analyzed,
                &mut budgets,
                &mut facts,
                &mut diags,
            ) {
                // the pool ran dry at this initializer: the whole
                // evaluation refuses, no further level drives
                break;
            }
        }
        if !diags.is_empty() {
            break;
        }
    }
    drop(guard);
    if !diags.is_empty() {
        return Err(diags);
    }
    Ok(sites
        .iter()
        .filter_map(|site| facts.get(&site.def).map(|fact| (site.def, fact.clone())))
        .collect())
}

/// One site's fenced run inside its dependency level: the answer embeds
/// as the const's value fact on success — the fact every later level's
/// reads substitute — or the refusal names the const.
fn run_const_site(
    site: &ConstSite,
    vm: &mut Vm,
    module_name: &str,
    analyzed: &Analyzed,
    budgets: &mut Budgets,
    facts: &mut ds_check::IdTable<DefId, ds_check::ConstFact>,
    diags: &mut Vec<Diagnostic>,
) -> bool {
    let ty = analyzed.checked.def_types.get(&site.def).copied();
    let charge = budgets.charge();
    if charge == 0 {
        diags.push(const_pool_refusal(site, budgets));
        return false;
    }
    let answer = vm.run_with_budget(module_name, &site.name, &[], charge, budgets.heap_words);
    budgets.spend(charge, vm.last_fuel_left());
    match answer {
        Ok(answer) if answer.as_slice().is_empty() => diags.push(site_refusal(
            site,
            "the initializer answers no word: a unit-typed const carries no value fact, so \
             nothing embeds here",
        )),
        Ok(answer) => match embed(answer.as_slice(), ty, analyzed, vm, EmbedSite::Const) {
            Ok(constant) => match const_fact(&constant) {
                Some(fact) => {
                    facts.insert(site.def, fact);
                },
                None => diags.push(site_refusal(site, &const_fact_refusal(&constant))),
            },
            Err(message) => diags.push(site_refusal(site, &message)),
        },
        Err(ds_vm::Trap::OutOfFuel) => {
            if budgets.pool_cut(charge) {
                // the pool, not the initializer's budget, cut this run
                // off: the whole evaluation refuses at this const
                diags.push(const_pool_refusal(site, budgets));
                return false;
            }
            diags.push(site_refusal(
                site,
                &format!(
                    "the initializer's evaluation ran past its {}-step budget: a pure \
                     initializer's non-terminating loop or recursion never answers on its own",
                    budgets.site_steps
                ),
            ));
        },
        Err(ds_vm::Trap::OutOfHeap { words, cap }) => diags.push(site_refusal(
            site,
            &format!(
                "the initializer's evaluation materialized {words} payload words, past its \
                 {cap}-word object-heap budget: a pure initializer's loop that grows a payload \
                 every iteration allocates without bound"
            ),
        )),
        Err(trap) => diags.push(site_refusal(
            site,
            &format!(
                "the initializer {} — the value a dependent would read does not exist, so the \
                 artifact build refuses",
                trap_text(&trap)
            ),
        )),
    }
    true
}

/// The sites in dependency order: each level holds the sites whose
/// initializer reads only already-solved sites, so lowering one level at
/// a time stages every fact before the site that reads it. A read cycle
/// answers its own diagnostic naming the ring.
fn const_dependency_levels(sites: &[ConstSite]) -> Result<Vec<Vec<usize>>, Diagnostic> {
    let position: HashMap<DefId, usize> = sites
        .iter()
        .enumerate()
        .map(|(index, site)| (site.def, index))
        .collect();
    let mut readers: Vec<Vec<usize>> = vec![Vec::new(); sites.len()];
    let mut pending: Vec<usize> = Vec::with_capacity(sites.len());
    for (index, site) in sites.iter().enumerate() {
        let reads = site.reads.iter().filter(|def| position.contains_key(def));
        let mut count = 0;
        for def in reads {
            readers[position[def]].push(index);
            count += 1;
        }
        pending.push(count);
    }
    let mut ready: Vec<usize> = (0..sites.len())
        .filter(|&index| pending[index] == 0)
        .collect();
    let mut levels = Vec::new();
    let mut solved = 0;
    while !ready.is_empty() {
        let level = std::mem::take(&mut ready);
        for &index in &level {
            solved += 1;
            for &reader in &readers[index] {
                pending[reader] -= 1;
                if pending[reader] == 0 {
                    ready.push(reader);
                }
            }
        }
        levels.push(level);
    }
    if solved < sites.len() {
        return Err(const_cycle_refusal(sites, &position, &pending));
    }
    Ok(levels)
}

/// The refusal of a read cycle: every const still pending reads another
/// still pending, so following the read chain from any of them repeats.
fn const_cycle_refusal(
    sites: &[ConstSite],
    position: &HashMap<DefId, usize>,
    pending: &[usize],
) -> Diagnostic {
    let start = pending
        .iter()
        .position(|count| *count > 0)
        .expect("a pending site starts the ring");
    let mut path: Vec<usize> = Vec::new();
    let mut at = start;
    let ring: &[usize] = loop {
        if let Some(first) = path.iter().position(|&index| index == at) {
            break &path[first..];
        }
        path.push(at);
        at = sites[at]
            .reads
            .iter()
            .filter_map(|def| position.get(def).copied())
            .find(|&index| pending[index] > 0)
            .expect("a pending site reads another pending site");
    };
    let names: Vec<&str> = ring
        .iter()
        .map(|&index| sites[index].name.as_str())
        .collect();
    Diagnostic::error(
        ErrorCode::LinkedConstCycle,
        format!(
            "the exported consts read one another in a cycle ({} -> {}): no dependency order \
             exists, so no value fact embodies them",
            names.join(" -> "),
            names[0]
        ),
    )
    .with_primary(sites[ring[0]].span, "the const's initializer")
    .with_secondary(sites[ring[0]].decl_span, "the exported const")
}

/// One dep-side evaluation site: a `pub` data const of a member file
/// whose initializer is no plain literal and no callable binding.
struct ConstSite {
    def: DefId,
    /// The binding's name — the slice's planned body runs under it.
    name: String,
    /// The binding name's span, the refusals' secondary.
    decl_span: Span,
    /// The initializer's span, the refusals' primary.
    span: Span,
    /// The local consts the initializer reads, in first-read order: the
    /// dependency edges the evaluation's order and cycle check walk.
    reads: Vec<DefId>,
}

/// Every dep-side evaluation site, in declaration order: the exported
/// (`pub`, the dependent-facing tier) immutable data consts defined
/// past the ambient band whose initializer carries no plain literal
/// fact. Callable bindings (a lambda or fn-typed initializer) ride the
/// callable clause; a plain literal's fact stands on its own; private
/// and `pub(pkg)` consts never cross to a dependent, so nothing
/// evaluates for them.
fn collect_const_sites<T>(asts: &[T], analyzed: &Analyzed, ambient_files: usize) -> Vec<ConstSite>
where
    T: std::borrow::Borrow<Ast>,
{
    let mut sites = Vec::new();
    for (index, ast) in asts.iter().enumerate().skip(ambient_files) {
        let res = &analyzed.resolutions[index];
        for item in items_of(std::borrow::Borrow::borrow(ast)) {
            let ItemKind::Local(local) = &item.kind else {
                continue;
            };
            if local.mutable {
                continue;
            }
            let ds_parse::Pattern::Binding { name, .. } = &local.pat else {
                continue;
            };
            if matches!(local.init, Expr::Lambda { .. }) {
                continue; // a callable const rides the callable clause
            }
            if ds_check::ConstFact::of_expr(&local.init).is_some() {
                continue; // plain: the literal is the fact
            }
            let Some(def) = analyzed.package.lookup_value(&name.name) else {
                continue;
            };
            if analyzed.package.def(def).vis != ds_check::Vis::Pub {
                continue; // never dependent-facing, nothing evaluates
            }
            if analyzed
                .checked
                .def_types
                .get(&def)
                .copied()
                .is_some_and(|ty| fn_typed(ty, analyzed))
            {
                continue; // a fn-typed const is a callable binding
            }
            sites.push(ConstSite {
                def,
                name: name.name.clone(),
                decl_span: name.span,
                span: local.init.span(),
                reads: const_reads(&local.init, res, analyzed),
            });
        }
    }
    sites
}

/// Whether a checked type names exactly one fn-signature atom.
fn fn_typed(ty: Ty, analyzed: &Analyzed) -> bool {
    matches!(analyzed.decls.universe.members(ty), [only] if analyzed
        .decls
        .universe
        .atom_decl(*only)
        .is_ok_and(|decl| matches!(decl.kind, ds_check::AtomKind::FnSig(..))))
}

/// The local data consts whose initializer is a plain literal: the fact
/// the slice substitutes for a read. A computed local const outside the
/// site list (a private one) answers no fact, so a read of it keeps the
/// lowering's top-level refusal.
fn local_const_facts(analyzed: &Analyzed) -> ds_check::IdTable<DefId, ds_check::ConstFact> {
    let mut facts = ds_check::IdTable::default();
    for (&def, local) in &analyzed.decls.consts {
        if local.mutable {
            continue;
        }
        if let Some(fact) = ds_check::ConstFact::of_expr(&local.init) {
            facts.insert(def, fact);
        }
    }
    facts
}

/// The local consts one initializer reads, in first-read order: the
/// resolution's own def at each single-segment path use — the same
/// resolution the slice's value walk reads, never a name lookup.
fn const_reads(init: &Expr, res: &ds_check::Resolutions, analyzed: &Analyzed) -> Vec<DefId> {
    let mut reads = Vec::new();
    walk_expr(init, &mut |expr, _| {
        let Expr::Path { path, .. } = expr else {
            return;
        };
        let Some(Res::Def(def)) = path_target(path, res) else {
            return;
        };
        if analyzed.decls.consts.contains_key(def) && !reads.contains(def) {
            reads.push(*def);
        }
    });
    reads
}

/// One embedded answer as the const link fact's own vocabulary: the
/// scalar words and a non-empty homogeneous list over one scalar word —
/// the same vocabulary a plain initializer's literal fact carries. A
/// tuple and an empty list answer `None` (the fact spells no tuple, and
/// an empty list has no element evidence — the literal spelling's own
/// line).
fn const_fact(constant: &ComptimeConst) -> Option<ds_check::ConstFact> {
    let scalar = |constant: &ComptimeConst| -> Option<ds_check::ConstFact> {
        match constant {
            ComptimeConst::Int(value) => Some(ds_check::ConstFact::Int(*value)),
            ComptimeConst::Float(value) => Some(ds_check::ConstFact::Float(*value)),
            ComptimeConst::Bool(value) => Some(ds_check::ConstFact::Bool(*value)),
            ComptimeConst::Str(text) => Some(ds_check::ConstFact::Str(text.clone())),
            ComptimeConst::List(_) | ComptimeConst::Tuple(_) => None,
        }
    };
    match constant {
        ComptimeConst::List(items) => {
            let [first, rest @ ..] = &items[..] else {
                return None;
            };
            let word = std::mem::discriminant(first);
            let mut facts = Vec::with_capacity(items.len());
            facts.push(scalar(first)?);
            for item in rest {
                if std::mem::discriminant(item) != word {
                    return None; // a mixed list spells no single element word
                }
                facts.push(scalar(item)?);
            }
            Some(ds_check::ConstFact::List(facts))
        },
        other => scalar(other),
    }
}

/// One embedded answer outside the const link fact's vocabulary, named
/// by its own shape: the fact's list carries its element's word, so an
/// empty list names none, and a tuple spells no scalar or list fact.
fn const_fact_refusal(constant: &ComptimeConst) -> String {
    let answer = match constant {
        ComptimeConst::List(items) if items.is_empty() => "an empty list carries no element word",
        ComptimeConst::List(_) => "a mixed list spells no single element word",
        ComptimeConst::Tuple(_) => "a tuple answer spells no scalar or list fact",
        ComptimeConst::Int(_)
        | ComptimeConst::Float(_)
        | ComptimeConst::Bool(_)
        | ComptimeConst::Str(_) => "the scalar answer spells no fact",
    };
    format!(
        "the initializer's answer is outside the const fact's vocabulary: the crossing values are \
         int, float, bool, string, and a list over one scalar word of those; {answer}, so nothing \
         embeds here"
    )
}

/// One evaluation site's refusal: the initializer primary, the binding
/// secondary naming the const, the const's own error code.
fn site_refusal(site: &ConstSite, message: &str) -> Diagnostic {
    Diagnostic::error(ErrorCode::LinkedConstEvalRefusal, message.to_owned())
        .with_primary(site.span, "the const's initializer")
        .with_secondary(
            site.decl_span,
            format!("the exported const `{}`", site.name),
        )
}

/// The compile-wide pool's refusal at one comptime call: the per-site
/// budget's own voice with the total fact stated — the call whose steps
/// exhausted what the pool held is the primary, and the whole compile
/// refuses there instead of driving one more site.
fn comptime_pool_refusal(span: Span, budgets: &Budgets) -> Diagnostic {
    Diagnostic::error(
        ErrorCode::ComptimeEvalRefusal,
        format!(
            "the comptime evaluation ran past the compile's {}-step pool: the per-site budget \
             bounds one call at {} steps, the pool bounds the whole compile, and this call \
             exhausted what remained, so the compile refuses here instead of driving one more site",
            budgets.total_steps, budgets.site_steps
        ),
    )
    .with_primary(span, "the comptime call")
}

/// The compile-wide pool's refusal at one exported const: the same
/// voice the initializer's per-site refusal uses, naming this const,
/// the whole evaluation refusing instead of evaluating one more.
fn const_pool_refusal(site: &ConstSite, budgets: &Budgets) -> Diagnostic {
    site_refusal(
        site,
        &format!(
            "the initializer's evaluation ran past the compile's {}-step pool: the per-site \
             budget bounds one initializer at {} steps, the pool bounds the whole evaluation, and \
             this initializer exhausted what remained, so the build refuses here instead of \
             evaluating one more const",
            budgets.total_steps, budgets.site_steps
        ),
    )
}

/// One fenced run's trap, as an evaluation refusal's clause: the deliberate
/// abort carries the message its spelling staged, and the recursion class
/// names the value stack it exhausted rather than the host's own bound, so
/// one source answers one text on every build. Every other class rides the
/// VM's own name; the step budget keeps each caller's own wording.
fn trap_text(trap: &ds_vm::Trap) -> String {
    match trap {
        ds_vm::Trap::Die { message } => format!("called `panic(\"{message}\")`"),
        ds_vm::Trap::StackOverflow { .. } => "overflowed the value stack: a recursion whose \
                                              frames never unwind answers only by overflowing it"
            .to_owned(),
        other => format!("trapped: {other:?}"),
    }
}

/// A slice an initializer does not lower into: the lowering's own span
/// primary when it names one, the first site's initializer otherwise.
fn slice_refusal(error: &ds_lower::LowerError, sites: &[ConstSite]) -> Diagnostic {
    let diagnostic = Diagnostic::error(
        ErrorCode::LinkedConstEvalRefusal,
        format!(
            "an exported const's initializer does not lower inside the evaluation fence: {error}"
        ),
    );
    match error.span() {
        Some(span) if matches!(error, ds_lower::LowerError::FrameTooWide { .. }) => {
            diagnostic.with_primary(span, "the frame that crossed the cap")
        },
        Some(span) => diagnostic.with_primary(span, "outside the evaluation slice's contract"),
        None => diagnostic.with_primary(sites[0].span, "the const's initializer"),
    }
}

/// The world-touching builtin row the fenced table refuses at `index`: its
/// ambient name and the reason the fence's marker carries, or `None` for
/// a row the fence serves. The fenced table is the one source of which
/// rows refuse — the tail truncation it replaces would drop every row
/// appended past the clock rows with it.
fn fenced_builtin_row(index: u32) -> Option<(&'static str, &'static str)> {
    ds_vm::comptime::fenced_builtin_module()
        .get(usize::try_from(index).ok()?)
        .and_then(|row| row.refused.map(|reason| (row.name, reason)))
}

/// The exported const the load error names: the slice plans one body per
/// const under its own name, and the error carries the name of the body
/// whose pool holds the refused reference. A name the slice does not
/// carry falls back to the first site — the load walks the slice's own
/// bodies, so a miss is artifact drift, never a user's.
fn named_site<'a>(sites: &'a [ConstSite], func: &str) -> &'a ConstSite {
    sites
        .iter()
        .find(|site| site.name == func)
        .unwrap_or(&sites[0])
}

/// The function a module build check names: the refusal parks its primary
/// on that body, and the classes refusing the module as a whole answer
/// none.
fn build_error_func(build: &ModuleBuildError) -> Option<&str> {
    match build {
        ModuleBuildError::DuplicateFunction(name) => Some(name),
        ModuleBuildError::PoolTooLarge { func, .. }
        | ModuleBuildError::FrameTooWide { func, .. }
        | ModuleBuildError::BodyDecode { func, .. }
        | ModuleBuildError::FuncfMismatch { func, .. }
        | ModuleBuildError::PoolIndex { func, .. }
        | ModuleBuildError::PoolKind { func, .. }
        | ModuleBuildError::RetSpanLayout { func, .. }
        | ModuleBuildError::ArenaRestoreWithoutMark { func, .. } => Some(func),
        ModuleBuildError::ChainIndex { .. } => None,
    }
}

/// One comptime install refusal in the slice's own spans: the body the load
/// error reached, primary, and the first call site that evaluates it,
/// secondary. A load error naming no body the slice carries parks the
/// primary on that call site alone — the load walks the slice's own bodies,
/// so such a miss is artifact drift rather than a user's call.
fn comptime_refusal(
    code: ErrorCode,
    message: String,
    fns: &[ComptimeFn],
    sites: &[CallSite],
    func: Option<&str>,
) -> Diagnostic {
    let diagnostic = Diagnostic::error(code, message);
    match func.and_then(|name| fns.iter().find(|f| f.name == name)) {
        Some(reached) => diagnostic
            .with_primary(reached.span, "the comptime function")
            .with_secondary(sites[0].span, "evaluated at this comptime call"),
        None => diagnostic.with_primary(sites[0].span, "the comptime call"),
    }
}

/// One fence owner's voice: the wording and the spans the
/// slice-install refusals name — the dep-side const naming the
/// initializer and its binding, the comptime call naming the comptime
/// function the load error reached and the first call site.
enum FenceVoice<'a> {
    /// The dep-side const: the named site's initializer primary, its
    /// binding secondary.
    Const(&'a [ConstSite]),
    /// The comptime call: the slice's own module name (a reference into
    /// that table is no uncarried module), the functions its table carries,
    /// and its call sites.
    Comptime {
        module: &'a str,
        fns: &'a [ComptimeFn],
        sites: &'a [CallSite],
    },
}

impl FenceVoice<'_> {
    /// One world-touching install refusal: the world surface's own
    /// parenthetical in this voice's wording and spans.
    fn world_refusal(&self, func: &str, surface: &str) -> Diagnostic {
        match self {
            FenceVoice::Const(sites) => site_refusal(
                named_site(sites, func),
                &format!(
                    "the initializer calls the world surface ({surface}); the evaluation fence \
                     refuses world-touching calls as compile errors"
                ),
            ),
            FenceVoice::Comptime { fns, sites, .. } => comptime_refusal(
                ErrorCode::ComptimeFenceRefusal,
                format!(
                    "this comptime function calls the world surface ({surface}); the comptime \
                     fence refuses world-touching calls as compile errors"
                ),
                fns,
                sites,
                Some(func),
            ),
        }
    }

    /// The unresolved callee outside the refused builtin rows: the comptime
    /// voice keeps its own arm; the const voice names the const the load
    /// error reached and reads the callee as the plain load error.
    fn unresolved_callee(
        &self,
        func: &str,
        module: &str,
        index: u32,
        error: &LoadError,
    ) -> Diagnostic {
        match self {
            FenceVoice::Const(sites) => site_refusal(
                named_site(sites, func),
                &format!("the evaluation slice does not install: {error:?}"),
            ),
            FenceVoice::Comptime {
                module: slice,
                fns,
                sites,
            } => {
                // a same-module reference is no uncarried module: it names
                // an index the installed table does not hold
                let message = if module == *slice {
                    format!(
                        "the comptime function `{func}` references function index {index}, an \
                         index the comptime slice's own function table does not hold; the slice \
                         plans its whole table at the fence, so the miss is artifact drift"
                    )
                } else {
                    format!(
                        "the comptime function `{func}` calls `{module}`, which the comptime \
                         slice does not carry; a comptime function may call the pure builtins, \
                         other comptime functions, and the helpers the fence admits (a pure or \
                         trap-only row)"
                    )
                };
                comptime_refusal(
                    ErrorCode::ComptimeFenceRefusal,
                    message,
                    fns,
                    sites,
                    Some(func),
                )
            },
        }
    }

    /// The load-error fallback: each voice parks the body the error
    /// names — the const voice the named site's initializer, the comptime
    /// voice the body a module build check names — falling back to the
    /// first site's own span when the error names no body the slice
    /// carries.
    fn install_refusal(&self, error: &LoadError) -> Diagnostic {
        match self {
            FenceVoice::Const(sites) => {
                let named = match error {
                    LoadError::Build(build) => build_error_func(build),
                    _ => None,
                };
                let site = named.map_or(&sites[0], |func| named_site(sites, func));
                Diagnostic::error(
                    ErrorCode::LinkedConstEvalRefusal,
                    format!("the evaluation slice does not install: {error:?}"),
                )
                .with_primary(site.span, "the const's initializer")
            },
            FenceVoice::Comptime { fns, sites, .. } => comptime_refusal(
                ErrorCode::ComptimeEvalRefusal,
                format!("the comptime slice does not install: {error:?}"),
                fns,
                sites,
                match error {
                    LoadError::Build(build) => build_error_func(build),
                    _ => None,
                },
            ),
        }
    }
}

/// The fence and slice-install refusals in one shape: a world call names
/// the capability (or the dropped clock-parking builtin row); anything
/// else the load error — each arm in the voice of the fence that
/// installed the slice.
fn fence_load_refusal(error: &LoadError, voice: &FenceVoice) -> Diagnostic {
    match error {
        LoadError::UnprovidedPlatformOp {
            func, capability, ..
        } => voice.world_refusal(func, &format!("`{capability}`")),
        // the world-touching builtin rows the fenced table refuses: each
        // parks the calling fiber against the clock, the same world
        // refusal the unserved platform ops take
        LoadError::UnresolvedCallee {
            func,
            module,
            index,
        } if *module == ds_vm::native::BUILTIN_MODULE
            && let Some((row, reason)) = fenced_builtin_row(*index) =>
        {
            voice.world_refusal(func, &format!("`{row}`: {reason}"))
        },
        LoadError::UnresolvedCallee {
            func,
            module,
            index,
        } => voice.unresolved_callee(func, module, *index, error),
        other => voice.install_refusal(other),
    }
}

/// One comptime call site: the callee's definition, the call's span, and
/// the argument expressions in parameter order.
struct CallSite {
    def: DefId,
    span: Span,
    args: Vec<Expr>,
}

/// One declared comptime function: its definition, its top-level name
/// (the slice's function-table entry), and its own span for diagnostics.
struct ComptimeFn {
    def: DefId,
    name: String,
    span: Span,
}

/// Every call whose callee is a comptime function, at the positions the
/// runtime module lowers: direct name calls and the UFCS dot form (the
/// receiver stages as the first argument). A comptime function's own
/// body is the evaluator's, not a lowered position — its nested comptime
/// calls are ordinary intra-module calls inside the fenced run, so the
/// walk skips those trees. The callee predicate here — a `decls.fns`
/// row with a comptime parameter — must stay in agreement with
/// [`comptime_functions`]: the fn it rows comptime is a bodied top-level
/// `fn` that collection reaches, a disagreement (a bodiless `fn`
/// signature) refusing at the drive loop.
fn collect_sites<T>(asts: &[T], analyzed: &Analyzed) -> Vec<CallSite>
where
    T: std::borrow::Borrow<Ast>,
{
    let mut sites = Vec::new();
    for (index, ast) in asts.iter().enumerate() {
        let res = &analyzed.resolutions[index];
        for item in items_of(std::borrow::Borrow::borrow(ast)) {
            if is_comptime_declaration(item) {
                continue;
            }
            walk_item(item, &mut |expr: &Expr, _| {
                let Expr::Call {
                    callee, args, span, ..
                } = expr
                else {
                    return;
                };
                let def = match callee.as_ref() {
                    Expr::Path { path, .. } => match path_target(path, res) {
                        Some(Res::Def(def)) => *def,
                        _ => return,
                    },
                    Expr::Field { name, .. } => match res.get(name.span) {
                        Some(Res::Dot(DotRes::Free { func, fed_param })) if *fed_param == 0 => {
                            *func
                        },
                        _ => return,
                    },
                    _ => return,
                };
                let is_comptime = analyzed.decls.fns.get(&def).is_some_and(|sig| {
                    sig.params
                        .iter()
                        .any(|p| matches!(p.mode, ParamMode::Comptime(_)))
                });
                if is_comptime {
                    sites.push(CallSite {
                        def,
                        span: *span,
                        args: args.iter().map(|arg| arg.value.clone()).collect(),
                    });
                }
            });
        }
    }
    sites
}

/// Whether a top-level item is a comptime fn declaration (its body is
/// the evaluator's, never a lowered position).
fn is_comptime_declaration(item: &Item) -> bool {
    let ItemKind::Local(local) = &item.kind else {
        return false;
    };
    let Expr::Lambda { params, .. } = &local.init else {
        return false;
    };
    params
        .iter()
        .any(|p| matches!(p.mode, ParamMode::Comptime(_)))
}

/// The package's declared comptime functions, in declaration order. The
/// collection must stay in agreement with [`collect_sites`]'s callee
/// predicate: one bodied top-level `fn` per signature that rows a
/// comptime parameter, a bodiless `fn` signature refusing at the drive
/// loop.
fn comptime_functions<T>(asts: &[T], analyzed: &Analyzed) -> Vec<ComptimeFn>
where
    T: std::borrow::Borrow<Ast>,
{
    let mut fns = Vec::new();
    for item in asts
        .iter()
        .map(std::borrow::Borrow::<Ast>::borrow)
        .flat_map(items_of)
    {
        let ItemKind::Local(local) = &item.kind else {
            continue;
        };
        let ds_parse::Pattern::Binding { name, .. } = &local.pat else {
            continue;
        };
        let Expr::Lambda { params, .. } = &local.init else {
            continue;
        };
        if !params
            .iter()
            .any(|p| matches!(p.mode, ParamMode::Comptime(_)))
        {
            continue;
        }
        let Some(def) = analyzed.package.lookup_value(&name.name) else {
            continue;
        };
        fns.push(ComptimeFn {
            def,
            name: name.name.clone(),
            span: name.span,
        });
    }
    fns
}

/// The reflection projection: declared atoms and enums to reflection
/// indices, with composite field types rendered as nameable
/// non-traversable entries.
struct Reflection<'a> {
    analyzed: &'a Analyzed,
    /// The VM's reflection table under construction.
    table: Vec<ComptimeType>,
    /// Declared atom to its reflection index.
    atoms: HashMap<TypeId, u8>,
    /// Declared non-generic enum to its reflection index.
    enums: HashMap<DefId, u8>,
    /// Rendered composite spelling to its synthetic index.
    composites: HashMap<String, u8>,
}

/// A reflection registration's refusal: the declaration is missing from
/// the projection's tables, or the table is out of rows — each index
/// rides one u8 word in the natives' answer, so the table caps at 256
/// rows and a package beyond it refuses by its own name, never as a
/// missing entry.
enum ReflectFail {
    Missing,
    Overflow,
}

impl<'a> Reflection<'a> {
    fn new(analyzed: &'a Analyzed) -> Self {
        Self {
            analyzed,
            table: Vec::new(),
            atoms: HashMap::default(),
            enums: HashMap::default(),
            composites: HashMap::default(),
        }
    }

    fn table_mut(&mut self) -> Vec<ComptimeType> {
        std::mem::take(&mut self.table)
    }

    /// The reflection index of a declared atom, registering it (and its
    /// field closure) on first reach.
    fn register_atom(&mut self, atom: TypeId) -> Result<u8, ReflectFail> {
        if let Some(&index) = self.atoms.get(&atom) {
            return Ok(index);
        }
        let decl = self
            .analyzed
            .decls
            .universe
            .atom_decl(atom)
            .map_err(|_| ReflectFail::Missing)?;
        let fields = match &decl.kind {
            ds_check::AtomKind::Struct(fields) => {
                let mut records = Vec::with_capacity(fields.len());
                for field in fields {
                    let type_index = self.register_field_type(&field.ty)?;
                    let tag = match &field.ty {
                        TypeExpr::Atom(id) => self
                            .analyzed
                            .decls
                            .universe
                            .atom_decl(*id)
                            .map(|decl| decl.name.clone())
                            .unwrap_or_default(),
                        _ => String::new(),
                    };
                    records.push(ComptimeField {
                        name: field.name.clone().unwrap_or_default(),
                        type_index,
                        tag,
                    });
                }
                records
            },
            // generic enums (opaque atoms), tags, and structural atoms
            // answer no fields: a generic declaration's fields exist only
            // after substitution (a non-generic enum reaches `register_enum`
            // instead: it owns no atom of its own, its name naming the union
            // of its minted cases)
            _ => Vec::new(),
        };
        let index = self.push(ComptimeType {
            name: decl.name.clone(),
            fields,
        })?;
        self.atoms.insert(atom, index);
        Ok(index)
    }

    /// The reflection index of a declared non-generic enum, registering
    /// one case record per case on first reach: `name` the case's
    /// declared name, `type` its payload — the case's own minted atom
    /// (a minted payload case IS a struct atom, traversable like any
    /// struct; the predeclared `none` atom when the case constructs
    /// bare), `tag` the constructor tag its values carry at runtime
    /// (the case's own name).
    fn register_enum(&mut self, def: DefId) -> Result<u8, ReflectFail> {
        if let Some(&index) = self.enums.get(&def) {
            return Ok(index);
        }
        let cases = self
            .analyzed
            .decls
            .enums
            .get(&def)
            .ok_or(ReflectFail::Missing)?
            .cases
            .clone();
        let mut records = Vec::with_capacity(cases.len());
        for (name, span, payload) in &cases {
            let type_index = match payload {
                ds_parse::EnumPayload::None => self.register_atom(TypeId::NONE)?,
                ds_parse::EnumPayload::Tuple(_) | ds_parse::EnumPayload::Struct(_) => {
                    // a linked enum's minted cases answer through the
                    // foreign name index the install filled — the
                    // package namespace never carries them
                    let case_def = self
                        .analyzed
                        .package
                        .lookup_type(name)
                        .or_else(|| self.analyzed.package.lookup_case(name))
                        .filter(|&d| self.analyzed.package.def(d).span == *span)
                        .or_else(|| self.analyzed.decls.foreign_type(name))
                        .ok_or(ReflectFail::Missing)?;
                    let atom = self
                        .analyzed
                        .decls
                        .atoms
                        .get(&case_def)
                        .copied()
                        .ok_or(ReflectFail::Missing)?;
                    self.register_atom(atom)?
                },
            };
            records.push(ComptimeField {
                name: name.clone(),
                type_index,
                tag: name.clone(),
            });
        }
        let name = self.analyzed.package.def(def).name.clone();
        let index = self.push(ComptimeType {
            name,
            fields: records,
        })?;
        self.enums.insert(def, index);
        Ok(index)
    }

    /// One field's declared type to a reflection index: a bare atom
    /// registers traversably, anything else renders to a nameable
    /// non-traversable entry.
    fn register_field_type(&mut self, ty: &TypeExpr) -> Result<u8, ReflectFail> {
        if let TypeExpr::Atom(id) = ty {
            return self.register_atom(*id);
        }
        let rendered = render_type_expr(ty, self.analyzed);
        if let Some(&index) = self.composites.get(&rendered) {
            return Ok(index);
        }
        let index = self.push(ComptimeType {
            name: rendered.clone(),
            fields: Vec::new(),
        })?;
        self.composites.insert(rendered, index);
        Ok(index)
    }

    /// One staged argument word: the parameter's annotation decides the
    /// shape — `type` stages a declared type's reflection index (the
    /// argument a single type name), one of the four scalar atoms stages
    /// a plain literal of its kind, and anything else has no comptime
    /// staging.
    fn stage(
        &mut self,
        vm: &mut Vm,
        annotation: Option<&ds_parse::Type>,
        arg: &Expr,
    ) -> Result<Value, String> {
        match (annotation, scalar_annotation(annotation)) {
            (Some(ds_parse::Type::TypeKw(_)), _) => self.stage_type(arg).map(Value::Tag),
            (_, Some(kind)) => stage_literal(vm, kind, arg),
            _ => Err(
                "a comptime parameter is annotated `type` or one of the scalar atoms int, float, \
                 bool, string; anything else refuses here"
                    .to_owned(),
            ),
        }
    }

    /// One staged type argument: the reflection index of the single type
    /// name the argument spells (parentheses read through, a pure
    /// spelling of the same form).
    fn stage_type(&mut self, arg: &Expr) -> Result<u8, String> {
        let Expr::Path { path, .. } = unparen(arg) else {
            return Err(
                "a comptime argument names a declared type; anything else (a local, an \
                 application like list[int], a type-typed value) refuses here"
                    .to_owned(),
            );
        };
        let [only] = path.segments.as_slice() else {
            return Err("a comptime argument is one segment".to_owned());
        };
        let file = only.span.file.as_u32() as usize;
        let Some(def) = self
            .analyzed
            .resolutions
            .get(file)
            .and_then(|res| res.get(only.span))
            .and_then(|res| match res {
                Res::Def(def) => Some(*def),
                _ => None,
            })
        else {
            return Err(format!("`{}` does not name a declared type", only.name));
        };
        // A declared type's reflection entry: an atom (structs, tags,
        // generic enums' opaque atoms) or a non-generic enum, which owns
        // no atom of its own — its name names the union of its minted
        // cases, so its entry carries one case record per case.
        let index = if let Some(&atom) = self.analyzed.decls.atoms.get(&def) {
            self.register_atom(atom)
        } else if self.analyzed.decls.enums.get(&def).is_some() {
            self.register_enum(def)
        } else {
            Err(ReflectFail::Missing)
        };
        index.map_err(|fail| match fail {
            ReflectFail::Missing => format!("`{}` has no reflection entry", only.name),
            ReflectFail::Overflow => "the comptime reflection table caps at 256 rows (its indices \
                                      ride one u8 word): a package with more distinct reflected \
                                      types refuses here"
                .to_owned(),
        })
    }

    fn push(&mut self, entry: ComptimeType) -> Result<u8, ReflectFail> {
        // The natives read each index as one u8 word, so the table caps
        // at 256 rows; row 257 refuses by its own name instead of
        // surfacing as a missing entry.
        let index = u8::try_from(self.table.len()).map_err(|_| ReflectFail::Overflow)?;
        self.table.push(entry);
        Ok(index)
    }
}

/// The expression inside any parentheses around it: a parenthesized
/// spelling of a staged form is the same form, so both staging doors read
/// through it. Nested parens flatten; the wrapped shape keeps its own
/// staging rule.
fn unparen(mut expr: &Expr) -> &Expr {
    while let Expr::Paren { inner, .. } = expr {
        expr = inner;
    }
    expr
}

/// The scalar kind one comptime parameter's annotation names, when it
/// names one of the four atoms the evaluator stages as a literal word.
enum ScalarKind {
    Int,
    Float,
    Bool,
    Str,
}

/// The scalar annotation of a comptime parameter: a bare one-segment
/// path naming one of the four scalar atoms (the checker's declaration
/// gate admits exactly these beside `type`).
fn scalar_annotation(annotation: Option<&ds_parse::Type>) -> Option<ScalarKind> {
    let ds_parse::Type::Path { path, args, .. } = annotation? else {
        return None;
    };
    if !args.is_empty() || path.segments.len() != 1 {
        return None;
    }
    match path.segments[0].name.as_str() {
        "int" => Some(ScalarKind::Int),
        "float" => Some(ScalarKind::Float),
        "bool" => Some(ScalarKind::Bool),
        "string" => Some(ScalarKind::Str),
        _ => None,
    }
}

/// One plain scalar literal staged as its word, a string interning into
/// the VM's root heap (the host-facing staging discipline). Parentheses
/// read through: a plain literal in parens stages as the same literal.
/// A string literal is its own text whether raw or escaped, and a
/// leading minus over a directly-spelled numeric literal folds into its
/// word.
fn stage_literal(vm: &mut Vm, kind: ScalarKind, arg: &Expr) -> Result<Value, String> {
    const SHAPE: &str = "a scalar comptime parameter takes a plain literal of its annotation; \
                         anything else (a name, an interpolated or suffixed literal) refuses here";
    match (kind, unparen(arg)) {
        (ScalarKind::Int, arg) => staged_int(arg)
            .map(Value::I64)
            .ok_or_else(|| SHAPE.to_owned()),
        (ScalarKind::Float, arg) => staged_float(arg)
            .map(Value::F64)
            .ok_or_else(|| SHAPE.to_owned()),
        (
            ScalarKind::Bool,
            Expr::Literal {
                lit: ds_parse::Literal::Bool(word),
                ..
            },
        ) => Ok(Value::Bool(*word)),
        (ScalarKind::Str, Expr::Str { parts, .. }) => {
            let mut text = String::new();
            for part in parts {
                match part {
                    StrPart::Text { text: chunk, .. } => text.push_str(chunk),
                    _ => return Err(SHAPE.to_owned()),
                }
            }
            Ok(vm.intern_str(&text))
        },
        (ScalarKind::Str, Expr::RawStr { text, .. }) => Ok(vm.intern_str(text)),
        _ => Err(SHAPE.to_owned()),
    }
}

/// One integer argument's word: a directly-spelled literal, or a leading
/// minus over one with the sign folded into the range read.
fn staged_int(arg: &Expr) -> Option<i64> {
    match arg {
        Expr::Literal {
            lit: ds_parse::Literal::Int { suffix, text },
            ..
        } if suffix.is_empty() => parse_int_word(text, false),
        Expr::Unary {
            op: ds_parse::UnaryOp::Neg,
            expr,
            ..
        } => match &**expr {
            Expr::Literal {
                lit: ds_parse::Literal::Int { suffix, text },
                ..
            } if suffix.is_empty() => parse_int_word(text, true),
            _ => None,
        },
        _ => None,
    }
}

/// One float argument's word: a directly-spelled literal, or a leading
/// minus over one.
fn staged_float(arg: &Expr) -> Option<f64> {
    match arg {
        Expr::Literal {
            lit: ds_parse::Literal::Float { suffix, text },
            ..
        } if suffix.is_empty() => text.parse().ok(),
        Expr::Unary {
            op: ds_parse::UnaryOp::Neg,
            expr,
            ..
        } => match &**expr {
            Expr::Literal {
                lit: ds_parse::Literal::Float { suffix, text },
                ..
            } if suffix.is_empty() => text.parse::<f64>().ok().map(|word| -word),
            _ => None,
        },
        _ => None,
    }
}

/// One integer literal's raw digit text (radix prefix kept, separators
/// already stripped by the parser) to the integer word it denotes, with
/// the written sign folded into the range: a leading minus admits the
/// `i64::MIN` magnitude the bare spelling refuses. The grammar admits
/// the uppercase radix spellings beside the lowercase ones, so both
/// stage as the same word.
fn parse_int_word(text: &str, negative: bool) -> Option<i64> {
    let (radix, digits) = match text.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, &text[2..]),
        [b'0', b'b' | b'B', ..] => (2, &text[2..]),
        [b'0', b'o' | b'O', ..] => (8, &text[2..]),
        _ => (10, text),
    };
    let magnitude = u64::from_str_radix(digits, radix).ok()?;
    if negative {
        // the minimum magnitude alone negates in range
        if magnitude == 1u64 << 63 {
            return Some(i64::MIN);
        }
        return i64::try_from(magnitude).ok().map(|word| -word);
    }
    i64::try_from(magnitude).ok()
}

/// One NaN answer's refusal: the embed spells floats as text, and the
/// text carries no sign or payload bits, while the runtime's own float
/// arithmetic answers the platform's NaN bits — under bit-structural
/// equality the embedded value would compare differently from the same
/// computation at run, so the answer refuses instead of embedding a
/// value the source cannot reproduce.
fn nan_answer_refusal() -> String {
    "a NaN answer does not embed: the embed spells floats as text, and the text carries no NaN \
     sign or payload bits, while the runtime's own arithmetic answers the platform's NaN bits, so \
     the embedded value would compare differently from the same computation at run; compute the \
     NaN at run instead"
        .to_owned()
}

/// The embeddable answer vocabulary, the clause every embed refusal's
/// tail names.
const EMBEDDABLE: &str = "the embeddable answers are int, float, bool, string, a list over \
                          embeddable elements, and a tuple over embeddable scalars";

/// The evaluation site an embed answer lands at: the voice the embed
/// refusals answer in — the comptime call naming its call machinery, the
/// dep const naming its initializer — over the same gates and the same
/// vocabulary. One wording source, both paths.
#[derive(Clone, Copy)]
enum EmbedSite {
    /// The comptime call: the answer embeds at the call over the call's
    /// checked type.
    Call,
    /// The dep-side const: the answer embeds at the initializer over the
    /// const's checked type.
    Const,
}

impl EmbedSite {
    /// Where the answer embeds.
    fn at(self) -> &'static str {
        match self {
            Self::Call => "at the call",
            Self::Const => "at the initializer",
        }
    }

    /// The checked type clause the gate read: the rendered type named in
    /// this voice, or the site's own type line when no type crossed.
    fn checked_type(self, rendered: Option<String>) -> String {
        match self {
            Self::Call => rendered.map_or_else(
                || "the call's own type".to_owned(),
                |ty| format!("the call's checked type `{ty}`"),
            ),
            Self::Const => rendered.map_or_else(
                || "the const's own type".to_owned(),
                |ty| format!("the const's checked type `{ty}`"),
            ),
        }
    }

    /// The vocabulary line's answering clause: this site's own answerer.
    fn vocabulary(self) -> String {
        let answerer = match self {
            Self::Call => "a comptime function answering anything else refuses here",
            Self::Const => "an initializer answering anything else refuses here",
        };
        format!("{EMBEDDABLE}; {answerer}")
    }
}

/// One embedded answer: the embeddable results are the scalar atoms,
/// string, a list over embeddable elements, and a tuple over embeddable
/// scalars (each staged at the site as the literal a user would have
/// written). Every answer embeds over the site's own checked type — a
/// scalar answer whose site checks as anything wider (a tuple, a unit,
/// a wider union) refuses here, never the lowering, and a multi-word
/// answer embeds only as a tuple whose arity and element types match
/// the site's checked tuple element for element. The refusals answer
/// in the site's own voice ([`EmbedSite`]).
fn embed(
    words: &[Value],
    call_ty: Option<Ty>,
    analyzed: &Analyzed,
    vm: &Vm,
    site: EmbedSite,
) -> Result<ComptimeConst, String> {
    if words.len() > 1 {
        return embed_tuple(words, call_ty, analyzed, vm, site);
    }
    let value = words
        .first()
        .copied()
        .expect("a drive answer carries a word");
    match value {
        Value::I64(word) => {
            gate_scalar_answer(call_ty, "int", analyzed, site)?;
            Ok(ComptimeConst::Int(word))
        },
        Value::F64(word) => {
            if word.is_nan() {
                return Err(nan_answer_refusal());
            }
            gate_scalar_answer(call_ty, "float", analyzed, site)?;
            Ok(ComptimeConst::Float(word))
        },
        Value::Bool(word) => {
            gate_scalar_answer(call_ty, "bool", analyzed, site)?;
            Ok(ComptimeConst::Bool(word))
        },
        Value::Ref(word) => {
            let objects = vm.objects();
            if let Ok((elems, stride)) = objects.list_parts(word.id()) {
                return embed_list(elems, stride, call_ty, analyzed, objects, site);
            }
            let text = objects
                .str_at(word.id())
                .map_err(|_| "the answer is not a string".to_owned())?;
            gate_scalar_answer(call_ty, "string", analyzed, site)?;
            Ok(ComptimeConst::Str(text.to_owned()))
        },
        Value::Tag(_) | Value::Fn(_) | Value::Arena(_) => Err(site.vocabulary()),
    }
}

/// One scalar answer's gate: the site's checked type must be exactly the
/// scalar atom the answer is, so a wider return (a tuple's head word, a
/// unit word) refuses at the embed instead of recording a truncated
/// answer the runtime lowering cannot stage.
fn gate_scalar_answer(
    call_ty: Option<Ty>,
    atom: &str,
    analyzed: &Analyzed,
    site: EmbedSite,
) -> Result<(), String> {
    let names = |ty: Ty| -> Option<String> {
        let members = analyzed.decls.universe.members(ty);
        match members {
            [only] => analyzed
                .decls
                .universe
                .atom_decl(*only)
                .ok()
                .map(|decl| decl.name.clone()),
            _ => None,
        }
    };
    let spelled = call_ty.and_then(names);
    match spelled.as_deref() {
        Some(name) if name == atom => Ok(()),
        _ => {
            let rendered = call_ty.map(|ty| analyzed.decls.universe.render(ty));
            let where_ = site.checked_type(rendered);
            Err(format!(
                "a scalar answer embeds only over its own scalar type {}; {where_} is wider, so \
                 the scalar's word does not embed there — {}",
                site.at(),
                site.vocabulary(),
            ))
        },
    }
}

/// One tuple element's own atom name: the elements of a solved tuple type
/// are single atoms (solving distributes products over unions
/// element-wise), so the per-element gate reads the atom's declaration
/// directly.
fn tuple_elem_name(elem: TypeId, analyzed: &Analyzed) -> Option<String> {
    analyzed
        .decls
        .universe
        .atom_decl(elem)
        .ok()
        .map(|decl| decl.name.clone())
}

/// One multi-word answer: embeddable only as a tuple over the four
/// scalar atoms, the site's own checked type a tuple of the same arity
/// with each element gated against its position's element type word for
/// word — the runtime lowering stages the tuple literal a user would
/// have written from exactly these facts.
fn embed_tuple(
    words: &[Value],
    call_ty: Option<Ty>,
    analyzed: &Analyzed,
    vm: &Vm,
    site: EmbedSite,
) -> Result<ComptimeConst, String> {
    let rendered = call_ty.map(|ty| analyzed.decls.universe.render(ty));
    let elems = call_ty.and_then(|ty| {
        let [only] = analyzed.decls.universe.members(ty) else {
            return None;
        };
        match analyzed
            .decls
            .universe
            .atom_decl(*only)
            .map(|decl| decl.kind.clone())
        {
            Ok(ds_check::AtomKind::Tuple(elems)) => Some(elems),
            _ => None,
        }
    });
    let Some(elems) = elems else {
        let where_ = site.checked_type(rendered);
        return Err(format!(
            "a multi-word answer embeds only as a tuple over scalars {}; {where_} is not a tuple \
             type — {}",
            site.at(),
            site.vocabulary(),
        ));
    };
    if elems.len() != words.len() {
        let where_ = site.checked_type(rendered);
        let at = site.at();
        let vocabulary = site.vocabulary();
        return Err(format!(
            "a multi-word answer embeds only as a tuple of the same arity {at}; {where_} takes \
             {elems_len} element(s), the answer carries {words_len} — {vocabulary}",
            elems_len = elems.len(),
            words_len = words.len(),
        ));
    }
    let mut items = Vec::with_capacity(words.len());
    for (word, elem) in words.iter().zip(&elems) {
        let name = tuple_elem_name(*elem, analyzed);
        let item = match (word, name.as_deref()) {
            (Value::I64(word), Some("int")) => ComptimeConst::Int(*word),
            (Value::F64(word), Some("float")) => {
                if word.is_nan() {
                    return Err(nan_answer_refusal());
                }
                ComptimeConst::Float(*word)
            },
            (Value::Bool(word), Some("bool")) => ComptimeConst::Bool(*word),
            (Value::Ref(word), Some("string")) => ComptimeConst::Str(
                vm.objects()
                    .str_at(word.id())
                    .map_err(|_| "the answer is not a string".to_owned())?
                    .to_owned(),
            ),
            _ => {
                let where_ = site.checked_type(rendered);
                return Err(format!(
                    "a tuple answer embeds one scalar per element over its own element type {}; \
                     {where_} names an element the answer's word does not match — {}",
                    site.at(),
                    site.vocabulary(),
                ));
            },
        };
        items.push(item);
    }
    Ok(ComptimeConst::Tuple(items))
}

/// One list answer: embeddable when every element is one embeddable word
/// and the site's own checked type is the list application (the runtime
/// lowering stages each element literal from that type's argument, so
/// the gate refusing here is what keeps the embed inside the literal
/// vocabulary).
fn embed_list(
    elems: &[Value],
    stride: usize,
    call_ty: Option<Ty>,
    analyzed: &Analyzed,
    objects: &ds_vm::object::Objects,
    site: EmbedSite,
) -> Result<ComptimeConst, String> {
    if stride > 1 {
        return Err(
            "a list answer embeds one embeddable word per element; a multi-word element (a \
             record, a tuple) refuses here"
                .to_owned(),
        );
    }
    let is_list_application = call_ty.is_some_and(|ty| {
        analyzed
            .decls
            .universe
            .members(ty)
            .first()
            .is_some_and(|&atom| {
                matches!(
                    analyzed.decls.universe.atom_decl(atom).map(|decl| &decl.kind),
                    Ok(ds_check::AtomKind::Apply(_, args)) if args.len() == 1
                )
            })
    });
    if !is_list_application {
        return Err(match site {
            EmbedSite::Call => "a list answer embeds over the call's own list type; a comptime \
                                function answering a list through a wider return type refuses here"
                .to_owned(),
            EmbedSite::Const => "a list answer embeds over the const's own list type; an \
                                 initializer answering a list through a wider declared type \
                                 refuses here"
                .to_owned(),
        });
    }
    let mut items = Vec::with_capacity(elems.len());
    for elem in elems {
        items.push(match elem {
            Value::I64(word) => ComptimeConst::Int(*word),
            Value::F64(word) => {
                if word.is_nan() {
                    return Err(nan_answer_refusal());
                }
                ComptimeConst::Float(*word)
            },
            Value::Bool(word) => ComptimeConst::Bool(*word),
            Value::Ref(word) => ComptimeConst::Str(
                objects
                    .str_at(word.id())
                    .map_err(|_| {
                        "the embeddable list elements are int, float, bool, and string".to_owned()
                    })?
                    .to_owned(),
            ),
            Value::Tag(_) | Value::Fn(_) | Value::Arena(_) => {
                return Err(
                    "the embeddable list elements are int, float, bool, and string; anything else \
                     refuses here"
                        .to_owned(),
                );
            },
        });
    }
    Ok(ComptimeConst::List(items))
}

/// A checker type expression rendered to its source-shaped spelling (the
/// `type_name` answer for composite field types).
fn render_type_expr(ty: &TypeExpr, analyzed: &Analyzed) -> String {
    let atom = |id: &TypeId| {
        analyzed
            .decls
            .universe
            .atom_decl(*id)
            .map_or_else(|_| "?".to_owned(), |decl| decl.name.clone())
    };
    match ty {
        TypeExpr::Atom(id) => atom(id),
        TypeExpr::Trait(id) => analyzed
            .decls
            .universe
            .trait_decl(*id)
            .map_or_else(|_| "?".to_owned(), |decl| decl.name.clone()),
        TypeExpr::Not(id) => format!(
            "~{}",
            analyzed
                .decls
                .universe
                .trait_decl(*id)
                .map_or_else(|_| "?".to_owned(), |decl| decl.name.clone())
        ),
        TypeExpr::Union(a, b) => {
            format!(
                "{} | {}",
                render_type_expr(a, analyzed),
                render_type_expr(b, analyzed)
            )
        },
        TypeExpr::Inter(a, b) => {
            format!(
                "{} & {}",
                render_type_expr(a, analyzed),
                render_type_expr(b, analyzed)
            )
        },
        TypeExpr::Diff(a, b) => {
            format!(
                "{} - {}",
                render_type_expr(a, analyzed),
                render_type_expr(b, analyzed)
            )
        },
        TypeExpr::Tuple(elements) => {
            let rendered: Vec<_> = elements
                .iter()
                .map(|element| render_type_expr(element, analyzed))
                .collect();
            format!("({})", rendered.join(", "))
        },
        TypeExpr::Empty => "empty".to_owned(),
    }
}

/// One block's statements and tail, then each expression node in
/// evaluation-relevant position: the walk reaches every place a call can
/// appear, so the evaluator's site collection and any future comptime
/// marking share one traversal.
fn walk_block(block: &BlockExpr, go: &mut dyn FnMut(&Expr, bool)) {
    for stmt in &block.stmts {
        walk_stmt(stmt, go);
    }
}

fn walk_stmt(stmt: &Stmt, go: &mut dyn FnMut(&Expr, bool)) {
    match &stmt.kind {
        StmtKind::Local(local) => walk_expr_in(&local.init, go, false),
        StmtKind::Fn(f) => {
            if let Some(body) = &f.body {
                walk_block(body, go);
            }
        },
        StmtKind::Expr(expr) => walk_expr_in(expr, go, false),
    }
}

fn walk_item(item: &Item, go: &mut dyn FnMut(&Expr, bool)) {
    match &item.kind {
        ItemKind::Local(local) => walk_expr_in(&local.init, go, false),
        // a deinit block is an ordinary body at a runtime position: a
        // comptime call inside it embeds its answer there like any other
        ItemKind::Struct(decl) => {
            for member in &decl.members {
                if let ds_parse::StructMember::Deinit { body, .. } = member {
                    walk_block(body, go);
                }
            }
        },
        ItemKind::Impl(imp) => {
            for f in &imp.fns {
                walk_fn(f, go);
            }
        },
        ItemKind::Trait(t) => {
            for member in &t.members {
                if let TraitMember::Fn(f) = member {
                    walk_fn(f, go);
                }
            }
        },
        _ => {},
    }
}

fn walk_fn(f: &FnDecl, go: &mut dyn FnMut(&Expr, bool)) {
    if let Some(body) = &f.body {
        walk_block(body, go);
    }
}

fn items_of(ast: &Ast) -> impl Iterator<Item = &Item> {
    ast.blocks.iter().flat_map(|block| block.items.iter())
}

/// The pre-order expression walk. `go` receives the node and whether
/// the node IS a call's direct callee spelling — that reach routes
/// through the call's own door, never as a standalone one; every other
/// node walks with the flag false.
fn walk_expr(expr: &Expr, go: &mut dyn FnMut(&Expr, bool)) {
    walk_expr_in(expr, go, false);
}

fn walk_expr_in(expr: &Expr, go: &mut dyn FnMut(&Expr, bool), in_callee: bool) {
    go(expr, in_callee);
    match expr {
        Expr::Literal { .. }
        | Expr::RawStr { .. }
        | Expr::Path { .. }
        | Expr::FnType { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        // a conversion placeholder holds nothing to visit
        | Expr::Invalid(_) => {},
        Expr::Str { parts, .. } => {
            for part in parts {
                match part {
                    StrPart::Text { .. } | StrPart::Ident { .. } => {},
                    StrPart::Expr { expr, .. } => walk_expr_in(expr, go, false),
                }
            }
        },
        Expr::Lambda { params, body, .. } => {
            for param in params {
                if let Some(default) = &param.default {
                    walk_expr_in(default, go, false);
                }
            }
            walk_expr_in(body, go, false);
        },
        Expr::Struct { fields, .. } => {
            for (_, value) in fields {
                if let Some(value) = value {
                    walk_expr_in(value, go, false);
                }
            }
        },
        Expr::Tuple { items, .. } | Expr::List { items, .. } => {
            for item in items {
                walk_expr(item, go);
            }
        },
        Expr::Paren { inner, .. } | Expr::Try { expr: inner, .. } => {
            walk_expr_in(inner, go, false);
        },
        Expr::Call {
            callee,
            args,
            trailing,
            ..
        } => {
            walk_expr_in(callee, go, true);
            walk_args_in(args, go);
            if let Some(block) = trailing {
                walk_expr_in(block, go, false);
            }
        },
        Expr::Field { recv, .. } => walk_expr_in(recv, go, false),
        Expr::FieldKey { recv, name, .. } => {
            walk_expr_in(recv, go, false);
            walk_expr_in(name, go, false);
        },
        Expr::Index { recv, index, .. } => {
            walk_expr_in(recv, go, false);
            walk_expr_in(index, go, false);
        },
        Expr::MapApply { key, value, .. } => {
            walk_expr_in(key, go, false);
            walk_expr_in(value, go, false);
        },
        Expr::Unary { expr, .. } | Expr::Is { expr, .. } => walk_expr_in(expr, go, false),
        Expr::Binary { left, right, .. } | Expr::Assign { left, right, .. } => {
            walk_expr_in(left, go, false);
            walk_expr_in(right, go, false);
        },
        Expr::Range { start, end, .. } => {
            walk_expr_in(start, go, false);
            walk_expr_in(end, go, false);
        },
        Expr::If {
            cond, then, else_, ..
        } => {
            walk_expr_in(cond, go, false);
            walk_block(then, go);
            if let Some(else_) = else_ {
                walk_expr_in(else_, go, false);
            }
        },
        Expr::Match {
            scrutinee, arms, ..
        } => {
            walk_expr_in(scrutinee, go, false);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    walk_expr_in(guard, go, false);
                }
                walk_expr_in(&arm.body, go, false);
            }
        },
        Expr::While { cond, body, .. } => {
            walk_expr_in(cond, go, false);
            walk_block(body, go);
        },
        Expr::For { iter, body, .. } => {
            walk_expr_in(iter, go, false);
            walk_expr_in(body, go, false);
        },
        Expr::Return { expr, .. } => {
            if let Some(expr) = expr {
                walk_expr_in(expr, go, false);
            }
        },
        Expr::Nursery { body, .. } | Expr::Spawn { body, .. } | Expr::Defer { body, .. } => {
            walk_block(body, go);
        },
        Expr::Block(block) => walk_block(block, go),
    }
}

fn walk_args_in(args: &[CallArg], go: &mut dyn FnMut(&Expr, bool)) {
    for arg in args {
        walk_expr_in(&arg.value, go, false);
    }
}

/// A path's target resolution, when the path is a single name.
fn path_target<'r>(path: &Path, res: &'r ds_check::Resolutions) -> Option<&'r Res> {
    let [only] = path.segments.as_slice() else {
        return None;
    };
    res.get(only.span)
}

#[cfg(test)]
mod tests {
    use ds_check::{DefId, Effect, EffectRow};
    use ds_diag::{ErrorCode, Files, Span};
    use ds_vm::loader::LoadError;

    use crate::{
        CallSite, ComptimeFn, ConstSite, FenceVoice, admission::row_admits,
        const_dependency_levels, fence_load_refusal,
    };

    /// The fence's row predicate: a pure row
    /// and a row of `trap` alone admit — the over-approximation the
    /// effects pass rows onto unsolved-type trapping operators (string
    /// concat included) fences nothing — while every other row refuses:
    /// each effect alone, and each beside `trap` (a world row keeps its
    /// refusal whatever `trap` rides with it).
    #[test]
    fn the_fence_admits_pure_and_trap_only_rows() {
        assert!(row_admits(EffectRow::PURE));
        assert!(row_admits(EffectRow::of(Effect::Trap)));
        assert!(!row_admits(EffectRow::of(Effect::World)));
        assert!(!row_admits(EffectRow::of(Effect::Error)));
        assert!(!row_admits(EffectRow::of(Effect::Cancel)));
        assert!(!row_admits(EffectRow::of(Effect::Discontinue)));
        assert!(!row_admits(
            EffectRow::of(Effect::Trap) | EffectRow::of(Effect::World)
        ));
        assert!(!row_admits(
            EffectRow::of(Effect::Trap) | EffectRow::of(Effect::Error)
        ));
        assert!(!row_admits(
            EffectRow::of(Effect::World) | EffectRow::of(Effect::Cancel)
        ));
    }

    /// The fenced builtin table refuses the clock rows alone and serves
    /// every other row at its own index: a truncated table would also drop
    /// the rows appended after the clock rows, so a pure builtin call in a
    /// comptime body would refuse as an unresolved module.
    #[test]
    fn the_fenced_builtin_table_refuses_the_clock_rows_alone() {
        let runtime = ds_vm::native::builtin_module();
        let fenced = ds_vm::comptime::fenced_builtin_module();
        assert_eq!(fenced.len(), runtime.len(), "every row keeps its index");
        for (index, (row, served)) in fenced.iter().zip(&runtime).enumerate() {
            assert_eq!(row.name, served.name, "row {index} keeps its name");
            let refused = [
                ds_vm::native::BUILTIN_TIMEOUT,
                ds_vm::native::BUILTIN_CHAN_SEND_DEADLINE,
                ds_vm::native::BUILTIN_CHAN_RECV_DEADLINE,
            ]
            .contains(&u32::try_from(index).expect("a row index fits u32"));
            assert_eq!(
                row.refused.is_some(),
                refused,
                "row {index} `{}` is refused exactly when it is a clock row",
                row.name
            );
        }
    }

    /// The evaluation's read order: one level per read step, so every
    /// fact a level's initializers read is solved before it lowers, and a
    /// read ring refuses by its own code naming the ring.
    #[test]
    fn the_const_read_order_levels_and_refuses_rings() {
        let mut files = Files::new();
        let file = files.add_source("m.ds", "pub const a = 0 pub const b = 0 pub const c = 0");
        let site = |index: u32, name: &str, reads: Vec<DefId>| ConstSite {
            def: DefId::from_raw(index),
            name: name.to_owned(),
            decl_span: Span::new(file, 1, 2),
            span: Span::new(file, 3, 4),
            reads,
        };
        let chain = [
            site(0, "c", Vec::new()),
            site(1, "b", vec![DefId::from_raw(0)]),
            site(2, "a", vec![DefId::from_raw(1)]),
        ];
        assert_eq!(
            const_dependency_levels(&chain).expect("an acyclic read chain orders"),
            vec![vec![0], vec![1], vec![2]],
            "one level per read step"
        );
        let ring = [
            site(0, "a", vec![DefId::from_raw(1)]),
            site(1, "b", vec![DefId::from_raw(0)]),
        ];
        let refusal = const_dependency_levels(&ring).expect_err("a read ring refuses");
        assert_eq!(refusal.code.as_str(), "DS2062");
        assert!(
            refusal.message.contains("a -> b -> a"),
            "the refusal names the ring: {}",
            refusal.message
        );
    }

    /// One install refusal over a package of several owners points at the
    /// owner the load error names — the body whose pool holds the refused
    /// reference — with its call site as the secondary, never at the first
    /// owner the slice happens to carry.
    #[test]
    fn an_install_refusal_points_at_the_owner_the_error_reached() {
        let mut files = Files::new();
        let file = files.add_source("m.ds", "fn first () -> () { } fn second () -> () { }");
        let call = Span::new(file, 40, 41);
        let fns = [
            ComptimeFn {
                def: DefId::from_raw(0),
                name: "first".to_owned(),
                span: Span::new(file, 3, 8),
            },
            ComptimeFn {
                def: DefId::from_raw(1),
                name: "second".to_owned(),
                span: Span::new(file, 25, 31),
            },
        ];
        let sites = [CallSite {
            def: DefId::from_raw(1),
            span: call,
            args: Vec::new(),
        }];
        let error = LoadError::UnresolvedCallee {
            func: "second".to_owned(),
            module: "@std/io".to_owned(),
            index: 0,
        };
        let voice = FenceVoice::Comptime {
            module: "m",
            fns: &fns,
            sites: &sites,
        };
        let diagnostic = fence_load_refusal(&error, &voice);
        assert_eq!(diagnostic.code.as_str(), "DS2033");
        assert_eq!(
            diagnostic.labels[0].span, fns[1].span,
            "the reached function"
        );
        assert_eq!(diagnostic.labels[1].span, call, "its call site");
        assert!(
            diagnostic
                .message
                .contains("which the comptime slice does not carry"),
            "a foreign module miss names the uncarried module: {}",
            diagnostic.message
        );

        // the slice's own module is no uncarried module: an index past its
        // own table words the miss as that table's
        let own = LoadError::UnresolvedCallee {
            func: "second".to_owned(),
            module: "m".to_owned(),
            index: 9,
        };
        let diagnostic = fence_load_refusal(&own, &voice);
        assert_eq!(diagnostic.code.as_str(), "DS2033");
        assert_eq!(diagnostic.labels[0].span, fns[1].span);
        assert_eq!(diagnostic.labels[1].span, call);
        assert!(
            diagnostic.message.contains("references function index 9")
                && diagnostic
                    .message
                    .contains("own function table does not hold"),
            "a same-module miss names the index the table lacks: {}",
            diagnostic.message
        );
        assert!(
            !diagnostic.message.contains("does not carry"),
            "a same-module miss names no uncarried module: {}",
            diagnostic.message
        );

        // a name the slice carries no body for parks the primary on the call
        // site alone, labelled as the span it is
        let unnamed = LoadError::UnresolvedCallee {
            func: "third".to_owned(),
            module: "@std/io".to_owned(),
            index: 0,
        };
        let diagnostic = fence_load_refusal(&unnamed, &voice);
        assert_eq!(diagnostic.labels.len(), 1, "one span, one label");
        assert_eq!(diagnostic.labels[0].span, call);
        assert_eq!(diagnostic.labels[0].label, "the comptime call");

        // the load-error fallback carries the pair too: a module build check
        // names the body it refused
        let build = LoadError::Build(ds_vm::ModuleBuildError::FrameTooWide {
            func: "second".to_owned(),
            slots: 300,
        });
        let diagnostic = fence_load_refusal(&build, &voice);
        assert_eq!(diagnostic.code.as_str(), "DS2034");
        assert_eq!(
            diagnostic.labels[0].span, fns[1].span,
            "the refused function"
        );
        assert_eq!(diagnostic.labels[1].span, call, "its call site");

        let consts = [
            ConstSite {
                def: DefId::from_raw(2),
                name: "seed".to_owned(),
                decl_span: Span::new(file, 50, 54),
                span: Span::new(file, 57, 58),
                reads: Vec::new(),
            },
            ConstSite {
                def: DefId::from_raw(3),
                name: "step".to_owned(),
                decl_span: Span::new(file, 60, 64),
                span: Span::new(file, 67, 68),
                reads: Vec::new(),
            },
        ];
        let error = LoadError::UnresolvedCallee {
            func: "step".to_owned(),
            module: "@std/io".to_owned(),
            index: 0,
        };
        let diagnostic = fence_load_refusal(&error, &FenceVoice::Const(&consts));
        assert_eq!(diagnostic.code, ErrorCode::LinkedConstEvalRefusal);
        assert_eq!(
            diagnostic.labels[0].span, consts[1].span,
            "the reached const"
        );
        assert_eq!(diagnostic.labels[1].span, consts[1].decl_span);

        // the const voice's own load-error fallback parks the named const's
        // initializer too: a module build check names the body it refused,
        // never the first const the slice happens to carry
        let build = LoadError::Build(ds_vm::ModuleBuildError::FrameTooWide {
            func: "step".to_owned(),
            slots: 300,
        });
        let diagnostic = fence_load_refusal(&build, &FenceVoice::Const(&consts));
        assert_eq!(diagnostic.code, ErrorCode::LinkedConstEvalRefusal);
        assert_eq!(
            diagnostic.labels[0].span, consts[1].span,
            "the refused const's initializer"
        );
        assert_eq!(diagnostic.labels[0].label, "the const's initializer");
    }
}
