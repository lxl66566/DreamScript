//! Regenerates the checked-`@std`-bundle artifact: runs the bundle's six
//! members through the pipeline (parse, derive expansion, collect and
//! resolve, the declaration phase for the mint/set logs, the full
//! analyze for the clean gate, the effects pass, the method rows) and
//! writes `src/std.dsi` — the member-identity header and the payload
//! digest ahead of the postcard-encoded tables the `std_dsi` module
//! embeds. The artifact is keyed on [`STD_MEMBER_IDENTITY`], the same
//! fold the reserved dep row records. Run it after any change to a
//! bundle member, the checker's tables, resolution, effects, or the
//! artifact format; the drift gates fail until this runs, and the
//! bundle must check and resolve clean on its own for the artifact to
//! write. The regeneration order puts this beside `gen-ambient-dsi` and
//! ahead of the dsmod generators, whose build identity folds the bytes
//! this writes.

use ds_dsi::artifact_bytes;
use ds_stdlib::{STD_MEMBER_IDENTITY, std_dsi};

fn main() {
    let artifact = std_dsi::generate();
    let bytes = artifact_bytes(STD_MEMBER_IDENTITY, &artifact);
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/std.dsi");
    std::fs::write(&out, &bytes).expect("writing the checked-bundle artifact");
    println!(
        "wrote {} bytes to {} ({} defs, {} methods, {} atoms, {} instances, {} sets, {} rows)",
        bytes.len(),
        out.display(),
        artifact.package.defs.len(),
        artifact.package.methods.len(),
        artifact.universe.atoms.len(),
        artifact.instances.len(),
        artifact.universe.sets.len(),
        artifact.effects.len(),
    );
}
