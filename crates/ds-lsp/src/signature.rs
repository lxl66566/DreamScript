//! The signature-help face: the call the trigger position sits in
//! answers the callable the checker's own answers name. The callee's
//! use resolution decides the tier (a plain definition, a qualified
//! trait member, a dot-call's free tier, a type-keyed or instance
//! member), and the recorded type-directed selection — the shared
//! [`crate::worker::member_selection`] seam the rename reads too — decides
//! which member a dot-call selected. Nothing here re-decides a
//! selection: a call whose selection the checker did not settle answers
//! the whole candidate union, so the failure stays visible in the
//! popup. Each face carries one parameter entry per written parameter,
//! the declaration's own spelling each.

use ds_check::{DefId, DotRes, MethodId, Res};
use ds_diag::Span;
use ds_parse::{Expr, ItemKind};
use ds_query::{ParseFile, QueryError};
use tower_lsp::lsp_types as lsp;

use crate::{
    Session, convert,
    features::member_decl,
    worker::{MemberSelection, member_selection},
};

/// One rendered signature: the protocol face plus the written parameter
/// count the active index folds against.
struct Face {
    info: lsp::SignatureInformation,
    params: usize,
    /// The parameters the call's receiver feeds ahead of the written
    /// arguments (a dot-call's value receiver feeds the first; a type
    /// receiver, a qualified call, and a plain call feed none).
    feed: usize,
}

impl Session {
    /// The signature help at the position: the tightest call whose
    /// argument region covers it answers the callable the checker
    /// selected, with the argument the cursor names highlighted.
    /// Callees nothing resolves (a poisoned parse, a failed check with
    /// no candidates) and faces with no written declaration (an
    /// fn-typed field's call, the handler forms, a local lambda value)
    /// answer nothing.
    pub(super) fn signature_help(
        &mut self,
        file: ds_diag::FileId,
        line: u32,
        character: u32,
    ) -> Result<Option<lsp::SignatureHelp>, QueryError> {
        let offset = convert::offset(
            self.db.files(),
            file,
            lsp::Position::new(line, character),
            self.encoding,
        );
        let parse = self.db.get::<ParseFile>(file)?;
        let Some(ast) = &parse.ast else {
            return Ok(None);
        };
        let Some(site) = call_at(ast, file, offset) else {
            return Ok(None);
        };
        // The callee's use span: the plain call's last path segment or
        // the dot-call's member name — the spans the resolution records
        // at. Any other callee shape (calling a call's result, a
        // lambda) names no declaration to render.
        let use_span = match site.callee() {
            Expr::Path { path, .. } => path.segments.last().map(|ident| ident.span),
            Expr::Field { name, .. } => Some(name.span),
            _ => None,
        };
        let Some(use_span) = use_span else {
            return Ok(None);
        };
        let resolved = self.linking(file)?.resolved.clone();
        let Some(index) = resolved.package.file_position(file) else {
            return Ok(None);
        };
        let Some((use_span, res)) = resolved.resolutions[index].covering(use_span) else {
            // The callee the session's resolution leaves unnamed — the
            // import-bound selection the graphless tier cannot bind —
            // answers the linked tier's served line, the same face the
            // hover tier renders.
            return Ok(self.linked_face(file, use_span));
        };
        let mut faces = Vec::new();
        match res {
            Res::Def(id) => {
                if let Some(face) = self.def_face(file, *id)? {
                    faces.push(face);
                }
            },
            Res::TraitMethod(id) => {
                if let Some(face) = self.member_face(file, *id)? {
                    faces.push(face);
                }
            },
            // The free tier won: the receiver feeds the parameter the
            // resolution recorded (always the first today).
            Res::Dot(DotRes::Free { func, fed_param }) => {
                if let Some(face) = self.def_face(file, *func)? {
                    faces.push(Face {
                        feed: 1 + *fed_param,
                        ..face
                    });
                }
            },
            // A module alias's qualified call: no value receiver, so
            // the written arguments map from the first parameter.
            Res::Dot(DotRes::Module { func }) => {
                if let Some(face) = self.def_face(file, *func)? {
                    faces.push(face);
                }
            },
            Res::Dot(DotRes::Methods { candidates } | DotRes::Static { candidates }) => {
                // A value receiver feeds the member's first parameter; a
                // type receiver (the static tier) feeds nothing.
                let feed = match res {
                    Res::Dot(DotRes::Static { .. }) => 0,
                    _ => 1,
                };
                let analyzed = self.linking(file)?.analyzed.clone();
                // The shared seam: the checker's selection when it
                // settled, the whole union when it did not — the
                // ambiguous call's failure face is every candidate.
                let picked = match member_selection(&analyzed, use_span, candidates) {
                    MemberSelection::Selected(id) => vec![id],
                    MemberSelection::Union(list) => list,
                };
                for id in picked {
                    if let Some(face) = self.member_face(file, id)? {
                        faces.push(Face { feed, ..face });
                    }
                }
            },
            // A field call names an fn-typed field, the handler forms
            // and a local lambda value carry no written declaration,
            // and a module alias's own use is not a callee.
            Res::Dot(DotRes::Field) | Res::Handler | Res::Local { .. } | Res::Module(_) => {},
        }
        if faces.is_empty() {
            return Ok(None);
        }
        // One face means the checker settled: it is the active one, and
        // the argument the cursor names highlights its parameter (past
        // the receiver's feed, capped by the written parameters). A
        // union names no active face — nothing was selected.
        let single = faces.len() == 1;
        let mut signatures = Vec::with_capacity(faces.len());
        let mut active_parameter = None;
        for face in faces {
            let mut info = face.info;
            info.active_parameter = u32::try_from(site.arg + face.feed)
                .ok()
                .filter(|index| (*index as usize) < face.params);
            if single {
                active_parameter = info.active_parameter;
            }
            signatures.push(info);
        }
        Ok(Some(lsp::SignatureHelp {
            signatures,
            active_signature: single.then_some(0),
            active_parameter,
        }))
    }

    /// The callable face of a package-level definition: the declaration
    /// item's rendered signature with the export tier's `pub` prefix
    /// stripped — the callable spelling, the one a call site uses. Only
    /// the callable shapes answer (a fn, an extern, a binding of a
    /// lambda); a call to anything else has no parameter face to show.
    fn def_face(&mut self, file: ds_diag::FileId, def: DefId) -> Result<Option<Face>, QueryError> {
        let resolved = self.linking(file)?.resolved.clone();
        let decl = resolved.package.def(def);
        let parse = self.db.get::<ParseFile>(decl.span.file)?;
        let Some(ast) = &parse.ast else {
            return Ok(None);
        };
        // Top-level items never nest, so the item whose span holds the
        // defining name occurrence is the declaration.
        let Some(item) = ast
            .blocks
            .iter()
            .flat_map(|block| block.items.iter())
            .find(|item| item.span.start <= decl.span.start && decl.span.end <= item.span.end)
        else {
            return Ok(None);
        };
        let Some(params) = callable_params(item) else {
            return Ok(None);
        };
        let src = self.db.files().source(item.span.file);
        let mut label = String::new();
        ds_fmt::signature::item(&mut label, src, item);
        let label = label.trim_end();
        // The export tier's prefix steps aside: the face is the
        // callable's, not the exported surface's.
        let label = label.strip_prefix("pub ").unwrap_or(label);
        if label.is_empty() {
            return Ok(None);
        }
        let doc = item
            .doc
            .iter()
            .map(|trivia| ds_parse::doc_body(src, trivia).to_owned())
            .collect::<Vec<String>>();
        Ok(Some(Face {
            info: information(label, params, src, &doc),
            params: params.len(),
            feed: 0,
        }))
    }

    /// The face of one registered member (a trait's member fn or an
    /// inherent impl function): the `ds info` member line the hover
    /// tier renders, with its own `///` run.
    fn member_face(
        &mut self,
        file: ds_diag::FileId,
        id: MethodId,
    ) -> Result<Option<Face>, QueryError> {
        let resolved = self.linking(file)?.resolved.clone();
        let method = resolved.package.method(id);
        let parse = self.db.get::<ParseFile>(method.span.file)?;
        let Some(ast) = &parse.ast else {
            return Ok(None);
        };
        let Some(item) = ast
            .blocks
            .iter()
            .flat_map(|block| block.items.iter())
            .find(|item| item.span.start <= method.span.start && method.span.end <= item.span.end)
        else {
            return Ok(None);
        };
        let src = self.db.files().source(method.span.file);
        let Some(decl) = member_decl(item, method.span) else {
            return Ok(None);
        };
        let mut label = String::new();
        ds_fmt::signature::member_fn(&mut label, src, decl);
        let label = label.trim_end().to_owned();
        if label.is_empty() {
            return Ok(None);
        }
        let doc = decl
            .doc
            .iter()
            .map(|trivia| ds_parse::doc_body(src, trivia).to_owned())
            .collect::<Vec<String>>();
        Ok(Some(Face {
            info: information(&label, &decl.params, src, &doc),
            params: decl.params.len(),
            feed: 0,
        }))
    }
}

impl Session {
    /// The linked tier's face: a callee one of the session's import
    /// rows binds — the selection the session's resolution names
    /// nothing for — answers the served surface's signature line and
    /// its `///` doc run, the same rendering the hover tier answers.
    /// The `.dsi` carries the rendered line, not the declaration's
    /// parameter list, so the face carries no parameter entries and no
    /// active slot; nothing bound, nothing served answers nothing.
    fn linked_face(&mut self, file: ds_diag::FileId, use_span: Span) -> Option<lsp::SignatureHelp> {
        let word = self.source_name(use_span);
        let (link, selected) = self.bound_import(file, &word)?;
        let doc = self.path(file)?;
        let surface = (self.linked)(doc, &link)?;
        let rendered = surface.signatures.get(&selected)?;
        let label = rendered.strip_prefix("pub ").unwrap_or(rendered);
        if label.is_empty() {
            return None;
        }
        let run = surface.docs.get(&selected).cloned().unwrap_or_default();
        Some(lsp::SignatureHelp {
            signatures: vec![lsp::SignatureInformation {
                label: label.to_owned(),
                documentation: (!run.is_empty()).then(|| {
                    lsp::Documentation::MarkupContent(lsp::MarkupContent {
                        kind: lsp::MarkupKind::Markdown,
                        value: run.join("\n"),
                    })
                }),
                parameters: Some(Vec::new()),
                active_parameter: None,
            }],
            active_signature: Some(0),
            active_parameter: None,
        })
    }
}

/// The written parameters of a callable item: the fn declaration's own,
/// or the lambda's when a binding converts (a top-level `fn` is a const
/// binding of one lambda at parse time). `None` names a shape no call
/// ever reaches (a struct, an import row, a plain value binding).
fn callable_params(item: &ds_parse::Item) -> Option<&[ds_parse::Param]> {
    match &item.kind {
        ItemKind::Fn(decl) | ItemKind::ExternFn(decl) => Some(&decl.params),
        ItemKind::Local(local) => match &local.init {
            Expr::Lambda { params, .. } => Some(params),
            _ => None,
        },
        _ => None,
    }
}

/// One signature face: the rendered label, the `///` run as markdown
/// when it answers, and one parameter entry per written parameter — the
/// declaration's own spelling, kept whole.
fn information(
    label: &str,
    params: &[ds_parse::Param],
    src: &str,
    doc: &[String],
) -> lsp::SignatureInformation {
    lsp::SignatureInformation {
        label: label.to_owned(),
        documentation: (!doc.is_empty()).then(|| {
            lsp::Documentation::MarkupContent(lsp::MarkupContent {
                kind: lsp::MarkupKind::Markdown,
                value: doc.join("\n"),
            })
        }),
        parameters: Some(
            params
                .iter()
                .map(|param| lsp::ParameterInformation {
                    label: lsp::ParameterLabel::Simple(
                        src[param.span.start as usize..param.span.end as usize].to_owned(),
                    ),
                    documentation: None,
                })
                .collect(),
        ),
        active_parameter: None,
    }
}

/// The tightest call expression whose argument region covers `at`: the
/// branch-following walk the member positions ride, collecting the
/// covering calls and answering the innermost. The cursor may sit
/// anywhere inside the call — the callee's own name included, the
/// client's retrigger positions land there too.
fn call_at<'a>(ast: &'a ds_parse::Ast, file: ds_diag::FileId, at: u32) -> Option<CallSite<'a>> {
    let mut best: Option<&'a Expr> = None;
    crate::completion::branch_exprs(ast, file, at, &mut |expr| {
        let span = expr.span();
        if span.file == file
            && span.start <= at
            && at < span.end
            && matches!(expr, Expr::Call { .. })
            && best.is_none_or(|held| {
                let held = held.span();
                span.end - span.start < held.end - held.start
            })
        {
            best = Some(expr);
        }
    });
    let call = best?;
    // The argument the cursor names: the first one it has not passed.
    let Expr::Call { args, .. } = call else {
        return None;
    };
    let arg = args.iter().take_while(|arg| arg.span.end < at).count();
    Some(CallSite { call, arg })
}

/// The call the trigger position sits in, with the argument index the
/// cursor names.
struct CallSite<'a> {
    call: &'a Expr,
    /// The 0-based written argument the position names: an argument the
    /// cursor sits inside claims itself, one the cursor has passed
    /// steps aside (a comma moves to the next).
    arg: usize,
}

impl CallSite<'_> {
    /// The called expression.
    fn callee(&self) -> &Expr {
        let Expr::Call { callee, .. } = self.call else {
            unreachable!("a call site carries a call");
        };
        callee
    }
}

#[cfg(test)]
mod tests {
    use ds_diag::FileId;
    use tower_lsp::lsp_types as lsp;

    use crate::Session;

    /// Registers one document under a stable test URI: the staged
    /// library root's path, the manifest beside it reading the document
    /// the package grammar its scenarios assume.
    fn open(session: &mut Session, path: &str, text: &str) -> FileId {
        let uri = lsp::Url::parse("file:///tmp/ds_lsp_signature.ds").expect("the test URI parses");
        let full = crate::tests::library_path(path);
        session.open(&full, uri, text).expect("the document opens");
        session
            .file(&full)
            .expect("the open registers the document")
    }

    fn help(source: &str, line: u32, character: u32) -> Option<lsp::SignatureHelp> {
        let mut session = Session::new();
        let file = open(&mut session, "a.ds", source);
        session
            .signature_help(file, line, character)
            .expect("the pass runs")
    }

    /// The labels of every answered signature, in answer order.
    fn labels(answer: &lsp::SignatureHelp) -> Vec<&str> {
        answer
            .signatures
            .iter()
            .map(|signature| signature.label.as_str())
            .collect()
    }

    /// The written spellings of one face's parameter entries.
    fn parameters(face: &lsp::SignatureInformation) -> Vec<String> {
        face.parameters
            .as_ref()
            .expect("the parameters answer")
            .iter()
            .map(|parameter| match &parameter.label {
                lsp::ParameterLabel::Simple(text) => text.clone(),
                // The offsets spelling never answers here: the faces
                // carry whole-spelling labels.
                lsp::ParameterLabel::LabelOffsets(_) => String::new(),
            })
            .collect()
    }

    /// A dot-call answers the selected member's own face: the label is
    /// the member line, one parameter entry per written parameter, the
    /// receiver feeding the first so the written arguments highlight
    /// one behind.
    #[test]
    fn a_dot_call_answers_the_selected_member() {
        let source = concat!(
            "struct pt { x: int }\n",
            "impl pt {\n",
            "  /// adds other.\n",
            "  fn plus(self, other: int) -> int { self.x + other }\n",
            "}\n",
            "fn main() {\n",
            "  const p = pt { x: 1 }\n",
            "  const n = p.plus(2)\n",
            "}\n",
        );
        let answer = help(source, 7, 17).expect("the member call answers");
        assert_eq!(labels(&answer), ["fn plus(self, other: int) -> int"]);
        assert_eq!(answer.active_signature, Some(0));
        // The cursor on the written argument names the second
        // parameter: the receiver fed the first (self).
        assert_eq!(answer.active_parameter, Some(1));
        assert_eq!(
            parameters(&answer.signatures[0]),
            ["self", "other: int"],
            "{answer:?}"
        );
        // The doc run rides the face.
        let documentation = answer.signatures[0]
            .documentation
            .as_ref()
            .expect("the doc run rides");
        let lsp::Documentation::MarkupContent(markup) = documentation else {
            panic!("the doc is markdown");
        };
        assert_eq!(markup.value, "adds other.");
    }

    /// A free function behind a dot (the UFCS tier) answers its own
    /// face, the receiver feeding its first parameter.
    #[test]
    fn a_ufcs_dot_call_answers_the_free_function() {
        let source = concat!(
            "fn total(xs: list[int], cap: int) -> int { 0 }\n",
            "fn main() {\n",
            "  const xs = [1, 2]\n",
            "  const n = xs.total(9)\n",
            "}\n",
        );
        let answer = help(source, 3, 20).expect("the UFCS call answers");
        assert_eq!(
            labels(&answer),
            ["fn total(xs: list[int], cap: int) -> int"]
        );
        assert_eq!(answer.active_parameter, Some(1), "{answer:?}");
        assert_eq!(parameters(&answer.signatures[0]), [
            "xs: list[int]",
            "cap: int"
        ]);
    }

    /// A plain call answers the declaration's callable face, the
    /// arguments mapping from the first parameter; the export tier's
    /// `pub` prefix steps aside, and a past-the-parameters cursor
    /// highlights nothing.
    #[test]
    fn a_plain_call_answers_the_declaration() {
        let source = concat!(
            "/// adds two.\n",
            "fn add(a: int, b: int) -> int { a + b }\n",
            "const n = add(1, 2)\n",
        );
        // The cursor on the second argument names parameter 1.
        let answer = help(source, 2, 16).expect("the plain call answers");
        assert_eq!(labels(&answer), ["fn add(a: int, b: int) -> int"]);
        assert_eq!(answer.active_parameter, Some(1));
        assert_eq!(parameters(&answer.signatures[0]), ["a: int", "b: int"]);
        // The pub spelling keeps its face callable: the export tier's
        // prefix steps aside.
        let exported = concat!(
            "pub fn add(a: int, b: int) -> int { a + b }\n",
            "const n = add(1, )\n",
        );
        let answer = help(exported, 1, 16).expect("the exported call answers");
        assert_eq!(labels(&answer), ["fn add(a: int, b: int) -> int"]);
        // The cursor right behind a comma names the next argument.
        assert_eq!(answer.active_parameter, Some(1));
        // A slot past the written parameters highlights none: the
        // empty argument list of a member whose only parameter is the
        // receiver already fed.
        let over = concat!(
            "struct pt { x: int }\n",
            "impl pt {\n  fn touch(self) -> int { self.x }\n}\n",
            "fn main() {\n  const p = pt { x: 1 }\n  const n = p.touch()\n}\n",
        );
        let answer = help(over, 6, 20).expect("the call answers");
        assert_eq!(answer.active_parameter, None, "{answer:?}");
        assert_eq!(labels(&answer), ["fn touch(self) -> int"]);
    }

    /// An ambiguous dot-call answers the whole candidate union: two
    /// faces, no active signature — the checker did not settle, and the
    /// popup shows why.
    #[test]
    fn an_ambiguous_call_answers_the_union() {
        let source = concat!(
            "trait a { fn f(self) -> int { 1 } }\n",
            "trait b { fn f(self) -> int { 2 } }\n",
            "tag unit\n",
            "impl a for unit { fn f(self) -> int { 1 } }\n",
            "impl b for unit { fn f(self) -> int { 2 } }\n",
            "const v = unit\n",
            "const n = v.f()\n",
        );
        let answer = help(source, 6, 13).expect("the union answers");
        assert_eq!(labels(&answer), ["fn f(self) -> int", "fn f(self) -> int"]);
        assert_eq!(answer.active_signature, None);
        assert_eq!(answer.active_parameter, None);
        assert_eq!(
            answer.signatures[0].parameters.as_ref().map(Vec::len),
            Some(1)
        );
    }

    /// A type-keyed static call maps the arguments from the first
    /// parameter: the type receiver feeds nothing.
    #[test]
    fn a_static_call_feeds_nothing() {
        let source = concat!(
            "struct bag { n: int }\n",
            "impl bag {\n",
            "  fn make(n: int) -> bag { bag { n } }\n",
            "}\n",
            "const b = bag.make(3)\n",
        );
        let answer = help(source, 4, 20).expect("the static call answers");
        assert_eq!(labels(&answer), ["fn make(n: int) -> bag"]);
        // The first written argument (3) names the first parameter.
        assert_eq!(answer.active_parameter, Some(0));
    }

    /// The callee's own name answers too (the client's retrigger
    /// positions land there); positions off every call, a broken parse,
    /// and a lambda value's call answer nothing.
    #[test]
    fn positions_off_a_call_answer_nothing() {
        let source = concat!(
            "fn add(a: int, b: int) -> int { a + b }\n",
            "const n = add(1, 2)\n",
        );
        // On the callee's own name the same face answers.
        let answer = help(source, 1, 10).expect("the callee's name answers");
        assert_eq!(labels(&answer), ["fn add(a: int, b: int) -> int"]);
        // A position in no call at all.
        assert!(help(source, 0, 5).is_none());
        // A broken parse answers nothing.
        assert!(help("const = =\n", 0, 5).is_none());
        // A lambda value's call names no declaration face.
        let lambdas = "fn main() {\n  const f = fn(x: int) -> int { x }\n  const n = f(1)\n}\n";
        assert!(help(lambdas, 2, 10).is_none());
    }
}
