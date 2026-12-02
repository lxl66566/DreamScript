//! The checker's file-scope discipline: a walk reads one file's shadow
//! tables through `Bodies::with_file` alone, so an early return inside a
//! guarded walk cannot strand the declaring file over the rest of the use
//! file. The lazy top-level fill is the one documented exception: it
//! swaps the file beside its resolution table and has no fallible edge
//! between its save and restore.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Every `self.file` write in the type checker sits inside the guard, or
/// inside the lazy fill that swaps the file with its resolution table.
#[test]
fn the_file_scope_is_written_only_by_the_guard() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/type_of");
    let mut writes = 0;
    for path in rust_sources(&root) {
        let source = fs::read_to_string(&path).expect("a checker source reads");
        let mut owner: Option<String> = None;
        for (index, line) in source.lines().enumerate() {
            if let Some(name) = fn_name(line) {
                owner = Some(name.to_owned());
                continue;
            }
            if line.trim_start().starts_with("//") || !line.contains("self.file =") {
                continue;
            }
            writes += 1;
            assert!(
                matches!(owner.as_deref(), Some("with_file" | "top_level_local")),
                "{}:{} writes the file scope outside the guard (owner {owner:?})",
                path.display(),
                index + 1
            );
        }
    }
    assert!(writes >= 3, "the scan found {writes} writes");
}

fn rust_sources(dir: &Path) -> Vec<PathBuf> {
    let mut sources = Vec::new();
    for entry in fs::read_dir(dir).expect("the checker's source tree reads") {
        let path = entry.expect("a source tree entry").path();
        if path.is_dir() {
            sources.extend(rust_sources(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            sources.push(path);
        }
    }
    sources
}

/// The declared name of a line spelling a function header.
fn fn_name(line: &str) -> Option<&str> {
    if line.trim_start().starts_with("//") {
        return None;
    }
    let (_, rest) = line.split_once("fn ")?;
    let name = rest
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .next()?;
    (!name.is_empty()).then_some(name)
}
