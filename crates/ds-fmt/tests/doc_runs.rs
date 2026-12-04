//! The doc-run re-attachment gate: the formatter must print every `///`
//! run the parse layer attaches to a struct field or a trait/impl member
//! directly above that same field or member, so re-parsing the formatted
//! output attaches the same run back to the same slot. The attachment rule
//! is the shared query in the parse layer, and this gate pins the wiring
//! around it: a recovery that claims a run the parse slots do not (or
//! drops one they do) shows up here as a slot that changed across a format.

mod common;

use common::{POSITIVE, fmt_once};
use ds_diag::Files;
use ds_parse::{Ast, ItemKind, StructMember, TraitMember, Trivia, parse};

/// The doc runs the parse layer attaches to the struct fields and
/// trait/impl members of every item, in walk order — one entry per slot,
/// empty slots included, so two sources compare positionally.
fn doc_slots(ast: &Ast, src: &str) -> Vec<Vec<String>> {
    let texts = |run: &[Trivia]| -> Vec<String> {
        run.iter()
            .map(|t| src[t.span.start as usize..t.span.end as usize].to_owned())
            .collect()
    };
    let mut slots = Vec::new();
    for block in &ast.blocks {
        for item in &block.items {
            match &item.kind {
                ItemKind::Struct(s) => {
                    for m in &s.members {
                        if let StructMember::Field(f) = m {
                            slots.push(texts(&f.doc));
                        }
                    }
                },
                ItemKind::Trait(t) => {
                    for m in &t.members {
                        if let TraitMember::Fn(f) = m {
                            slots.push(texts(&f.doc));
                        }
                    }
                },
                ItemKind::Impl(i) => {
                    for f in &i.fns {
                        slots.push(texts(&f.doc));
                    }
                },
                _ => {},
            }
        }
    }
    slots
}

/// The doc slots of one source, in walk order.
fn slots_of(name: &str, src: &str) -> Vec<Vec<String>> {
    let mut files = Files::new();
    let file = files.add_source(name, src);
    let ast =
        parse(&files, file).unwrap_or_else(|d| panic!("{name} should parse: {}", d[0].message));
    doc_slots(&ast, files.source(file))
}

/// One source passes when the formatted output re-attaches exactly the doc
/// runs the parse layer attached, to the same slots.
fn check_reattachment(name: &str, src: &str) {
    let before = slots_of(name, src);
    let out = fmt_once(name, src);
    let after = slots_of(name, &out);
    assert_eq!(
        before, after,
        "{name}: a field or member doc run did not re-attach across the format\n--- \
         src:\n{src}\n--- output:\n{out}"
    );
}

#[test]
fn doc_runs_reattach_across_a_format() {
    for (i, src) in POSITIVE.iter().enumerate() {
        check_reattachment(&format!("positive[{i}]"), src);
    }
    let dir = ds_corpus_path::dir();
    let entries = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("conformance corpus missing at {}: {e}", dir.display()));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "ds") {
            continue;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {name}: {e}"));
        check_reattachment(&name, &source);
    }
}

/// The edge shapes the corpus may not cover: the run above a one-line
/// member list (shared-line slots), a member whose run a plain comment
/// severs, and a blank line cut loose.
#[test]
fn doc_runs_reattach_on_edge_shapes() {
    let sources = [
        // A field sharing the struct's line co-claims the struct's own doc.
        "/// own\nstruct s { x: int }\n",
        // The run above a one-line member list attaches to every entry on
        // the shared line.
        "struct s { /// both\nx: int, y: int }\n",
        // A plain comment between the run and the member severs the run.
        "struct s {\n/// doc\n// plain\nx: int\n}\n",
        // A blank line between the run and the member severs the run.
        "struct s {\n/// doc\n\nx: int\n}\n",
        // `////` is the separator-comment form, never a doc.
        "struct s {\n////\n/// doc\nx: int\n}\n",
        // A trait member, an impl member, and a struct field together.
        "trait t {\n/// one\nfn a(self) -> int\n/// two\nfn b(self) -> int\n}\nimpl t for int \
         {\n/// three\nfn a(self) -> int { 0 }\n}\nstruct s {\n/// four\nx: int\n}\n",
        // An indented doc run still starts its own line.
        "struct s {\n    /// doc\n    x: int\n}\n",
        // A member with no doc at all.
        "struct s {\nx: int\n}\ntrait t {\nfn a(self) -> int\n}\n",
    ];
    for (i, src) in sources.iter().enumerate() {
        check_reattachment(&format!("edge[{i}]"), src);
    }
}
