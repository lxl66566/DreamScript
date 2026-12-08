//! The `ds lsp` subcommand: the language-server protocol on stdin and
//! stdout, the editor embedding of the same query surface the REPL and
//! `ds check` drive. The engine runs on a dedicated worker thread; this
//! subcommand only builds the runtime the protocol loop needs — and the
//! linked-surface provider the hover's linked tier reads, serving the
//! `.dsi` artifacts a run of the edited package's graph cached.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, Mutex},
};

use anyhow::Result;
use clap::Args;
use ds_mod::Hash128;

/// The `ds lsp` surface: no options in the first slice (the client's
/// `initialize` carries the protocol configuration).
#[derive(Debug, Args)]
pub struct LspArgs {}

/// Serves the protocol until the client shuts the server down or
/// disconnects.
///
/// # Errors
///
/// Runtime-construction and stream failures only; language-level
/// problems travel as published diagnostics, never as exits.
pub fn lsp(_args: &LspArgs) -> Result<ExitCode> {
    // The protocol loop is async while the CLI stays sync, so the
    // runtime lives and dies inside the subcommand.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let (surfaces, link_names) = linked_providers();
    runtime.block_on(ds_lsp::serve_with(
        tokio::io::stdin(),
        tokio::io::stdout(),
        ds_lsp::Providers {
            surfaces,
            imports: linked_member_provider(),
            link_names,
        },
    ))?;
    Ok(ExitCode::SUCCESS)
}

/// The LSP's linked-member provider: the import surfaces a document's
/// selections bind through, built by the graph compile the run path
/// takes — every resolved dep compiled once per root behind the consumed
/// inputs' fingerprint, and the unit's import rows walked over the
/// session's own trees, so an unsaved edit's spans key the surface map.
/// A root that answers nothing serves no surface and the session keeps
/// its package-free reading. A first demand per root pays what a run
/// does — the resolution and the declared artifacts' installs — and every
/// later rebuild walks the memoized graph's surfaces alone.
fn linked_member_provider() -> ds_lsp::ImportProvider {
    let graphs: Mutex<HashMap<PathBuf, (Option<Hash128>, crate::package::Graph)>> =
        Mutex::new(HashMap::new());
    Arc::new(
        move |doc: &Path, asts: &[Arc<ds_parse::Ast>], files: &mut dyn ds_diag::LinkFiles| {
            let root = doc.parent()?.to_path_buf();
            let print = crate::package::resolution_fingerprint(doc);
            let mut held = graphs.lock().ok()?;
            if held.get(&root).is_none_or(|(memoed, _)| *memoed != print) {
                held.remove(&root);
                // resolution and the dep compiles run outside the lock
                drop(held);
                let graph = crate::package::open(doc, false, crate::report::ErrorFormat::Human)
                    .ok()
                    .flatten()?;
                held = graphs.lock().ok()?;
                held.insert(root.clone(), (print, graph));
            }
            let graph = &mut held.get_mut(&root)?.1;
            // the session registers the merged ambient first, so the unit
            // reads the merged @std tier and the surfaces' spans rebase
            // after the ambient's band
            graph
                .surfaces(files, asts, 1, ds_stdlib::AmbientShape::Merged, None)
                .ok()
        },
    )
}

/// The LSP's linked-surface provider: a document whose directory holds
/// a `ds.pkg` resolves its package graph's key inputs once per process
/// and serves each linked name's `.dsi` surface from the artifact a run
/// of the same graph cached beside the dep's compiled module — the same
/// key fold, so a package run and an editor session over the same
/// worktree read one artifact. The memo's invalidation key is the
/// content fingerprint of the input set the root's resolution consumed
/// (the manifest's bytes plus each path dep directory's content
/// hash): each hover compares it once — a cheap read, never a
/// resolution — and a mismatch re-resolves the root and drops its
/// served surfaces, so a dep repin or a manifest edit mid-session
/// lands with no restart while an unchanged input set stands on the
/// memo. The maps' lock guards reads and writes alone: the fingerprint
/// read, graph resolution, and artifact decode run outside it, so a
/// slow read or resolve never holds the maps against the engine's
/// next demand. A root that answers nothing (no manifest beside the
/// document, an unresolvable graph, no cached artifact) records no
/// entry, so the next hover re-probes — the common miss being one
/// manifest stat — and a `ds.pkg` that appears mid-session serves;
/// every miss answers nothing and the hover falls back to the session's
/// own tiers. Recomputing negatives is the smaller shape against a
/// timestamped expiry: it carries no constant and no clock branch, and
/// a graph that refuses resolution re-probes exactly what each
/// `ds run` invocation pays.
fn linked_providers() -> (ds_lsp::SurfaceProvider, ds_lsp::LinkNamesProvider) {
    providers_over(
        |doc| {
            crate::package::resolve_identities(doc, crate::report::ErrorFormat::Human)
                .ok()
                .flatten()
        },
        crate::package::resolution_fingerprint,
    )
}

/// The provider pair over caller-named resolve and fingerprint seams:
/// each document's graph keys come from `resolve` (the production seam
/// the package light entry answers) and the consumed inputs' content
/// fingerprint from `fingerprint` (the production seam the manifest
/// and path dep fold answers), so the memo policy — the fingerprint
/// compared once per hover ahead of every map read, resolution and
/// decode outside the lock, positives re-resolving exactly when the
/// inputs changed, negatives re-probed — is testable without a store
/// or a manifest. Both tiers read one memo: the `.dsi` surfaces serve
/// the resolved deps' cached artifacts, the link names answer the same
/// resolution's dep names (the import row's stem candidates), so a
/// repin moves both with one re-resolve.
fn providers_over(
    resolve: impl Fn(&Path) -> Option<crate::package::GraphKeys> + Send + Sync + 'static,
    fingerprint: impl Fn(&Path) -> Option<Hash128> + Send + Sync + 'static,
) -> (ds_lsp::SurfaceProvider, ds_lsp::LinkNamesProvider) {
    #[derive(Default)]
    struct Memo {
        /// Each package root's consumed-input fingerprint over its
        /// resolved graph keys: the pair the cheap compare re-resolves
        /// behind. A root that answers nothing records no entry, so
        /// the next hover re-probes it.
        roots: HashMap<PathBuf, (Option<Hash128>, crate::package::GraphKeys)>,
        /// Each served (root, link name) surface, decoded once under
        /// the root's current keys — a re-resolve landing other keys
        /// drops the root's entries with them.
        surfaces: HashMap<(PathBuf, String), Arc<ds_lsp::LinkedSurface>>,
    }

    // The keys one demand's root lands: the cheap fingerprint compare
    // ahead of every map read, resolution outside the lock (a racing
    // second resolution only lands the same keys, the double-check
    // keeping one incumbent), positives re-resolving exactly when the
    // inputs changed, a miss recording nothing so the next demand
    // re-probes, a failed fingerprint read recording no row — the one
    // walk both tiers read.
    fn keys_for<F>(
        memo: &Mutex<Memo>,
        doc: &Path,
        root: &Path,
        print: Option<Hash128>,
        resolve: &F,
    ) -> Option<crate::package::GraphKeys>
    where
        F: Fn(&Path) -> Option<crate::package::GraphKeys>,
    {
        let hit = {
            let memo = memo.lock().ok()?;
            match memo.roots.get(root) {
                Some((memoed, keys)) if *memoed == print => Some(keys.clone()),
                _ => None,
            }
        };
        if let Some(keys) = hit {
            return Some(keys);
        }
        let Some(resolved) = resolve(doc) else {
            let mut memo = memo.lock().ok()?;
            memo.roots.remove(root);
            memo.surfaces.retain(|(held, _), _| held != root);
            return None;
        };
        let mut memo = memo.lock().ok()?;
        let changed = memo
            .roots
            .get(root)
            .is_none_or(|(_, keys)| *keys != resolved);
        if changed {
            memo.surfaces.retain(|(held, _), _| held != root);
        }
        // A failed fingerprint read records no row: `None` names an
        // unseen input set, so a row keyed on it could answer a later
        // failing demand with keys a changed tree outdated — and only
        // the read's own next success would heal it. The held row
        // stays; the next successful read proves it or re-resolves,
        // which is why the hit above needs no `None` branch.
        if let Some(print) = print {
            memo.roots
                .insert(root.to_path_buf(), (Some(print), resolved.clone()));
        }
        Some(resolved)
    }
    // Both tiers share the seams behind Arcs: one closure each reads
    // them, and neither seam is Clone.
    let resolve = Arc::new(resolve);
    let fingerprint = Arc::new(fingerprint);
    let memo = Arc::new(Mutex::new(Memo::default()));

    let surface: ds_lsp::SurfaceProvider = {
        let (memo, resolve, fingerprint) = (
            Arc::clone(&memo),
            Arc::clone(&resolve),
            Arc::clone(&fingerprint),
        );
        Arc::new(move |doc: &Path, link: &str| {
            let root = doc.parent()?.to_path_buf();
            let print = (*fingerprint)(doc);
            let keys = keys_for(&memo, doc, &root, print, &*resolve)?;
            let key = (root, link.to_owned());
            if let Some(surface) = memo.lock().ok()?.surfaces.get(&key) {
                return Some(Arc::clone(surface));
            }
            let surface = Arc::new(dep_surface(&keys, &key.1)?);
            let mut memo = memo.lock().ok()?;
            memo.surfaces.entry(key).or_insert(Arc::clone(&surface));
            Some(surface)
        })
    };
    let names: ds_lsp::LinkNamesProvider = {
        let (memo, resolve, fingerprint) = (
            Arc::clone(&memo),
            Arc::clone(&resolve),
            Arc::clone(&fingerprint),
        );
        Arc::new(move |doc: &Path| {
            // The names tier answers empty where the surface tier's
            // `?` refuses: no root, no resolution, no names.
            let Some(root) = doc.parent().map(Path::to_path_buf) else {
                return Vec::new();
            };
            let print = (*fingerprint)(doc);
            let Some(keys) = keys_for(&memo, doc, &root, print, &*resolve) else {
                return Vec::new();
            };
            keys.identities.keys().cloned().collect()
        })
    };
    (surface, names)
}

/// One linked name's served surface from its cached `.dsi`: the dep fold
/// the run path keys (the resolved graph's identities and artifact pins
/// over the member's own), the bytes beside the dsmod, and the
/// package-surface conversion over the decoded artifact's own member
/// band. Any miss is `None` — a cache miss, never an error.
fn dep_surface(keys: &crate::package::GraphKeys, link: &str) -> Option<ds_lsp::LinkedSurface> {
    let identity = *keys.identities.get(link)?;
    // a dep member compiles package-shaped (never a script session), so
    // the fold keys the package reading
    let cache = crate::run_cache::RunCache::discover_linked(true, &crate::run_cache::CacheKeys {
        identities: &keys.identities,
        artifacts: &keys.artifact_pins,
        ambient: crate::run_cache::AmbientMode::Package,
    });
    let artifact = cache.dep_dsi_path(link, identity)?;
    let bytes = std::fs::read(&artifact).ok()?;
    let decoded = ds_dsi::decode_prefix(&bytes, identity).ok()?;
    let files = decoded
        .package
        .files
        .iter()
        .map(|file| file.id)
        .collect::<Vec<_>>();
    let prefix = ds_dsi::serve_prefix(&decoded, &files).ok()?;
    let band = ds_dsi::surface::SurfaceBand {
        leading: crate::source::package_ambient_files(false, link),
        trailing: 0,
    };
    Some(ds_lsp::LinkedSurface {
        signatures: ds_dsi::surface::surface_lines(&prefix, band)
            .into_iter()
            .collect(),
        docs: ds_dsi::surface::surface_docs(&prefix, band)
            .into_iter()
            .collect(),
        declarations: linked_declarations(
            &decoded,
            &prefix,
            band.leading,
            keys.resolved
                .deps()
                .get(link)
                .and_then(|package| package.dir.as_deref()),
        ),
    })
}

/// One linked dep's served declaring facts: each exported definition's
/// member file path beside its name span, the export tier, and the
/// declaring package's own recorded uses — the artifact's file records
/// naming every span's member, the resolution's directory addressing
/// it on disk. A dep whose declaring members answer no disk file (a
/// registry-served bundle, the reserved ambient) serves none: the
/// rename's refusal stays wherever the serve is incomplete, the
/// session verifying each served span against the very text it edits.
/// The use tiers counted are exactly the checker's use index's — a
/// definition and a dot-call's free or module-qualified tiers — so the
/// served set is the declaring package's complete recorded use set.
fn linked_declarations(
    decoded: &ds_dsi::PrefixDsi,
    prefix: &ds_dsi::ServedPrefix,
    leading: usize,
    root: Option<&Path>,
) -> HashMap<String, ds_lsp::LinkedDeclaration> {
    let Some(root) = root else {
        return HashMap::new();
    };
    let records = &decoded.package.files;
    if records.len() < leading || records.len() != decoded.uses.len() {
        return HashMap::new();
    }
    let paths: HashMap<_, _> = records
        .iter()
        .map(|record| (record.id, root.join(&record.name)))
        .collect();
    let own: std::collections::HashSet<_> =
        records[leading..].iter().map(|record| record.id).collect();
    let callables: std::collections::HashSet<u32> =
        decoded.decls.fns.iter().map(|(def, _)| *def).collect();
    let mut out = HashMap::new();
    for (index, def) in prefix.package.defs().enumerate() {
        if !own.contains(&def.span.file) || def.vis != ds_check::Vis::Pub {
            continue;
        }
        let Some(path) = paths.get(&def.span.file) else {
            continue;
        };
        let target = u32::try_from(index).expect("def count fits u32");
        let is_extern = decoded
            .package
            .defs
            .get(index)
            .is_some_and(|data| data.is_extern);
        // the callable tier is the stored signature's: a bodied fn
        // collects as the const-arrow binding whose row the fns table
        // carries (the surface tier's own rendering rule), a data
        // binding carries none
        let kind = if is_extern {
            ds_lsp::LinkedKind::Extern
        } else if callables.contains(&target) {
            ds_lsp::LinkedKind::Fn
        } else {
            match def.kind {
                ds_check::DefKind::Const | ds_check::DefKind::Var => ds_lsp::LinkedKind::Binding,
                _ => ds_lsp::LinkedKind::Type,
            }
        };
        let uses = records
            .iter()
            .zip(&decoded.uses)
            .filter_map(|(record, table)| {
                let path = paths.get(&record.id)?;
                Some(
                    table
                        .iter()
                        .filter(|use_| use_target(&use_.res) == Some(target))
                        .map(|use_| ds_lsp::LinkedUse {
                            path: path.clone(),
                            start: use_.span.start,
                            end: use_.span.end,
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .flatten()
            .collect();
        out.insert(def.name.clone(), ds_lsp::LinkedDeclaration {
            path: path.clone(),
            start: def.span.start,
            end: def.span.end,
            kind,
            uses,
        });
    }
    out
}

/// The use-table target a resolution names, the checker's use index's
/// exact tiers: a definition, and a dot-call's free-function or
/// module-qualified tier. The method tiers stay type-directed, the
/// handler and module-alias forms name no definition target.
fn use_target(res: &ds_dsi::ResData) -> Option<u32> {
    match res {
        ds_dsi::ResData::Def(def) => Some(*def),
        ds_dsi::ResData::Dot(
            ds_dsi::DotResData::Free { func, .. } | ds_dsi::DotResData::Module { func },
        ) => Some(*func),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        path::Path,
        sync::{
            Arc, Mutex, OnceLock,
            atomic::{AtomicUsize, Ordering},
        },
    };

    use ds_mod::Hash128;

    use super::providers_over;
    use crate::package::GraphKeys;

    fn empty_keys() -> GraphKeys {
        GraphKeys {
            identities: BTreeMap::new(),
            artifact_pins: BTreeMap::new(),
            resolved: empty_resolved(),
        }
    }

    /// An empty resolved graph: the provider's seams here carry no dep,
    /// so the memo's directory comparison reads none.
    fn empty_resolved() -> Arc<ds_pkg::Resolved> {
        let manifest = ds_pkg::Manifest::parse(
            "name = \"app\"\nversion = \"0.1.0\"\n",
            ds_diag::FileId::new(0),
        )
        .expect("the empty manifest parses");
        Arc::new(
            ds_pkg::resolve(&manifest, Path::new("."), |_, _| {
                unreachable!("a dep-free graph fetches nothing")
            })
            .expect("the empty graph resolves"),
        )
    }

    /// One generation's keys: a single dep identity, so a re-resolve
    /// under a different generation answers different keys.
    fn keys_of(identity: Hash128) -> GraphKeys {
        GraphKeys {
            identities: BTreeMap::from([("@lib".to_owned(), identity)]),
            artifact_pins: BTreeMap::new(),
            resolved: empty_resolved(),
        }
    }

    /// The roots memo's negative policy: a root that answers nothing
    /// records no entry, so every hover re-probes and a manifest that
    /// appears mid-session serves on the next hover; once a root
    /// answers, its keys stay memoized while the consumed inputs'
    /// fingerprint holds.
    #[test]
    fn negative_roots_reprobe_until_the_manifest_answers() {
        let probes = Arc::new(AtomicUsize::new(0));
        let answered = Arc::new(Mutex::new(false));
        let (provider, _names) = providers_over(
            {
                let probes = Arc::clone(&probes);
                let answered = Arc::clone(&answered);
                move |doc: &Path| {
                    assert!(doc.ends_with("main.ds"), "the seam sees the document");
                    probes.fetch_add(1, Ordering::SeqCst);
                    answered.lock().expect("uncontended").then(empty_keys)
                }
            },
            {
                let answered = Arc::clone(&answered);
                move |doc: &Path| {
                    assert!(doc.ends_with("main.ds"), "the seam sees the document");
                    answered
                        .lock()
                        .expect("uncontended")
                        .then(|| Hash128::compute(b"manifest"))
                }
            },
        );
        let doc = Path::new("worktree/main.ds");
        assert!(provider(doc, "@lib").is_none());
        assert!(provider(doc, "@lib").is_none());
        assert_eq!(
            probes.load(Ordering::SeqCst),
            2,
            "a miss records nothing, so every hover re-probes"
        );
        *answered.lock().expect("uncontended") = true;
        assert!(
            provider(doc, "@lib").is_none(),
            "the empty graph serves no link"
        );
        assert_eq!(
            probes.load(Ordering::SeqCst),
            3,
            "the re-probe sees the manifest that appeared mid-session"
        );
        assert!(provider(doc, "@lib").is_none());
        assert_eq!(
            probes.load(Ordering::SeqCst),
            3,
            "a resolved root memoizes while the fingerprint holds"
        );
    }

    /// A mismatched fingerprint re-resolves the root mid-session: the
    /// manifest edit a dep repin is moves the consumed inputs'
    /// fingerprint, so the memo re-resolves and the new keys land with
    /// no restart — while the unchanged input set after it stands on
    /// the memo, no re-resolve.
    #[test]
    fn a_fingerprint_mismatch_re_resolves_the_root_mid_session() {
        // the manifest's generation: 0 the original pin, 1 the repin
        let generation = Arc::new(AtomicUsize::new(0));
        let probes = Arc::new(AtomicUsize::new(0));
        let (provider, _names) = providers_over(
            {
                let generation = Arc::clone(&generation);
                let probes = Arc::clone(&probes);
                move |doc: &Path| {
                    assert!(doc.ends_with("main.ds"), "the seam sees the document");
                    probes.fetch_add(1, Ordering::SeqCst);
                    Some(match generation.load(Ordering::SeqCst) {
                        0 => keys_of(Hash128::compute(b"lib-v1")),
                        _ => keys_of(Hash128::compute(b"lib-v2")),
                    })
                }
            },
            {
                let generation = Arc::clone(&generation);
                move |doc: &Path| {
                    assert!(doc.ends_with("main.ds"), "the seam sees the document");
                    Some(match generation.load(Ordering::SeqCst) {
                        0 => Hash128::compute(b"manifest-v1"),
                        _ => Hash128::compute(b"manifest-v2"),
                    })
                }
            },
        );
        let doc = Path::new("worktree/main.ds");
        // the root resolves once and memoizes behind its fingerprint
        assert!(provider(doc, "@lib").is_none());
        assert_eq!(probes.load(Ordering::SeqCst), 1);
        // the unchanged input set stands on the memo
        assert!(provider(doc, "@lib").is_none());
        assert_eq!(
            probes.load(Ordering::SeqCst),
            1,
            "the memo hit re-resolves nothing"
        );
        // the repin: the manifest's bytes changed, so the fingerprint
        // mismatches and the root re-resolves mid-session
        generation.store(1, Ordering::SeqCst);
        assert!(provider(doc, "@lib").is_none());
        assert_eq!(
            probes.load(Ordering::SeqCst),
            2,
            "the changed inputs re-resolve the root"
        );
        // the repinned manifest's fingerprint memoizes the new keys
        assert!(provider(doc, "@lib").is_none());
        assert_eq!(
            probes.load(Ordering::SeqCst),
            2,
            "the memo hit stands on the new fingerprint"
        );
    }

    /// Graph resolution runs outside the maps' lock: a resolve seam
    /// that re-enters the provider for another document's link answers
    /// instead of deadlocking on the lock the old provider held across
    /// its resolution.
    #[test]
    fn resolution_runs_outside_the_maps_lock() {
        let nested: Arc<OnceLock<ds_lsp::SurfaceProvider>> = Arc::new(OnceLock::new());
        let (provider, _names) = providers_over(
            {
                let nested = Arc::clone(&nested);
                move |doc: &Path| {
                    if doc.ends_with("inner.ds") {
                        return Some(empty_keys());
                    }
                    let provider = nested.get().expect("the provider registers first");
                    assert!(provider(Path::new("nested/inner.ds"), "@lib").is_none());
                    Some(empty_keys())
                }
            },
            |_| Some(Hash128::compute(b"manifest")),
        );
        assert!(nested.set(provider.clone()).is_ok(), "set once");
        assert!(provider(Path::new("outer/main.ds"), "@lib").is_none());
    }

    /// The link-name tier reads the one memoized resolution the
    /// surfaces read: the resolved graph's identities in name order,
    /// with nothing where the resolution refuses, and the memo hit
    /// re-resolving nothing while the fingerprint holds.
    #[test]
    fn link_names_read_the_memoized_resolution() {
        let probes = Arc::new(AtomicUsize::new(0));
        let resolved = Arc::new(Mutex::new(false));
        let (surface, names) = providers_over(
            {
                let probes = Arc::clone(&probes);
                let resolved = Arc::clone(&resolved);
                move |doc: &Path| {
                    assert!(doc.ends_with("main.ds"), "the seam sees the document");
                    probes.fetch_add(1, Ordering::SeqCst);
                    resolved
                        .lock()
                        .expect("uncontended")
                        .then(|| keys_of(Hash128::compute(b"lib-v1")))
                }
            },
            |_| Some(Hash128::compute(b"manifest")),
        );
        let doc = Path::new("worktree/main.ds");
        assert!(names(doc).is_empty(), "nothing resolves, no names");
        // the negative re-probes: a miss records nothing, so the
        // surface tier's demand re-resolves too
        assert!(surface(doc, "@lib").is_none());
        *resolved.lock().expect("uncontended") = true;
        assert_eq!(names(doc), ["@lib"]);
        assert_eq!(names(doc), ["@lib"]);
        assert_eq!(
            probes.load(Ordering::SeqCst),
            3,
            "the memo hit re-resolves nothing"
        );
    }

    /// A failed fingerprint read records no row: the demand still
    /// resolves and serves, but every demand under the failing read
    /// re-probes — a `None`-keyed row could answer a later failure
    /// with keys a changed tree outdated. The read's success
    /// re-resolves once and the memo stands from there.
    #[test]
    fn a_failed_fingerprint_read_records_no_row() {
        let probes = Arc::new(AtomicUsize::new(0));
        let readable = Arc::new(Mutex::new(false));
        let (_surface, names) = providers_over(
            {
                let probes = Arc::clone(&probes);
                move |doc: &Path| {
                    assert!(doc.ends_with("main.ds"), "the seam sees the document");
                    probes.fetch_add(1, Ordering::SeqCst);
                    Some(keys_of(Hash128::compute(b"lib-v1")))
                }
            },
            {
                let readable = Arc::clone(&readable);
                move |doc: &Path| {
                    assert!(doc.ends_with("main.ds"), "the seam sees the document");
                    readable
                        .lock()
                        .expect("uncontended")
                        .then(|| Hash128::compute(b"manifest"))
                }
            },
        );
        let doc = Path::new("worktree/main.ds");
        // the read fails: every demand resolves, none memoizes
        assert_eq!(names(doc), ["@lib"]);
        assert_eq!(names(doc), ["@lib"]);
        assert_eq!(
            probes.load(Ordering::SeqCst),
            2,
            "a demand under a failed read never hits a `None` row"
        );
        // the read heals: one resolve memoizes, the next demand hits
        *readable.lock().expect("uncontended") = true;
        assert_eq!(names(doc), ["@lib"]);
        assert_eq!(
            probes.load(Ordering::SeqCst),
            3,
            "the healed read re-resolves once"
        );
        assert_eq!(names(doc), ["@lib"]);
        assert_eq!(
            probes.load(Ordering::SeqCst),
            3,
            "the memo hit stands on the healed read"
        );
    }
}
