//! The word-1 writer: the first x86-64 compiled-code producer behind the
//! tier switch.
//!
//! The writer consumes one function of the tier-2 SSA lowering the load
//! path built and answers an executable code page plus the facts a call
//! site needs to enter it. The machine code is copy-and-patch: every
//! covered instruction form has one stencil, a small C function compiled
//! and shape-verified at build time; the writer pastes the stencil bytes
//! into a private page and patches each hole with the operand's scratch
//! slot, the constant's word, or an absolute block address. No machine
//! code is written by hand: a compiler that disagrees with the stencil
//! contract once fails the build-time verification, the build ships the
//! empty table, the writer refuses every function, and execution stays
//! interpreted.
//!
//! # The covered subset
//!
//! A function compiles when its body uses only the forms with stencils:
//! i64/f64/bool constants and the frame-entry zero, wrapping i64
//! arithmetic and the bitwise trio, f64 arithmetic, the typed comparisons,
//! the i64-to-f64 conversion, branches, and the one-word return. Calls,
//! strings, tags, heap words, placed RC counts, the error mark, and every
//! trapping arithmetic form refuse: the function stays interpreted, its
//! entry descriptor never flips, and the refusal is invisible except as
//! speed. Frame slots hold i64, f64, bool, or tag words only — any other
//! slot kind refuses the whole function, since the scratch words would
//! carry values a leaf with such slots could observe.
//!
//! # The entry contract
//!
//! The compiled code is a leaf entered by the interpreter's call seam
//! under the SysV argument registers: `rdi` the scratch word array,
//! `rsi` the answer word's address. The function's parameters occupy
//! scratch slots `0..params_len` (every block's parameters are slot-
//! anchored), so the seam stages the arguments there before the call and
//! reads the answer word back after it. Non-parameter vregs take fresh
//! scratch slots past the frame's body span, and an edge's move sequence
//! transfers the predecessor's exit versions into the target block's
//! anchored positions before its body runs.
//!
//! The compiled leaf answers its caller without growing the interpreter's
//! value stack: a call into compiled code pushes no frame, so a chain of
//! them rides the host's native stack and the per-entry stack-limit
//! compare never fires inside one.

use crate::ssa::{Bin, Cvt, Ins, SsaFunction, Term};

/// The scratch word budget one compiled leaf may demand. The call seam
/// stages one buffer of this size on its own frame; a function needing
/// more refuses.
pub const SCRATCH_SLOTS: usize = 64;

#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
mod page;

#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
mod stencil {
    //! The build-generated stencil table: compiler-produced bytes plus the
    //! hole offsets the paste patches.

    /// One verified stencil.
    pub(super) struct Stencil {
        /// The pasted byte count, after any trailing cut.
        pub(super) len: usize,
        /// The compiled bytes.
        pub(super) bytes: &'static [u8],
        /// The holes, in the operand declaration order the paste patches.
        pub(super) holes: &'static [Hole],
    }

    pub(super) struct Hole {
        /// The hole's byte offset inside the stencil's pasted bytes.
        pub(super) at: u32,
        /// How the patch computes the value.
        pub(super) kind: HoleKind,
    }

    pub(super) enum HoleKind {
        /// A scratch slot index; `scaled` records the immediate holding
        /// the address `8 * index`.
        Slot { scaled: bool },
        /// A raw immediate word.
        Imm,
        /// An absolute paste address: the taken arm.
        Tgt,
        /// An absolute paste address: the not-taken arm.
        Alt,
    }

    include!(concat!(env!("OUT_DIR"), "/word1_stencils.rs"));
}

#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
use page::Page;
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
use stencil::HoleKind;

/// Why a function refuses compilation. A refusal stores nothing and flips
/// no descriptor: the function stays interpreted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// This target verified no stencil build; no compiled code exists.
    NoStencils,
    /// The answer is a span or the body halts, not a one-word return.
    AnswerShape,
    /// The return paths disagree about the answer's word kind.
    AnswerKindConflict,
    /// An instruction form outside the covered subset.
    Instruction,
    /// A frame slot kind outside the covered subset.
    SlotKind,
    /// The function needs more scratch words than the budget.
    ScratchOverflow,
    /// The page allocation refused.
    NoPage,
}

/// The call-site facts of one compiled function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The scratch word count the entry reads (the seam's buffer width).
    pub scratch: usize,
    /// The answer word's kind.
    pub answer: ds_abi::SlotType,
}

/// One compiled function: the executable page plus its entry pointer.
/// The owning module version keeps the body alive exactly as long as the
/// descriptors that name it; dropping it unmaps the page.
pub struct CompiledBody {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    page: Page,
}

impl std::fmt::Debug for CompiledBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompiledBody")
            .field("code_ptr", &self.code_ptr())
            .finish()
    }
}

impl CompiledBody {
    /// The entry pointer, the value the descriptor's second word holds.
    #[must_use]
    pub fn code_ptr(&self) -> usize {
        self.page.as_usize()
    }
}

/// Whether this target holds a verified stencil build: the writer can
/// paste; without it every function refuses and execution stays
/// interpreted, which the degradation pins assert either way.
#[must_use]
pub fn available() -> bool {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        stencil::AVAILABLE
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    {
        false
    }
}

/// Compiles one lowered function into an executable body, or names the
/// refusal. The caller flips the function's entry descriptor from the
/// answered pointer; a refusal answers no pointer, so the descriptor
/// stays null and the function stays interpreted.
///
/// # Errors
///
/// [`Refused`] names the fact that kept the function interpreted; the
/// refusal changes no observable state.
pub fn compile(f: &SsaFunction) -> Result<(CompiledBody, Facts), Refused> {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        compile_x64(f)
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    {
        let _ = f;
        Err(Refused::NoStencils)
    }
}

#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
fn compile_x64(f: &SsaFunction) -> Result<(CompiledBody, Facts), Refused> {
    use ds_abi::SlotType;
    use stencil::AVAILABLE;

    if !AVAILABLE {
        return Err(Refused::NoStencils);
    }
    for &ty in &f.slot_tys {
        if !matches!(
            ty,
            SlotType::I64 | SlotType::F64 | SlotType::Bool | SlotType::Tag
        ) {
            return Err(Refused::SlotKind);
        }
    }
    // the answer kind: every return path agrees, or the function refuses
    let mut answer: Option<SlotType> = None;
    for block in &f.blocks {
        if let Term::Ret { word } = &block.term {
            match answer {
                None => answer = Some(f.ty(*word)),
                Some(kind) if kind == f.ty(*word) => {},
                Some(_) => return Err(Refused::AnswerKindConflict),
            }
        }
    }
    let Some(answer) = answer else {
        return Err(Refused::AnswerShape);
    };

    // the scratch map: block parameters anchor at their slot position,
    // every other vreg takes a fresh word past the body span
    let body_len = f.body_len;
    let mut scratch_of = vec![usize::MAX; f.vregs.len()];
    for block in &f.blocks {
        for (slot, &vreg) in block.params.iter().enumerate() {
            scratch_of[vreg.0 as usize] = slot;
        }
    }
    let mut scratch = body_len;
    for slot in &mut scratch_of {
        if *slot == usize::MAX {
            *slot = scratch;
            scratch += 1;
        }
    }
    if scratch > SCRATCH_SLOTS {
        return Err(Refused::ScratchOverflow);
    }

    let mut e = Emitter {
        scratch_of: &scratch_of,
        out: Vec::new(),
        values: Vec::new(),
        targets: Vec::new(),
        landings: Vec::new(),
        stub_jumps: Vec::new(),
        body_at: vec![0; f.blocks.len()],
    };
    // the edges: one landing per (predecessor, target, arm)
    let mut edges: Vec<Vec<(u32, bool)>> = vec![Vec::new(); f.blocks.len()];
    for (index, block) in f.blocks.iter().enumerate() {
        let from = u32::try_from(index).expect("a block table fits u32");
        match block.term {
            Term::Jmp { target, .. } => edges[target.0 as usize].push((from, true)),
            Term::Jmpif {
                target, otherwise, ..
            } => {
                edges[target.0 as usize].push((from, true));
                edges[otherwise.0 as usize].push((from, false));
            },
            _ => {},
        }
    }
    for (index, block) in f.blocks.iter().enumerate() {
        let block_id = u32::try_from(index).expect("a block table fits u32");
        if index == 0 {
            // the page's first byte is the entry: the descriptor's
            // code pointer names the paste start
            e.paste_simple(stencil::ENTRY);
        } else {
            // the incoming edges' move stubs, in predecessor order; an
            // identity transfer lands on the body itself
            let mut incoming = edges[index].clone();
            incoming.sort_unstable();
            let mut identity = Vec::new();
            for (from, taken) in incoming {
                let args = match &f.blocks[from as usize].term {
                    Term::Jmp { args, .. } => args,
                    Term::Jmpif { targs, oargs, .. } => {
                        if taken {
                            targs
                        } else {
                            oargs
                        }
                    },
                    _ => unreachable!("an edge's source carries a branch"),
                };
                let start = e.out.len();
                let mut moved = false;
                for (slot, &v) in args.iter().enumerate() {
                    let src = scratch_of[v.0 as usize];
                    if src != slot {
                        e.paste_slots(stencil::MOVE, &[slot, src]);
                        moved = true;
                    }
                }
                if moved {
                    // the move sequence ends in an explicit jump to the
                    // block's body: one edge's stub must never fall into
                    // the next edge's, whose moves belong to a different
                    // predecessor's environment
                    let at = e.paste_simple(stencil::JMP);
                    for hole in stencil::TABLE[stencil::JMP].holes {
                        e.stub_jumps.push((at + hole.at as usize, block_id));
                    }
                    e.landings.push(((from, block_id, taken), start));
                } else {
                    identity.push((from, taken));
                }
            }
            let body_start = e.out.len();
            e.body_at[index] = body_start;
            for (from, taken) in identity {
                e.landings.push(((from, block_id, taken), body_start));
            }
        }
        for ins in &block.insts {
            e.ins(ins)?;
        }
        match &block.term {
            Term::Jmp { target, .. } => {
                let at = e.paste_simple(stencil::JMP);
                for hole in stencil::TABLE[stencil::JMP].holes {
                    match hole.kind {
                        HoleKind::Tgt => e
                            .targets
                            .push((at + hole.at as usize, (block_id, target.0, true))),
                        _ => unreachable!("the transfer stencil holds one target hole"),
                    }
                }
            },
            Term::Jmpif {
                cond,
                target,
                otherwise,
                ..
            } => {
                let cond = scratch_of[cond.0 as usize];
                let at = e.paste_simple(stencil::JMPIF);
                for hole in stencil::TABLE[stencil::JMPIF].holes {
                    let at = at + hole.at as usize;
                    match hole.kind {
                        HoleKind::Slot { scaled } => {
                            e.values.push((at, slot_word(cond, scaled)));
                        },
                        HoleKind::Tgt => {
                            e.targets.push((at, (block_id, target.0, true)));
                        },
                        HoleKind::Alt => {
                            e.targets.push((at, (block_id, otherwise.0, false)));
                        },
                        HoleKind::Imm => {
                            unreachable!("the conditional stencil holds no immediate")
                        },
                    }
                }
            },
            Term::Ret { word } => {
                let word = scratch_of[word.0 as usize];
                e.paste_slots(stencil::RET_ONE, &[word]);
            },
            Term::RetSpan { .. } | Term::Halt { .. } => return Err(Refused::AnswerShape),
        }
    }

    // lay the page, then resolve: slot and immediate holes from the
    // recorded values, jump holes from the landings' absolute addresses
    let page = Page::alloc(e.out.len()).map_err(|()| Refused::NoPage)?;
    let base = page.as_usize() as u64;
    let mut out = e.out;
    for (at, value) in &e.values {
        out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
    }
    for (at, (from, to, taken)) in &e.targets {
        let landing = e
            .landings
            .iter()
            .find(|((f, t, k), _)| (*f, *t, *k) == (*from, *to, *taken))
            .expect("every jump names an emitted landing")
            .1;
        let value = base + landing as u64;
        out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
    }
    for (at, block) in &e.stub_jumps {
        let value = base + e.body_at[*block as usize] as u64;
        out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
    }
    page.copy(&out);
    Ok((CompiledBody { page }, Facts { scratch, answer }))
}

/// One paste: where each emitted stencil sits, which holes take values
/// now, and which take block addresses after the layout.
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
struct Emitter<'a> {
    scratch_of: &'a [usize],
    out: Vec<u8>,
    /// Value holes: `(byte offset, word)`.
    values: Vec<(usize, u64)>,
    /// Jump holes: `(imm offset, edge)`, resolved after the layout.
    targets: Vec<(usize, (u32, u32, bool))>,
    /// Each edge's landing offset: `((predecessor, target, taken), at)`.
    landings: Vec<((u32, u32, bool), usize)>,
    /// Each stub's closing jump: `(imm offset, target block)`, resolved
    /// against the block bodies' offsets after the layout.
    stub_jumps: Vec<(usize, u32)>,
    /// Each block's body offset, filled as the layout emits it.
    body_at: Vec<usize>,
}

#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
impl Emitter<'_> {
    /// The holes of one pasted stencil, slot values in declaration order.
    fn paste_slots(&mut self, id: usize, slots: &[usize]) {
        let start = self.paste_simple(id);
        self.fill(id, start, slots, None);
    }

    /// The constant stencil: one slot hole plus one immediate hole.
    fn paste_imm(&mut self, id: usize, dst: usize, imm: u64) {
        let start = self.paste_simple(id);
        self.fill(id, start, &[dst], Some(imm));
    }

    fn paste_simple(&mut self, id: usize) -> usize {
        let st = &stencil::TABLE[id];
        let start = self.out.len();
        self.out.extend_from_slice(&st.bytes[..st.len]);
        start
    }

    /// Fills one stencil's holes: slot values in declaration order, the
    /// trailing immediate hole when one exists.
    fn fill(&mut self, id: usize, start: usize, slots: &[usize], imm: Option<u64>) {
        let st = &stencil::TABLE[id];
        let mut next_slot = 0;
        for hole in st.holes {
            match hole.kind {
                HoleKind::Slot { scaled } => {
                    let value = slot_word(slots[next_slot], scaled);
                    next_slot += 1;
                    self.values.push((start + hole.at as usize, value));
                },
                HoleKind::Imm => {
                    self.values.push((
                        start + hole.at as usize,
                        imm.expect("the hole is an immediate"),
                    ));
                },
                HoleKind::Tgt | HoleKind::Alt => {
                    unreachable!("a value stencil holds no jump hole")
                },
            }
        }
    }

    fn ins(&mut self, ins: &Ins) -> Result<(), Refused> {
        use stencil::*;
        match *ins {
            Ins::LoadI64 { dst, imm } => {
                self.paste_imm(
                    LOAD_I64,
                    self.scratch_of[dst.0 as usize],
                    imm.cast_unsigned(),
                );
            },
            Ins::LoadF64 { dst, imm } => {
                self.paste_imm(LOAD_F64, self.scratch_of[dst.0 as usize], imm.to_bits());
            },
            Ins::LoadBool { dst, imm } => {
                self.paste_imm(LOAD_BOOL, self.scratch_of[dst.0 as usize], u64::from(imm));
            },
            Ins::LoadZero { dst } => {
                self.paste_imm(LOAD_ZERO, self.scratch_of[dst.0 as usize], 0);
            },
            Ins::Binary { dst, op, lhs, rhs } => {
                let (dst, lhs, rhs) = (
                    self.scratch_of[dst.0 as usize],
                    self.scratch_of[lhs.0 as usize],
                    self.scratch_of[rhs.0 as usize],
                );
                let id = stencil_of(op)?;
                self.paste_slots(id, &[dst, lhs, rhs]);
            },
            Ins::Cvt { dst, op, src } => match op {
                Cvt::I2F => {
                    let (dst, src) = (
                        self.scratch_of[dst.0 as usize],
                        self.scratch_of[src.0 as usize],
                    );
                    self.paste_slots(I2F, &[dst, src]);
                },
                Cvt::F2I => return Err(Refused::Instruction),
            },
            Ins::LoadStr { .. }
            | Ins::LoadFunc { .. }
            | Ins::TagTest { .. }
            | Ins::TagTestNot { .. }
            | Ins::TagNew { .. }
            | Ins::Call { .. }
            | Ins::CallSpan { .. }
            | Ins::CallGeneric { .. }
            | Ins::Rc(_)
            | Ins::ErrMark => return Err(Refused::Instruction),
        }
        Ok(())
    }
}

/// The scratch word a slot hole patches: the addressing carries the byte
/// scale when the stencil's immediate already holds `8 * index`.
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
fn slot_word(slot: usize, scaled: bool) -> u64 {
    if scaled { slot as u64 * 8 } else { slot as u64 }
}

/// The covered operation set, one stencil each; every other form refuses.
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
fn stencil_of(op: Bin) -> Result<usize, Refused> {
    use stencil::*;
    Ok(match op {
        Bin::WrapAddI64 => WRAP_ADD,
        Bin::WrapSubI64 => WRAP_SUB,
        Bin::WrapMulI64 => WRAP_MUL,
        Bin::BitAndI64 => BIT_AND,
        Bin::BitXorI64 => BIT_XOR,
        Bin::BitOrI64 => BIT_OR,
        Bin::AddF64 => FADD,
        Bin::SubF64 => FSUB,
        Bin::MulF64 => FMUL,
        Bin::DivF64 => FDIV,
        Bin::EqI64 => EQ_I64,
        Bin::NeqI64 => NEQ_I64,
        Bin::LtI64 => LT_I64,
        Bin::LeI64 => LE_I64,
        Bin::GtI64 => GT_I64,
        Bin::GeI64 => GE_I64,
        Bin::EqF64 => EQ_F64_BITS,
        Bin::NeqF64 => NEQ_F64_BITS,
        Bin::LtF64 => LT_F64,
        Bin::LeF64 => LE_F64,
        Bin::GtF64 => GT_F64,
        Bin::GeF64 => GE_F64,
        Bin::EqBool => EQ_BOOL,
        Bin::NeqBool => NEQ_BOOL,
        Bin::AddI64
        | Bin::SubI64
        | Bin::MulI64
        | Bin::DivI64
        | Bin::ModI64
        | Bin::ShlI64
        | Bin::ShrI64
        | Bin::StrCat
        | Bin::EqStr
        | Bin::NeqStr => return Err(Refused::Instruction),
    })
}
