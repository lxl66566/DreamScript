#![no_main]

// Property: the dsi artifact decode never panics over arbitrary bytes —
// the raw bytes meet the header gates and the digest, and the same bytes
// stamped with a matching source hash and payload digest reach the
// version gate and the postcard payload decode, so the table
// conversions behind a well-framed artifact answer arbitrary payloads
// too. The payload-shape pin (crates/ds-dsi/tests/payload_shape.rs)
// stays the format's drift gate; this target is the input robustness
// gate.
use ds_mod::Hash128;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let source_hash = Hash128::compute(b"fuzz dsi prefix");
    // the raw bytes as the artifact: the header gates and the digest
    // refuse or decode, never panic
    let _ = ds_dsi::decode_prefix(data, source_hash);
    // the bytes as a stamped payload: the target mints the header, so
    // the version gate and the payload decode answer the arbitrary tail
    let mut stamped = Vec::with_capacity(32 + data.len());
    stamped.extend_from_slice(source_hash.as_bytes());
    stamped.extend_from_slice(Hash128::compute(data).as_bytes());
    stamped.extend_from_slice(data);
    if let Ok(prefix) = ds_dsi::decode_prefix(&stamped, source_hash) {
        std::hint::black_box(prefix);
    }
});
