//! The runtime-pair demand walk: the trait-method demands one generic body stages evidence words
//! for, collected over the body tree.

use super::{discover::loop_copy_count, *};

pub(crate) fn runtime_pairs(
    analyzed: &Analyzed,
    res: &Resolutions,
    replay: Option<&ReplayBody>,
    bounds: &HashMap<String, HashSet<TraitId>>,
    body: &Expr,
    demands: &Demands,
) -> Vec<RuntimePair> {
    let mut walk = PairWalk {
        analyzed,
        res,
        replay,
        bounds,
        demands,
        seen: HashSet::new(),
        out: Vec::new(),
        comptime_path: Vec::new(),
    };
    walk.expr(body);
    walk.out
}

/// Whether an atom names a minted type variable anywhere in its shape —
/// any variable (`None`), or one of the given written base name: the
/// variable itself, or one nested in an application argument. A
/// trait-reference argument carrying one names a compound substitution
/// this seam resolves per variable alone; a branch head carrying the
/// named one keeps its per-branch condition on it.
pub(in crate::func) fn carries_a_var(
    universe: &ds_check::Universe,
    atom: TypeId,
    want: Option<&str>,
) -> bool {
    if let Some(name) = crate::shape::var_param_name(universe, atom) {
        return want.is_none_or(|want| name == want);
    }
    let Ok(decl) = universe.atom_decl(atom) else {
        return false;
    };
    match &decl.kind {
        AtomKind::Apply(_, args) => args.iter().any(|arg| {
            universe
                .members(*arg)
                .iter()
                .any(|&a| carries_a_var(universe, a, want))
        }),
        _ => false,
    }
}

/// The staged chain word for a demand whose variable the entering
/// branch's head never mentions: no chain object, a marker a nested
/// dispatch can read only under a narrowing that branch cannot satisfy,
/// trapping loudly there (a checker gap) rather than calling a wrong
/// body.
pub(crate) const DEAD_CHAIN: i64 = -1;

/// The generic parameter one single-atom receiver covers: the atom itself
/// when it is a minted variable, else the variable at the deepest
/// single-argument constructor chain inside it (`list[t]` and
/// `list[list[t]]` both demand on `t`). Union receivers and variable-free
/// atoms cover nothing — the demand walk and the nested-site lookup key
/// by this one name.
pub(in crate::func) fn peeled_param(universe: &ds_check::Universe, atom: TypeId) -> Option<String> {
    if let Some(param) = crate::shape::var_param_name(universe, atom) {
        return Some(param);
    }
    let decl = universe.atom_decl(atom).ok()?;
    let AtomKind::Apply(_, args) = &decl.kind else {
        return None;
    };
    let [only] = args.as_ref() else {
        return None;
    };
    let [member] = universe.members(*only) else {
        return None;
    };
    peeled_param(universe, *member)
}

/// The pair-collecting walk over one member body.
pub(super) struct PairWalk<'a> {
    pub(super) analyzed: &'a Analyzed,
    pub(super) res: &'a Resolutions,
    /// The replayed body this walk descends, when the walked entry is
    /// one of a linked generic fn's: the plan-side dispatch reads route
    /// its decoded bundle ahead of the analyzed tables.
    pub(super) replay: Option<&'a ReplayBody>,
    pub(super) bounds: &'a HashMap<String, HashSet<TraitId>>,
    pub(super) demands: &'a Demands,
    pub(super) seen: HashSet<(String, MethodId)>,
    pub(super) out: Vec<RuntimePair>,
    /// The active written `for comptime` copy path while the walk
    /// descends one copy's body: the demand reads route through the
    /// per-copy tables, or a copy-local bound receiver's fact is
    /// invisible and the frame never stages its evidence slot.
    pub(super) comptime_path: Vec<u32>,
}

impl PairWalk<'_> {
    /// The copy record at one span over the walk's active written-copy
    /// path (the demand pass runs at declaration and mint sites, never
    /// inside a per-instance expansion, so the instance tables take no
    /// part here).
    fn copy_record(&self, span: Span) -> Option<&ds_check::type_of::CopyRecords> {
        copy_record_at(&self.analyzed.checked, None, &self.comptime_path, span)
    }

    /// The checked receiver type at one span, the copy-routed read
    /// with the replayed body's bundle between the per-copy tables and
    /// the analyzed ones.
    fn recv_val(&self, span: Span) -> Option<Val> {
        self.copy_record(span)
            .and_then(|rec| rec.val)
            .or_else(|| {
                self.replay
                    .and_then(|replay| replay.records.expr_types.get(&span))
                    .copied()
            })
            .or_else(|| self.analyzed.checked.expr_types.get(&span).copied())
    }

    /// One dot-call whose receiver covers a bounded type variable demands
    /// one evidence word: the member it calls, recorded once. The receiver
    /// is the variable itself (a nested runtime site) or a constructor
    /// over it (a transitive site whose serving body is itself a generic
    /// impl member — its rider words ride this frame's area for the same
    /// pair, so the walk collects the demand here too).
    fn call(&mut self, callee: &Expr, recv: &Expr) {
        let Expr::Field { name, .. } = callee else {
            return;
        };
        // A type-keyed member call carries no receiver value, so no frame
        // variable can demand an evidence word through it.
        if matches!(
            self.res.get(name.span),
            Some(Res::Dot(DotRes::Static { .. }))
        ) {
            return;
        }
        let Some(Res::Dot(DotRes::Methods { candidates })) = self.res.get(name.span) else {
            return;
        };
        let Some(val) = self.recv_val(recv.span()) else {
            return;
        };
        let [only] = self.analyzed.decls.universe.members(val.ty) else {
            return;
        };
        // the instance declaration and the body's checking mint their own
        // variable atoms; the written parameter name bridges them
        let Some(param) = peeled_param(&self.analyzed.decls.universe, *only) else {
            return;
        };
        let Some(traits) = self.bounds.get(&param) else {
            return;
        };
        for &method in candidates {
            let MethodOwner::Trait(def) = &self.analyzed.package.method(method).owner else {
                continue;
            };
            let Some(&trait_id) = self.analyzed.decls.traits.get(def) else {
                continue;
            };
            if traits.contains(&trait_id) && self.seen.insert((param.clone(), method)) {
                self.out.push(RuntimePair {
                    var: param.clone(),
                    method,
                });
            }
        }
    }

    /// One interpolation hole whose implicit `show` dispatch resolves
    /// through this frame's runtime evidence: the checker's
    /// hole record names the trait member and the operand's checked
    /// type peels the frame variable the dispatch's slot lookup reads —
    /// the same demand a written bound dot-call collects. A solved
    /// instance or an inherent owner records beside the hole record and
    /// stages its own words, so those demand nothing.
    fn hole_demand(&mut self, span: Span, recv: Span) {
        let Some(method) = self
            .copy_record(span)
            .and_then(|rec| rec.hole_show)
            .or_else(|| {
                self.replay
                    .and_then(|replay| replay.records.hole_show.get(&span))
                    .copied()
            })
            .or_else(|| {
                self.analyzed
                    .checked
                    .hole_show_dispatches
                    .get(&span)
                    .copied()
            })
        else {
            return;
        };
        let routed = self
            .copy_record(span)
            .is_some_and(|rec| rec.trait_call.is_some() || rec.inherent_call.is_some())
            || self.replay.is_some_and(|replay| {
                replay.records.trait_calls.contains_key(&span)
                    || replay.records.inherent_calls.contains_key(&span)
            })
            || self.analyzed.checked.trait_calls.contains_key(&span)
            || self.analyzed.checked.inherent_calls.contains_key(&span);
        if routed {
            return;
        }
        let Some(val) = self.recv_val(recv) else {
            return;
        };
        let [only] = self.analyzed.decls.universe.members(val.ty) else {
            return;
        };
        let Some(param) = peeled_param(&self.analyzed.decls.universe, *only) else {
            return;
        };
        let MethodOwner::Trait(def) = &self.analyzed.package.method(method).owner else {
            return;
        };
        let Some(&trait_id) = self.analyzed.decls.traits.get(def) else {
            return;
        };
        if self
            .bounds
            .get(&param)
            .is_some_and(|traits| traits.contains(&trait_id))
            && self.seen.insert((param.clone(), method))
        {
            self.out.push(RuntimePair { var: param, method });
        }
    }

    /// A call site entering a generic body — a free generic fn (named,
    /// or a UFCS dot-call feeding its first parameter) or a generic
    /// inherent impl's member — stages the callee's own runtime-evidence
    /// demands as the callee's trailing words. The checker's per-call
    /// record answers each demanded bound under this site's
    /// substitution, keyed by the callee's own variable name: a solved
    /// answer stages constants at the site, while a `None` answer (only
    /// an in-scope assumption covers it, so the substitution is this
    /// frame's own variable) reads this frame's evidence slots — the
    /// walk collects that demand here, keyed by the frame variable the
    /// staging's slot lookup peels. A trait dispatch site collects
    /// nothing here: the follow chain its entering site carries serves
    /// the transitive level.
    fn callee_demands(&mut self, callee: &Expr, call: Span, recv: Option<&Expr>) {
        let id = match callee {
            Expr::Field { name, .. } => match self.res.get(name.span) {
                Some(Res::Dot(DotRes::Free { func, .. })) => BodyId::Free(*func),
                // the checker-selected inherent member, when one won — the
                // type-keyed static call selects through the same record;
                // its receiver is no value, so a runtime-demand answer
                // (only a generic impl body has one) finds no variable and
                // contributes nothing, matching the checker's refusal
                Some(Res::Dot(DotRes::Methods { .. } | DotRes::Static { .. })) => {
                    let Some(method) = self
                        .copy_record(call)
                        .and_then(|rec| rec.inherent_call)
                        .or_else(|| {
                            self.replay
                                .and_then(|replay| replay.records.inherent_calls.get(&call))
                                .copied()
                        })
                        .or_else(|| self.analyzed.checked.inherent_calls.get(&call).copied())
                    else {
                        return;
                    };
                    let Some(&impl_site) = self.analyzed.decls.inherent_impls.get(&method) else {
                        return;
                    };
                    BodyId::Member {
                        impl_site,
                        member: self.analyzed.package.method(method).name.clone(),
                    }
                },
                _ => return,
            },
            Expr::Path { span, .. } => match self.res.get(*span) {
                Some(Res::Def(def)) => BodyId::Free(*def),
                _ => return,
            },
            _ => return,
        };
        let Some(pairs) = self.demands.get(&id) else {
            return;
        };
        for pair in pairs {
            let MethodOwner::Trait(def) = self.analyzed.package.method(pair.method).owner else {
                continue;
            };
            let Some(&trait_id) = self.analyzed.decls.traits.get(&def) else {
                continue;
            };
            let universe = &self.analyzed.decls.universe;
            // the runtime form's substituted type: the free fn's record
            // carries the solved type itself; the inherent record carries
            // none, and the receiver's checked type peels the same frame
            // variable the staging's slot lookup reads
            // The per-call bounds record, the copy-routed read: a
            // copy-local site's answers live in the per-copy tables.
            let free_record = || {
                self.copy_record(call)
                    .and_then(|rec| rec.generic_bounds.clone())
                    .or_else(|| {
                        self.replay
                            .and_then(|replay| replay.records.generic_call_bounds.get(&call))
                            .cloned()
                    })
                    .or_else(|| {
                        self.analyzed
                            .checked
                            .generic_call_bounds
                            .get(&call)
                            .cloned()
                    })
            };
            let member_record = || {
                self.copy_record(call)
                    .and_then(|rec| rec.inherent_bounds.clone())
                    .or_else(|| {
                        self.replay
                            .and_then(|replay| replay.records.inherent_call_bounds.get(&call))
                            .cloned()
                    })
                    .or_else(|| {
                        self.analyzed
                            .checked
                            .inherent_call_bounds
                            .get(&call)
                            .cloned()
                    })
            };
            let solved = match &id {
                BodyId::Free(_) => {
                    let Some((_, _, served, solved)) = free_record().and_then(|record| {
                        record
                            .iter()
                            .find(|(var, bound, ..)| {
                                crate::shape::var_param_name(universe, *var).as_deref()
                                    == Some(pair.var.as_str())
                                    && *bound == trait_id
                            })
                            .copied()
                    }) else {
                        continue;
                    };
                    if served.is_some() {
                        continue;
                    }
                    solved
                },
                BodyId::Member { .. } => {
                    let Some((_, _, served)) = member_record().and_then(|record| {
                        record
                            .iter()
                            .find(|(var, bound, _)| {
                                crate::shape::var_param_name(universe, *var).as_deref()
                                    == Some(pair.var.as_str())
                                    && *bound == trait_id
                            })
                            .copied()
                    }) else {
                        continue;
                    };
                    if served.is_some() {
                        continue;
                    }
                    let Some(recv) = recv else {
                        continue;
                    };
                    let Some(val) = self.recv_val(recv.span()) else {
                        continue;
                    };
                    val.ty
                },
                // a dispatch target reaches its default body through the
                // trait path, never a name
                BodyId::Default { .. } => return,
            };
            let [only] = universe.members(solved) else {
                continue;
            };
            let Some(param) = peeled_param(universe, *only) else {
                continue;
            };
            // the frame's declared bounds carry the trait (the checker
            // satisfied the callee's bound through one), mirroring the
            // walk's own dot-call collection
            if !self
                .bounds
                .get(&param)
                .is_some_and(|traits| traits.contains(&trait_id))
            {
                continue;
            }
            if self.seen.insert((param.clone(), pair.method)) {
                self.out.push(RuntimePair {
                    var: param,
                    method: pair.method,
                });
            }
        }
    }

    /// One block's statements: a block-local `fn` body's demands stage
    /// into the closure block from this frame's slots at the
    /// construction, so this frame carries their slots transitively.
    fn block(&mut self, block: &BlockExpr) {
        for stmt in &block.stmts {
            match &stmt.kind {
                StmtKind::Local(local) => self.expr(&local.init),
                StmtKind::Fn(f) => {
                    if let Some(body) = &f.body {
                        self.block(body);
                    }
                },
                StmtKind::Expr(expr) => self.expr(expr),
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Literal { .. }
            | Expr::RawStr { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::FnType { .. }
            | Expr::Path { .. }
            // a conversion placeholder demands no slot
            | Expr::Invalid(_) => {},
            // a spawned block's demands ride its entry argument area,
            // staged from this frame's evidence slots at the spawn site,
            // so this frame must carry a slot for every demand lexically
            // inside it, transitively
            Expr::Spawn { body, .. } => self.block(body),
            // a value-site lambda's body sites demand evidence too: the
            // construction stages the words from this frame's slots into
            // the capture block, so this frame must carry a slot for
            // every demand lexically inside the lambda, transitively
            Expr::Lambda { body, .. } => self.expr(body),
            Expr::Str { parts, .. } => {
                for part in parts {
                    match part {
                        StrPart::Text { .. } => {},
                        StrPart::Expr { span, expr } => {
                            self.hole_demand(*span, expr.span());
                            self.expr(expr);
                        },
                        StrPart::Ident { span, name } => self.hole_demand(*span, name.span),
                    }
                }
            },
            Expr::Paren { inner, .. }
            | Expr::Try { expr: inner, .. }
            | Expr::Unary { expr: inner, .. } => self.expr(inner),
            Expr::Block(inner) => self.block(inner),
            Expr::Struct { fields, .. } => {
                for (_, value) in fields {
                    if let Some(value) = value {
                        self.expr(value);
                    }
                }
            },
            Expr::Tuple { items, .. } | Expr::List { items, .. } => {
                for item in items {
                    self.expr(item);
                }
            },
            Expr::Call {
                span,
                callee,
                args,
                trailing,
                ..
            } => {
                if let Expr::Field { recv, .. } = &**callee {
                    self.call(callee, recv);
                    self.callee_demands(callee, *span, Some(recv));
                    self.expr(recv);
                } else {
                    self.callee_demands(callee, *span, None);
                    self.expr(callee);
                }
                for arg in args {
                    self.expr(&arg.value);
                }
                if let Some(block_arg) = trailing {
                    self.expr(block_arg);
                }
            },
            Expr::Field { recv, .. } => self.expr(recv),
            Expr::FieldKey { recv, name, .. } => {
                self.expr(recv);
                self.expr(name);
            },
            Expr::Index { recv, index, .. } => {
                self.expr(recv);
                self.expr(index);
            },
            Expr::MapApply { key, value, .. } => {
                self.expr(key);
                self.expr(value);
            },
            Expr::Is { expr, .. } => self.expr(expr),
            Expr::Binary { left, right, .. } | Expr::Assign { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            },
            Expr::Range { start, end, .. } => {
                self.expr(start);
                self.expr(end);
            },
            Expr::If {
                cond, then, else_, ..
            } => {
                self.expr(cond);
                self.block(then);
                if let Some(else_expr) = else_ {
                    self.expr(else_expr);
                }
            },
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.expr(scrutinee);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                }
            },
            Expr::While { cond, body, .. } => {
                self.expr(cond);
                self.block(body);
            },
            Expr::For {
                span, iter, body, comptime, ..
            } => {
                self.expr(iter);
                // A written copy's bound-receiver site demands its
                // evidence word per copy: the walk descends each copy
                // so the reads route through the per-copy tables. A
                // per-instance loop (the once-check's marker, no
                // fields) walks once — its sites solve per concrete
                // instance, never a declared-body demand.
                if *comptime
                    && let Some(copies) =
                        loop_copy_count(&self.analyzed.checked, None, &self.comptime_path, *span)
                {
                    for index in 0..copies {
                        self.comptime_path
                            .push(u32::try_from(index).expect("copy index fits u32"));
                        self.expr(body);
                        self.comptime_path.pop();
                    }
                    return;
                }
                self.expr(body);
            },
            Expr::Return { expr, .. } => {
                if let Some(expr) = expr {
                    self.expr(expr);
                }
            },
            Expr::Nursery { body, .. } | Expr::Defer { body, .. } => {
                self.block(body);
            },
        }
    }
}
