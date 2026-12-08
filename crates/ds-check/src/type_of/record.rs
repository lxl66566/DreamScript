//! The checked-fact writers: every fact the lowering reads back (expression
//! types, binder facts, calls and bounds, place stores) is written here,
//! routed by `record_scope` to the body-wide table, a written `for comptime`
//! copy, or a per-instance expansion's copy.

use super::*;

/// The dedup-push one site row takes: a shape already in the span's
/// rows adds nothing, a new one appends in record order.
fn push_site_row(rows: &mut Vec<(InstanceBody, Vec<Ty>)>, body: InstanceBody, args: Vec<Ty>) {
    if !rows
        .iter()
        .any(|(seen, seen_args)| *seen == body && *seen_args == args)
    {
        rows.push((body, args));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(n: u32) -> Span {
        Span::new(ds_diag::FileId::new(0), n, n)
    }

    fn member_body(at: Span, name: &str) -> InstanceBody {
        InstanceBody::Member {
            impl_site: at,
            member: name.to_owned(),
        }
    }

    #[test]
    fn a_site_row_dedups_its_shapes() {
        let mut rows: Vec<(InstanceBody, Vec<Ty>)> = Vec::new();
        let body = member_body(span(1), "show");
        // The same shape re-recorded at one span enqueues once.
        push_site_row(&mut rows, body.clone(), Vec::new());
        push_site_row(&mut rows, body.clone(), Vec::new());
        assert_eq!(rows.len(), 1);
        // A different shape at the same span appends in record order.
        let other = member_body(span(2), "show");
        push_site_row(&mut rows, other.clone(), Vec::new());
        push_site_row(&mut rows, body.clone(), Vec::new());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, body);
        assert_eq!(rows[1].0, other);
    }
}

/// Routes one fact write by the scope: the body-wide `table` at
/// `span`, or the `slot` of the written copy / the per-instance copy.
macro_rules! record_fact {
    ($self:ident, $span:ident, $table:ident, $slot:ident, $value:ident) => {
        match $self.record_scope() {
            RecordScope::Body => {
                $self.$table.insert($span, $value);
            },
            RecordScope::Written(path) => {
                $self
                    .comptime_records
                    .entry((path, $span))
                    .or_default()
                    .$slot = Some($value);
            },
            RecordScope::Instance(id, args, path) => {
                $self
                    .comptime_instance_records
                    .entry((id, args, path, $span))
                    .or_default()
                    .$slot = Some($value);
            },
        }
    };
}

impl Bodies<'_> {
    pub(super) fn record_scope(&self) -> RecordScope {
        if self.comptime_path.is_empty() {
            return RecordScope::Body;
        }
        let path = self.comptime_path.clone();
        match &self.instance {
            Some(run) => RecordScope::Instance(run.body.clone(), Rc::clone(&run.args), path),
            None => RecordScope::Written(path),
        }
    }

    pub(super) fn record_val(&mut self, span: Span, val: Val) {
        record_fact!(self, span, expr_types, val, val);
    }

    pub(super) fn record_binder(&mut self, span: Span, fact: crate::linearity::BinderFact) {
        record_fact!(self, span, binders, binder, fact);
    }

    /// The expansion worklist's site row: every solved call or member
    /// dispatch into a body that could hold a per-instance loop must be
    /// reachable here, the walk mode never hiding it. One span carries
    /// one row per shape: a written loop's copies re-record the call at
    /// the same span under different solved arguments, so the rows
    /// accumulate in record order, and a shape already in the span's
    /// rows dedups — a re-walk of the same shape adds no row.
    pub(super) fn record_site(&mut self, span: Span, body: InstanceBody, args: Vec<Ty>) {
        push_site_row(self.comptime_sites.entry(span).or_default(), body, args);
    }

    pub(super) fn record_generic_call(&mut self, def: DefId, span: Span, solved: Vec<Ty>) {
        self.record_site(span, InstanceBody::Fn(def), solved.clone());
        record_fact!(self, span, generic_calls, generic_call, solved);
    }

    pub(super) fn record_generic_bounds(&mut self, span: Span, bounds: GenericCallBounds) {
        record_fact!(self, span, generic_call_bounds, generic_bounds, bounds);
    }

    pub(super) fn record_trait_call(&mut self, span: Span, call: TraitCall) {
        record_fact!(self, span, trait_calls, trait_call, call);
    }

    pub(super) fn record_inherent_call(&mut self, span: Span, method: MethodId) {
        record_fact!(self, span, inherent_calls, inherent_call, method);
    }

    pub(super) fn record_inherent_bounds(&mut self, span: Span, bounds: InherentCallBounds) {
        record_fact!(self, span, inherent_call_bounds, inherent_bounds, bounds);
    }

    pub(super) fn record_is_test(&mut self, span: Span, ty: Ty) {
        record_fact!(self, span, is_tests, is_test, ty);
    }

    pub(super) fn record_directed_tag(&mut self, span: Span, atom: TypeId) {
        record_fact!(self, span, directed_tags, directed_tag, atom);
    }

    pub(super) fn record_handler_handled(&mut self, span: Span, ty: Ty) {
        record_fact!(self, span, handler_handled, handler_handled, ty);
    }

    pub(super) fn record_hole_show(&mut self, span: Span, method: MethodId) {
        record_fact!(self, span, hole_show_dispatches, hole_show, method);
    }

    pub(super) fn record_member_params(&mut self, span: Span, params: Vec<Ty>) {
        record_fact!(self, span, member_call_params, member_params, params);
    }

    pub(super) fn record_member_param_rows(&mut self, span: Span, rows: Vec<Vec<Ty>>) {
        record_fact!(self, span, member_call_param_rows, member_param_rows, rows);
    }

    pub(super) fn record_member_clause(&mut self, span: Span, solved: Vec<Ty>) {
        record_fact!(self, span, member_call_clauses, member_clause, solved);
    }

    pub(super) fn record_place_store(&mut self, span: Span, store: PlaceStore) {
        record_fact!(self, span, place_stores, place_store, store);
    }
}
