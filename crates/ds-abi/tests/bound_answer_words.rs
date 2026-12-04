//! The bound return widths: the overlay words every bound call site sizes
//! its caller's area to. The accessor's match is exhaustive, so a new kind
//! is a compile error at the one authority that decides its width; this
//! table pins what each existing kind answers.

use ds_abi::BoundRet;

/// Every kind beside the overlay words its answer spans: the absent word a
/// unit return rides, one word per scalar or boxed pair, the wide
/// envelope's two field words.
const WIDTHS: [(BoundRet, u8); 7] = [
    (BoundRet::Unit, 1),
    (BoundRet::Int, 1),
    (BoundRet::Bool, 1),
    (BoundRet::Float, 1),
    (BoundRet::Str, 1),
    (BoundRet::Bytes, 1),
    (BoundRet::Wide, 2),
];

#[test]
fn every_bound_return_kind_answers_its_overlay_words() {
    for (ret, words) in WIDTHS {
        assert_eq!(ret.answer_words(), words, "the overlay words of {ret:?}");
    }
}
