---
id: str-grapheme-index
description: "String positions are unicode scalars, so clusters span several and the width-bounded members miscount east-asian text: decide a cluster or cell-width tier"
status: done
priority: 2
type: decision
tags: [correctness, stdlib, language-surface]
created_at: 2026-12-04T11:13:53.203035039Z
updated_at: 2026-12-04T18:00:51.844206146Z
done_at: 2026-12-04T18:00:51.844206146Z
---
The 2026-12-04 string-semantics audit (lane straudit) checked every checked member and landed the pins; the index vocabulary is one: a unicode scalar (code point) index, never a byte offset and never a grapheme cluster. `substring`/`char_at`/`index_of`/`s.view` all speak it (`s.len()` is the scalar count), so the answers compose, and multi-byte text never cuts a code point. Probed through the body-level pins (`the_char_reads_stay_unicode_scalars`, `the_search_family_counts_scalars_never_bytes`): `"e\u{301}".char_at(0)` is `'e'` and `char_at(1)` is the combining mark; `"👨‍👩‍👧".len()` is 5 (three emoji + two joiners). Two consequences need an author ruling.

(a) Grapheme clusters are outside the vocabulary, so a user-perceived character is several positions and any width-bounded operation can split it: `s.substring(0, 1)` over `"e\u{301}"` answers a bare `e` (the accent re-renders on whatever follows), and `s.pad_left(width, pad)`/`pad_right` measure scalars, so a CJK scalar or an emoji family occupies one counted position but two or more terminal cells — column alignment of the format family is wrong for every east-asian width and for every emoji. Options: keep scalars as the one index and add an explicit segmenter only where measured (a `units`-style @std member over the scalar walk with the combining/ZWJ tables, large); add a display-width member (`s.cells()`); or admit graphemes as the index vocabulary for the width-bounded members alone, which forks the vocabulary the current design keeps whole. Recommendation: keep scalars, and answer the alignment pain with an explicit `s.pad_*_cells(width)`-style member rather than a second index space.

(b) The `str_hash`/`char_hash` pair and `str_compare`/`char_compare` agree (a char hashes and orders like its one-scalar string), so a scalar-keyed and a text-keyed map row can never collide by content. Any grapheme tier must extend that agreement or the two faces fork.

No code change is queued on this card: it holds the ruling request alone.

Ruled (2026-12-05, the author in person): the user coordinate stays the unicode scalar — the string face is the text face. `len`/`substring`/`char_at`/`index_of`/`view` keep their scalar positions (never cutting a code point by construction); `for c in s` lands as the blessed walk (a new for-arm, the checker's "a string walks its char_at positions" hint retiring, positional `char_at` demoting to the explicit O(n) access); the additive members are `starts_with`/`ends_with`, `s.byte_len()` (the O(1) byte fact), and `c.utf8_len()`; grapheme segmentation and display width are @std library territory (width-aware padding variants included), the core never gaining a second index vocabulary. The byte-offset proposal is rejected: a checked `substring` answering none on CJK text (five bytes mid-character) optimizes the rare scanner at the cost of the common text case, and the `bytes` type already owns the byte tier. Zero re-key — the landing (card string-face-additive) is purely additive.
