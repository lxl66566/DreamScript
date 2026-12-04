//! Wall-clock bench of the lexer plus the pest grammar alone: every
//! conformance `.ds` file through `ds_parse::parse` with no checker,
//! lowerer, or VM behind it. The corpus is the fixed parse workload the
//! conformance gate already keeps valid, built once outside the timing
//! loop and parsed once before the bench registers, so the timed body
//! only ever runs a corpus already known to parse; a file that fails to
//! parse fails the bench instead of timing a diagnostic path.

use std::path::PathBuf;

use ds_diag::{FileId, Files};
use ds_parse::parse;

/// The corpus sources held in one [`Files`] registry, ordered by name, plus
/// their ids and total byte count.
struct Corpus {
    files: Files,
    ids: Vec<FileId>,
    bytes: u64,
}

fn corpus() -> Corpus {
    let root = ds_corpus_path::dir();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("the conformance directory lists")
        .map(|entry| entry.expect("the directory entry reads").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ds"))
        .collect();
    paths.sort();
    let mut files = Files::new();
    let mut ids = Vec::with_capacity(paths.len());
    let mut bytes = 0;
    for path in &paths {
        let source = std::fs::read_to_string(path).expect("the corpus file reads");
        bytes += source.len() as u64;
        ids.push(
            files.add_source(
                path.file_name()
                    .expect("the corpus file has a name")
                    .to_string_lossy()
                    .as_ref(),
                &source,
            ),
        );
    }
    assert!(!ids.is_empty(), "the corpus carries at least one file");
    Corpus { files, ids, bytes }
}

fn main() {
    let corpus = corpus();
    let bytes = corpus.bytes;
    for id in &corpus.ids {
        parse(&corpus.files, *id).expect("the corpus file parses");
    }
    // The corpus rides into the setup thunk, so its build stays outside
    // every timing loop while the body reads the same registry the
    // pre-flight parses proved valid.
    let registry = tourbillon::RegistryBuilder::new().bench(
        tourbillon::bench_with_setup(
            "parse/corpus",
            move || corpus,
            |corpus| {
                for id in &corpus.ids {
                    let ast = parse(&corpus.files, *id).expect("the corpus file parses");
                    std::hint::black_box(ast);
                }
            },
        )
        .group(["parse"])
        .throughput(tourbillon::Throughput::Bytes(bytes)),
    );
    tourbillon::main_with(registry);
}
