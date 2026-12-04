use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use ds_diag::FileId;
use tower_lsp::lsp_types as lsp;

use super::*;

mod autoimport;
mod commands;
mod completion;
mod hover;
mod ontype;
mod rename;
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
    static LIBRARY_ROOT: PathBuf = {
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
    };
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
    session
        .open(&library_path(path), uri, text)
        .expect("the document opens")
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
    session
        .open(&bare_path(name), uri, text)
        .expect("the document opens")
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
