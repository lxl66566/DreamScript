// Writes valid .dsmod seeds into fuzz/corpus/fuzz_read_dsmod so the
// fuzz_read_dsmod campaign can reach past the header checks into the
// accepted-module path (the write(read(x)) == x assert). The drawing
// lives in the shared fuzz/dsmod_gen.rs, which the nextest pin in
// crates/ds-mod/tests/dsmod_gen.rs sweeps too, so a format bump that
// breaks the generator fails there instead of at this tool. The
// section-row-swap corpus reproducer is derived from the first seed
// here too. Usage: cargo run --manifest-path fuzz/Cargo.toml --bin
// gen_dsmod_seeds (the output path resolves from the manifest
// directory, so the working directory does not matter).

#[path = "../dsmod_gen.rs"]
mod dsmod_gen;

fn main() {
    let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join("fuzz_read_dsmod");
    std::fs::create_dir_all(&out_dir).expect("create corpus dir");
    let mut first = None;
    for seed in 1..=dsmod_gen::SEED_COUNT {
        let bytes = dsmod_gen::drawn_bytes(seed);
        if seed == 1 {
            first = Some(bytes.clone());
        }
        let path = out_dir.join(format!("seed-{seed:02}.dsmod"));
        std::fs::write(&path, bytes).expect("write seed");
        println!("wrote {}", path.display());
    }
    write_row_swap_reproducer(&out_dir, &first.expect("the loop writes seed 1"));
}

/// The campaign-found reproducer, derived from the first seed: the
/// type-metadata and effect-rows directory rows' kind bytes transposed
/// over their identical payloads, the body digest restamped over the
/// swapped bytes — a validly digested artifact whose directory is not
/// the writer's, which the reader must refuse as a non-canonical order,
/// never accept and re-serialize differently.
fn write_row_swap_reproducer(out_dir: &std::path::Path, seed_one: &[u8]) {
    let mut bytes = seed_one.to_vec();
    let dir = directory_at(&bytes);
    // the generated first seed carries exactly the four required rows,
    // every offset and length under 128, so each row is three bytes
    assert_eq!(bytes[dir], ds_mod::SectionKind::Blocks.tag());
    assert_eq!(bytes[dir + 3], ds_mod::SectionKind::TypeMetadata.tag());
    assert_eq!(bytes[dir + 6], ds_mod::SectionKind::EffectRows.tag());
    assert_eq!(bytes[dir + 9], ds_mod::SectionKind::Templates.tag());
    let (head, tail) = bytes.split_at_mut(dir + 6);
    std::mem::swap(&mut head[dir + 3], &mut tail[0]);
    restamp_digest(&mut bytes);
    let path = out_dir.join("section-row-swap.dsmod");
    std::fs::write(&path, &bytes).expect("write reproducer");
    println!("wrote {}", path.display());
}

/// The first directory row's offset: the fixed header prefix, then the
/// variable header fields walked by their own lengths (the target's
/// triple when the target names one, the module name, dependency
/// entries, the source hash, the row count). Every walked length is a
/// single-byte uleb: the generator's strings stay far below 128.
fn directory_at(bytes: &[u8]) -> usize {
    let mut at = ds_mod::BODY_AT;
    if bytes[5] == ds_mod::TargetClass::Triple(String::new()).tag() {
        at += 1 + usize::from(bytes[at]);
    }
    at += 1 + usize::from(bytes[at]);
    let dep_count = usize::from(bytes[at]);
    at += 1;
    for _ in 0..dep_count {
        at += 1 + usize::from(bytes[at]) + 16;
    }
    at + 16 + 1
}

/// Stamps the body digest over the bytes behind its slot.
fn restamp_digest(bytes: &mut [u8]) {
    let digest = ds_mod::Hash128::compute(&bytes[ds_mod::BODY_AT..]);
    let at = ds_mod::BODY_AT - ds_mod::BODY_DIGEST_LEN;
    bytes[at..ds_mod::BODY_AT].copy_from_slice(digest.as_bytes());
}
