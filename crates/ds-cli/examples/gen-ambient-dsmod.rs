//! Regenerates the checked-in ambient dsmod artifact: runs the ambient
//! member alone through the pipeline (parse, the fresh analyze, the
//! declaration-only lowering whose `main` waiver the artifact's
//! generation needs) and writes `../ds-stdlib/src/ambient.dsmod` — the
//! 16-byte artifact-identity header followed by the module bytes the
//! run path's serving seam embeds. The header folds the std-owned
//! inputs alone (`ds_stdlib::artifact_identity`: the ambient source,
//! the bundle's member identity, the dsmod format version), never
//! build-scoped state, so a landing touching no std input never re-keys
//! the checked-in bytes and they verify in every worktree. The drift
//! gate in `src/ambient_dsmod.rs` pins the two spellings equal by
//! comparing this file's output against its own fresh generation. Run
//! it after any change to `ambient.ds`, the checker, the lowerer, or
//! the dsmod format; the drift gates fail until this runs, and the
//! ambient must check and lower clean on its own for the artifact to
//! write.

use ds_mod::Hash128;

fn main() {
    let mut files = ds_diag::Files::new();
    let id = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE);
    let ast = ds_parse::parse(&files, id).expect("the ambient parses");
    let analyzed = ds_meta::analyze_owned(&files, vec![std::sync::Arc::new(ast)], &[false]);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the ambient does not check clean: {:?}",
        analyzed.checked.diags
    );
    let lowered = ds_lower::lower_ambient(
        "@std",
        Hash128::compute(ds_stdlib::AMBIENT_SOURCE.as_bytes()),
        &analyzed.asts,
        &analyzed,
    )
    .expect("the ambient lowers");
    let module = lowered.module();
    assert!(
        module.chains().is_empty(),
        "the ambient's lowering mints a chain table: the splice installs function records and tag \
         rows only, so the serving seam needs widening first"
    );
    let mut bytes = ds_stdlib::artifact_identity().as_bytes().to_vec();
    bytes.extend_from_slice(&ds_mod::write(module));
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("ds-stdlib")
        .join("src")
        .join("ambient.dsmod");
    std::fs::write(&out, &bytes).expect("writing the ambient dsmod artifact");
    println!(
        "wrote {} bytes to {} ({} functions, {} tag rows)",
        bytes.len(),
        out.display(),
        module.functions().len(),
        module.tags().len()
    );
}
