//! The checked-in `@std` bundle dsmod artifact behind the cold dep fill:
//! the reserved package's own members pre-lowered to module form,
//! embedded in ds-stdlib beside the ambient dsmod, so the walk's `@std`
//! demand serves the embedded module instead of compiling the bundle's
//! six members in-process, and the `@std` compile's own lowering splices
//! the served records verbatim (`ds_lower`'s served seam) with nothing
//! left to lower — the compile unit IS the artifact's source.
//!
//! The artifact is a pure cache, never correctness-load-bearing: the
//! serving seam validates the bytes before installing anything, and
//! every miss falls back to the fresh in-process pipeline with no
//! behavior change. The decode parks once per process behind one shared
//! handle the same way the ambient dsmod parks: every serve clones what
//! it consumes, so a process that compiles or serves the bundle
//! repeatedly pays the validating decode once. The checks mirror the
//! ambient artifact's identity story —
//!
//! * the 16-byte header must fold the std-owned artifact identity
//!   ([`ds_stdlib::artifact_identity`]: the ambient source, the bundle's member identity, the dsmod
//!   format version — never build-scoped state), so a std edit the artifact predates never serves
//!   while landings touching no std input keep the bytes verifying in every worktree;
//! * the payload must pass `ds_mod::read`'s validating decode (magic, format version, section
//!   framing, payload versions, per-word body canonicity);
//! * the module must name the reserved package's link name and carry the bundle's member identity
//!   ([`ds_stdlib::STD_MEMBER_IDENTITY`], the fold the dep row records);
//! * the module must carry no chains: the splice installs function records plus the tag rows the
//!   bodies minted, so a chain table — a module fact no splice installs — is still a miss.
//!
//! The drift gate pins the artifact like the ambient's: a byte gate
//! regenerates from the current compiler and compares, the equivalence
//! pin runs the `@std` compile through the served splice and the fresh
//! lowering and byte-compares the finished modules, and the miss matrix
//! exercises every refusal.

use std::sync::{Arc, OnceLock};

use ds_mod::{Hash128, Module, read};

use crate::ambient_dsmod::{AMBIENT_MODULE_NAME, HEADER};

/// The artifact's resident module, decoded and validated once per
/// process behind one shared handle: every input the validation reads
/// is process-constant (the embedded bytes, the std-owned artifact
/// identity, the embedded member identity), so the checks answer once
/// with the same verdict each serve would reach, and a miss stays
/// cached with it — a drifted artifact answers every caller with the
/// same miss it answers today, only without re-decoding the bytes per
/// call. Both consumers clone their own copy (the walk its module, the
/// splice its function records and tag rows), so the clone — plain
/// `Vec` copies, no varint decode, no body re-validation — is all a
/// later serve pays, and no caller holds the resident itself: no two
/// compiles share a mutable module.
pub(crate) fn resident() -> Option<Arc<Module>> {
    RESIDENT
        .get_or_init(|| decode(ds_stdlib::STD_DSMOD, &ds_stdlib::artifact_identity()).map(Arc::new))
        .clone()
}

/// The artifact's decoded module, parked once per process.
static RESIDENT: OnceLock<Option<Arc<Module>>> = OnceLock::new();

/// The served `@std` splice for this build, when the embedded artifact
/// verifies: the function records the `@std` compile splices in front of
/// its own table — the table's whole prefix, the compile unit being
/// the artifact's own source — plus the tag rows those bodies minted.
/// `None` is the miss every caller falls back from.
pub(crate) fn serve() -> Option<ds_lower::Served> {
    let module = resident()?;
    Some(ds_lower::Served {
        tags: module.tags().to_vec(),
        functions: module.functions().to_vec(),
        spans: module.pc_spans().cloned(),
    })
}

/// The validating decode over artifact bytes: the miss matrix in one
/// place, so the refusal gates exercise exactly the checks the resident
/// park consults.
fn decode(bytes: &[u8], identity: &Hash128) -> Option<Module> {
    let (header, payload) = bytes.split_first_chunk::<HEADER>()?;
    if header != identity.as_bytes() {
        return None;
    }
    let module = read(payload).ok()?;
    if module.name() != AMBIENT_MODULE_NAME {
        return None;
    }
    if module.source_hash() != ds_stdlib::STD_MEMBER_IDENTITY {
        return None;
    }
    if !module.chains().is_empty() {
        return None;
    }
    Some(module)
}

/// The bundle's six members lowered as one `@std` module, generated from
/// the current compiler: the members' parses, the fresh analyze (the
/// `.dsi` round pins the served and fresh id spaces equal, so either
/// analyze lowers identically), and the declaration-only lowering whose
/// `main` waiver the artifact's generation needs. The bundle must check
/// and lower clean on its own for the artifact to build.
#[cfg(test)]
pub(crate) fn generate_module() -> Module {
    let members = ds_stdlib::std_member_texts();
    let mut files = ds_diag::Files::new();
    let mut asts = Vec::new();
    for (path, text) in &members {
        let id = files.add_source(path.clone(), text);
        asts.push(Arc::new(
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
        AMBIENT_MODULE_NAME,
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
    module.clone()
}

/// The artifact's bytes for one generated module: the artifact
/// identity's fold ahead of the module's own bytes.
#[cfg(test)]
pub(crate) fn artifact_bytes(module: &Module, identity: Hash128) -> Vec<u8> {
    let mut bytes = identity.as_bytes().to_vec();
    bytes.extend_from_slice(&ds_mod::write(module));
    bytes
}

/// The per-bytes splice over freshly decoded bytes: the refusal gates'
/// probe shape, exercising the same validating decode the resident
/// consults.
#[cfg(test)]
fn serve_bytes(bytes: &[u8], identity: &Hash128) -> Option<ds_lower::Served> {
    let module = decode(bytes, identity)?;
    let spans = module.pc_spans().cloned();
    Some(ds_lower::Served {
        tags: module.tags().to_vec(),
        functions: module.into_functions(),
        spans,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The embedded artifact must byte-match a fresh generation over the
    /// current bundle and compiler: any grammar, checker, lowerer, or
    /// format drift fails here until `cargo run -p ds-cli --example
    /// gen-std-dsmod` regenerates it.
    #[test]
    fn the_artifact_matches_a_fresh_generation() {
        let fresh = artifact_bytes(&generate_module(), ds_stdlib::artifact_identity());
        assert_eq!(
            ds_stdlib::STD_DSMOD,
            fresh.as_slice(),
            "the @std bundle dsmod artifact drifted; regenerate with `cargo run -p ds-cli \
             --example gen-std-dsmod`"
        );
    }

    /// The embedded artifact serves in this build: the walk's `@std`
    /// demand and the `@std` compile's splice take the artifact, not the
    /// fresh compile.
    #[test]
    fn the_embedded_artifact_serves() {
        let served = serve().expect("the embedded artifact verifies");
        assert!(
            served.functions.len() > 20,
            "the bundle's bodies are many; a shrunk serve is a drifted artifact"
        );
        assert_eq!(
            served.tags.len(),
            generate_module().tags().len(),
            "the served tag rows match the fresh generation's"
        );
        let module = resident().expect("the embedded artifact verifies");
        assert_eq!(module.name(), AMBIENT_MODULE_NAME);
        assert_eq!(module.source_hash(), ds_stdlib::STD_MEMBER_IDENTITY);
    }

    /// Every refusal in the miss matrix, each over bytes the run path
    /// could plausibly hold: a wrong identity (a stale artifact), a
    /// truncated file, a corrupt payload, a stale member identity, and a
    /// module carrying a chain table the splice does not install.
    #[test]
    fn every_miss_refuses_the_serve() {
        let identity = ds_stdlib::artifact_identity();
        let good = artifact_bytes(&generate_module(), identity);

        // a stale artifact identity
        assert!(serve_bytes(&good, &Hash128::new([9; 16])).is_none());

        // a build-scoped header: the script cache's own digest, the
        // stamp the pre-narrowing fold baked — never this artifact's
        // identity, so bytes a build-digest tree generated refuse
        assert!(
            serve_bytes(
                &good,
                &Hash128::compute(crate::run_cache::BUILD_ID.as_bytes())
            )
            .is_none()
        );

        // a truncated artifact
        assert!(serve_bytes(&good[..good.len() - 1], &identity).is_none());

        // a corrupt payload: the header passes, the dsmod decode refuses
        let mut corrupt = good.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0xff;
        assert!(
            serve_bytes(&corrupt, &identity).is_none(),
            "a flipped payload byte must fail the validating read"
        );

        // a stale member identity (a bundle the artifact predates)
        let module = generate_module();
        let stale = Module::new(
            AMBIENT_MODULE_NAME,
            ds_mod::TargetClass::Bytecode,
            Hash128::new([1; 16]),
        )
        .with_function(module.functions()[0].clone());
        assert!(serve_bytes(&artifact_bytes(&stale, identity), &identity).is_none());

        // a module whose chain table the splice does not install
        let chained = module.clone().with_chain(ds_mod::EvidenceChain {
            func: 0,
            dep: None,
            next: Vec::new(),
            keyed: Vec::new(),
        });
        assert!(serve_bytes(&artifact_bytes(&chained, identity), &identity).is_none());

        // the unperturbed bytes still serve
        assert!(serve_bytes(&good, &identity).is_some());
    }

    /// The decode parks once per process: two resident fetches answer
    /// one shared handle (a per-serve decode would mint two), so a
    /// process that serves the bundle repeatedly pays the validating
    /// decode once. The park is process state, so one test process must
    /// do both fetches itself.
    #[test]
    fn the_resident_module_parks_one_decode_per_process() {
        let first = resident().expect("the embedded artifact verifies");
        let second = resident().expect("the second fetch serves");
        assert!(
            Arc::ptr_eq(&first, &second),
            "the resident module is one shared handle across fetches"
        );
    }

    /// Every serve answers the resident module's own records: the splice
    /// clones its function records and tag rows off the park, so two
    /// serves answer equal content.
    #[test]
    fn every_serve_answers_the_resident_module() {
        let resident = resident().expect("the embedded artifact verifies");
        let first = serve().expect("the first serve clones the resident");
        let second = serve().expect("the second serve clones the resident");
        assert_eq!(first.tags, second.tags, "the tag rows answer equal");
        assert_eq!(
            first.functions.len(),
            second.functions.len(),
            "both serves install the same record count"
        );
        assert_eq!(
            first.functions.len(),
            resident.functions().len(),
            "each serve carries the resident module's whole record set"
        );
        for (served, resident_row) in first.functions.iter().zip(resident.functions()) {
            assert_eq!(served.name(), resident_row.name());
        }
    }
}
