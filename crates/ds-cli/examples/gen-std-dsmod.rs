//! Regenerates the checked-in `@std` bundle dsmod artifact: runs the
//! bundle's six members through the pipeline (parse, the fresh analyze,
//! the declaration-only lowering whose `main` waiver the artifact's
//! generation needs) and writes `../ds-stdlib/src/std.dsmod` — the
//! 16-byte artifact-identity header followed by the module bytes the
//! run path's serving seam embeds. The module carries the reserved
//! package's link name and the bundle's member identity; the header
//! folds the std-owned inputs alone (`ds_stdlib::artifact_identity`:
//! the ambient source, the member identity, the dsmod format version),
//! never build-scoped state, so a landing touching no std input never
//! re-keys the checked-in bytes and they verify in every worktree. Run
//! it after `gen-std-identity` when the bundle members change — the
//! header folds the member identity the identity example regenerates,
//! and the payload lowers the member texts — and after any change to
//! the checker, the lowerer, or the dsmod format. The drift gate in
//! `src/std_dsmod.rs` pins the two spellings equal by comparing this
//! file's output against its own fresh generation, and the bundle must
//! check and lower clean on its own for the artifact to write.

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
    let mut bytes = ds_stdlib::artifact_identity().as_bytes().to_vec();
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
