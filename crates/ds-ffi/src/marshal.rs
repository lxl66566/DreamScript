//! The widened C-ABI encoding: the signature
//! vocabulary — the scalar words, a `string` or `bytes` parameter
//! riding a call-scoped (pointer, length) pair of
//! GP words, the borrow valid for the call's duration alone (the type
//! layer forbids the pointer from escaping), a unit return riding
//! the absent word, and a `string`/`bytes` return as the same pair the
//! callee answers. The word boundary counts C words, not parameters: a
//! pair parameter occupies two, so two pair parameters fill the
//! enumerated transmute's envelope exactly.
//!
//! A returned pair is a call-scoped borrow too: the callee owns the
//! buffer it answers and frees or reuses it, the interpreter copies the
//! bytes out at the copy-out, which runs after the callee returned, so the
//! buffer must stay live that long, and no allocator crosses the boundary
//! in either direction. A callee may therefore answer the same buffer on
//! every call as long as it does not free it before the copy-out — each
//! answer's copy is independent of the next.
//!
//! Dispatch is two-tier: a signature within [`MAX_PARAMS`] C words
//! rides the enumerated transmute (the hand-rolled hot path), and a
//! wider one stages the same word patterns through a libffi CIF — the
//! arity the vocabulary admits has no cap.
//!
//! An opaque linear handle rides one GP word, the encoding [`Param::Int`]
//! and [`Ret::Int`] already spell: the foreign side reads the DS value's
//! one `int` key and the wire shape carries no handle-ness. A nominal
//! struct whose only field is such a handle spans that same key word, so
//! it crosses under the identical encoding and the field's claim is the
//! value's; a struct whose fields are all GP words within the
//! two-eightbyte envelope stages them positionally under the same
//! per-word encodings, its wide return reading the envelope's register
//! pair ([`Ret::Wide`]) — on the x86_64 Windows ABI that envelope passes
//! by reference, so the caller hands this face its copy's pointer as the
//! plain integer word, the by-reference spelling the register rules need
//! no struct description for. The owning side is the declaration's contract —
//! the interpreter binding that returns or borrows the value closes the
//! resource through the value's `deinit`, once.
//!
//! The language-side consumption runs over this face: the lowering
//! seam admits the pair encodings, the unit return and the opaque handle
//! at the bound-extern declaration (the pool constant carrying the
//! return's marshaling word), and the VM stage marshals each staged word
//! per its own kind onto the signature below, copying a pair answer into
//! the interpreter's heap at the copy-out, after the foreign frame
//! returned.

use crate::{
    Symbol,
    word::{ArgWord, dispatch},
};

/// The marshaling face's fast-path word boundary: a signature within
/// this many C words dispatches over the enumerated transmute (a
/// string/bytes pair parameter occupying two), a wider one through the
/// libffi CIF path.
pub const MAX_PARAMS: usize = 4;

/// The most bytes one pair answer copies out: the same 1 MiB per-call
/// cap the world natives' bounded reads take. A longer answer is a
/// callee's length bug, refused loudly rather than read past its buffer.
pub const MAX_ANSWER_BYTES: usize = 1024 * 1024;

/// One extern parameter's marshaling encoding: the scalar words, the
/// borrowed string/bytes pair, and the opaque handle's key word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    /// The i64 GP word, an opaque handle's key included.
    Int,
    /// The u8 GP word.
    Bool,
    /// The f64 FP word.
    Float,
    /// The call-scoped (pointer, length) GP pair over a `string`'s
    /// UTF-8 bytes.
    Str,
    /// The call-scoped (pointer, length) GP pair over a `bytes`
    /// buffer.
    Bytes,
}

impl Param {
    /// The C words the encoding stages.
    #[must_use]
    pub fn words(self) -> usize {
        match self {
            Self::Int | Self::Bool | Self::Float => 1,
            Self::Str | Self::Bytes => 2,
        }
    }
}

/// One extern return's marshaling encoding: a scalar word, the
/// callee's (pointer, length) pair, or the absent word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ret {
    /// No return word — the C void.
    Unit,
    /// The i64 GP word, an opaque handle's handed-over key included.
    Int,
    /// The u8 GP word.
    Bool,
    /// The f64 FP word.
    Float,
    /// The callee's (pointer, length) GP pair over UTF-8 bytes.
    Str,
    /// The callee's (pointer, length) GP pair over a byte buffer.
    Bytes,
    /// The two GP words a C struct of two INTEGER eightbytes answers in,
    /// the envelope's register pair: a nominal aggregate's field words,
    /// in declaration order.
    Wide,
}

/// One marshaled extern signature: the parameter encodings in call
/// order and the return encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sig {
    /// The parameter encodings, in call order.
    pub params: Vec<Param>,
    /// The return encoding.
    pub ret: Ret,
}

/// One argument in flight: the marshaled word, or the borrow a pair
/// encoding stages its pointer over — call-scoped, valid for the
/// call's duration alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arg<'a> {
    /// The i64 word.
    Int(i64),
    /// The u8 word.
    Bool(bool),
    /// The f64 word.
    Float(f64),
    /// The borrowed UTF-8 bytes.
    Str(&'a str),
    /// The borrowed buffer.
    Bytes(&'a [u8]),
}

/// One call's answer: a scalar word, the callee's pair copied out as
/// owned bytes, or the absent word.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// No return word.
    Unit,
    /// The i64 word.
    Int(i64),
    /// The u8 word.
    Bool(bool),
    /// The f64 word.
    Float(f64),
    /// The callee's UTF-8 answer, copied out of its buffer.
    Str(String),
    /// The callee's byte answer, copied out of its buffer.
    Bytes(Vec<u8>),
    /// The callee's two GP field words, in register order.
    Wide([i64; 2]),
}

/// Why a marshaled call refused: the libffi interface refused to
/// prepare the call, an argument disagrees with its parameter's
/// encoding, the argument count disagrees with the signature, or the
/// answer's pair does not describe a readable buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MarshalError {
    /// The libffi call interface refused to prepare the signature.
    #[error("the libffi call interface refused to prepare the marshaled signature")]
    Prep,
    /// The argument at `index` disagrees with its parameter's encoding.
    #[error("the argument at {index} disagrees with its parameter's marshaling")]
    Kind {
        /// The first disagreeing argument's index.
        index: usize,
    },
    /// The argument count disagrees with the signature: `index` is the
    /// first position past the shorter side, where no argument lives.
    #[error("the argument count disagrees with the signature at {index}")]
    Count {
        /// The first position past the shorter side.
        index: usize,
    },
    /// The answer's pair does not describe a readable buffer: a null
    /// pointer with a non-zero length, or a length past
    /// [`MAX_ANSWER_BYTES`].
    #[error("the answer's (pointer, length) pair names {len} unreadable bytes")]
    Pair {
        /// The length the callee answered.
        len: usize,
    },
    /// A `string` answer's bytes are not UTF-8.
    #[error("the string answer's bytes are not UTF-8")]
    Text,
}

/// One borrowed buffer's (pointer, length) words as the raw GP
/// patterns both dispatch tiers stage: the pointer bit-cast into the
/// register's pattern, the length riding the word beside it. The
/// enumerated targets rule pointers and buffer lengths the same
/// INTEGER class at the same width, so the bit-cast is exact.
#[allow(clippy::cast_possible_wrap)]
fn pair_gp(bytes: &[u8]) -> [i64; 2] {
    [bytes.as_ptr() as usize as i64, bytes.len() as i64]
}

/// The pair words the enumerated transmute stages: the raw patterns
/// wrapped in their register class.
fn pair_words(bytes: &[u8]) -> [ArgWord; 2] {
    pair_gp(bytes).map(ArgWord::Gp)
}

/// One answered (pointer, length) pair as the C ABI spells it: the two
/// GP words a two-field struct return rides. The callee owns the buffer
/// the pair names and frees or reuses it, and the interpreter copies the
/// bytes out of it at the copy-out, which runs after the callee returned,
/// so the buffer must stay live that long and no allocator crosses the
/// boundary in either direction.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pair {
    /// The buffer's address, bit-cast into its GP word.
    ptr: usize,
    /// The buffer's length in bytes.
    len: usize,
}

impl Pair {
    /// The callee's buffer copied out: an empty pair (a null pointer or a
    /// zero length) answers no bytes, a null pointer with a length or a
    /// length past [`MAX_ANSWER_BYTES`] refuses.
    fn copy_out(self) -> Result<Vec<u8>, MarshalError> {
        if self.len == 0 {
            return Ok(Vec::new());
        }
        if self.ptr == 0 || self.len > MAX_ANSWER_BYTES {
            return Err(MarshalError::Pair { len: self.len });
        }
        // A pair whose range wraps the address space cannot describe a
        // readable buffer; refusing keeps the slice's own contract
        // (the range must not wrap) ahead of the unsafe construction.
        if self.ptr.checked_add(self.len).is_none() {
            return Err(MarshalError::Pair { len: self.len });
        }
        // SAFETY: the callee's contract answers a pair describing `len`
        // bytes of buffer that stays live at this copy-out, which runs
        // after the callee returned; a callee that answers dead storage
        // (its own stack frame) reads garbage here and no check can
        // detect it.
        let bytes = unsafe { core::slice::from_raw_parts(self.ptr as *const u8, self.len) };
        Ok(bytes.to_vec())
    }

    /// The pair as a `string` answer: the bytes must be UTF-8.
    fn text(self) -> Result<Answer, MarshalError> {
        let bytes = self.copy_out()?;
        let text = String::from_utf8(bytes).map_err(|_| MarshalError::Text)?;
        Ok(Answer::Str(text))
    }

    /// The pair as the wide return's two raw GP words, in register
    /// order: the same struct return the pair encodings read, its fields
    /// bit-cast back to the signed words the aggregate's fields stage
    /// as. No pointer or length contract applies — the words are the
    /// answer's own field values.
    #[allow(clippy::cast_possible_wrap)]
    fn words(self) -> Answer {
        Answer::Wide([self.ptr as i64, self.len as i64])
    }
}

/// One CIF argument's storage cell: the value the call's `Arg`
/// references point into, alive through the call.
enum Cell {
    /// The GP word's i64 storage.
    Gp(i64),
    /// The bool word's byte storage (the low byte is the contract).
    Byte(u8),
    /// The FP word's f64 storage.
    Fp(f64),
}

impl Symbol {
    /// Calls the bound symbol over one marshaled signature: the
    /// arguments stage per their encodings — scalar words singly, a
    /// `string`/`bytes` borrow as its call-scoped (pointer, length)
    /// pair — and the answer marshals back, the unit return answering
    /// [`Answer::Unit`] and a `string`/`bytes` return its pair's bytes
    /// copied out of the callee's buffer. Within [`MAX_PARAMS`] C words
    /// the call runs over the enumerated transmute; a wider signature
    /// stages the same words through a libffi CIF. The call is blocking
    /// and synchronous: it pins the calling fiber for its whole
    /// duration, and a foreign abort kills the process.
    ///
    /// # The ABI contract
    ///
    /// The signature must be the callee's true C prototype. Both dispatch
    /// tiers transmute the symbol's address into the function-pointer type
    /// the signature spells, so a parameter count or register class the
    /// callee does not take calls it through a mismatched type — undefined
    /// behavior no complete check can catch. The one callable/object fact
    /// an object format carries is ELF's symbol type, and the bound tier —
    /// the one holder that meets both the library's bytes and the live
    /// loader — records it per export and refuses a recorded data export
    /// (`STT_OBJECT`, `STT_TLS`) at its own call site; `STT_NOTYPE` (a
    /// linker alias, a hand-written assembly symbol) stays admitted, and
    /// the PE export directory and the Mach-O exports trie carry no kind
    /// at all, their blind spot documented rather than filtered. A bare
    /// [`Symbol`] keeps the declaration as its only claim: the OS loader
    /// (`dlsym`/`GetProcAddress`) answers addresses alone and carries no
    /// kind. The producer's `extern` declaration is the claim and its
    /// lowering checks the staged words against that declaration; a
    /// hand-built dsmod reaches this call with a signature of its own
    /// choosing.
    ///
    /// # Errors
    ///
    /// [`MarshalError::Kind`] when an argument's shape disagrees with
    /// its parameter's encoding, [`MarshalError::Count`] when the
    /// argument count disagrees with the signature,
    /// [`MarshalError::Pair`] or [`MarshalError::Text`] when a pair
    /// answer is unreadable or not UTF-8, and [`MarshalError::Prep`]
    /// when the libffi interface refuses to prepare the call.
    pub fn call(&self, sig: &Sig, args: &[Arg<'_>]) -> Result<Answer, MarshalError> {
        if args.len() != sig.params.len() {
            return Err(MarshalError::Count {
                index: args.len().min(sig.params.len()),
            });
        }
        let width: usize = sig.params.iter().map(|param| param.words()).sum();
        if width <= MAX_PARAMS {
            self.call_enumerated(sig, args, width)
        } else {
            self.call_wide(sig, args, width)
        }
    }

    /// The enumerated fast path: the staged words and the placement
    /// mask (bit i set when word i rides the FP register) select the
    /// monomorphized transmute arm. The width gate in [`Symbol::call`]
    /// bounds the staged count, so the mask's u8 shift never overflows
    /// and every arm here reads the words it staged.
    fn call_enumerated(
        self,
        sig: &Sig,
        args: &[Arg<'_>],
        width: usize,
    ) -> Result<Answer, MarshalError> {
        let mut words = Vec::with_capacity(width);
        let mut mask = 0u8;
        let mut staged = 0usize;
        for (index, (arg, param)) in args.iter().zip(&sig.params).enumerate() {
            match (arg, param) {
                (Arg::Int(value), Param::Int) => {
                    words.push(ArgWord::Gp(*value));
                    staged += 1;
                },
                (Arg::Bool(value), Param::Bool) => {
                    words.push(ArgWord::Gp(i64::from(*value)));
                    staged += 1;
                },
                (Arg::Float(value), Param::Float) => {
                    words.push(ArgWord::Fp(*value));
                    mask |= 1 << staged;
                    staged += 1;
                },
                (Arg::Str(text), Param::Str) => {
                    words.extend_from_slice(&pair_words(text.as_bytes()));
                    staged += 2;
                },
                (Arg::Bytes(buffer), Param::Bytes) => {
                    words.extend_from_slice(&pair_words(buffer));
                    staged += 2;
                },
                _ => return Err(MarshalError::Kind { index }),
            }
        }
        debug_assert_eq!(
            words.len(),
            width,
            "every encoding stages its own word count"
        );
        match sig.ret {
            Ret::Unit => {
                dispatch!(self, &words, mask, ());
                Ok(Answer::Unit)
            },
            Ret::Int => Ok(Answer::Int(dispatch!(self, &words, mask, i64))),
            Ret::Bool => Ok(Answer::Bool(dispatch!(self, &words, mask, u8) != 0)),
            Ret::Float => Ok(Answer::Float(dispatch!(self, &words, mask, f64))),
            Ret::Str => dispatch!(self, &words, mask, Pair).text(),
            Ret::Bytes => Ok(Answer::Bytes(
                dispatch!(self, &words, mask, Pair).copy_out()?,
            )),
            Ret::Wide => Ok(dispatch!(self, &words, mask, Pair).words()),
        }
    }

    /// The CIF path past the enumerated envelope: the same word
    /// patterns stage into typed storage cells, a libffi CIF over the
    /// matching C types preps, and the call runs through it — libffi
    /// owns the register placement the enumerated arms spell by hand.
    fn call_wide(self, sig: &Sig, args: &[Arg<'_>], width: usize) -> Result<Answer, MarshalError> {
        use libffi::middle::{Arg as CifArg, Cif, CodePtr, Type, ffi_abi_FFI_DEFAULT_ABI};

        let mut cells: Vec<Cell> = Vec::with_capacity(width);
        let mut types: Vec<Type> = Vec::with_capacity(width);
        for (index, (arg, param)) in args.iter().zip(&sig.params).enumerate() {
            match (arg, param) {
                (Arg::Int(value), Param::Int) => {
                    cells.push(Cell::Gp(*value));
                    types.push(Type::i64());
                },
                (Arg::Bool(value), Param::Bool) => {
                    cells.push(Cell::Byte(u8::from(*value)));
                    types.push(Type::u8());
                },
                (Arg::Float(value), Param::Float) => {
                    cells.push(Cell::Fp(*value));
                    types.push(Type::f64());
                },
                (Arg::Str(text), Param::Str) => {
                    let [pointer, length] = pair_gp(text.as_bytes());
                    cells.push(Cell::Gp(pointer));
                    cells.push(Cell::Gp(length));
                    types.push(Type::i64());
                    types.push(Type::i64());
                },
                (Arg::Bytes(buffer), Param::Bytes) => {
                    let [pointer, length] = pair_gp(buffer);
                    cells.push(Cell::Gp(pointer));
                    cells.push(Cell::Gp(length));
                    types.push(Type::i64());
                    types.push(Type::i64());
                },
                _ => return Err(MarshalError::Kind { index }),
            }
        }
        debug_assert_eq!(
            cells.len(),
            width,
            "every encoding stages its own word count"
        );
        // the references point into the cells, which hold through the
        // call below
        let cif_args: Vec<CifArg<'_>> = cells
            .iter()
            .map(|cell| match cell {
                Cell::Gp(value) => CifArg::new(value),
                Cell::Byte(value) => CifArg::new(value),
                Cell::Fp(value) => CifArg::new(value),
            })
            .collect();
        let cif = Cif::try_new(types, match sig.ret {
            Ret::Unit => Type::void(),
            Ret::Int => Type::i64(),
            Ret::Bool => Type::u8(),
            Ret::Float => Type::f64(),
            // the pair's struct lays its fields out first: libffi's CIF
            // prep reads the size and alignment `struct_offsets` computes;
            // the wide return reads the same two-GP-word struct
            Ret::Str | Ret::Bytes | Ret::Wide => {
                let mut pair = Type::structure([Type::i64(), Type::i64()]);
                pair.struct_offsets(ffi_abi_FFI_DEFAULT_ABI)
                    .map_err(|_| MarshalError::Prep)?;
                pair
            },
        })
        .map_err(|_| MarshalError::Prep)?;
        let code = CodePtr(self.address() as *mut core::ffi::c_void);
        // Safety: the CIF's declared types spell exactly the C-ABI
        // words the signature staged (the scalar words, a pair's
        // pointer and length, the return word or the returned pair), so
        // libffi's register placement matches a callee compiled against
        // the bound extern's written prototype — the same declaration
        // trust the enumerated arms assume. The cells live across the
        // call, and the symbol's address stays valid while its library
        // stays loaded (the bound module's own contract).
        match sig.ret {
            Ret::Unit => {
                unsafe { cif.call::<()>(code, &cif_args) };
                Ok(Answer::Unit)
            },
            Ret::Int => Ok(Answer::Int(unsafe { cif.call::<i64>(code, &cif_args) })),
            Ret::Bool => Ok(Answer::Bool(
                unsafe { cif.call::<u8>(code, &cif_args) } != 0,
            )),
            Ret::Float => Ok(Answer::Float(unsafe { cif.call::<f64>(code, &cif_args) })),
            Ret::Str => unsafe { cif.call::<Pair>(code, &cif_args) }.text(),
            Ret::Bytes => Ok(Answer::Bytes(
                unsafe { cif.call::<Pair>(code, &cif_args) }.copy_out()?,
            )),
            Ret::Wide => Ok(unsafe { cif.call::<Pair>(code, &cif_args) }.words()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Answer, Arg, MarshalError, Param, Ret, Sig};

    /// The boundary tests call real callees through their own
    /// addresses, both dispatch tiers included — the prototypes here
    /// spell exactly what the signatures below declare.
    extern "C" fn c_sum4(a: i64, b: i64, c: i64, d: i64) -> i64 {
        a + b + c + d
    }

    extern "C" fn c_sum5(one: i64, two: i64, three: i64, four: i64, five: i64) -> i64 {
        one + two + three + four + five
    }

    extern "C" fn c_pick4(choose: u8, left: f64, _spare: u8, right: f64) -> f64 {
        if choose != 0 { left } else { right }
    }

    extern "C" fn c_any5(one: u8, two: u8, three: u8, four: u8, five: u8) -> u8 {
        u8::from(one != 0 || two != 0 || three != 0 || four != 0 || five != 0)
    }

    #[allow(clippy::cast_possible_wrap)]
    extern "C" fn c_text_len(
        _a: *const u8,
        a_len: usize,
        _b: *const u8,
        b_len: usize,
        bias: i64,
    ) -> i64 {
        (a_len + b_len) as i64 + bias
    }

    #[allow(clippy::cast_possible_wrap)]
    extern "C" fn c_two_len(_a: *const u8, a_len: usize, _b: *const u8, b_len: usize) -> i64 {
        (a_len + b_len) as i64
    }

    /// A signature at the word boundary calls through the enumerated
    /// arms: four GP words answer, the placement mask empty.
    #[test]
    fn a_signature_at_the_word_boundary_calls_enumerated() {
        let sig = Sig {
            params: vec![Param::Int; 4],
            ret: Ret::Int,
        };
        let args = [Arg::Int(1), Arg::Int(2), Arg::Int(3), Arg::Int(4)];
        let answer = crate::test_symbol(c_sum4 as *const () as usize)
            .call(&sig, &args)
            .expect("the boundary signature calls");
        assert_eq!(answer, Answer::Int(10));
    }

    /// The boundary's mixed placement: the bool words ride the GP file
    /// and the floats the FP file in one four-word call, the mask
    /// selecting the matching enumerated arm.
    #[test]
    fn the_mixed_placement_at_the_word_boundary_calls_enumerated() {
        let sig = Sig {
            params: vec![Param::Bool, Param::Float, Param::Bool, Param::Float],
            ret: Ret::Float,
        };
        let args = [
            Arg::Bool(true),
            Arg::Float(1.5),
            Arg::Bool(false),
            Arg::Float(2.5),
        ];
        let answer = crate::test_symbol(c_pick4 as *const () as usize)
            .call(&sig, &args)
            .expect("the mixed boundary signature calls");
        assert_eq!(answer, Answer::Float(1.5));
    }

    /// Two pair parameters stage four C words exactly — the envelope's
    /// own arithmetic — and call through the enumerated arms.
    #[test]
    fn two_pairs_fill_the_envelope_and_call_enumerated() {
        let sig = Sig {
            params: vec![Param::Str, Param::Str],
            ret: Ret::Int,
        };
        let args = [Arg::Str("ab"), Arg::Str("cdef")];
        let answer = crate::test_symbol(c_two_len as *const () as usize)
            .call(&sig, &args)
            .expect("the pair-filled signature calls");
        assert_eq!(answer, Answer::Int(6));
    }

    /// One word past the boundary calls through the CIF path: five GP
    /// words marshal and answer.
    #[test]
    fn a_signature_past_the_word_boundary_calls_through_the_cif() {
        let sig = Sig {
            params: vec![Param::Int; 5],
            ret: Ret::Int,
        };
        let args = [
            Arg::Int(1),
            Arg::Int(2),
            Arg::Int(3),
            Arg::Int(4),
            Arg::Int(5),
        ];
        let answer = crate::test_symbol(c_sum5 as *const () as usize)
            .call(&sig, &args)
            .expect("the past-boundary signature calls");
        assert_eq!(answer, Answer::Int(15));
    }

    /// The bool word rides the CIF path's byte storage: five bool
    /// parameters marshal and the u8 answer marshals back.
    #[test]
    fn bool_words_call_through_the_cif_byte_storage() {
        let sig = Sig {
            params: vec![Param::Bool; 5],
            ret: Ret::Bool,
        };
        let args = [
            Arg::Bool(false),
            Arg::Bool(false),
            Arg::Bool(false),
            Arg::Bool(false),
            Arg::Bool(true),
        ];
        let answer = crate::test_symbol(c_any5 as *const () as usize)
            .call(&sig, &args)
            .expect("the bool signature calls");
        assert_eq!(answer, Answer::Bool(true));
    }

    /// A pair-staged signature past the boundary calls through the CIF
    /// path: each string borrow stages its (pointer, length) GP pair,
    /// the borrowed bytes read only for the call's duration.
    #[test]
    fn pairs_past_the_word_boundary_call_through_the_cif() {
        let sig = Sig {
            params: vec![Param::Str, Param::Str, Param::Int],
            ret: Ret::Int,
        };
        let args = [Arg::Str("hello"), Arg::Str("ds"), Arg::Int(2)];
        let answer = crate::test_symbol(c_text_len as *const () as usize)
            .call(&sig, &args)
            .expect("the pair-staged signature calls");
        assert_eq!(answer, Answer::Int(9));
    }

    /// The encodings own word arithmetic: a scalar parameter stages one
    /// C word, a string/bytes pair two — the boundary counts words,
    /// not parameters, so two pairs fill the envelope exactly.
    #[test]
    fn pair_parameters_stage_two_words_each() {
        assert_eq!(Param::Int.words(), 1);
        assert_eq!(Param::Bool.words(), 1);
        assert_eq!(Param::Float.words(), 1);
        assert_eq!(Param::Str.words(), 2);
        assert_eq!(Param::Bytes.words(), 2);
        assert_eq!(
            Param::Str.words() + Param::Bytes.words(),
            crate::MAX_PARAMS,
            "two pairs fill the word envelope exactly"
        );
    }

    /// A pair whose range wraps the address space refuses before the
    /// unsafe slice is ever formed.
    #[test]
    fn an_address_wrapping_pair_refuses() {
        let over = super::Pair {
            ptr: usize::MAX,
            len: 1,
        };
        assert_eq!(over.copy_out(), Err(MarshalError::Pair { len: 1 }));
        let text = over.text();
        assert_eq!(text, Err(MarshalError::Pair { len: 1 }));
    }

    /// An argument disagreeing with its parameter's encoding refuses
    /// with the first disagreeing index; a count disagreement refuses
    /// past the shorter side, where no argument lives. The kind check
    /// runs on both dispatch tiers.
    #[test]
    fn a_disagreeing_argument_or_count_refuses_with_its_index() {
        let sig = Sig {
            params: vec![Param::Int, Param::Str],
            ret: Ret::Unit,
        };
        let error = crate::test_symbol(0)
            .call(&sig, &[Arg::Int(0), Arg::Bytes(&[1])])
            .expect_err("the bytes argument disagrees with the string parameter");
        assert_eq!(error, MarshalError::Kind { index: 1 });
        let error = crate::test_symbol(0)
            .call(&sig, &[Arg::Int(0)])
            .expect_err("the missing argument refuses");
        assert_eq!(error, MarshalError::Count { index: 1 });
        let error = crate::test_symbol(0)
            .call(&sig, &[Arg::Int(0), Arg::Str("ds"), Arg::Int(2)])
            .expect_err("the extra argument refuses");
        assert_eq!(error, MarshalError::Count { index: 2 });
        let wide = Sig {
            params: vec![Param::Int; 5],
            ret: Ret::Unit,
        };
        let error = crate::test_symbol(0)
            .call(&wide, &[Arg::Int(0); 4])
            .expect_err("the short argument list refuses past the boundary too");
        assert_eq!(error, MarshalError::Count { index: 4 });
    }
}
