//! The `as` selection's refusals and their notes: a call site whose
//! spelling carries no dispatch vocabulary, a selection naming no serving
//! impl with the named-impl hint, and the re-export chain a crossed
//! declaration names.

use super::super::super::*;

impl Bodies<'_> {
    /// DS2050: a call site's `as` selection where no trait dispatch
    /// carries an instance vocabulary to select from. The call still
    /// types through its ordinary reading.
    pub(in crate::type_of) fn selection_without_dispatch(
        &mut self,
        selection: &Ident,
        span: Span,
        what: &str,
    ) {
        self.error(
            ErrorCode::InstanceSelectionWithoutDispatch,
            format!(
                "the `as {}` selection names no trait dispatch: {what}",
                selection.name
            ),
            span,
            "selection on a non-dispatch call",
        );
    }

    /// DS2051: the `as` selection names no serving impl of the trait for
    /// the receiver. The note names the named impls serving the receiver
    /// when any do, else every named impl the trait carries.
    pub(in crate::type_of) fn unknown_selection(
        &mut self,
        trait_id: TraitId,
        recv: Ty,
        selection: &Ident,
        span: Span,
    ) {
        let serving = crate::instance_solve::named_servers(
            &self.decls.universe,
            &self.decls.instances,
            &self.assumptions,
            trait_id,
            recv,
        );
        let mut names: Vec<&str> = serving
            .iter()
            .filter_map(|id| self.decls.instances.name(*id))
            .collect();
        if names.is_empty() {
            names = self
                .decls
                .instances
                .of_trait(trait_id)
                .iter()
                .filter_map(|id| self.decls.instances.name(*id))
                .collect();
        }
        names.sort_unstable();
        names.dedup();
        let mut diag = Diagnostic::error(
            ErrorCode::UnknownInstanceSelection,
            format!(
                "the `as {}` selection names no impl of `{}` for `{}`",
                selection.name,
                self.trait_name(trait_id),
                self.decls.universe.render(recv)
            ),
        )
        .with_primary(span, "no impl carries this name for this receiver");
        if !names.is_empty() {
            diag = diag.with_note(format!(
                "the named impls of the trait: {}",
                names
                    .iter()
                    .map(|name| format!("`as {name}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        self.diags.push(diag);
    }

    /// The unselected-call note when a receiver's only serving impls are
    /// named: the refusal names the selection the vocabulary offers
    /// instead of a bare missing instance.
    pub(in crate::type_of) fn named_selection_note(
        &self,
        trait_id: TraitId,
        recv: Ty,
    ) -> Option<String> {
        let names: Vec<&str> = crate::instance_solve::named_servers(
            &self.decls.universe,
            &self.decls.instances,
            &self.assumptions,
            trait_id,
            recv,
        )
        .iter()
        .filter_map(|id| self.decls.instances.name(*id))
        .collect();
        if names.is_empty() {
            return None;
        }
        Some(format!(
            "this receiver's impls are named; a call site selects one with `as {}`",
            names.first().unwrap_or(&"")
        ))
    }

    /// The re-export chain note on a dispatch refusal: a trait or
    /// receiver head that crossed as a re-export names the origin
    /// package its declaration came through, and the impl row the
    /// dispatch needed only crosses when the origin's own compile
    /// serves one — a row the origin kept back (a generic or
    /// conditional impl, an unplanned member) leaves the facade
    /// consumer with no impl, and this note names that chain instead
    /// of letting the refusal read as the re-exporter's silence.
    pub(in crate::type_of) fn reexport_chain_note(
        &self,
        trait_names: &[String],
        recv: Ty,
    ) -> Option<String> {
        let mut crossed: Vec<(String, String)> = Vec::new();
        for name in trait_names {
            let Some(&def) = self.decls.foreign_type_names.get(name) else {
                continue;
            };
            let Some(origin) = self
                .package
                .foreign()
                .get(&def)
                .and_then(|entry| entry.origin.clone())
            else {
                continue;
            };
            if !crossed.iter().any(|(seen, _)| seen == name) {
                crossed.push((name.clone(), origin));
            }
        }
        for atom in self.decls.universe.members(recv) {
            let Some(&def) = self.decls.defs_of_atoms.get(atom) else {
                continue;
            };
            let Some(entry) = self.package.foreign().get(&def) else {
                continue;
            };
            let Some(origin) = entry.origin.as_deref() else {
                continue;
            };
            if !crossed.iter().any(|(seen, _)| seen == &entry.name) {
                crossed.push((entry.name.clone(), origin.to_owned()));
            }
        }
        if crossed.is_empty() {
            return None;
        }
        let spelled = crossed
            .iter()
            .map(|(name, origin)| format!("`{name}` of `{origin}`"))
            .collect::<Vec<_>>()
            .join(", ");
        Some(format!(
            "this dispatch crossed re-exports ({spelled}); an impl row crosses only when the \
             origin package's own compile serves it"
        ))
    }
}
