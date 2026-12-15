//! The tier-2 path: a typed SSA IR over the tier-1 body semantics, the
//! lowering from the dsmod v6 function record into it, and the x86-64
//! writer that compiles the covered subset of that IR into code pages.
//!
//! The uop contract names this crate's role: the tier-1 dispatch loop
//! (`ds-vm`), the copy-and-patch stencils, and the bytecode-to-SSA lowering
//! all consume the one uop set, and one bytecode-to-SSA lowering is
//! shared by every tier. This crate carries that lowering, its IR, and
//! the writer. The VM consumes them behind its tier switch: the load path
//! builds each installed version's lowering and stores it read-only on
//! that version, [`word1`] compiles the covered bodies at the same
//! install and flips their entry descriptors, and the call seam enters a
//! flipped descriptor's page instead of dispatching the body. A body the
//! writer refuses keeps its descriptor null and runs interpreted, so the
//! switch changes speed only.
//!
//! Promotion compiles whole bodies. Loop-body OSR, the in-frame J-variant
//! transitions, superinstructions, stencils for other targets, and tier 3
//! are not built.
//!
//! # The IR in one paragraph
//!
//! Functions are blocks of typed instructions over virtual registers
//! ([`ssa::Vreg`], typed by [`ds_abi::SlotType`], the frame slot's own vocabulary).
//! Control flow is explicit: every block ends in one [`ssa::Term`], and
//! every non-entry block takes one parameter per frame body slot in slot
//! order — the whole environment, so an edge transfers the frame state
//! uniformly. That uniform transfer is the door the later slices need: a
//! J-variant stencil patches per block, and an OSR entry materializes a
//! running frame from exactly the edge's slot-ordered argument list.
//!
//! # What lowers today
//!
//! The lowering is per function: each function record lowers on its own,
//! a refusal leaves that function's slot empty with its typed face
//! recorded beside it, and a caller naming an unlowered callee refuses
//! too (the call's answer kinds have no source). [`lower::lower`] keeps
//! the whole-module `Result` — one refused function fails the module,
//! the contract the refusal pins pin — while [`lower::lower_partial`]
//! answers the mixed map the tier-2 install rides: the refused functions
//! stay interpreted and their refusal is invisible except as speed.
//!
//! The pure tier-1 core the entry slice's differential shapes need:
//! constants (the pool's i64/f64/bool/string entries, and the minted
//! function words), typed arithmetic and comparisons, conversions, slot
//! moves, tag construction and tests, plain and tail calls, callable-word
//! calls (a minted word resolved through the CALLS seam), CALLG with its
//! evidence words, returns (word and span), and the placed RC words and
//! the error trace mark as ordered effects. The closure pair (CLOSURE_NEW,
//! CAPTURE_STORE), a CALLS whose callable word no mint names, the arena
//! pair, a cross-module or bound callee, and a builtin row used as a
//! callable word refuse with typed errors. A builtin row whose answer width
//! only the call site knows (the tag-less and borrowed totals, the keyed
//! fallible span) lowers from the answer span its pool entry carries, and
//! refuses when a pool entry carries none.
//!
//! # What compiles today
//!
//! [`word1`] compiles a whole body when every form it uses has a stencil:
//! i64/f64/bool constants and the frame-entry zero, wrapping and bitwise
//! i64 arithmetic, f64 arithmetic, the typed comparisons and conversions,
//! the checked arithmetic with its trap edges and the report those edges
//! raise out of a page, branches, the word and span returns, the tag
//! word's construction and its two tests, the string loads and compares,
//! the placed RC counts, plain and tail intra-module calls whose callee
//! compiled, and the covered native and generic call-outs. The error mark
//! gets no page from the writer, and a bound callee or a callable word no
//! mint names gets no lowering at all: the body stays interpreted, and a
//! refusal is invisible except as speed.

mod defs;
pub mod lower;
pub mod ssa;
pub mod stencil_target;
pub mod word1;

pub use lower::{LowerError, LoweredModule, PoolKind, lower_partial};
pub use ssa::{
    AnswerShape, Bin, Block, BlockId, Callee, Cvt, Ins, PoolConst, SsaFunction, Term, Vreg,
};
pub use word1::{Facts as Word1Facts, compile as compile_word1};
