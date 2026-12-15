// Writes dsi prefix seeds into fuzz/corpus/fuzz_dsi_prefix so the
// fuzz_dsi_prefix campaign starts from a valid artifact: a valid payload
// is hash-gated, version-gated, and postcard-typed — unguessable by
// mutation like a dsmod — and only valid-payload bytes reach the table
// conversions and the serve half the target's stamped path fronts. The
// artifacts mint under the fuzz target's own source hash, so the raw
// path decodes them directly and the bare body drops into the stamped
// framing the target itself builds; a foreign-version body and a
// truncated header ride beside them as the refusal carriers. Usage:
// cargo run --manifest-path fuzz/Cargo.toml --bin gen_dsi_seeds (the
// output path resolves from the manifest directory).

use ds_diag::FileId;
use ds_dsi::{
    AtomRef, DeclsData, FileRecord, PackageData, PrefixDsi, UniverseLog, artifact_bytes,
    decode_prefix, serve_prefix,
};
use ds_mod::Hash128;

/// The fuzz target's own source-hash constant: the minted raw artifact
/// decodes under it, and the stamped path the target builds over the
/// bare body reuses it too.
fn target_hash() -> Hash128 {
    Hash128::compute(b"fuzz dsi prefix")
}

/// The minimal serveable artifact, the shape the ds-dsi decode tests pin:
/// one interned name, one file record, one interned set over that name.
fn artifact() -> PrefixDsi {
    PrefixDsi {
        names: vec!["probe".to_owned()],
        package: PackageData {
            files: vec![FileRecord {
                id: FileId::new(0),
                name: "probe.ds".to_owned(),
            }],
            defs: Vec::new(),
            type_names: Vec::new(),
            value_names: Vec::new(),
            case_names: Vec::new(),
            methods: Vec::new(),
            method_index: Vec::new(),
        },
        docs: Vec::new(),
        uses: vec![Vec::new()],
        universe: UniverseLog {
            atoms: Vec::new(),
            traits: Vec::new(),
            memberships: Vec::new(),
            mints: Vec::new(),
            sets: vec![vec![AtomRef { name: 0, id: 0 }]],
            impl_args: Vec::new(),
            inherent_bounds: Vec::new(),
            var_counter: 0,
        },
        decls: DeclsData {
            atoms: Vec::new(),
            defs_of_atoms: Vec::new(),
            structs: Vec::new(),
            enums: Vec::new(),
            cases: Vec::new(),
            fns: Vec::new(),
            members: Vec::new(),
            inherent: Vec::new(),
            trait_members: Vec::new(),
            trait_member_defaults: Vec::new(),
            trait_generics: Vec::new(),
            instance_impls: Vec::new(),
            inherent_impls: Vec::new(),
        },
        instances: Vec::new(),
        effects: Vec::new(),
        method_rows: Vec::new(),
        lines: Vec::new(),
    }
}

fn main() {
    let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join("fuzz_dsi_prefix");
    std::fs::create_dir_all(&out_dir).expect("create corpus dir");
    let hash = target_hash();
    let bytes = artifact_bytes(hash, &artifact());

    // the raw path: the artifact decodes past the header gates, the
    // digest, the version gate, and the postcard payload, and the
    // decoded tables serve
    let prefix = decode_prefix(&bytes, hash).expect("the minted artifact decodes");
    let ids: Vec<FileId> = prefix.package.files.iter().map(|file| file.id).collect();
    serve_prefix(&prefix, &ids).expect("the minted artifact serves");
    let path = out_dir.join("valid-prefix.dsi");
    std::fs::write(&path, &bytes).expect("write seed");
    println!("wrote {}", path.display());

    // the stamped path: the bare body (version byte plus postcard
    // payload) inside the framing the fuzz target mints around
    // arbitrary bytes — decode and serve answer the same
    let body = &bytes[32..];
    let mut stamped = Vec::with_capacity(32 + body.len());
    stamped.extend_from_slice(hash.as_bytes());
    stamped.extend_from_slice(Hash128::compute(body).as_bytes());
    stamped.extend_from_slice(body);
    let prefix = decode_prefix(&stamped, hash).expect("the stamped body decodes");
    let ids: Vec<FileId> = prefix.package.files.iter().map(|file| file.id).collect();
    serve_prefix(&prefix, &ids).expect("the stamped body serves");
    let path = out_dir.join("valid-body.dsi");
    std::fs::write(&path, body).expect("write seed");
    println!("wrote {}", path.display());

    // the loud refusal: the payload's version byte carried forward one
    // step, digest restamped — the version gate refuses by name
    let mut foreign_body = vec![bytes[32].wrapping_add(1)];
    foreign_body.extend_from_slice(&bytes[33..]);
    let mut foreign = hash.as_bytes().to_vec();
    foreign.extend(Hash128::compute(&foreign_body).as_bytes());
    foreign.extend(&foreign_body);
    assert!(
        decode_prefix(&foreign, hash).is_err(),
        "a foreign payload version refuses"
    );
    let path = out_dir.join("foreign-version.dsi");
    std::fs::write(&path, &foreign).expect("write seed");
    println!("wrote {}", path.display());

    // the gate refusal: a header cut mid-hash never reaches the digest
    assert!(
        decode_prefix(&bytes[..8], hash).is_err(),
        "a truncated header refuses"
    );
    let path = out_dir.join("truncated-header.dsi");
    std::fs::write(&path, &bytes[..8]).expect("write seed");
    println!("wrote {}", path.display());
}
