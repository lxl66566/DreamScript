//! The tier-2 entry slice: a typed SSA IR over the tier-1 body semantics,
//! plus the lowering from the dsmod v6 function record into it.
//!
//! The uop contract names this crate's role: the tier-1 dispatch loop
//! (`ds-vm`), the copy-and-patch stencils, and the bytecode-to-SSA lowering
//! all consume the one uop set, and one bytecode-to-SSA lowering is
//! shared by every tier. This crate carries that lowering and its IR. The
//! VM does not call it yet — the landing is additive, and the codegen and
//! tiering door (J-variants, loop-body OSR, stencils) waits on its own
//! decision.
//!
//! # The IR in one paragraph
//!
//! Functions are blocks of typed instructions over virtual registers
//! ([`ssa::Vreg`], typed by [`SlotType`], the frame slot's own vocabulary).
//! Control flow is explicit: every block ends in one [`ssa::Term`], and
//! every non-entry block takes one parameter per frame body slot in slot
//! order — the whole environment, so an edge transfers the frame state
//! uniformly. That uniform transfer is the door the later slices need: a
//! J-variant stencil patches per block, and an OSR entry materializes a
//! running frame from exactly the edge's slot-ordered argument list.
//!
//! # What lowers today
//!
//! The pure tier-1 core the entry slice's differential shapes need:
//! constants (the pool's i64/f64/bool/string entries, and the minted
//! function words), typed arithmetic and comparisons, conversions, slot
//! moves, tag construction and tests, plain and tail calls, callable-word
//! calls (a minted word resolved through the CALLS seam), CALLG with its
//! evidence words, returns (word and span), and the placed RC words and
//! the error trace mark as ordered effects. The closure pair (CLOSURE_NEW,
//! CAPTURE_STORE), a CALLS whose callable word no mint names, the arena
//! pair, a cross-module or bound callee, a builtin row used as a callable
//! word, and a builtin row whose answer width only the call site knows (the
//! tag-less and borrowed totals, the keyed fallible span) refuse with typed
//! errors — later slices, not silent mislowerings.

pub mod lower;
pub mod ssa;
pub mod word1;

pub use lower::{LowerError, LoweredModule, PoolKind};
pub use ssa::{
    AnswerShape, Bin, Block, BlockId, Callee, Cvt, Ins, PoolConst, SsaFunction, Term, Vreg,
};
pub use word1::{Facts as Word1Facts, compile as compile_word1};
