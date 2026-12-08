//! Randomized frame-guard property, the nextest-runnable stand-in for the
//! cargo-fuzz target `fuzz_lsp_frame` (the shared leg in `fuzz/lsp_leg.rs`,
//! included by path so target and mirror cannot drift): the LSP server reads
//! a JSON-RPC frame stream from an outside process, so arbitrary client
//! bytes never panic, every session folds at its input's EOF, and every frame
//! it wrote back keeps the `Content-Length` framing and a JSON body.
//!
//! The fixed contracts ride the same seam: a `Content-Length` past the
//! frame's extent refuses with the `-32700` class, a well-framed request
//! round-trips its `id`, and a resync after a malformed frame answers the
//! next good frame. The committed seed corpus keeps the fuzz target's starting
//! inputs on those shapes.

#[path = "../../../fuzz/lsp_leg.rs"]
mod lsp_leg;

use lsp_leg::{exercise, frame, frames, session};
use serde_json::{Value, json};

/// xorshift64* PRNG: deterministic, no dependency, good enough for byte noise.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn byte(&mut self) -> u8 {
        u8::try_from(self.next_u64() >> 56).expect("top 8 bits fit u8")
    }
}

/// The shutdown request's frame for `id`, the shape a client sends.
fn request(id: u64) -> Vec<u8> {
    frame(
        json!({"jsonrpc": "2.0", "id": id, "method": "shutdown"})
            .to_string()
            .as_bytes(),
    )
}

/// The replies one input's session wrote back, its framing already checked.
fn replies(input: &[u8]) -> Vec<Value> {
    let out = session(input).expect("the session folds at its input's EOF");
    frames(&out).expect("every frame the session writes keeps its framing")
}

/// Whether a reply is the guard's own parse error.
fn is_parse_error(reply: &Value) -> bool {
    reply["error"]["code"] == -32700 && reply["id"] == Value::Null
}

/// Case count for the noise sweep; a CI fuzz job can crank it with
/// `FUZZ_RUNS=<n> cargo nextest run`. Invalid or unset values keep the
/// default. One case is one short session, so the default stays cheap.
fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(96)
        .min(20_000)
}

/// The never-panic half over arbitrary bytes: pure noise reaches the header
/// parser, the body decoder, and the resync scanner, and every session still
/// folds at its input's EOF with a well-framed output.
#[test]
fn arbitrary_bytes_never_panic() {
    for seed in 0..fuzz_runs() {
        let len = usize::try_from(seed % 16).expect("fits") * 71;
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let bytes: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        std::hint::black_box(exercise(&bytes));
    }
}

/// A `Content-Length` the header block's extent cannot be added to names no
/// frame any client could hold, so the guard refuses it with the `-32700`
/// class instead of overflowing the frame's extent.
#[test]
fn a_content_length_past_the_extent_refuses() {
    let input = format!("Content-Length: {}\r\n\r\n", usize::MAX).into_bytes();
    let replies = replies(&input);
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert!(is_parse_error(&replies[0]), "{replies:?}");
}

/// A flood of header blocks that complete but name no `Content-Length`
/// ends by policy at the guard's cap: the same `-32700` refusal the
/// boundary-less stretch answers — one per cap-width stretch and one
/// per breach, never per burst — and the next real frame still resyncs
/// to its answer.
#[test]
fn a_header_flood_without_a_length_ends_at_the_cap_and_the_next_frame_answers() {
    // The guard's cap spelled here: one cap-width of blocks plus
    // slack, so a breach must fire while a tail of blocks stays
    // buffered behind it for the next stretch.
    const CAP: usize = 4 << 20;
    const SLACK: usize = 64 << 10;
    let block = b"X: y\r\n\r\n";
    let mut input = block.repeat((CAP + SLACK) / block.len());
    input.extend(request(7));
    let replies = replies(&input);
    let parse_errors = replies.iter().filter(|reply| is_parse_error(reply)).count();
    assert!(
        (2..32).contains(&parse_errors),
        "one refusal per stretch and per breach, never per burst: {parse_errors} of {replies:?}"
    );
    let answer = replies
        .iter()
        .find(|reply| reply["id"] == 7)
        .expect("the session survives the flood and resyncs");
    assert_eq!(answer["error"]["code"], -32002, "{answer}");
}

/// A well-framed body decodes to a request, reaches the server, and its `id`
/// rides the answer back: the reply is the un-initialized session's own
/// refusal, never the guard's `-32700`.
#[test]
fn a_well_framed_request_round_trips_its_id() {
    let replies = replies(&request(41));
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(replies[0]["id"], 41, "{replies:?}");
    assert_eq!(replies[0]["error"]["code"], -32002, "{replies:?}");
}

/// A malformed body is swallowed behind one `-32700` reply, and the resync
/// lands on the next frame's `Content-Length`: the request behind it still
/// answers. The two replies interleave, so the order is not fixed.
#[test]
fn a_resync_after_a_malformed_frame_answers_the_next() {
    let mut input = frame(b"{not json");
    input.extend(request(42));
    let replies = replies(&input);
    assert_eq!(replies.len(), 2, "{replies:?}");
    assert_eq!(
        replies.iter().filter(|reply| is_parse_error(reply)).count(),
        1,
        "{replies:?}"
    );
    assert_eq!(
        replies.iter().filter(|reply| reply["id"] == 42).count(),
        1,
        "{replies:?}"
    );
}

/// Every committed seed holds the property, and the corpus reaches both the
/// answer and the refusal sides: a sweep that answered nothing would pass the
/// never-panic half alone.
#[test]
fn corpus_seeds_hold_the_property() {
    const DIR: &str = "../../fuzz/corpus/fuzz_lsp_frame";
    let mut seeds: Vec<_> = std::fs::read_dir(DIR)
        .unwrap_or_else(|err| panic!("{DIR}: {err}"))
        .map(|entry| entry.expect("readable dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "frame"))
        .collect();
    seeds.sort();
    assert!(
        seeds.len() >= 3,
        "the committed seed corpus must be present (found {})",
        seeds.len()
    );
    let mut answered = 0;
    let mut refused = 0;
    for path in seeds {
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        for reply in exercise(&bytes) {
            answered += u64::from(reply["id"] != Value::Null);
            refused += u64::from(is_parse_error(&reply));
        }
    }
    assert!(answered > 0, "the seed corpus must reach the answer path");
    assert!(refused > 0, "the seed corpus must reach a refusal");
}
