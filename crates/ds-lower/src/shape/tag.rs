//! The module-wide tag-id table: first-use minting over the module's
//! distinct tag atoms, the served splice's seeded rows, and the linked
//! modules' reservations (the shared tag mapping).

use ds_check::{Analyzed, TypeId};
use rustc_hash::FxHashMap;

use super::{FIRST_RESERVED_TAG, Shapes, unsupported};
use crate::error::LowerError;

impl<'a> Shapes<'a> {
    /// The module-wide tag id of one atom, minted at first use while
    /// functions lower in declaration order: the smallest id at or past
    /// the counter that no row owns, where the owners are the keyed
    /// atoms, the unkeyed served rows, and the linked modules'
    /// reservations (the shared tag mapping). The skip past the
    /// reservations is what keeps an unserved splice honest: the
    /// reservations are the ids frozen inside the linked artifacts'
    /// code immediates, and they sit above the ambient's own id space
    /// (the producer minted them after its ambient walk), so a fresh
    /// ambient-first walk takes the ambient's ids from zero below them
    /// — the same id space the splice seeds, so a union word crossing
    /// from a linked module compares against the same id either way.
    /// Except the predeclared `none`, whose discriminant is the
    /// platform's own (never a module-local id, never a table row): an
    /// optional word crossing a module boundary carries the same
    /// immediate on both sides with nothing to seed. The allocated id
    /// is checked against the platform's reserved top: a module with
    /// more distinct tag atoms than the space below it leaves refuses
    /// with a typed error instead of wrapping into the reserved range.
    pub(crate) fn tag_id(&mut self, atom: TypeId) -> Result<u8, LowerError> {
        if let Some(tag) = self.tags.get(&atom) {
            return Ok(*tag);
        }
        if atom == TypeId::NONE {
            return Ok(crate::native::NONE_TAG);
        }
        let mut tag = self.next_tag;
        while tag < FIRST_RESERVED_TAG && self.id_taken(tag) {
            tag += 1;
        }
        if tag >= FIRST_RESERVED_TAG {
            return Err(unsupported(
                "a union member",
                "the module's distinct tag atoms exceed the tag-id space below the platform's \
                 reserved top",
            ));
        }
        self.next_tag = tag + 1;
        self.tags.insert(atom, tag);
        Ok(tag)
    }

    /// Whether any row owns one tag id: a keyed atom, an unkeyed served
    /// row, or a linked reservation.
    fn id_taken(&self, id: u8) -> bool {
        self.tags.values().any(|&held| held == id)
            || self.unkeyed_rows.iter().any(|row| row.id == id)
    }

    /// Seeds the tag table from the served splice's rows: the spliced
    /// bodies carry the ambient's minted ids as code immediates, so the
    /// merged module must own those ids before any body lowers here,
    /// and the ids must be the ones the fresh lowering's ambient-first
    /// walk assigns. The rows must be dense from zero and below the
    /// reserved range, and each atom may key at most once. A row carrying
    /// a declaring identity (a non-empty declaring file) resolves through
    /// that identity — the (file, declaration, label) triple the fresh
    /// analysis records for every declared atom — so two files declaring
    /// one label key their own rows instead of folding onto the label's
    /// first holder, the fold that silently answered [`LowerError::ServedDrift`]
    /// on the shadowed row. A defless row (a structural atom the body
    /// walk the splice skips mints, its identity content-derived) resolves
    /// through the label alone, the address a structural atom's name is
    /// total over. An unresolved row rides the table verbatim instead of
    /// refusing — its id stays owned either way, and two unkeyed rows of
    /// one label are the legal shadow shape the table's rows-key-by-atom
    /// discipline allows; the served bytes' identity pin and the
    /// equivalence gates hold the row set against the fresh walk.
    pub(crate) fn seed_served(&mut self, rows: &[ds_mod::MemberTag]) -> Result<(), LowerError> {
        let declared = Self::declared_tag_atoms(self.analyzed);
        for (at, row) in rows.iter().enumerate() {
            let drift = |what: &str| LowerError::ServedDrift {
                detail: format!(
                    "the served tag row {at} is `{}` (id {}): {what}",
                    row.name, row.id
                ),
            };
            if usize::from(row.id) != at {
                return Err(drift("the ids are not dense from zero"));
            }
            if row.id >= FIRST_RESERVED_TAG {
                return Err(drift("the id reaches the platform's reserved range"));
            }
            let atom = if row.file.is_empty() {
                self.universe.atom_by_name(&row.name)
            } else {
                declared.get(&(&row.file, &row.decl, &row.name)).copied()
            };
            if let Some(atom) = atom {
                if self.tags.contains_key(&atom) {
                    return Err(drift("the row names an atom twice"));
                }
                self.tags.insert(atom, row.id);
            } else {
                self.unkeyed_rows.push(row.clone());
            }
            self.next_tag = row.id + 1;
        }
        Ok(())
    }

    /// The analyzed package's declared tag atoms, keyed by their
    /// declaring identity: the (declaring file, declaring declaration,
    /// label) triple a served row carries. Two files of one package may
    /// declare one label — distinct atoms, distinct ids — so the label
    /// alone addresses only the first holder, while the triple is the
    /// atom's own declaration the fresh analysis minted it from.
    fn declared_tag_atoms(
        analyzed: &'a Analyzed,
    ) -> FxHashMap<(&'a str, &'a str, &'a str), TypeId> {
        let mut declared = FxHashMap::default();
        for (atom, def) in &analyzed.decls.defs_of_atoms {
            let Ok(decl) = analyzed.decls.universe.atom_decl(*atom) else {
                continue;
            };
            let def = analyzed.package.def(*def);
            let file = analyzed.span_files[def.span.file.as_u32() as usize].name();
            declared.insert((file, def.name.as_str(), decl.name.as_str()), *atom);
        }
        declared
    }

    /// The tag table's rows, one per minted atom in id order (sorting by
    /// id reconstructs the assignment order; linked reservations interleave
    /// as their own rows wherever they sit). Each row carries its atom's
    /// declaring identity — the declaring declaration's name and the file
    /// declaring it lives in — beside the label: two files may declare one
    /// label (distinct atoms, distinct ids), so the rows key by atom, a
    /// declaration the seeding re-keys through the identity pair rather
    /// than the label's first holder. A defless structural atom (a body
    /// check's minted application) carries an empty declaring identity:
    /// it names no declaration, and a consumer's seeding reads that
    /// emptiness as ride-unkeyed.
    pub(crate) fn tag_rows(&self) -> Vec<ds_mod::MemberTag> {
        let mut rows: Vec<ds_mod::MemberTag> = self
            .tags
            .iter()
            .map(|(atom, id)| {
                let def = self.analyzed.decls.defs_of_atoms.get(atom);
                ds_mod::MemberTag {
                    decl: def.map_or_else(String::new, |def| {
                        self.analyzed.package.def(*def).name.clone()
                    }),
                    file: def.map_or_else(String::new, |def| {
                        let span = self.analyzed.package.def(*def).span;
                        self.analyzed.span_files[span.file.as_u32() as usize]
                            .name()
                            .to_owned()
                    }),
                    name: self
                        .analyzed
                        .decls
                        .universe
                        .atom_decl(*atom)
                        .map_or_else(|_| String::new(), |decl| decl.name.clone()),
                    id: *id,
                }
            })
            .collect();
        rows.extend(self.unkeyed_rows.iter().cloned());
        rows.sort_unstable_by_key(|row| row.id);
        rows
    }

    /// Seeds the tag table from the linked modules' rows (the shared tag
    /// mapping), each row beside the import declaration whose member
    /// served it: a union-typed word crossing a module boundary carries
    /// the producing module's tag ids as immediates, so this compile's
    /// own table reserves each row's id for the atom the linked facts
    /// mint under the same name before any body lowers here — and the
    /// reservations own their ids without moving the mint counter, so
    /// [`Shapes::tag_id`]'s allocation skips them and the ambient's own
    /// first-use walk still takes the ids from zero below them (the
    /// reservation set sits above the producer's ambient space by
    /// construction, so both orders agree on every id). A row keys an
    /// atom only when that atom is this compile's own linked-fact mint
    /// (the name index names the def the install minted) — every other
    /// row drops: a name this compile resolves to its own local atom
    /// cannot carry a crossing value (the linked signature naming it
    /// refused at the walk), and a name resolving to nothing here (the
    /// producer's private atoms) crosses the same way never. Rows may
    /// repeat (two imports of one package); an exact repeat is a no-op.
    /// A row whose id another name already owns refuses — a refusal
    /// that answers at its own import — naming the row: two linked
    /// packages disagreeing on one id is a cross-wire no remap can fix
    /// (their code immediates are frozen in their artifacts), the
    /// shared mapping tier's own refusal.
    pub(crate) fn seed_linked(
        &mut self,
        rows: &[(ds_mod::MemberTag, ds_diag::Span)],
    ) -> Result<(), LowerError> {
        for (row, import) in rows {
            let name = &row.name;
            let id = row.id;
            let refuse = |reason: String| LowerError::LinkedTagRow {
                name: name.clone(),
                id,
                reason,
                import: *import,
            };
            if id >= FIRST_RESERVED_TAG {
                return Err(refuse(
                    "the id reaches the platform's reserved range".to_owned(),
                ));
            }
            // the ambient-shared declaration's own atom: the reserved
            // package's core member re-declares this compile's own
            // ambient text, so the row names an atom the reserve walk
            // minted under the shared record's def. One declaration
            // mints one id — a disagreement refuses loud, an unkeyed
            // atom takes the producer's id as its reservation, and no
            // second row rides.
            if let Some(def) = self.analyzed.package.shared_foreign_type_def(name) {
                let Some(atom) = self
                    .analyzed
                    .decls
                    .atoms
                    .get(&def)
                    .copied()
                    .filter(|&atom| self.universe.atom_by_name(name) == Some(atom))
                else {
                    continue;
                };
                match self.tags.get(&atom) {
                    Some(&held) if held == id => {},
                    Some(&held) => {
                        return Err(refuse(format!(
                            "the ambient's own mint holds id {held} — the linked module re-keyed \
                             its own row"
                        )));
                    },
                    None => {
                        if let Some(held) = self.id_owner(id) {
                            return Err(refuse(format!(
                                "`{held}` already owns the id — two linked modules disagree on \
                                 the id space, and their code immediates are frozen in their \
                                 artifacts"
                            )));
                        }
                        self.tags.insert(atom, id);
                    },
                }
                continue;
            }
            // the linked-fact mint this name answers, when it is one
            let Some(atom) = self
                .analyzed
                .decls
                .foreign_type(name)
                .and_then(|def| self.analyzed.decls.atoms.get(&def).copied())
                .filter(|&atom| self.universe.atom_by_name(name) == Some(atom))
            else {
                continue;
            };
            match self.tags.get(&atom) {
                Some(&held) if held == id => {},
                Some(&held) => {
                    return Err(refuse(format!(
                        "the linked mint already holds id {held} — a linked module re-keyed its \
                         own row"
                    )));
                },
                None => {
                    if let Some(held) = self.id_owner(id) {
                        return Err(refuse(format!(
                            "`{held}` already owns the id — two linked modules disagree on the id \
                             space, and their code immediates are frozen in their artifacts"
                        )));
                    }
                    self.tags.insert(atom, id);
                },
            }
        }
        Ok(())
    }

    /// The label owning one tag id already: a keyed atom's declaration
    /// label or an unkeyed row's label.
    fn id_owner(&self, id: u8) -> Option<String> {
        for (&atom, &held) in &self.tags {
            if held == id
                && let Ok(decl) = self.universe.atom_decl(atom)
            {
                return Some(decl.name.clone());
            }
        }
        for row in &self.unkeyed_rows {
            if row.id == id {
                return Some(row.name.clone());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use ds_diag::Files;
    use ds_parse::parse;
    use rustc_hash::FxHashMap;

    use super::*;

    /// The linked tag rows seed this compile's table (the shared tag
    /// mapping): a row naming a linked-fact mint keys the atom at the
    /// row's id, an exact repeat is a no-op, fresh mints take the
    /// smallest unowned ids (skipping the keyed reservations — the
    /// fallback's ambient-first walk keeps the ambient's ids from zero
    /// below them), every other row drops (a local atom's name never
    /// crosses — the linked signature naming it refused), and two
    /// linked names claiming one id refuse with the row named.
    #[test]
    fn linked_tag_rows_seed_key_mints_and_refuse_crossed_ids() {
        /// One linked row beside the import declaration that served it:
        /// the label under the producer's own declaring declaration name
        /// (the test's spellings share both).
        fn row(label: &str, id: u8, at: ds_diag::Span) -> (ds_mod::MemberTag, ds_diag::Span) {
            (
                ds_mod::MemberTag {
                    decl: label.to_owned(),
                    file: "linked.ds".to_owned(),
                    name: label.to_owned(),
                    id,
                },
                at,
            )
        }
        let mut files = Files::new();
        let source = concat!(
            "pub tag int
",
            "tag local
",
            "import @lib (tone, quiet, loud)
",
            "fn probe(t: tone) -> int {
",
            "  match t {
",
            "    quiet => 1,
",
            "    loud => 2,
",
            "  }
",
            "}
",
            "fn main() -> int {
",
            "7
",
            "}
",
        );
        let id = files.add_source("seed.ds", source);
        let ast = parse(&files, id).expect("the probe parses");
        let at = ds_diag::Span::new(id, 1, 1);
        let entry = |name: &str, fact: Option<ds_check::TypeFact>| ds_check::ForeignEntry {
            name: name.to_owned(),
            vis: ds_check::Vis::Pub,
            kind: ds_check::ForeignKind::Type,
            generic: false,
            defaulted: false,
            decl_span: at,
            sig: None,
            row: ds_check::EffectRow::default(),
            caps: 0,
            value: None,
            ty: fact.map(std::sync::Arc::new),
            link: 0,
            origin: None,
            via: None,
            func: None,
            std: false,
        };
        let unit = || ds_check::import::CasePayload::Unit;
        let surface = ds_check::MemberSurface {
            templates: Vec::new(),
            tags: Vec::new(),
            impls: Vec::new(),
            inherent: Vec::new(),
            entries: vec![
                entry(
                    "tone",
                    Some(ds_check::TypeFact::Enum {
                        cases: vec![
                            ds_check::import::TypeCase {
                                name: "quiet".to_owned(),
                                payload: unit(),
                            },
                            ds_check::import::TypeCase {
                                name: "loud".to_owned(),
                                payload: unit(),
                            },
                        ],
                        linear: false,
                    }),
                ),
                entry(
                    "quiet",
                    Some(ds_check::TypeFact::Case(ds_check::import::CaseFact {
                        enum_name: "tone".to_owned(),
                        payload: unit(),
                    })),
                ),
                entry(
                    "loud",
                    Some(ds_check::TypeFact::Case(ds_check::import::CaseFact {
                        enum_name: "tone".to_owned(),
                        payload: unit(),
                    })),
                ),
            ],
        };
        let mut imports = ds_check::ImportGraph::new();
        for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
            if let ds_parse::ItemKind::Import(import) = &item.kind {
                imports.add(
                    import.span,
                    ds_check::ImportSurface::Linked(surface.clone()),
                );
            }
        }
        let (package, resolutions, _) = ds_check::resolve_package_linked(&[&ast], &imports);
        let analyzed = ds_check::type_of::analyze_resolved(
            &files,
            vec![std::sync::Arc::new(ast)].into(),
            package.into(),
            resolutions.into(),
            Vec::new(),
            std::sync::Arc::default(),
        );
        assert!(
            analyzed.checked.diags.is_empty(),
            "the probe checks clean: {:?}",
            analyzed.checked.diags
        );
        let atom_of = |name: &str| {
            analyzed
                .decls
                .foreign_type(name)
                .and_then(|def| analyzed.decls.atoms.get(&def).copied())
                .unwrap_or_else(|| panic!("{name} minted"))
        };
        let local = analyzed
            .decls
            .universe
            .atom_by_name("local")
            .expect("the local tag declares");

        // the keyed seed: quiet at 5, loud at 6, an exact repeat skipped,
        // the local atom's row dropped, a name resolving to nothing dropped
        let empty_apply = FxHashMap::default();
        let empty_enum_apply = FxHashMap::default();
        let types =
            crate::types::Types::new(&analyzed.decls.universe, &empty_apply, &empty_enum_apply);
        let mut shapes = Shapes::new(&analyzed, &types, std::collections::HashSet::new());
        shapes
            .seed_linked(&[
                row("quiet", 5, at),
                row("loud", 6, at),
                row("quiet", 5, at),
                row("local", 3, at),
                row("private", 4, at),
            ])
            .expect("the rows seed");
        assert_eq!(shapes.tag_id(atom_of("quiet")), Ok(5));
        assert_eq!(shapes.tag_id(atom_of("loud")), Ok(6));
        // the dropped rows' ids stay free and a fresh mint takes the
        // smallest unowned id — zero, below the keyed reservations, the
        // order an ambient-first walk needs to reproduce the served
        // splice's id space over linked rows
        assert_eq!(shapes.tag_id(local), Ok(0));

        // a second linked name claiming a keyed id refuses, naming the
        // row and the holder
        let empty_apply = FxHashMap::default();
        let empty_enum_apply = FxHashMap::default();
        let types =
            crate::types::Types::new(&analyzed.decls.universe, &empty_apply, &empty_enum_apply);
        let mut crossed = Shapes::new(&analyzed, &types, std::collections::HashSet::new());
        crossed
            .seed_linked(&[row("quiet", 5, at)])
            .expect("the first row seeds");
        let err = crossed
            .seed_linked(&[row("loud", 5, at)])
            .expect_err("two linked mints cannot share one id");
        assert!(
            err.to_string().contains("loud") && err.to_string().contains("quiet"),
            "the refusal names the row and the holder: {err}"
        );
        assert_eq!(err.code(), Some(ds_diag::ErrorCode::LinkedTagRowRefused));
        assert_eq!(err.span(), Some(at));

        // a row reaching the reserved range refuses
        let empty_apply = FxHashMap::default();
        let empty_enum_apply = FxHashMap::default();
        let types =
            crate::types::Types::new(&analyzed.decls.universe, &empty_apply, &empty_enum_apply);
        let mut reserved = Shapes::new(&analyzed, &types, std::collections::HashSet::new());
        let err = reserved
            .seed_linked(&[row("quiet", FIRST_RESERVED_TAG, at)])
            .expect_err("the reserved range is closed");
        assert!(
            err.to_string().contains("reserved"),
            "the refusal names the range: {err}"
        );
        assert_eq!(err.span(), Some(at));
    }

    /// The reserved package's ambient-shared rows validate the one
    /// identity both sides compile: the registration gate records the
    /// consumer's own ambient def (a std entry naming a locally
    /// declared type), and the seed keys the rows against the ambient's
    /// own atoms — an unkeyed atom takes the producer's id as its
    /// reservation, an exact repeat is a no-op, and a row whose id the
    /// ambient's own mint already holds differently refuses loud.
    #[test]
    fn the_shared_rows_validate_the_ambient_mint() {
        /// One linked row beside the import declaration that served it:
        /// the label under the producer's own declaring declaration name
        /// (the test's spellings share both).
        fn row(label: &str, id: u8, at: ds_diag::Span) -> (ds_mod::MemberTag, ds_diag::Span) {
            (
                ds_mod::MemberTag {
                    decl: label.to_owned(),
                    file: "linked.ds".to_owned(),
                    name: label.to_owned(),
                    id,
                },
                at,
            )
        }
        let mut files = Files::new();
        let source = concat!(
            "pub tag int
",
            "pub enum tone {
",
            "  quiet
",
            "  loud
",
            "}
",
            "import @lib (tone, quiet, loud)
",
            "fn probe(t: tone) -> int {
",
            "  match t {
",
            "    quiet => 1,
",
            "    loud => 2,
",
            "  }
",
            "}
",
            "fn main() -> int {
",
            "7
",
            "}
",
        );
        let id = files.add_source("shared.ds", source);
        let ast = parse(&files, id).expect("the probe parses");
        let at = ds_diag::Span::new(id, 1, 1);
        let entry = |name: &str, fact: Option<ds_check::TypeFact>| ds_check::ForeignEntry {
            name: name.to_owned(),
            vis: ds_check::Vis::Pub,
            kind: ds_check::ForeignKind::Type,
            generic: false,
            defaulted: false,
            decl_span: at,
            sig: None,
            row: ds_check::EffectRow::default(),
            caps: 0,
            value: None,
            ty: fact.map(std::sync::Arc::new),
            link: 0,
            origin: None,
            via: None,
            func: None,
            std: true,
        };
        let unit = || ds_check::import::CasePayload::Unit;
        let surface = ds_check::MemberSurface {
            templates: Vec::new(),
            tags: Vec::new(),
            impls: Vec::new(),
            inherent: Vec::new(),
            entries: vec![
                entry(
                    "tone",
                    Some(ds_check::TypeFact::Enum {
                        cases: vec![
                            ds_check::import::TypeCase {
                                name: "quiet".to_owned(),
                                payload: unit(),
                            },
                            ds_check::import::TypeCase {
                                name: "loud".to_owned(),
                                payload: unit(),
                            },
                        ],
                        linear: false,
                    }),
                ),
                entry(
                    "quiet",
                    Some(ds_check::TypeFact::Case(ds_check::import::CaseFact {
                        enum_name: "tone".to_owned(),
                        payload: unit(),
                    })),
                ),
                entry(
                    "loud",
                    Some(ds_check::TypeFact::Case(ds_check::import::CaseFact {
                        enum_name: "tone".to_owned(),
                        payload: unit(),
                    })),
                ),
            ],
        };
        let mut imports = ds_check::ImportGraph::new();
        for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
            if let ds_parse::ItemKind::Import(import) = &item.kind {
                imports.add(
                    import.span,
                    ds_check::ImportSurface::Linked(surface.clone()),
                );
            }
        }
        let (package, resolutions, diags) = ds_check::resolve_package_linked(&[&ast], &imports);
        assert!(diags.is_empty(), "the shared probe checks clean: {diags:?}");
        // the registration gate recorded the ambient-shared identity:
        // every selection binds the ambient's own def, no mint exists
        for name in ["tone", "quiet", "loud"] {
            let shared = package
                .shared_foreign_type_def(name)
                .unwrap_or_else(|| panic!("{name} recorded shared"));
            assert!(
                package.foreign().get(&shared).is_none(),
                "the shared record carries no mint"
            );
        }
        let analyzed = ds_check::type_of::analyze_resolved(
            &files,
            vec![std::sync::Arc::new(ast)].into(),
            package.into(),
            resolutions.into(),
            Vec::new(),
            std::sync::Arc::default(),
        );
        assert!(
            analyzed.checked.diags.is_empty(),
            "the probe checks clean: {:?}",
            analyzed.checked.diags
        );
        let quiet = analyzed
            .decls
            .universe
            .atom_by_name("quiet")
            .expect("the ambient's own quiet atom mints");
        let loud = analyzed
            .decls
            .universe
            .atom_by_name("loud")
            .expect("the ambient's own loud atom mints");

        // the unkeyed ambient atoms take the producer's ids as their
        // reservations, and an exact repeat is a no-op
        let empty_apply = FxHashMap::default();
        let empty_enum_apply = FxHashMap::default();
        let types =
            crate::types::Types::new(&analyzed.decls.universe, &empty_apply, &empty_enum_apply);
        let mut shapes = Shapes::new(&analyzed, &types, std::collections::HashSet::new());
        shapes
            .seed_linked(&[row("quiet", 4, at), row("loud", 5, at)])
            .expect("the shared rows seed");
        shapes
            .seed_linked(&[row("quiet", 4, at), row("loud", 5, at)])
            .expect("the exact repeat is a no-op");
        assert_eq!(shapes.tag_id(quiet), Ok(4));
        assert_eq!(shapes.tag_id(loud), Ok(5));

        // the ambient's own mint keyed first: a row carrying another id
        // refuses loud, naming the row and the held id
        let types =
            crate::types::Types::new(&analyzed.decls.universe, &empty_apply, &empty_enum_apply);
        let mut keyed = Shapes::new(&analyzed, &types, std::collections::HashSet::new());
        assert_eq!(keyed.tag_id(quiet), Ok(0));
        assert_eq!(keyed.tag_id(loud), Ok(1));
        let err = keyed
            .seed_linked(&[row("quiet", 5, at)])
            .expect_err("the ambient's own mint cannot re-key");
        assert!(
            err.to_string().contains("quiet") && err.to_string().contains("holds id 0"),
            "the refusal names the row and the held id: {err}"
        );
    }

    /// The shadowed-label shape the served splice must key honestly: two
    /// files of one package declare one label (distinct atoms, distinct
    /// ids), the fresh table carries both rows under their declaring
    /// identities, and seeding those rows back keys each atom at its own
    /// id with the drift gate quiet — the label-keyed fold the seeding
    /// replaced answers `ServedDrift` on the second row and silently
    /// disables the cache for every shadowed module. A defless row (an
    /// empty declaring identity) rides unkeyed beside them, its id owned.
    #[test]
    fn the_shadowed_label_keys_both_rows_and_the_drift_gate_stays_quiet() {
        let a = concat!(
            "pub tag refused\n",
            "pub tag quit\n",
            "pub tag int\n",
            "\n",
            "pub type u = refused | quit\n",
            "\n",
            "pub fn consume(v: u) -> int {\n",
            "  match v {\n",
            "    refused => 1\n",
            "    quit => 0\n",
            "  }\n",
            "}\n",
        );
        let b = concat!(
            "tag refused\n",
            "\n",
            "type v = refused | int\n",
            "\n",
            "fn mk_v() -> v {\n",
            "  refused\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  if mk_v() is refused {\n",
            "    1\n",
            "  } else {\n",
            "    2\n",
            "  }\n",
            "}\n",
        );
        let mut files = Files::new();
        let ida = files.add_source("a.ds", a);
        let idb = files.add_source("b.ds", b);
        let asts = [
            parse(&files, ida).expect("a.ds parses"),
            parse(&files, idb).expect("b.ds parses"),
        ];
        let analyzed = ds_check::analyze(&files, &asts);
        assert!(
            analyzed.checked.diags.is_empty(),
            "the shadow package checks clean: {:?}",
            analyzed.checked.diags
        );
        let lowered = crate::lower(
            "shadow",
            ds_mod::Hash128::compute(b"shadow"),
            &asts,
            &analyzed,
        )
        .expect("the shadow package lowers");
        let rows: Vec<ds_mod::MemberTag> = lowered
            .tags()
            .iter()
            .filter(|row| row.name == "refused")
            .cloned()
            .collect();
        assert_eq!(
            rows.len(),
            2,
            "both declaring files mint rows: {:?}",
            lowered.tags()
        );
        assert_eq!(rows[0].id, 0, "first use in declaration order");
        assert_ne!(rows[0].id, rows[1].id, "the atoms keep distinct ids");
        assert_ne!(rows[0].file, rows[1].file, "the declaring files differ");
        assert!(
            rows.iter().all(|row| row.decl == "refused"),
            "each row names its declaring declaration: {rows:?}"
        );

        // seeding the fresh table's own rows keys each atom at its own id,
        // the drift gate silent, and reproduces the table exactly (the
        // whole row set seeds: the ids must stay dense from zero)
        let table = lowered.tags().to_vec();
        {
            let empty_apply = FxHashMap::default();
            let empty_enum_apply = FxHashMap::default();
            let types =
                crate::types::Types::new(&analyzed.decls.universe, &empty_apply, &empty_enum_apply);
            let mut shapes = Shapes::new(&analyzed, &types, std::collections::HashSet::new());
            shapes
                .seed_served(&table)
                .expect("the shadow rows seed without drift");
            assert_eq!(
                shapes.tag_rows(),
                table,
                "the seeded table answers the rows"
            );
        }

        // a defless row (empty declaring identity) rides unkeyed beside the
        // keyed rows, its id owned either way
        {
            let mut with_defless = table.clone();
            with_defless.push(ds_mod::MemberTag {
                decl: String::new(),
                file: String::new(),
                name: String::new(),
                id: u8::try_from(table.len()).expect("the tag ids are dense from zero"),
            });
            let empty_apply = FxHashMap::default();
            let empty_enum_apply = FxHashMap::default();
            let types =
                crate::types::Types::new(&analyzed.decls.universe, &empty_apply, &empty_enum_apply);
            let mut shapes = Shapes::new(&analyzed, &types, std::collections::HashSet::new());
            shapes
                .seed_served(&with_defless)
                .expect("the defless row rides without drift");
            assert_eq!(
                shapes.tag_rows(),
                with_defless,
                "the defless row rides the table verbatim"
            );
        }
    }
}
