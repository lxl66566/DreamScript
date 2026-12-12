//! The corpus seed generator's pin, nextest-runnable without libfuzzer:
//! the shared builder in `fuzz/dsmod_gen.rs` draws modules the
//! validating reader accepts and re-serializes canonically, and the
//! draw keeps reaching every variable section the corpus exists to
//! exercise. A format bump that breaks the generator fails here, at
//! test time, instead of at the next tool invocation.

#[path = "../../../fuzz/dsmod_gen.rs"]
mod dsmod_gen;

use ds_mod::{read, write};

#[test]
fn drawn_seeds_read_back_canonical() {
    for seed in 1..=dsmod_gen::SEED_COUNT {
        let bytes = dsmod_gen::drawn_bytes(seed);
        let module =
            read(&bytes).unwrap_or_else(|err| panic!("seed {seed}: the reader refused it: {err}"));
        assert_eq!(write(&module), bytes, "seed {seed}: canonical bytes");
    }
}

/// A draw that collapsed onto the required sections only would still
/// read back and starve the campaign: the committed seed set must keep
/// exercising dependencies, tag rows, templates, span tables, and
/// multi-function modules, and all three target classes.
#[test]
fn drawn_corpus_covers_the_format() {
    let mut with_functions = 0u64;
    let mut multi_function = 0u64;
    let mut with_deps = 0u64;
    let mut with_tags = 0u64;
    let mut with_templates = 0u64;
    let mut with_spans = 0u64;
    let mut targets = [0u64; 3];
    for seed in 1..=dsmod_gen::SEED_COUNT {
        let module = dsmod_gen::drawn_module(&mut dsmod_gen::seed_rng(seed));
        let functions = module.functions().len();
        if functions > 0 {
            with_functions += 1;
        }
        if functions > 1 {
            multi_function += 1;
        }
        if !module.deps().is_empty() {
            with_deps += 1;
        }
        if !module.tags().is_empty() {
            with_tags += 1;
        }
        if !module.templates().is_empty() {
            with_templates += 1;
        }
        if module.pc_spans().is_some() {
            with_spans += 1;
        }
        targets[match module.target() {
            ds_mod::TargetClass::Bytecode => 0,
            ds_mod::TargetClass::Wasm => 1,
            ds_mod::TargetClass::Triple(_) => 2,
        }] += 1;
    }
    assert!(with_functions > 0, "the draw must carry functions");
    assert!(multi_function > 0, "the draw must carry several functions");
    assert!(with_deps > 0, "the draw must carry dependencies");
    assert!(with_tags > 0, "the draw must carry tag rows");
    assert!(with_templates > 0, "the draw must carry templates");
    assert!(with_spans > 0, "the draw must carry span tables");
    assert!(
        targets.iter().all(|&count| count > 0),
        "the draw must carry every target class: {targets:?}"
    );
}
