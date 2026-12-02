//! Regenerates the checked-in `@std` bundle dsmod artifact: runs the
//! bundle's six members through the pipeline (parse, the fresh analyze,
//! the declaration-only lowering whose `main` waiver the artifact's
//! generation needs) and writes `../ds-stdlib/src/std.dsmod` — the
//! 16-byte build-identity header followed by the module bytes the run
//! path's serving seam embeds. The module carries the reserved package's
//! link name and the bundle's member identity; the header folds the
//! same build digest the script-cache key folds (`run_cache.rs`'s
//! `BUILD_ID`), through the same fold. The drift gate in
//! `src/std_dsmod.rs` pins the two spellings equal by comparing this
//! file's output against its own fresh generation. Run it after any
//! change to a bundle member, the checker, the lowerer, or the dsmod
//! format; the drift gates fail until this runs, and it runs LAST in
//! the regeneration order — its build identity folds every other
//! artifact's bytes, so the blob and `.dsi` generators (the ambient
//! trio's and the bundle family's) must all run first. The bundle must
//! check and lower clean on its own for the artifact to write.

use ds_mod::Hash128;

/// The build identity, the `run_cache` fold's own chain: the build-time
/// digest when the sibling sources are present, the package version in
/// packaged builds.
const BUILD_ID: &str =
    if env!("DS_BUILD_ID").is_empty() { env!("CARGO_PKG_VERSION") } else { env!("DS_BUILD_ID") };

fn main() {
    let members = ds_stdlib::std_member_texts();
    let mut files = ds_diag::Files::new();
    let mut asts = Vec::new();
    for (path, text) in &members {
        let id = files.add_source(path.clone(), text);
        asts.push(std::sync::Arc::new(
            ds_parse::parse(&files, id).expect("the bundle member parses"),
        ));
    }
    let flags = vec![false; asts.len()];
    let analyzed = ds_meta::analyze_owned(&files, asts, &flags);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the bundle does not check clean: {:?}",
        analyzed.checked.diags
    );
    let lowered = ds_lower::lower_ambient(
        "@std",
        ds_stdlib::STD_MEMBER_IDENTITY,
        &analyzed.asts,
        &analyzed,
    )
    .expect("the bundle lowers");
    let module = lowered.module();
    assert!(
        module.chains().is_empty(),
        "the bundle's lowering mints a chain table: the splice installs function records and tag \
         rows only, so the serving seam needs widening first"
    );
    let mut bytes = Hash128::compute(BUILD_ID.as_bytes()).as_bytes().to_vec();
    bytes.extend_from_slice(&ds_mod::write(module));
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("ds-stdlib")
        .join("src")
        .join("std.dsmod");
    std::fs::write(&out, &bytes).expect("writing the bundle dsmod artifact");
    println!(
        "wrote {} bytes to {} ({} functions, {} tag rows)",
        bytes.len(),
        out.display(),
        module.functions().len(),
        module.tags().len()
    );
}
