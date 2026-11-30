#![no_main]

// Property: the ds.pkg line-file parsers are panic-clean and refuse the
// known drift classes instead of accepting them. Fuzz bytes parse as a
// manifest (an accepted manifest is the fixed point of its own canonical
// serialization — the lock's bytes are a pure function of the model) and
// land as a registry row file (the fetch answers the structured
// taxonomy, never a found bundle for a malformed listing, and every
// mutation class the manifest and row grammars' tests pin refuses with
// its diagnostic). The shared leg lives in `pkg_leg.rs`; the
// nextest-runnable mirror is crates/ds-pkg/tests/fuzz_pkg.rs.
#[path = "../pkg_leg.rs"]
mod pkg_leg;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let drawn = pkg_leg::exercise(data);
    std::hint::black_box((
        drawn.manifest_accepted,
        drawn.manifest_identities,
        drawn.rows_refused,
        drawn.rows_structured,
    ));
});
