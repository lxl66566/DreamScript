use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use ds_diag::{FileId, Span};
use tower_lsp::lsp_types as lsp;

use super::*;

mod autoimport;
mod commands;
mod completion;
mod folding;
mod hover;
mod ontype;
mod rename;
mod signature;
mod sync;
mod tokens;

thread_local! {
    /// One staged library root per test thread: the `ds.pkg` beside it
    /// reads every harness document the package grammar — the reading
    /// the unit scenarios pin, beside the manifest their shapes assume.
    /// The entry reading's own answers are the reading-parity
    /// integration pins' (a bare file is the script entry). The root
    /// lands under the system tmp at a pid-suffixed name, the house
    /// temp style, its content never read back.
    static LIBRARY_ROOT: PathBuf = staged_library_root();
}

/// One freshly staged library root under the system tmp at a pid- and
/// counter-suffixed name, the house temp style, its content never read
/// back; the multi-root pins stage the alternation's other folders
/// through it.
pub(crate) fn staged_library_root() -> PathBuf {
    static ROOTS: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ds_lsp_lib-{}-{}",
        std::process::id(),
        ROOTS.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::create_dir_all(&dir).expect("the staged library root creates");
    std::fs::write(
        dir.join(ds_pkg::MANIFEST_FILE),
        "name = \"lsp_lib\"\nversion = \"0.1.0\"\n",
    )
    .expect("the staged manifest writes");
    dir
}

/// The absolute path of one harness document, beside the staged
/// library root's manifest.
pub(crate) fn library_path(path: &str) -> PathBuf {
    LIBRARY_ROOT.with(|root| root.join(path))
}

/// The document table's key for one harness document: the same staged
/// spelling `open` registered, so edits and lookups address the doc the
/// way the client addresses it — by its name under the session's root.
pub(crate) fn doc_path(path: &str) -> PathBuf {
    library_path(path)
}

fn open(session: &mut Session, path: &str, text: &str) -> FileId {
    let uri = lsp::Url::parse("file:///tmp/ds_lsp_session.ds").expect("the test URI parses");
    let full = library_path(path);
    session.open(&full, uri, text).expect("the document opens");
    session
        .file(&full)
        .expect("the open registers the document")
}

/// Opens one harness document under a chosen staged root: the two-root
/// pins stage the alternation's other folder through a fresh
/// [`staged_library_root`], whose manifest reads that folder's
/// documents the package grammar beside them.
pub(crate) fn open_under(session: &mut Session, root: &Path, name: &str, text: &str) -> FileId {
    let uri = lsp::Url::parse("file:///tmp/ds_lsp_session.ds").expect("the test URI parses");
    let full = root.join(name);
    session.open(&full, uri, text).expect("the document opens");
    session
        .file(&full)
        .expect("the open registers the document")
}

/// The absolute path of one bare harness document: flat under the
/// system tmp, where no `ds.pkg` sits beside, so the entry reading owns
/// the file's answers — the reading the file's own run takes.
pub(crate) fn bare_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ds_lsp_bare-{}-{name}", std::process::id()))
}

/// Opens one bare (entry-reading) harness document.
pub(crate) fn open_bare(session: &mut Session, name: &str, text: &str) -> FileId {
    let uri = lsp::Url::parse("file:///tmp/ds_lsp_session.ds").expect("the test URI parses");
    let full = bare_path(name);
    session.open(&full, uri, text).expect("the document opens");
    session
        .file(&full)
        .expect("the open registers the document")
}

/// One linked surface the provider tier serves: the `@lib` fixture's
/// exported `pick`, spelled as its cached `.dsi` renders it.
fn lib_surface() -> std::sync::Arc<LinkedSurface> {
    std::sync::Arc::new(LinkedSurface {
        signatures: std::collections::HashMap::from([(
            "pick".to_owned(),
            "pub fn pick(n: int) -> int".to_owned(),
        )]),
        docs: std::collections::HashMap::from([("pick".to_owned(), vec![
            "The identity: the number back, unchanged.".to_owned(),
        ])]),
        declarations: std::collections::HashMap::new(),
    })
}

/// A session whose import tier serves one `@lib` member built from
/// `source`'s first `fn` declaration: the written signature types the
/// linked call and carries the affine layer's pass mode (the consume
/// parameter moves the caller's binding), and `row` is the effect row
/// the surface carries — the caller's edge unions it the way the
/// linked module's own pass would. The fixture's own spans never
/// render (the declaring member is not an open document), and
/// `file_handle` is the ambient's own non-copyable struct, so the
/// consumer's resolution knows the parameter's type and the affine
/// layer tracks its moves.
pub(crate) fn member_import_session(source: &str, row: ds_check::EffectRow) -> Session {
    member_import_session_where(source, row, |doc: &Path| {
        doc.file_name().is_some_and(|name| name == "main.ds")
    })
}

/// [`member_import_session`] over a chosen document gate: the provider
/// answers every document `keep` names — the gate the composition pins
/// tune, where a nested member opened directly runs its own link pass.
pub(crate) fn member_import_session_where(
    source: &str,
    row: ds_check::EffectRow,
    keep: fn(&Path) -> bool,
) -> Session {
    // The provider is `'static`: the fixture text and row move in,
    // owned, so every request the session serves reads the same ones.
    let source = source.to_owned();
    let imports: ImportProvider = std::sync::Arc::new(
        move |doc: &Path,
              asts: &[std::sync::Arc<ds_parse::Ast>],
              _files: &mut dyn ds_diag::LinkFiles| {
            if !keep(doc) {
                return None;
            }
            let mut fixture = ds_diag::Files::new();
            let fixture_file = fixture.add_source("lib.ds", &source);
            let fixture_ast = ds_parse::parse(&fixture, fixture_file).expect("the fixture parses");
            let Some(decl) = fixture_ast
                .blocks
                .iter()
                .flat_map(|block| block.items.iter())
                .find_map(|item| match &item.kind {
                    ds_parse::ItemKind::Fn(decl) => Some(decl),
                    _ => None,
                })
            else {
                panic!("the fixture declares a fn");
            };
            let params = decl
                .params
                .iter()
                .map(|param| ds_check::ParamSig {
                    name: param.name.name.clone(),
                    span: param.name.span,
                    mode: ds_parse::ParamMode::Consume(param.span),
                    ty: param.ty.clone(),
                    default: None,
                })
                .collect();
            let generics = decl
                .generics
                .iter()
                .map(|param| ds_check::GenericParam {
                    name: param.name.name.clone(),
                    span: param.name.span,
                    bound: param.bound.clone(),
                })
                .collect();
            let sig = std::sync::Arc::new(ds_check::FnSig {
                generics,
                params,
                ret: decl.ret.clone(),
                bind: None,
            });
            let entry = ds_check::ForeignEntry {
                name: decl.name.name.clone(),
                vis: ds_check::Vis::Pub,
                kind: ds_check::ForeignKind::Fn,
                generic: false,
                defaulted: false,
                decl_span: Span::new(FileId::new(u32::MAX), 0, 5),
                sig: Some(sig),
                row,
                caps: 0,
                value: None,
                ty: None,
                link: 0,
                origin: None,
                via: None,
                func: None,
                std: false,
            };
            let surface = ds_check::ImportSurface::Linked(ds_check::MemberSurface {
                templates: Vec::new(),
                entries: vec![entry],
                impls: Vec::new(),
                inherent: Vec::new(),
                tags: Vec::new(),
            });
            let mut imports = ImportGraph::new();
            for ast in asts {
                for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
                    if let ds_parse::ItemKind::Import(import) = &item.kind {
                        imports.add(import.span, surface.clone());
                    }
                }
            }
            (!imports.is_empty()).then_some(imports)
        },
    );
    Session::with_providers(Providers {
        surfaces: no_surface(),
        imports,
        link_names: no_link_names(),
    })
}

fn linking_session() -> Session {
    Session::with_linked_and_names(
        std::sync::Arc::new(|doc: &Path, link: &str| {
            (link == "@lib" && doc.file_name().is_some_and(|name| name == "main.ds"))
                .then(lib_surface)
        }),
        std::sync::Arc::new(|doc: &Path| {
            (doc.file_name().is_some_and(|name| name == "main.ds"))
                .then(|| "@lib".to_owned())
                .into_iter()
                .collect()
        }),
    )
}
