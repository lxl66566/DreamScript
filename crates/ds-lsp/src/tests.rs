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

fn open(session: &mut Session, path: &str, text: &str) -> FileId {
    let uri = lsp::Url::parse("file:///tmp/ds_lsp_session.ds").expect("the test URI parses");
    session
        .open(Path::new(path), uri, text)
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
    Session::with_linked(std::sync::Arc::new(|doc: &Path, link: &str| {
        (link == "@lib" && doc.file_name().is_some_and(|name| name == "main.ds")).then(lib_surface)
    }))
}
