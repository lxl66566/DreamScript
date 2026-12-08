#![no_main]

// Property: the dsi artifact decode and its serve half never panic over
// arbitrary bytes — the raw bytes meet the header gates and the digest,
// and the same bytes stamped with a matching source hash and payload
// digest reach the version gate, the postcard payload decode, and the
// table conversions behind a well-framed artifact (the namespace and
// declaration tables' conversion, then the serve over the payload's own
// file ids), so a corrupt payload answers a refusal or a bounded serve,
// never a panic. The payload-shape pin
// (crates/ds-dsi/tests/payload_shape.rs) stays the format's drift gate;
// this target is the input robustness gate.
use ds_diag::FileId;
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
        // the decoded tables as the serve's input: the payload's own
        // file ids answer the serve's foreign-registration gate, so the
        // conversion and the serve half answer the tables themselves —
        // a refusal (an unknown discriminant, a misordered table, a row
        // keyed past the artifact's own id spaces) or a served prefix,
        // never a panic
        let ids: Vec<FileId> = prefix.package.files.iter().map(|file| file.id).collect();
        if let Ok(served) = ds_dsi::serve_prefix(&prefix, &ids) {
            std::hint::black_box(served);
        }
    }
});
