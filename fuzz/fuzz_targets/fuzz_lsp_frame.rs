#![no_main]

// Property: the LSP frame guard and the pinned transport it fronts are total
// over arbitrary client bytes — no input answers a panic, every session folds
// at its input's EOF, and every frame the session wrote back keeps the
// `Content-Length` framing and a JSON body, so a synthesized `-32700` reply
// never splices into a server frame. The shared leg (`lsp_leg.rs`) carries
// the seam; the nextest-runnable mirror is
// crates/ds-lsp/tests/fuzz_lsp_frame.rs, which pins the fixed inputs too (a
// `Content-Length` past the frame's extent refusing with `-32700`, a
// well-framed request round-tripping its `id`, and a resync after a malformed
// frame answering the next good frame).
#[path = "../lsp_leg.rs"]
mod lsp_leg;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let replies = lsp_leg::exercise(data);
    std::hint::black_box(replies.len());
});
