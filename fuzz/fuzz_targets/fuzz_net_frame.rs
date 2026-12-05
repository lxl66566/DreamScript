#![no_main]

// Property: the response framing machine never panics over arbitrary
// bytes — the chunked decode and the response parse answer every input
// with a body or a refusal, and a body the chunked decode accepts never
// passes the decoded-bytes cap. The seam is cfg(fuzzing)-only: the
// re-export lives behind the same cfg in ds-vm, the release surface
// carrying no bridge, so no nextest mirror rides this target — the
// framing's refusal shapes stay pinned by the decoder's own unit tests.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(body) = ds_vm::decode_chunked(data) {
        assert!(body.len() <= ds_vm::NET_CAP);
    }
    if let Ok(response) = ds_vm::parse_response(data) {
        std::hint::black_box(response);
    }
});
