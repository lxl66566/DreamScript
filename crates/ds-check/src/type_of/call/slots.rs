//! The argument staging into signature slots: positional, named, and trailing-lambda mapping, then
//! the checked walk.

use super::super::*;

impl Bodies<'_> {
    /// Maps call arguments onto signature parameter slots: positional
    /// arguments in order, named arguments by parameter name, the trailing
    /// lambda at the next open position; omissions must carry a literal
    /// default. `None` returns after diagnosing.
    pub(super) fn arg_slots<'x>(
        &mut self,
        fed: Option<&'x Expr>,
        skip: usize,
        args: &'x [ds_parse::CallArg],
        trailing: Option<&'x Expr>,
        params: &[ParamSig],
        span: Span,
    ) -> Option<Vec<Option<&'x Expr>>> {
        // The named-argument form constructs an enum case's payload
        // alone: a function call's named spelling only ever trapped
        // DS4009 at lowering, so the gate refuses at the argument's own
        // span. Every argument still walks, its own diagnostics
        // surfacing beside the gate.
        if let Some(first) = args.iter().find(|arg| arg.name.is_some()) {
            let name = first
                .name
                .as_ref()
                .expect("the find matched a named argument");
            self.error(
                ErrorCode::TypeMismatch,
                "named arguments fill an enum case's payload only; a function call takes its \
                 arguments positionally"
                    .to_owned(),
                name.span,
                "named argument on a function call",
            );
            if let Some(fed) = fed {
                self.expr(fed, None);
            }
            for arg in args {
                self.expr(&arg.value, None);
            }
            if let Some(tail) = trailing {
                self.expr(tail, None);
            }
            return None;
        }
        let mut slots: Vec<Option<&'x Expr>> = vec![None; params.len()];
        let mut next_positional = skip;
        let mut ok = true;
        // The UFCS-fed receiver occupies the first positional slot.
        if let Some(fed) = fed {
            if slots.is_empty() {
                self.error(
                    ErrorCode::ArityMismatch,
                    "the dot-call receiver has no parameter to feed".to_owned(),
                    span,
                    "extra argument",
                );
                ok = false;
            } else {
                slots[0] = Some(fed);
                next_positional = 1;
            }
        }
        // Leading parameters the caller already handled (a method's
        // receiver) count as filled.
        for arg in args {
            match &arg.name {
                Some(name) => {
                    let value: &'x Expr = &arg.value;
                    match params.iter().position(|p| p.name == name.name) {
                        Some(index) if slots[index].is_none() => slots[index] = Some(value),
                        Some(_) => {
                            self.error(
                                ErrorCode::ArityMismatch,
                                format!("argument `{}` is given twice", name.name),
                                name.span,
                                "duplicate argument",
                            );
                            ok = false;
                        },
                        None => {
                            self.error(
                                ErrorCode::UnresolvedName,
                                format!("no parameter `{}`", name.name),
                                name.span,
                                "no such parameter",
                            );
                            ok = false;
                        },
                    }
                },
                None => {
                    if next_positional < slots.len() {
                        let value: &'x Expr = &arg.value;
                        slots[next_positional] = Some(value);
                        next_positional += 1;
                    } else {
                        self.error(
                            ErrorCode::ArityMismatch,
                            "more arguments than parameters".to_owned(),
                            arg.span,
                            "extra argument",
                        );
                        ok = false;
                    }
                },
            }
        }
        if let Some(tail) = trailing {
            if next_positional < slots.len() && slots[next_positional].is_none() {
                let value: &'x Expr = tail;
                slots[next_positional] = Some(value);
            } else {
                self.error(
                    ErrorCode::ArityMismatch,
                    "the trailing lambda has no parameter to feed".to_owned(),
                    span,
                    "extra argument",
                );
                ok = false;
            }
        }
        let missing: Vec<&str> = slots
            .iter()
            .zip(params.iter())
            .enumerate()
            .filter(|(index, (slot, param))| {
                slot.is_none() && param.default.is_none() && *index >= skip
            })
            .map(|(_, (_, param))| param.name.as_str())
            .collect();
        if !missing.is_empty() {
            let names = missing
                .iter()
                .map(|m| format!("`{m}`"))
                .collect::<Vec<_>>()
                .join(", ");
            self.diags.push(
                Diagnostic::error(
                    ErrorCode::ArityMismatch,
                    format!("missing argument(s): {names}"),
                )
                .with_primary(span, "missing arguments"),
            );
            ok = false;
        }
        if ok { Some(slots) } else { None }
    }

    /// Checks filled slots against their parameter types and omitted ones
    /// against their written literal defaults. The filled slots' walked
    /// values return aligned with `slots` — a dispatch that must refine
    /// an ambiguous receiver head reads the argument types off them
    /// after the walk.
    pub(super) fn check_slots(
        &mut self,
        slots: &[Option<&Expr>],
        params: &[ParamSig],
        param_tys: &[Option<Ty>],
    ) -> Vec<Option<Val>> {
        let mut vals = Vec::with_capacity(slots.len());
        for ((slot, param), param_ty) in slots.iter().zip(params.iter()).zip(param_tys.iter()) {
            match (slot, param_ty) {
                (Some(arg), Some(param_ty)) => {
                    // A lambda argument's expectation can cite the
                    // callee's written parameter type when the lambda's
                    // arity refuses; any other argument clears it.
                    self.expected_ty_span = match peel_paren(arg) {
                        Expr::Lambda { .. } => param.ty.as_ref().map(Type::span),
                        _ => None,
                    };
                    let val = self.expr(arg, Some(*param_ty));
                    self.expected_ty_span = None;
                    self.expect_contains(val, *param_ty, arg.span(), "argument");
                    vals.push(Some(val));
                },
                (Some(arg), None) => {
                    vals.push(Some(self.expr(arg, None)));
                },
                (None, Some(param_ty)) => {
                    if let Some(default) = &param.default {
                        let val = self.expr(default, Some(*param_ty));
                        self.expect_contains(val, *param_ty, default.span(), "default value");
                    }
                    vals.push(None);
                },
                (None, None) => vals.push(None),
            }
        }
        vals
    }
}
