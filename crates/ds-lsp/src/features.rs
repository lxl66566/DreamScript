//! The feature answers over the session: the position queries and the
//! document-wide ones, each reading the engine's memoized queries through the
//! session's database, with the helpers the position answers share.

use std::path::Path;

use ds_check::{
    DefId as PackageDef, DotRes, ForeignEntry, ForeignKind, ImportGraph, ImportSurface,
    MemberSurface, MethodId, MethodOwner, Res,
};
use ds_diag::{FileId, Span};
use ds_query::{Analyzed, BlockIndex, Expanded, ParseFile, QueryError, Resolve, ScopeIndex};
use rustc_hash::FxHashSet;
use tower_lsp::lsp_types as lsp;

use crate::{
    LinkedKind, Session, autoimport, completion, convert, tokens,
    worker::{HoverAnswer, MemberSelection, RenameAnswer, Target, member_selection},
};

/// The member `fn` declaration of one registered method: the trait
/// member or impl function whose span holds the method's registered name
/// span, the declaration the hover tier and the signature face render.
pub(crate) fn member_decl<'a>(
    item: &'a ds_parse::Item,
    name: Span,
) -> Option<&'a ds_parse::FnDecl> {
    let mut fns: Vec<&'a ds_parse::FnDecl> = Vec::new();
    match &item.kind {
        ds_parse::ItemKind::Trait(t) => {
            for member in &t.members {
                if let ds_parse::TraitMember::Fn(fd) = member {
                    fns.push(fd);
                }
            }
        },
        ds_parse::ItemKind::Impl(i) => fns.extend(i.fns.iter()),
        _ => {},
    }
    fns.into_iter()
        .find(|fd| fd.span.start <= name.start && name.end <= fd.span.end)
}

/// Whether `name` spells a fresh binding name: the grammar itself decides
/// (a probe parse of one binding against a scratch registry, so keywords
/// and malformed spellings fail exactly as they would in source), and the
/// reserved language names stay out.
fn fresh_name(name: &str) -> bool {
    if name == "self" || name == "Self" || name == "none" {
        return false;
    }
    let mut files = ds_diag::Files::new();
    let file = files.add_source("probe.ds", &format!("const {name} = 1\n"));
    ds_parse::parse(&files, file).is_ok()
}

/// The word covering the byte offset (an identifier's contiguous
/// alphanumeric-and-underscore run), when the offset sits inside one or
/// just past its last character. Word characters are ASCII, so the run's
/// ends are always char boundaries.
fn word_at(src: &str, offset: u32) -> Option<(String, u32, u32)> {
    let bytes = src.as_bytes();
    let mut at = (offset as usize).min(bytes.len());
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    // a cursor just past the word's last character still names it
    if at == bytes.len() || !is_word(bytes[at]) {
        at = at.checked_sub(1)?;
    }
    if at >= bytes.len() || !is_word(bytes[at]) {
        return None;
    }
    let mut start = at;
    while start > 0 && is_word(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = at + 1;
    while end < bytes.len() && is_word(bytes[end]) {
        end += 1;
    }
    Some((
        src.get(start..end)?.to_owned(),
        u32::try_from(start).expect("the offset came from a u32"),
        u32::try_from(end).expect("the offset came from a u32"),
    ))
}

/// The link name one import declaration links under: an
/// at-sigil path's package stem with the sigil, a bare path whole — the
/// one rule the dep-list writer, the link positions, and the surface
/// builder all derive from.
fn link_name(import: &ds_parse::ImportDecl) -> String {
    let mut name = String::new();
    if import.path.at_sign {
        name.push('@');
        name.push_str(&import.path.segments[0].name);
    } else {
        for (at, segment) in import.path.segments.iter().enumerate() {
            if at > 0 {
                name.push('/');
            }
            name.push_str(&segment.name);
        }
    }
    name
}

/// One held import row binding a word: the link it names, the selected
/// member's own spelling, the bound occurrence's span in the document,
/// the row's own span the link pass keys on, and the guards the edit
/// set refuses on.
struct LinkRow {
    /// The document carrying the row.
    file: FileId,
    /// The link name the row resolves under.
    link: String,
    /// The selected member's own export spelling.
    own: String,
    /// The bound spelling's occurrence (an alias's when aliased).
    bound_span: Span,
    /// The import declaration's span, the link pass's key.
    import_span: Span,
    /// A `pub import` row: a re-export whose dependents carry no
    /// loaded analysis.
    reexport: bool,
    /// A module alias on the row: its qualified uses record no
    /// definition the session's tables serve.
    module_alias: bool,
}

/// The cross-package answer at one unnamed position.
enum CrossOutcome {
    /// The served edit set.
    Served(CrossSet),
    /// A refusal the seam's own guard names.
    Refused(String),
    /// Not a linked name the seam can serve: the plain rename path's
    /// refusal.
    NotCross,
}

/// The served cross-package edit set: one substitution over the
/// declaring declaration, the declaring package's own uses, the import
/// rows' selections, and every import-bound use the session's link
/// pass records — each edit carried with the URI it lands under.
struct CrossSet {
    /// The word's range and current spelling, prepare's answer.
    word: (lsp::Range, String),
    /// Each target URI with its edit ranges, in position order.
    edits: Vec<(lsp::Url, lsp::Range)>,
}

impl CrossSet {
    /// The prepare-rename answer at the served position.
    fn into_prepare(self) -> RenameAnswer {
        RenameAnswer::Prepare(self.word.0, self.word.1)
    }

    /// The rename answer: the substitution over every served span.
    fn into_edit(self, new_name: &str) -> RenameAnswer {
        let mut changes: std::collections::HashMap<lsp::Url, Vec<lsp::TextEdit>> =
            std::collections::HashMap::new();
        for (uri, range) in self.edits {
            changes.entry(uri).or_default().push(lsp::TextEdit {
                range,
                new_text: new_name.to_owned(),
            });
        }
        RenameAnswer::Edit(lsp::WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        })
    }
}

/// One attributed declaration's minted range: the derive families mint
/// their synthesized trees' nodes inside the attributed declaration's
/// own byte range, and every minted span avoids the declaration's
/// written identifier and type spans beside the item's own and its
/// attributes' (the mint's skip list; the written uses come back
/// through `ds_meta::derive::written_use_spans`).
struct MintedRange {
    file: FileId,
    start: u32,
    end: u32,
    /// The written spans inside the range that no minted span ever
    /// equals.
    written: std::collections::HashSet<Span>,
}

impl Session {
    /// The hover answer at the position: the checked type of the covering
    /// expression, rendered through the analysis universe, with its
    /// effect row appended (the enclosing definition's row when no
    /// recorded expression covers the position), preceded by the
    /// declaration tier — the signature spelling and the `///` doc run
    /// of the `pub` package declaration the position names, or of the
    /// registered member its use selects — the same line `ds info`
    /// prints for that declaration. A name one of the package's imports
    /// selects that resolution could not bind answers the linked tier's
    /// line with its doc run when the embedder serves that package's
    /// cached `.dsi`.
    pub(super) fn hover(
        &mut self,
        path: &Path,
        file: FileId,
        line: u32,
        character: u32,
    ) -> Result<Option<HoverAnswer>, QueryError> {
        let offset = convert::offset(
            self.db.files(),
            file,
            lsp::Position { line, character },
            self.encoding,
        );
        let linking = self.linking(file)?;
        let analyzed = linking.analyzed.clone();
        // The smallest covering expression span answers: spans nest, so
        // the tightest one is the expression the cursor sits in.
        let mut best: Option<(u32, u32)> = None;
        let mut best_val = None;
        for (span, val) in &analyzed.checked.expr_types {
            if span.file != file {
                continue;
            }
            let covers = if span.start == span.end {
                offset == span.start
            } else {
                span.start <= offset && offset < span.end
            };
            if covers && best.is_none_or(|(start, end)| span.end - span.start < end - start) {
                best = Some((span.start, span.end));
                best_val = Some(val);
            }
        }
        // The checked-expression half, unchanged in shape: the rendered
        // type plus the row (the expression's own, the enclosing
        // definition's the fallback).
        let mut range = None;
        let mut contents = String::new();
        if let Some(val) = best_val {
            let universe = &analyzed.decls.universe;
            contents = format!("```dreamscript\n{}\n```", universe.render(val.ty));
            // The effect row prefers the tightest covering expression's own
            // row (the effects pass's per-span table, the same covering
            // predicate as the type lookup above); the enclosing definition's
            // row is the fallback when no recorded span covers the position.
            // Both read the linking bundle — the one resolution the checked
            // type above answers — so the row cannot miss or disagree with
            // the type at an import-bound position (the package-free query
            // values record no row for a call their resolution leaves
            // unknown).
            if let Some(row) = linking.effects.row_at(file, offset) {
                contents = format!("{contents}\n~ {}", row.render());
            } else {
                let index = self.db.get::<BlockIndex>(file)?;
                let block = index
                    .blocks
                    .iter()
                    .find(|b| b.span.start <= offset && offset <= b.span.end);
                if let Some(block) = block {
                    for raw in 0..analyzed.package.len() {
                        let Ok(raw) = u32::try_from(raw) else { break };
                        let def = analyzed.package.def(PackageDef::from_raw(raw));
                        if def.span.file == file
                            && block.span.start <= def.span.start
                            && def.span.end <= block.span.end
                        {
                            if let Some(row) = linking.effects.of(PackageDef::from_raw(raw)) {
                                contents = format!("{contents}\n~ {}", row.render());
                            }
                            break;
                        }
                    }
                }
            }
            let (start, end) = best.expect("a covering span exists with a value");
            range = Some(convert::range(
                self.db.files(),
                Span::new(file, start, end),
                self.encoding,
            ));
        }
        // The declaration tier: a name resolving to a `pub` package
        // declaration — or to a registered member — answers its
        // signature spelling with its `///` doc run first; a name one of
        // the package's imports selects — the import-bound def the
        // session's package-free resolution left unknown — answers the
        // linked tier's line instead, never displacing a resolved name.
        let linked = match self.surface(file, offset)? {
            Some(found) => Some(found),
            None => self.linked_surface(path, file, offset),
        };
        if let Some((signature, doc, name_range)) = linked {
            let mut block = format!("```dreamscript\n{signature}\n```");
            if !doc.is_empty() {
                block.push_str("\n\n");
                block.push_str(&doc.join("\n"));
            }
            contents = if contents.is_empty() { block } else { format!("{block}\n\n{contents}") };
            range = range.or(Some(name_range));
        }
        match range {
            Some(range) => Ok(Some(HoverAnswer { contents, range })),
            // Neither a checked expression, a package-declared name, nor
            // an import-selected one: no answer.
            None => Ok(None),
        }
    }

    /// The linked-name tier: a word the hovered document's imports select
    /// — the import-bound def the session's package-free resolution left
    /// unknown — answers its `.dsi` signature line with its `///` doc
    /// run from the embedder's surface provider, both read off the cached
    /// artifact the provider serves, covering the word's range. A
    /// selection's alias binds the name the way the checker's link pass
    /// would, so both spellings serve; the hovered document's own rows
    /// answer first (they are the binder resolution would reach) and
    /// another open member's rows only fill in behind them, in file-id
    /// order; a word nothing selects answers nothing, exactly as before.
    fn linked_surface(
        &mut self,
        path: &Path,
        file: FileId,
        offset: u32,
    ) -> Option<(String, Vec<String>, lsp::Range)> {
        let (word, start, end) = word_at(self.db.files().source(file), offset)?;
        let (package, selected) = self.bound_import(file, &word)?;
        let surface = (self.linked)(path, &package)?;
        let line = surface.signatures.get(&selected)?.clone();
        let doc = surface.docs.get(&selected).cloned().unwrap_or_default();
        Some((
            line,
            doc,
            convert::range(self.db.files(), Span::new(file, start, end), self.encoding),
        ))
    }

    /// The import selection binding `word` for `file`: its own import rows
    /// first, then another open member's — the selection may sit beside
    /// the use in the same package (the cross-document hover precedent),
    /// and the fallback walks the documents in file-id order so two
    /// members importing one name from different packages answer the same
    /// way every request.
    pub(super) fn bound_import(&mut self, file: FileId, word: &str) -> Option<(String, String)> {
        if let Some(hit) = self.import_selection(file, word) {
            return Some(hit);
        }
        let mut others: Vec<FileId> = self
            .docs
            .values()
            .map(|doc| doc.file)
            .filter(|&other| other != file)
            .collect();
        others.sort_unstable_by_key(|other| other.as_u32());
        others
            .into_iter()
            .find_map(|other| self.import_selection(other, word))
    }

    /// The first import selection `file`'s rows bind as `word`: the link
    /// name the row resolves under beside the selected member's own
    /// spelling. `None` for a file whose parse failed and for a word no
    /// row selects.
    fn import_selection(&mut self, file: FileId, word: &str) -> Option<(String, String)> {
        let Ok(parse) = self.db.get::<ParseFile>(file) else {
            return None;
        };
        let Some(ast) = &parse.ast else {
            return None;
        };
        ast.blocks
            .iter()
            .flat_map(|block| block.items.iter())
            .filter_map(|item| match &item.kind {
                ds_parse::ItemKind::Import(import) => Some(import),
                _ => None,
            })
            .find_map(|import| {
                import
                    .select
                    .iter()
                    .find(|selection| {
                        selection
                            .alias
                            .as_ref()
                            .unwrap_or(&selection.name)
                            .name
                            .as_str()
                            == word
                    })
                    .map(|selection| (link_name(import), selection.name.name.clone()))
            })
    }

    /// The refusal message when the position names a name a dependency
    /// package exports: the word is one the session's import rows select
    /// (the hovered document's own first, then another open member's,
    /// the same resolution hover serves), and the embedder's linked tier
    /// serves it as that package's exported definition. Rename there
    /// would edit a subset — the declaring package's own files are no
    /// open documents, and the dependents referencing the name have no
    /// loaded analysis — so the request refuses naming the declaring
    /// package.
    fn cross_package_rename(&mut self, file: FileId, offset: u32) -> Option<String> {
        let (word, ..) = word_at(self.db.files().source(file), offset)?;
        let (link, selected) = self.bound_import(file, &word)?;
        let doc = self.path(file)?;
        let surface = (self.linked)(doc, &link)?;
        if !surface.signatures.contains_key(&selected) {
            return None;
        }
        Some(format!(
            "`{selected}` is declared in package `{link}`: a cross-package rename would also edit \
             that package's own files and every dependent referencing the name, and this session \
             loads the open documents' package alone, so the rename is refused"
        ))
    }

    /// The answer at a position no session resolution names: the
    /// cross-package edit set when the seam serves every piece of it,
    /// the refusal the seam names when it cannot, or the plain
    /// names-nothing refusal when the position names no linked name.
    fn unnamed_position_answer(
        &mut self,
        file: FileId,
        offset: u32,
        new_name: Option<&str>,
    ) -> Result<RenameAnswer, QueryError> {
        match self.cross_package_edit(file, offset)? {
            CrossOutcome::Served(set) => {
                if let Some(new_name) = new_name {
                    if !fresh_name(new_name) {
                        return Ok(RenameAnswer::Refused(format!(
                            "`{new_name}` is not a fresh identifier"
                        )));
                    }
                    return Ok(set.into_edit(new_name));
                }
                Ok(set.into_prepare())
            },
            CrossOutcome::Refused(message) => Ok(RenameAnswer::Refused(message)),
            CrossOutcome::NotCross => Ok(RenameAnswer::Refused(
                self.cross_package_rename(file, offset)
                    .unwrap_or_else(|| "the position names no definition or use".to_owned()),
            )),
        }
    }

    /// The cross-package edit set at one unnamed position: the word one
    /// held import row binds, the linked surface serving its declaring
    /// fact, and a link pass over the session's own trees recording the
    /// import-bound uses. Every piece the seam cannot prove — no served
    /// declaration, a tier the session's analysis does not record, a
    /// member whose text refuses a served span, a second package or
    /// member binding the same spelling, a re-export or module-alias row
    /// whose dependents and qualified uses ride no recorded table, a use
    /// outside the open documents — answers [`CrossOutcome::NotCross`],
    /// keeping the refusal the seam names.
    fn cross_package_edit(
        &mut self,
        file: FileId,
        offset: u32,
    ) -> Result<CrossOutcome, QueryError> {
        let Some((word, word_start, word_end)) = word_at(self.db.files().source(file), offset)
        else {
            return Ok(CrossOutcome::NotCross);
        };
        let Some(rows) = self.link_bound_rows(&word)? else {
            return Ok(CrossOutcome::NotCross);
        };
        // the position's own document binds the name: a word only
        // another member's rows select keeps the refusal the seam
        // names, since
        // its own file's occurrences would bind nothing
        if !rows.iter().any(|row| row.file == file) {
            return Ok(CrossOutcome::NotCross);
        }
        // a re-export's dependents and a module alias's qualified uses
        // ride no table this session proves: the set would be a subset
        if rows.iter().any(|row| row.reexport || row.module_alias) {
            return Ok(CrossOutcome::NotCross);
        }
        // one binding across the open documents: two rows naming
        // different packages, or two members under one spelling, select
        // different declarations
        let first = &rows[0];
        if rows
            .iter()
            .any(|row| row.link != first.link || row.own != first.own)
        {
            return Ok(CrossOutcome::NotCross);
        }
        let doc = self
            .path(file)
            .expect("a bound row's document carries a path");
        let Some(surface) = (self.linked)(doc, &first.link) else {
            return Ok(CrossOutcome::NotCross);
        };
        let Some(declaration) = surface.declarations.get(&first.own) else {
            return Ok(CrossOutcome::NotCross);
        };
        if declaration.kind == LinkedKind::Extern {
            return Ok(CrossOutcome::Refused(
                "extern names are platform link spellings; renaming them is refused".to_owned(),
            ));
        }
        if declaration.kind != LinkedKind::Fn {
            // the type tiers' occurrences are no recorded value uses,
            // and the binding tier's value fact rides no served surface
            return Ok(CrossOutcome::NotCross);
        }
        let mut edits: Vec<(lsp::Url, lsp::Range)> = Vec::new();
        // the declaring declaration and the declaring package's own
        // uses: each served span verified against the very text the
        // client will apply the edit to
        if self
            .served_edit(
                self.encoding,
                &declaration.path,
                declaration.start,
                declaration.end,
                &first.own,
                &mut edits,
            )
            .is_none()
        {
            return Ok(CrossOutcome::NotCross);
        }
        for served in &declaration.uses {
            if self
                .served_edit(
                    self.encoding,
                    &served.path,
                    served.start,
                    served.end,
                    &first.own,
                    &mut edits,
                )
                .is_none()
            {
                return Ok(CrossOutcome::NotCross);
            }
        }
        // the link pass over the document's own root's trees: one
        // served entry per binding row, the declaring span it carries
        // minting the linked def the uses resolve to. The pass reads
        // the current text alone, so a recorded use is exactly a use.
        let expanded = self.db.get::<Expanded>(self.package_of(file))?;
        let declaring_file = self.docs.get(&declaration.path).map(|doc| doc.file);
        let served_span = Span::new(
            declaring_file.unwrap_or_else(|| FileId::new(u32::MAX)),
            declaration.start,
            declaration.end,
        );
        let mut imports = ImportGraph::new();
        for row in &rows {
            imports.add(
                row.import_span,
                ImportSurface::Linked(MemberSurface {
                    templates: Vec::new(),
                    entries: vec![ForeignEntry {
                        name: first.own.clone(),
                        vis: ds_check::Vis::Pub,
                        kind: ForeignKind::Fn,
                        generic: false,
                        defaulted: false,
                        decl_span: served_span,
                        sig: None,
                        row: ds_check::EffectRow::PURE,
                        caps: 0,
                        value: None,
                        ty: None,
                        link: 0,
                        origin: None,
                        via: None,
                        func: None,
                        std: false,
                    }],
                    impls: Vec::new(),
                    inherent: Vec::new(),
                    tags: Vec::new(),
                }),
            );
        }
        let (package, resolutions, _) = ds_check::resolve_package_linked(&expanded.asts, &imports);
        let uses = ds_check::UseIndex::build(&resolutions);
        // every def minted at the served span: the linked def, plus the
        // session's own declaration of the same member when the
        // declaring document is itself open — its uses bind through the
        // package namespace, the import tier never firing there
        let mut targets = Vec::new();
        for raw in 0..package.len() {
            let raw = u32::try_from(raw).expect("def count fits u32");
            let id = PackageDef::from_raw(raw);
            if package.def(id).span == served_span {
                targets.push(id);
            }
        }
        if targets.is_empty() {
            return Ok(CrossOutcome::NotCross);
        }
        for id in targets {
            for span in uses.def_uses(id) {
                let Some(uri) = self.uri(span.file) else {
                    // a use outside the open documents rides no proof:
                    // the set would be a subset
                    return Ok(CrossOutcome::NotCross);
                };
                edits.push((uri, convert::range(self.db.files(), *span, self.encoding)));
            }
        }
        // the selections themselves: each binding row's occurrence
        for row in &rows {
            let Some(uri) = self.uri(row.file) else {
                return Ok(CrossOutcome::NotCross);
            };
            edits.push((
                uri,
                convert::range(self.db.files(), row.bound_span, self.encoding),
            ));
        }
        edits.sort_unstable_by(|a, b| {
            a.0.as_str()
                .cmp(b.0.as_str())
                .then_with(|| a.1.start.cmp(&b.1.start))
                .then_with(|| a.1.end.cmp(&b.1.end))
        });
        edits.dedup();
        Ok(CrossOutcome::Served(CrossSet {
            word: (
                convert::range(
                    self.db.files(),
                    Span::new(file, word_start, word_end),
                    self.encoding,
                ),
                word,
            ),
            edits,
        }))
    }

    /// One served member occurrence turned into an edit: its verified
    /// address below, pushed with the URI it lands under.
    fn served_edit(
        &self,
        enc: convert::Encoding,
        path: &Path,
        start: u32,
        end: u32,
        expected: &str,
        edits: &mut Vec<(lsp::Url, lsp::Range)>,
    ) -> Option<()> {
        let (uri, range) = self.served_location(enc, path, start, end, expected)?;
        edits.push((uri, range));
        Some(())
    }

    /// One served member occurrence's address: the URI and range the
    /// answer names. An open document's own text verifies the span in
    /// place, a member no document carries is read from its path — the
    /// very text the answer addresses — and a drifted, unreadable, or
    /// unaddressable member answers nothing.
    fn served_location(
        &self,
        enc: convert::Encoding,
        path: &Path,
        start: u32,
        end: u32,
        expected: &str,
    ) -> Option<(lsp::Url, lsp::Range)> {
        if let Some(file) = self.docs.get(path).map(|doc| doc.file) {
            let source = self.db.files().source(file);
            source
                .get(start as usize..end as usize)
                .filter(|got| *got == expected)?;
            return Some((
                self.uri(file)?,
                convert::range(self.db.files(), Span::new(file, start, end), enc),
            ));
        }
        let text = std::fs::read_to_string(path).ok()?;
        text.get(start as usize..end as usize)
            .filter(|got| *got == expected)?;
        Some((
            lsp::Url::from_file_path(path).ok()?,
            convert::range_in(&text, start, end, enc)?,
        ))
    }

    /// Every held import row across the open documents binding `word`
    /// under its bound spelling: the link it names, the selected
    /// member's own spelling, the bound occurrence's span, and the row
    /// guards the edit set reads. Documents walk in file-id order, so
    /// the answer is deterministic; a document whose parse failed
    /// contributes no rows.
    fn link_bound_rows(&mut self, word: &str) -> Result<Option<Vec<LinkRow>>, QueryError> {
        let mut files: Vec<FileId> = self.docs.values().map(|doc| doc.file).collect();
        files.sort_unstable_by_key(|file| file.as_u32());
        let mut rows = Vec::new();
        for file in files {
            let parse = self.db.get::<ParseFile>(file)?;
            let Some(ast) = &parse.ast else {
                continue;
            };
            for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
                let ds_parse::ItemKind::Import(import) = &item.kind else {
                    continue;
                };
                if !ds_parse::import_cond(import).held() {
                    continue;
                }
                for selection in &import.select {
                    let bound = selection.alias.as_ref().unwrap_or(&selection.name);
                    if bound.name.as_str() != word {
                        continue;
                    }
                    rows.push(LinkRow {
                        file,
                        link: link_name(import),
                        own: selection.name.name.clone(),
                        bound_span: bound.span,
                        import_span: import.span,
                        reexport: matches!(item.vis, Some(ds_parse::Vis::Pub(_))),
                        module_alias: import.alias.is_some(),
                    });
                }
            }
        }
        Ok((!rows.is_empty()).then_some(rows))
    }

    /// The declaration tier of the name at the position: the resolution's
    /// target when the position names a use, the declaration itself when
    /// it names the definition. A `pub` package-level definition answers
    /// its signature spelling and its `///` doc run (locals and non-
    /// exported declarations stay out, `pub(pkg)` included); a registered
    /// member — a trait's member fn, an inherent impl's function — answers
    /// the same pair over its own `fn` declaration, the callable surface
    /// the call sites select. The renderer is the one `ds info` prints,
    /// one declaration's signature over its own parse tree.
    fn surface(
        &mut self,
        file: FileId,
        offset: u32,
    ) -> Result<Option<(String, Vec<String>, lsp::Range)>, QueryError> {
        let ranges = self.minted_ranges(file)?;
        let Some((name_span, target)) = self.target_at(file, offset, &ranges)? else {
            return Ok(None);
        };
        let answer = match target {
            Target::Def(def) => {
                let resolved = self.linking(file)?.resolved.clone();
                let decl = resolved.package.def(def);
                // A linked member's declaration answers the embedder's
                // `.dsi` tier: its source is no open document, and the
                // read tier is the one a repin mid-session re-keys.
                if self.uri(decl.span.file).is_none() && decl.span.file != self.ambient {
                    return Ok(None);
                }
                let parse = self.db.get::<ParseFile>(decl.span.file)?;
                let Some(ast) = &parse.ast else {
                    return Ok(None);
                };
                // Top-level items never nest, so the item whose span holds
                // the defining name occurrence is the declaration.
                let Some(item) =
                    ast.blocks
                        .iter()
                        .flat_map(|block| block.items.iter())
                        .find(|item| {
                            item.span.start <= decl.span.start && decl.span.end <= item.span.end
                        })
                else {
                    return Ok(None);
                };
                if !matches!(item.vis, Some(ds_parse::Vis::Pub(_))) {
                    return Ok(None);
                }
                let src = self.db.files().source(item.span.file);
                let mut line = String::new();
                ds_fmt::signature::item(&mut line, src, item);
                if line.trim_end().is_empty() {
                    return Ok(None);
                }
                let doc = item
                    .doc
                    .iter()
                    .map(|t| ds_parse::doc_body(src, t).to_owned())
                    .collect();
                Some((line.trim_end().to_owned(), doc))
            },
            Target::Method(id) => {
                let resolved = self.linking(file)?.resolved.clone();
                let method = resolved.package.method(id);
                if self.uri(method.span.file).is_none() && method.span.file != self.ambient {
                    return Ok(None);
                }
                let parse = self.db.get::<ParseFile>(method.span.file)?;
                let Some(ast) = &parse.ast else {
                    return Ok(None);
                };
                let Some(item) =
                    ast.blocks
                        .iter()
                        .flat_map(|block| block.items.iter())
                        .find(|item| {
                            item.span.start <= method.span.start && method.span.end <= item.span.end
                        })
                else {
                    return Ok(None);
                };
                let src = self.db.files().source(method.span.file);
                let Some(fd) = member_decl(item, method.span) else {
                    return Ok(None);
                };
                let mut line = String::new();
                ds_fmt::signature::member_fn(&mut line, src, fd);
                if line.trim_end().is_empty() {
                    return Ok(None);
                }
                let doc = fd
                    .doc
                    .iter()
                    .map(|t| ds_parse::doc_body(src, t).to_owned())
                    .collect();
                Some((line.trim_end().to_owned(), doc))
            },
            _ => None,
        };
        Ok(answer.map(|(line, doc)| {
            (
                line,
                doc,
                convert::range(self.db.files(), name_span, self.encoding),
            )
        }))
    }

    /// The definitions of the name use at the position: the linked
    /// resolution's target — the one resolution the session's other
    /// position answers read — mapped to the open documents the target
    /// spans live in; a use the resolution leaves unnamed answers the
    /// served `.dsi` declaring fact's location instead. A name nothing
    /// resolves and no served fact declares answers nothing.
    pub(super) fn definition(
        &mut self,
        file: FileId,
        line: u32,
        character: u32,
    ) -> Result<Vec<lsp::Location>, QueryError> {
        let offset = convert::offset(
            self.db.files(),
            file,
            lsp::Position { line, character },
            self.encoding,
        );
        let resolved = self.linking(file)?.resolved.clone();
        let package = &resolved.package;
        let Some(index) = package.file_position(file) else {
            return Ok(Vec::new());
        };
        let Some(res) = resolved.resolutions[index].enclosing(Span::new(file, offset, offset))
        else {
            return Ok(self.linked_definition(file, offset));
        };
        let targets = match res {
            Res::Def(id) => vec![package.def(*id).span],
            Res::Local { bind } => vec![*bind],
            Res::TraitMethod(id) => vec![package.method(*id).span],
            Res::Dot(DotRes::Free { func, .. } | DotRes::Module { func }) => {
                vec![package.def(*func).span]
            },
            Res::Dot(DotRes::Methods { candidates } | DotRes::Static { candidates }) => candidates
                .iter()
                .map(|id| package.method(*id).span)
                .collect(),
            // A field call's name is the receiver's field label, a
            // declaration the value-namespace tables never hold. The
            // handler forms and a bare module alias name no definition
            // behind them (the alias's members are the cross-package
            // scope round's).
            Res::Dot(DotRes::Field) | Res::Handler | Res::Module(_) => Vec::new(),
        };
        let files = self.db.files();
        let locations: Vec<lsp::Location> = targets
            .into_iter()
            .filter_map(|span| {
                self.uri(span.file).map(|uri| lsp::Location {
                    uri,
                    range: convert::range(files, span, self.encoding),
                })
            })
            .collect();
        if locations.is_empty() {
            // every target lives in a file no document carries — a
            // linked member's display span, the ambient — so the served
            // declaring fact is the addressable answer, when one serves
            return Ok(self.linked_definition(file, offset));
        }
        Ok(locations)
    }

    /// The served declaring fact at one unnamed position: the word one
    /// of the session's import rows selects — the import-bound use the
    /// resolution names nothing for — answers the `.dsi` declaration's
    /// member location, the served span verified against the declaring
    /// file's own text exactly as the rename seam's edits verify. No
    /// row, no served surface, no served declaration, or a drifted
    /// member answers nothing: the session fabricates no location.
    fn linked_definition(&mut self, file: FileId, offset: u32) -> Vec<lsp::Location> {
        let Some((word, ..)) = word_at(self.db.files().source(file), offset) else {
            return Vec::new();
        };
        let Some((link, selected)) = self.bound_import(file, &word) else {
            return Vec::new();
        };
        let Some(doc) = self.path(file) else {
            return Vec::new();
        };
        let Some(surface) = (self.linked)(doc, &link) else {
            return Vec::new();
        };
        let Some(declaration) = surface.declarations.get(&selected) else {
            return Vec::new();
        };
        let Some((uri, range)) = self.served_location(
            self.encoding,
            &declaration.path,
            declaration.start,
            declaration.end,
            &selected,
        ) else {
            return Vec::new();
        };
        vec![lsp::Location { uri, range }]
    }

    /// The completion items at the position, ranked by the typed prefix:
    /// a member position with a checked receiver answers the receiver's
    /// members; a type position answers the in-scope type variables ahead
    /// of the visible type names; every other position answers the names
    /// visible there — the ambient's declarations, the package's others,
    /// then the enclosing local scopes innermost-first — plus, behind a
    /// typed keyword prefix, the fixed skeletons the position's
    /// probe-decided site admits, and, behind an unresolved typed prefix
    /// at a bare-name or type position, the auto-import tier's edits over
    /// the exported ambient members whose names prefix-match.
    pub(super) fn completion(
        &mut self,
        file: FileId,
        line: u32,
        character: u32,
    ) -> Result<Vec<lsp::CompletionItem>, QueryError> {
        let offset = convert::offset(
            self.db.files(),
            file,
            lsp::Position { line, character },
            self.encoding,
        );
        let (prefix, dot) = {
            let source = self.db.files().source(file);
            (
                completion::typed_prefix(source, offset),
                completion::member_dot(source, offset),
            )
        };
        // An import row answers the row's own vocabulary: the link-name
        // stem, the path's pending segment, the selection list's served
        // exports — the file's value and type scope names no row slot
        // admits.
        if let Some(slot) = {
            let source = self.db.files().source(file);
            completion::import_row(source, offset)
        } {
            let items = match slot {
                completion::RowSlot::Stem => {
                    let mut items = vec![lsp::CompletionItem {
                        label: "@std".to_owned(),
                        kind: Some(lsp::CompletionItemKind::MODULE),
                        ..lsp::CompletionItem::default()
                    }];
                    if let Some(doc) = self.path(file) {
                        items.extend((self.link_names)(doc).into_iter().map(|name| {
                            lsp::CompletionItem {
                                label: name,
                                kind: Some(lsp::CompletionItemKind::MODULE),
                                ..lsp::CompletionItem::default()
                            }
                        }));
                    }
                    items
                },
                completion::RowSlot::Module { link } if link == "@std" => ds_stdlib::STD_MODULES
                    .iter()
                    .map(|module| lsp::CompletionItem {
                        label: module.name.to_owned(),
                        kind: Some(lsp::CompletionItemKind::MODULE),
                        ..lsp::CompletionItem::default()
                    })
                    .collect(),
                // Another path serves no member table the session reads.
                completion::RowSlot::Module { .. } => Vec::new(),
                completion::RowSlot::Select { link } => self.selection_items(file, &link)?,
            };
            return Ok(completion::rank(items, &prefix));
        }
        // A member position with a checked receiver answers the members
        // alone; one with no checked receiver falls through to the scope
        // answer below (never a guess at members). The analysis is the
        // session's linked bundle, the one hover reads: a receiver whose
        // annotated type only an import selection binds carries its
        // members there and nowhere in the package-free query values.
        if let Some(dot) = dot {
            let analyzed = self.linking(file)?.analyzed.clone();
            let ast = self.db.get::<ParseFile>(file)?.ast;
            if let Some(recv) = completion::receiver_val(&analyzed, ast.as_deref(), file, dot) {
                return Ok(completion::rank(
                    completion::members(&analyzed, recv),
                    &prefix,
                ));
            }
        }
        let parse = self.db.get::<ParseFile>(file)?;
        if let Some(ast) = &parse.ast {
            let resolved = self.db.get::<Resolve>(self.package_of(file))?;
            if let Some(vars) = completion::type_vars(ast, &resolved.package, file, offset) {
                let frames = self.db.get::<ScopeIndex>(file)?.frames;
                let entries =
                    ds_check::scope::visible_at(&frames, &resolved.package, self.ambient, offset);
                let mut items = completion::type_items(&vars, &entries);
                // The auto-import tier serves a type position behind an
                // unresolved typed prefix: no in-scope type variable,
                // `Self`, or visible type-namespace name carries the
                // prefix's own spelling.
                if !prefix.is_empty()
                    && vars.names.iter().all(|(name, _)| name != &prefix)
                    && (!vars.self_in_scope || prefix != "Self")
                    && entries.iter().all(|entry| {
                        !completion::type_namespace(entry.kind) || entry.name != prefix
                    })
                {
                    autoimport::attach(
                        &mut items,
                        &autoimport::Inputs {
                            files: self.db.files(),
                            file,
                            source: self.db.files().source(file),
                            ast,
                            package: &resolved.package,
                            ambient: self.ambient,
                            encoding: self.encoding,
                        },
                        &prefix,
                        autoimport::Namespace::Type,
                    );
                }
                return Ok(completion::rank(items, &prefix));
            }
        }
        let frames = self.db.get::<ScopeIndex>(file)?.frames;
        let resolved = self.db.get::<Resolve>(self.package_of(file))?;
        let entries = ds_check::scope::visible_at(&frames, &resolved.package, self.ambient, offset);
        let mut items: Vec<lsp::CompletionItem> = entries
            .iter()
            .map(|entry| lsp::CompletionItem {
                label: entry.name.clone(),
                kind: Some(convert::completion_kind(entry.kind)),
                ..lsp::CompletionItem::default()
            })
            .collect();
        // The skeletons ride the scope answer behind a typed keyword
        // prefix — never at a member position, where the dot names a
        // field or member spelling no skeleton expands into — and the
        // rank's stable sort keeps each behind every same-prefix name.
        if dot.is_none() {
            let source = self.db.files().source(file);
            items.extend(completion::snippets(source, offset, &prefix));
            // The auto-import tier serves a bare-name position behind an
            // unresolved typed prefix: no visible name carries the
            // prefix's own spelling. A member position never takes it —
            // importing a name serves no dot — and a poisoned parse
            // answers no edit (no rows to read).
            if !prefix.is_empty()
                && entries.iter().all(|entry| entry.name != prefix)
                && let Some(ast) = &parse.ast
            {
                autoimport::attach(
                    &mut items,
                    &autoimport::Inputs {
                        files: self.db.files(),
                        file,
                        source,
                        ast,
                        package: &resolved.package,
                        ambient: self.ambient,
                        encoding: self.encoding,
                    },
                    &prefix,
                    autoimport::Namespace::Value,
                );
            }
        }
        Ok(completion::rank(items, &prefix))
    }

    /// The selection list's candidates: a served surface's export names
    /// with their `.dsi` typing, the reserved stem's exported ambient
    /// members (the merged reading validates an `@std` selection against
    /// the merged namespace), and nothing where no surface serves the
    /// link.
    fn selection_items(
        &mut self,
        file: FileId,
        link: &str,
    ) -> Result<Vec<lsp::CompletionItem>, QueryError> {
        if link == "@std" {
            let resolved = self.db.get::<Resolve>(self.package_of(file))?;
            return Ok(resolved
                .package
                .defs()
                .filter(|def| def.span.file == self.ambient && def.vis.exported())
                .map(|def| lsp::CompletionItem {
                    label: def.name.clone(),
                    kind: Some(convert::completion_kind(def.kind.into())),
                    ..lsp::CompletionItem::default()
                })
                .collect());
        }
        let Some(surface) = self.path(file).and_then(|doc| (self.linked)(doc, link)) else {
            return Ok(Vec::new());
        };
        // A served surface answers each exported name with its `.dsi`
        // signature line — the declaring fact the hover tier renders,
        // here the candidate's typing. The map's iteration order is not
        // an answer's, so the labels sort.
        let mut items: Vec<lsp::CompletionItem> = surface
            .signatures
            .iter()
            .map(|(name, line)| lsp::CompletionItem {
                label: name.clone(),
                kind: surface
                    .declarations
                    .get(name)
                    .map(|decl| convert::linked_kind(decl.kind)),
                detail: Some(line.clone()),
                ..lsp::CompletionItem::default()
            })
            .collect();
        items.sort_unstable_by(|a, b| a.label.cmp(&b.label));
        Ok(items)
    }

    /// The resolved target at the position together with the name
    /// occurrence that names it: the covering use's resolution, else the
    /// definition, local binder, or registered method whose own name the
    /// position names (declaration positions record no use). `None`
    /// answers for positions on no name.
    fn target_at(
        &mut self,
        file: FileId,
        offset: u32,
        ranges: &[MintedRange],
    ) -> Result<Option<(Span, Target)>, QueryError> {
        let resolved = self.linking(file)?.resolved.clone();
        let package = &resolved.package;
        let covering = package
            .file_position(file)
            .and_then(|index| resolved.resolutions[index].covering(Span::new(file, offset, offset)))
            // a use recorded inside a synthesized item's range is minted
            // source: the position names nothing written
            .filter(|&(use_span, _)| !Self::minted_hit(ranges, use_span));
        if let Some((use_span, res)) = covering {
            return Ok(match res {
                Res::Def(id) => Some((use_span, Target::Def(*id))),
                Res::Local { bind } => Some((use_span, Target::Local(*bind))),
                Res::TraitMethod(id) => Some((use_span, Target::Method(*id))),
                Res::Dot(DotRes::Free { func, .. }) => Some((use_span, Target::Def(*func))),
                Res::Dot(DotRes::Methods { candidates } | DotRes::Static { candidates }) => {
                    // The checker's type-directed selection names the
                    // member behind the dot; a call whose selection is
                    // missing failed its own check, and the raw
                    // candidates name no single member. The answer is
                    // the shared seam's, never a re-decision here.
                    let analyzed = self.linking(file)?.analyzed.clone();
                    Some((
                        use_span,
                        match member_selection(&analyzed, use_span, candidates) {
                            MemberSelection::Selected(method) => Target::Method(method),
                            MemberSelection::Union(list) => Target::Methods(list),
                        },
                    ))
                },
                // The field tier, the module-qualified tier, the
                // handler forms, and a module alias name no single
                // target behind them.
                Res::Dot(DotRes::Field | DotRes::Module { .. }) | Res::Handler | Res::Module(_) => {
                    None
                },
            });
        }
        for raw in 0..package.len() {
            let def = package.def(PackageDef::from_raw(
                u32::try_from(raw).expect("def count fits u32"),
            ));
            if def.span.file == file
                && !Self::minted_hit(ranges, def.span)
                && def.span.start <= offset
                && offset < def.span.end
            {
                return Ok(Some((
                    def.span,
                    Target::Def(PackageDef::from_raw(
                        u32::try_from(raw).expect("def count fits u32"),
                    )),
                )));
            }
        }
        for (raw, method) in package.methods().enumerate() {
            if method.span.file == file
                && !Self::minted_hit(ranges, method.span)
                && method.span.start <= offset
                && offset < method.span.end
            {
                return Ok(Some((
                    method.span,
                    Target::Method(MethodId::from_raw(
                        u32::try_from(raw).expect("method count fits u32"),
                    )),
                )));
            }
        }
        // A trait impl's own member fn name is not registered (the
        // trait's member is the one candidate); a position on it names
        // that member through the impl's trait reference.
        if let Some((name_span, id)) = self.impl_member_at(file, offset)? {
            return Ok(Some((name_span, Target::Method(id))));
        }
        // A local binder's own name: the scope frames carry every binder.
        let frames = self.db.get::<ScopeIndex>(file)?.frames;
        Ok(frames
            .iter()
            .flat_map(|frame| frame.bindings.iter())
            .filter(|binding| !Self::minted_hit(ranges, binding.span))
            .find(|binding| binding.span.start <= offset && offset < binding.span.end)
            .map(|binding| (binding.span, Target::Local(binding.span))))
    }

    /// Every binder of the local's defining scope that shares its name:
    /// or-pattern alternatives rebind one name, so a local's declaration
    /// side is possibly several binder spans. The defining scope is the
    /// innermost frame holding the binder the resolution recorded.
    fn local_binders(&mut self, bind: Span) -> Result<Vec<Span>, QueryError> {
        let frames = self.db.get::<ScopeIndex>(bind.file)?.frames;
        let name = self.source_name(bind);
        let Some(frame) = frames
            .iter()
            .filter(|frame| {
                frame.span.file == bind.file
                    && frame.span.start <= bind.start
                    && bind.end <= frame.span.end
            })
            .min_by_key(|frame| frame.span.end - frame.span.start)
        else {
            return Ok(vec![bind]);
        };
        let binders: Vec<Span> = frame
            .bindings
            .iter()
            .filter(|binding| binding.name == name)
            .map(|binding| binding.span)
            .collect();
        Ok(if binders.is_empty() { vec![bind] } else { binders })
    }

    /// Every trait impl's own member fn name occurrence with the trait its
    /// impl resolves to: `(trait def, name span, name text)`, in file then
    /// source order. The trait reference resolves through the same
    /// resolution table every other answer reads, so a same-named impl of
    /// another trait never lands in the set. Trait impls do not
    /// re-register their members — the trait's own member is the one
    /// candidate — so this walk is the only place an impl's member name
    /// occurrence is named.
    fn impl_member_names(
        &mut self,
        file: FileId,
    ) -> Result<Vec<(PackageDef, Span, String)>, QueryError> {
        let resolved = self.linking(file)?.resolved.clone();
        let mut out = Vec::new();
        for (index, member) in resolved.package.files().enumerate() {
            let Some(res) = resolved.resolutions.get(index) else {
                continue;
            };
            let parse = self.db.get::<ParseFile>(member)?;
            let Some(ast) = &parse.ast else {
                continue;
            };
            for imp in ast
                .blocks
                .iter()
                .flat_map(|block| block.items.iter())
                // a derive-synthesized impl carries no written member
                // occurrence: its member names are minted source
                .filter(|item| !item.synthesized)
                .filter_map(|item| match &item.kind {
                    ds_parse::ItemKind::Impl(imp) => Some(imp),
                    _ => None,
                })
            {
                let Some(trait_ref) = &imp.trait_ref else {
                    continue;
                };
                let [head] = trait_ref.path.segments.as_slice() else {
                    continue;
                };
                let Some(Res::Def(def)) = res.get(head.span) else {
                    continue;
                };
                out.extend(
                    imp.fns
                        .iter()
                        .map(|f| (*def, f.name.span, f.name.name.clone())),
                );
            }
        }
        Ok(out)
    }

    /// The registered trait member a trait impl's own member fn name
    /// occurrence names at the position.
    fn impl_member_at(
        &mut self,
        file: FileId,
        offset: u32,
    ) -> Result<Option<(Span, MethodId)>, QueryError> {
        let resolved = self.linking(file)?.resolved.clone();
        let package = &resolved.package;
        for &(def, span, ref name) in &self.impl_member_names(file)? {
            if span.file != file || !(span.start <= offset && offset < span.end) {
                continue;
            }
            let owns = |id: MethodId| {
                matches!(&package.method(id).owner,
                    MethodOwner::Trait(owner) if *owner == def)
            };
            let Some(id) = package.method_candidates(name).find(|&id| owns(id)) else {
                continue;
            };
            return Ok(Some((span, id)));
        }
        Ok(None)
    }

    /// The declaration-side name occurrences of one registered member: its
    /// own declaration, plus — when it belongs to a trait — every impl's
    /// same-named member fn (its own name is the trait member's spelling,
    /// so a rename covers them alike).
    fn member_decl_spans(&mut self, file: FileId, id: MethodId) -> Result<Vec<Span>, QueryError> {
        let resolved = self.linking(file)?.resolved.clone();
        let package = &resolved.package;
        let method = package.method(id);
        let MethodOwner::Trait(trait_def) = &method.owner else {
            return Ok(vec![method.span]);
        };
        let mut spans = vec![method.span];
        spans.extend(
            self.impl_member_names(file)?
                .iter()
                .filter(|&&(def, _, ref name)| def == *trait_def && name == &method.name)
                .map(|&(_, span, _)| span),
        );
        Ok(spans)
    }

    /// The source spelling of one span's text.
    pub(super) fn source_name(&self, span: Span) -> String {
        self.db.files().source(span.file)[span.start as usize..span.end as usize].to_owned()
    }

    /// The attributed declarations' minted ranges across the package's
    /// files. A resolution record inside one of these ranges names
    /// synthesized source unless it carries a written span — the same
    /// synthesis boundary the semantic-token walk applies when it skips
    /// the `synthesized`-marked trees.
    fn minted_ranges(&mut self, file: FileId) -> Result<Vec<MintedRange>, QueryError> {
        let resolved = self.linking(file)?.resolved.clone();
        let mut files: Vec<FileId> = resolved.package.files().collect();
        files.sort_unstable_by_key(|file| file.as_u32());
        let mut out = Vec::new();
        for file in files {
            let parse = self.db.get::<ParseFile>(file)?;
            let Some(ast) = &parse.ast else {
                continue;
            };
            for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
                if item.synthesized || item.attrs.is_empty() {
                    continue;
                }
                out.push(MintedRange {
                    file,
                    start: item.span.start,
                    end: item.span.end,
                    written: ds_meta::derive::written_use_spans(item),
                });
            }
        }
        Ok(out)
    }

    /// Whether `span` records a minted occurrence: the span lies inside
    /// an attributed declaration's range and carries none of its written
    /// spans.
    fn minted_hit(ranges: &[MintedRange], span: Span) -> bool {
        ranges.iter().any(|range| {
            range.file == span.file
                && range.start <= span.start
                && span.end <= range.end
                && !range.written.contains(&span)
        })
    }

    /// Whether the source spells `name` as a whole word exactly at
    /// `span`: the slice matches and the bytes on both sides sit outside
    /// an identifier run. A minted span over the declaration's
    /// unattributed bytes can coincide with the name's spelling only
    /// inside a longer written run, which this check refuses.
    fn spells_whole_name(&self, span: Span, name: &str) -> bool {
        let source = self.db.files().source(span.file);
        let Some(got) = source.get(span.start as usize..span.end as usize) else {
            return false;
        };
        let edge = |byte: Option<u8>| {
            byte.is_none_or(|b| !(b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80))
        };
        let before = if span.start == 0 {
            None
        } else {
            source.as_bytes().get(span.start as usize - 1).copied()
        };
        got == name && edge(before) && edge(source.as_bytes().get(span.end as usize).copied())
    }

    /// Whether the definition at `span` declares an `extern` function:
    /// the surface fact at its own file's parse tree (extern names are
    /// platform link spellings, not fresh names).
    fn is_extern(&mut self, span: Span) -> Result<bool, QueryError> {
        let parse = self.db.get::<ParseFile>(span.file)?;
        Ok(parse.ast.as_deref().is_some_and(|ast| {
            ast.blocks.iter().any(|block| {
                block.items.iter().any(|item| {
                    matches!(&item.kind, ds_parse::ItemKind::ExternFn(f) if f.name.span == span)
                })
            })
        }))
    }

    /// The references of the name at the position: every use resolving
    /// to the same target across the package, plus the target's own
    /// declaration when the client asks. Uses inside the ambient answer
    /// no location: no open document carries their file.
    pub(super) fn references(
        &mut self,
        file: FileId,
        line: u32,
        character: u32,
        include_declaration: bool,
    ) -> Result<Vec<lsp::Location>, QueryError> {
        let offset = convert::offset(
            self.db.files(),
            file,
            lsp::Position { line, character },
            self.encoding,
        );
        let ranges = self.minted_ranges(file)?;
        let Some((_, target)) = self.target_at(file, offset, &ranges)? else {
            return Ok(Vec::new());
        };
        let resolved = self.linking(file)?.resolved.clone();
        let mut spans: Vec<Span> = Vec::new();
        match target {
            Target::Def(id) => {
                if include_declaration {
                    spans.push(resolved.package.def(id).span);
                }
                spans.extend(resolved.uses.def_uses(id).iter().copied());
            },
            Target::Local(bind) => {
                let binders = self.local_binders(bind)?;
                if include_declaration {
                    spans.extend(binders.iter().copied());
                }
                for binder in &binders {
                    spans.extend(resolved.uses.local_uses(*binder).iter().copied());
                }
            },
            Target::Method(id) => {
                if include_declaration {
                    spans.extend(self.member_decl_spans(file, id)?);
                }
                spans.extend(resolved.uses.method_uses(id).iter().copied());
                let analyzed = self.linking(file)?.analyzed.clone();
                spans.extend(
                    analyzed
                        .checked
                        .method_selections
                        .iter()
                        .filter(|&(_, &selected)| selected == id)
                        .map(|(&span, _)| span),
                );
            },
            Target::Methods(candidates) => {
                for id in candidates {
                    if include_declaration {
                        spans.push(resolved.package.method(id).span);
                    }
                    spans.extend(resolved.uses.method_uses(id).iter().copied());
                }
            },
        }
        spans.sort_unstable_by_key(|span| (span.file.as_u32(), span.start));
        spans.dedup();
        // A recorded span inside an attributed declaration's range names
        // minted source unless it carries one of the declaration's
        // written spans, so the derive's own occurrences never answer.
        spans.retain(|span| !Self::minted_hit(&ranges, *span));
        let files = self.db.files();
        Ok(spans
            .into_iter()
            .filter_map(|span| {
                self.uri(span.file).map(|uri| lsp::Location {
                    uri,
                    range: convert::range(files, span, self.encoding),
                })
            })
            .collect())
    }

    /// The rename-ready answer at the position: the name's range and its
    /// current spelling, or a refusal message.
    pub(super) fn prepare_rename(
        &mut self,
        file: FileId,
        line: u32,
        character: u32,
    ) -> Result<RenameAnswer, QueryError> {
        let offset = convert::offset(
            self.db.files(),
            file,
            lsp::Position { line, character },
            self.encoding,
        );
        let ranges = self.minted_ranges(file)?;
        let Some((name_span, target)) = self.target_at(file, offset, &ranges)? else {
            return self.unnamed_position_answer(file, offset, None);
        };
        match target {
            Target::Def(id) => {
                let resolved = self.linking(file)?.resolved.clone();
                let def = resolved.package.def(id);
                if self.uri(def.span.file).is_none() {
                    // A linked member renames through the served
                    // declaring facts, never a plain substitution here.
                    if def.span.file != self.ambient {
                        return self.unnamed_position_answer(file, offset, None);
                    }
                    return Ok(RenameAnswer::Refused(
                        "the name lives in the stdlib ambient, which no open document can edit"
                            .to_owned(),
                    ));
                }
                if self.is_extern(def.span)? {
                    return Ok(RenameAnswer::Refused(
                        "extern names are platform link spellings; renaming them is refused"
                            .to_owned(),
                    ));
                }
                if Self::is_language_name(&def.name) {
                    return Ok(RenameAnswer::Refused(
                        "`self` is a language name; renaming is refused".to_owned(),
                    ));
                }
                let range = convert::range(self.db.files(), name_span, self.encoding);
                Ok(RenameAnswer::Prepare(range, def.name.clone()))
            },
            Target::Local(bind) => {
                let name = self.source_name(bind);
                if Self::is_language_name(&name) {
                    return Ok(RenameAnswer::Refused(
                        "`self` is a language name; renaming is refused".to_owned(),
                    ));
                }
                let range = convert::range(self.db.files(), name_span, self.encoding);
                Ok(RenameAnswer::Prepare(range, name))
            },
            Target::Method(id) => {
                let resolved = self.linking(file)?.resolved.clone();
                let method = resolved.package.method(id);
                if self.uri(method.span.file).is_none() {
                    if method.span.file != self.ambient {
                        return self.unnamed_position_answer(file, offset, None);
                    }
                    return Ok(RenameAnswer::Refused(
                        "the member lives in the stdlib ambient, which no open document can edit"
                            .to_owned(),
                    ));
                }
                let range = convert::range(self.db.files(), name_span, self.encoding);
                Ok(RenameAnswer::Prepare(range, method.name.clone()))
            },
            Target::Methods(_) => Ok(RenameAnswer::Refused(
                "the dot-call's type-directed selection did not settle; the call itself fails its \
                 check, so it names no member"
                    .to_owned(),
            )),
        }
    }

    /// Whether a name is a reserved language spelling.
    fn is_language_name(name: &str) -> bool {
        name == "self" || name == "Self"
    }

    /// The rename of the name at the position: a plain substitution of
    /// `new_name` over the target's declaration and every use, or a
    /// refusal message.
    pub(super) fn rename(
        &mut self,
        file: FileId,
        line: u32,
        character: u32,
        new_name: &str,
    ) -> Result<RenameAnswer, QueryError> {
        let offset = convert::offset(
            self.db.files(),
            file,
            lsp::Position { line, character },
            self.encoding,
        );
        let ranges = self.minted_ranges(file)?;
        let Some((_, target)) = self.target_at(file, offset, &ranges)? else {
            return self.unnamed_position_answer(file, offset, Some(new_name));
        };
        if !fresh_name(new_name) {
            return Ok(RenameAnswer::Refused(format!(
                "`{new_name}` is not a fresh identifier"
            )));
        }
        let resolved = self.linking(file)?.resolved.clone();
        let mut spans = match target {
            Target::Def(id) => {
                let def = resolved.package.def(id);
                // The refusal order matches prepare-rename's, so one name
                // refuses for the same reason on both requests.
                if self.uri(def.span.file).is_none() {
                    if def.span.file != self.ambient {
                        return self.unnamed_position_answer(file, offset, Some(new_name));
                    }
                    return Ok(RenameAnswer::Refused(
                        "the name lives in the stdlib ambient, which no open document can edit"
                            .to_owned(),
                    ));
                }
                if self.is_extern(def.span)? {
                    return Ok(RenameAnswer::Refused(
                        "extern names are platform link spellings; renaming them is refused"
                            .to_owned(),
                    ));
                }
                let mut spans = vec![def.span];
                spans.extend(resolved.uses.def_uses(id).iter().copied());
                spans
            },
            Target::Local(bind) => {
                let mut spans = self.local_binders(bind)?;
                let mut uses = Vec::new();
                for binder in &spans {
                    uses.extend(resolved.uses.local_uses(*binder).iter().copied());
                }
                spans.extend(uses);
                spans
            },
            Target::Method(id) => {
                let mut spans = self.member_decl_spans(file, id)?;
                spans.extend(resolved.uses.method_uses(id).iter().copied());
                let analyzed = self.linking(file)?.analyzed.clone();
                spans.extend(
                    analyzed
                        .checked
                        .method_selections
                        .iter()
                        .filter(|&(_, &selected)| selected == id)
                        .map(|(&span, _)| span),
                );
                spans
            },
            Target::Methods(_) => {
                return Ok(RenameAnswer::Refused(
                    "the dot-call's type-directed selection did not settle; the call itself fails \
                     its check, so it names no member"
                        .to_owned(),
                ));
            },
        };
        spans.sort_unstable_by_key(|span| (span.file.as_u32(), span.start));
        spans.dedup();
        // A derive-synthesized occurrence rides no written bytes: the
        // mint allocates its spans inside the attributed declaration's
        // own range, so every recorded position inside one of those
        // ranges that carries no written span is minted source and drops
        // here — the same criterion the semantic-token walk applies to
        // the synthesized trees.
        spans.retain(|span| !Self::minted_hit(&ranges, *span));
        if spans.is_empty() {
            return Ok(RenameAnswer::Refused(
                "the position names a derive-synthesized declaration, which carries no written \
                 occurrence to rename"
                    .to_owned(),
            ));
        }
        // The old name is the spelling every survivor must carry: the
        // declaration side from the tables, the local side from its own
        // bytes.
        let old_name = match target {
            Target::Def(id) => resolved.package.def(id).name.clone(),
            Target::Local(bind) => self.source_name(bind),
            Target::Method(id) => resolved.package.method(id).name.clone(),
            Target::Methods(_) => unreachable!("the ambiguous dot-call refused above"),
        };
        // Every emitted edit replaces a whole-word occurrence of the old
        // name: an edit slicing anything else would corrupt the source,
        // so the request fails loudly instead of emitting one.
        for span in &spans {
            assert!(
                self.spells_whole_name(*span, &old_name),
                "a rename edit would slice {:?}, not the whole name {old_name:?}",
                self.source_name(*span),
            );
        }
        // An edit reaching a file with no open document (the ambient)
        // has nowhere to land: the rename refuses.
        if spans.iter().any(|span| self.uri(span.file).is_none()) {
            return Ok(RenameAnswer::Refused(
                "the rename reaches the stdlib ambient, which no open document can edit".to_owned(),
            ));
        }
        let files = self.db.files();
        let mut changes: std::collections::HashMap<lsp::Url, Vec<lsp::TextEdit>> =
            std::collections::HashMap::new();
        for span in spans {
            let uri = self
                .uri(span.file)
                .expect("every span's file carries an open document");
            changes.entry(uri).or_default().push(lsp::TextEdit {
                range: convert::range(files, span, self.encoding),
                new_text: new_name.to_owned(),
            });
        }
        Ok(RenameAnswer::Edit(lsp::WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }))
    }

    /// The document's top-level symbols out of its parse tree.
    pub(super) fn symbols(&mut self, file: FileId) -> Result<Vec<lsp::DocumentSymbol>, QueryError> {
        let parse = self.db.get::<ParseFile>(file)?;
        let Some(ast) = &parse.ast else {
            return Ok(Vec::new());
        };
        Ok(convert::symbols(self.db.files(), ast, self.encoding))
    }

    /// The document's folding ranges out of its parse tree: each braced
    /// body, each braced member list, and each `##` separator section
    /// that spans more than one line. A document whose parse failed
    /// answers none.
    pub(super) fn folding(&mut self, file: FileId) -> Result<Vec<lsp::FoldingRange>, QueryError> {
        let parse = self.db.get::<ParseFile>(file)?;
        let Some(ast) = &parse.ast else {
            return Ok(Vec::new());
        };
        // The shared walk's constructor probes decide only how a bracketed
        // argument traverses; the document's own package answers that probe.
        let resolved = self.db.get::<Resolve>(self.package_of(file))?;
        Ok(crate::folding::ranges(
            self.db.files(),
            ast,
            &resolved.package,
            self.encoding,
        ))
    }

    /// The document's canonical-format whole-file edit, or an empty edit
    /// list when the source already carries the canonical form.
    pub(super) fn format(
        &mut self,
        file: FileId,
    ) -> Result<Option<Vec<lsp::TextEdit>>, QueryError> {
        let parse = self.db.get::<ParseFile>(file)?;
        let Some(ast) = &parse.ast else {
            return Ok(None);
        };
        let formatted = ds_fmt::format_source(self.db.files(), file, ast);
        if formatted == *parse.source {
            return Ok(Some(Vec::new()));
        }
        let len = u32::try_from(self.db.files().source(file).len())
            .expect("a registered source fits u32 byte offsets");
        let edit = lsp::TextEdit {
            range: lsp::Range::new(
                lsp::Position::new(0, 0),
                convert::position(self.db.files(), file, len, self.encoding),
            ),
            new_text: formatted,
        };
        Ok(Some(vec![edit]))
    }

    /// The on-type format edit at the position after one trigger
    /// keystroke: the tightest declaration region the trigger names —
    /// the enclosing declaration of a newline typed inside a body, the
    /// declaration a `}` just closed — rendered through `ds-fmt`'s
    /// per-item seam over the session's current text. One trimmed edit
    /// covers the reformatted region, never the whole document; a
    /// poisoned parse (no region is determinable, so nothing
    /// reformats), a trigger the server never registered, a position no
    /// region names, or a region already carrying the canonical form
    /// answers no edits.
    pub(super) fn on_type_format(
        &mut self,
        file: FileId,
        line: u32,
        character: u32,
        ch: &str,
    ) -> Result<Option<Vec<lsp::TextEdit>>, QueryError> {
        if ch != "\n" && ch != "}" {
            return Ok(Some(Vec::new()));
        }
        let parse = self.db.get::<ParseFile>(file)?;
        let Some(ast) = &parse.ast else {
            return Ok(None);
        };
        let offset = convert::offset(
            self.db.files(),
            file,
            lsp::Position { line, character },
            self.encoding,
        );
        // The typed character sits just behind the cursor on both
        // registered triggers, so the position and its left neighbor
        // name the region: the declaration containing the position
        // first, then the one the typed character closed (a newline
        // directly behind an item's end).
        let item = [offset, offset.saturating_sub(1)]
            .iter()
            .find_map(|&probe| {
                ast.blocks
                    .iter()
                    .flat_map(|block| block.items.iter())
                    .filter(|item| !item.synthesized)
                    .find(|item| {
                        let (start, end) = ds_fmt::item_region(item);
                        start <= probe && probe <= end
                    })
            });
        let Some(item) = item else {
            return Ok(Some(Vec::new()));
        };
        let region = ds_fmt::format_item(self.db.files(), file, item);
        let source = self.db.files().source(file);
        // The shared prefix and suffix stay in place: the edit covers
        // exactly the changed middle of the region, the minimal range.
        let old = &source[region.start as usize..region.end as usize];
        let prefix = old
            .chars()
            .zip(region.text.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum::<usize>();
        let suffix = old[prefix..]
            .chars()
            .rev()
            .zip(region.text[prefix..].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum::<usize>();
        let start = u32::try_from(region.start as usize + prefix)
            .expect("a region start fits u32 byte offsets");
        let end = u32::try_from(region.end as usize - suffix)
            .expect("a region end fits u32 byte offsets");
        let new_text = &region.text[prefix..region.text.len() - suffix];
        if start == end && new_text.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let files = self.db.files();
        Ok(Some(vec![lsp::TextEdit {
            range: lsp::Range::new(
                convert::position(files, file, start, self.encoding),
                convert::position(files, file, end, self.encoding),
            ),
            new_text: new_text.to_owned(),
        }]))
    }

    /// The document's whole-file semantic token stream, delta-encoded,
    /// cached per file on the engine revision: a request over an
    /// unchanged revision answers the cached stream, and any input
    /// change bumps the revision and walks again — one pass over the
    /// parse tree reading the resolution side table, the scope-index
    /// frames, and the declaration tables the queries hold at ask time
    /// (a document whose parse failed answers empty, uncached).
    pub(super) fn semantic_tokens(
        &mut self,
        file: FileId,
    ) -> Result<Vec<lsp::SemanticToken>, QueryError> {
        let revision = self.db.revision();
        if let Some((cached_at, stream)) = self.token_cache.get(&file)
            && *cached_at == revision
        {
            return Ok(stream.clone());
        }
        let parse = self.db.get::<ParseFile>(file)?;
        let Some(ast) = &parse.ast else {
            return Ok(Vec::new());
        };
        let package = self.package_of(file);
        let resolved = self.db.get::<Resolve>(package)?;
        let Some(index) = resolved.package.file_position(file) else {
            return Ok(Vec::new());
        };
        let analyzed = self.db.get::<Analyzed>(package)?.analyzed;
        let fn_defs: FxHashSet<PackageDef> = analyzed.decls.fns.iter().map(|(id, _)| *id).collect();
        let frames = self.db.get::<ScopeIndex>(file)?.frames;
        self.token_walks += 1;
        let encoding = self.encoding;
        let stream = tokens::stream(
            self.db.files(),
            file,
            ast,
            &tokens::Inputs {
                resolutions: &resolved.resolutions[index],
                package: &resolved.package,
                fn_defs: &fn_defs,
                frames: &frames,
            },
            encoding,
        );
        self.token_cache.insert(file, (revision, stream.clone()));
        Ok(stream)
    }
}
