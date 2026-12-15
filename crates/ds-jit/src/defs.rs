//! The call-overlay must-def dataflow over the tier-1 body.
//!
//! The SSA carries a block parameter per frame slot, the outgoing-argument
//! area included; the lowering binds a block's overlay parameters into its
//! walk environment only where every path to the block holds a write — the
//! tier-1 truth that a frame word survives an edge, refused where some path
//! leaves the word stale. This module computes that per-block-entry set:
//! a forward must-analysis over the body's own blocks, the transfer one
//! union with the block's unconditional overlay writes, the join an
//! intersection over predecessors, the entry starting empty (a frame's
//! overlay begins the run undefined). Call sites resolve their answer
//! width through the same pool and tables the walk resolves with, so the
//! analysis and the walk agree word for word; a site the tables cannot
//! size contributes nothing here and refuses with its own error later.

use std::collections::BTreeSet;

use ds_abi::{
    ConstIdx, Inst,
    native::{GENERIC_NATIVES, NATIVES, NativeModule},
    uop::Uop,
};

use crate::ssa::{AnswerShape, BlockId, PoolConst};

/// The overlay words every path to a block's entry holds a write for,
/// per block id.
pub(crate) struct OverlayMustDefs {
    entries: Vec<BTreeSet<u8>>,
}

impl OverlayMustDefs {
    /// The block entry's vouched overlay words.
    pub(crate) fn at(&self, block: BlockId) -> &BTreeSet<u8> {
        &self.entries[block.index()]
    }

    /// Runs the analysis over the decoded body and the block cut the
    /// walk already derived (`leaders` lists each block's first pc in id
    /// order, and a block runs from its leader to the next one). The
    /// shape table carries a `None` per function its own pass refused:
    /// such a callee vouches no answer width, so its call sites write
    /// nothing here and the caller refuses at the site regardless.
    pub(crate) fn analyze(
        body: &[Inst],
        body_len: usize,
        slots_len: usize,
        leaders: &[usize],
        pool: &[PoolConst],
        answers: &[Option<crate::lower::AnswerFacts>],
    ) -> Self {
        let block_count = leaders.len();
        // the pc's owning block: the walk's `block_at` names leaders only,
        // so the analysis derives the full span per block (a block runs
        // from its leader to the next one)
        let mut owner: Vec<Option<BlockId>> = vec![None; body.len()];
        for (block, &start) in leaders.iter().enumerate() {
            let end = leaders.get(block + 1).copied().unwrap_or(body.len());
            let id = BlockId(u32::try_from(block).expect("block fits u32"));
            owner[start..end].fill(Some(id));
        }
        // each block's unconditional overlay writes: every word before
        // the terminator runs, so the block's whole pc span counts
        let writes: Vec<BTreeSet<u8>> = leaders
            .iter()
            .enumerate()
            .map(|(block, &start)| {
                let end = leaders.get(block + 1).copied().unwrap_or(body.len());
                (start..end)
                    .flat_map(|pc| overlay_writes(pc, body[pc], pool, answers, body_len))
                    .collect()
            })
            .collect();
        // the predecessors, off the body's jumps and every block's
        // implicit fallthrough — the same edges the walk's terminators
        // name
        let mut preds: Vec<Vec<usize>> = vec![Vec::new(); block_count];
        let ends = |inst: &Inst| {
            matches!(
                inst,
                Inst::Uop(
                    Uop::Jmp { .. }
                        | Uop::Jmpif { .. }
                        | Uop::JmpifNot { .. }
                        | Uop::Ret { .. }
                        | Uop::RetSpan { .. }
                        | Uop::Halt { .. }
                )
            )
        };
        for (pc, inst) in body.iter().enumerate() {
            let Some(from) = owner[pc] else {
                continue;
            };
            let mut arms: Vec<usize> = Vec::new();
            // the fallthrough: a word that runs on gains the next word's
            // block, and a conditional's not-taken arm is its own word's
            // fallthrough
            let falls_through =
                !ends(inst) || matches!(inst, Inst::Uop(Uop::Jmpif { .. } | Uop::JmpifNot { .. }));
            if falls_through
                && let Some(block) = owner.get(pc + 1).copied().flatten()
                && block != from
            {
                arms.push(block.index());
            }
            if let Inst::Uop(uop) = *inst
                && let target = match uop {
                    Uop::Jmp { target }
                    | Uop::Jmpif { target, .. }
                    | Uop::JmpifNot { target, .. } => Some(target),
                    _ => None,
                }
                && let Some(target) = target
                && let Some(block) = owner.get(target as usize).copied().flatten()
            {
                arms.push(block.index());
            }
            for block in arms {
                preds[block].push(from.index());
            }
        }
        // the fixpoint: the entry starts empty, every other block at the
        // full overlay, and the sets only shrink, so the walk converges
        // to the exact must-def join
        let universe: BTreeSet<u8> = (body_len..slots_len)
            .map(|slot| u8::try_from(slot).expect("slot fits u8"))
            .collect();
        let mut entries: Vec<BTreeSet<u8>> = vec![universe.clone(); block_count];
        if block_count > 0 {
            entries[0] = BTreeSet::new();
        }
        loop {
            let mut changed = false;
            for block in 1..block_count {
                let joined: BTreeSet<u8> = preds[block]
                    .iter()
                    .map(|&pred| {
                        let mut out = entries[pred].clone();
                        out.extend(writes[pred].iter().copied());
                        out
                    })
                    .reduce(|left, right| {
                        left.intersection(&right).copied().collect::<BTreeSet<u8>>()
                    })
                    .unwrap_or_else(|| universe.clone());
                if joined != entries[block] {
                    entries[block] = joined;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        Self { entries }
    }
}

/// The overlay words one body word writes: a `dst` over the argument area,
/// or a call's answer span (the site width the pool entry carries). A site
/// the tables cannot size writes nothing here — the walk refuses it with
/// its own typed error. The plain dynamic dispatch (`CALLS`) writes nothing
/// too: its answer width rides the runtime word, so a read past one
/// refuses. The spanned form (`CALLS_SPAN`) vouches the span its pool
/// entry carries — the same width the lowering's dsts take, the producer
/// guaranteeing the entry and the callee's plan agree, so the must-def
/// admission and the walk stay word-for-word aligned.
fn overlay_writes(
    pc: usize,
    inst: Inst,
    pool: &[PoolConst],
    answers: &[Option<crate::lower::AnswerFacts>],
    body_len: usize,
) -> Vec<u8> {
    let one = |dst: u8| {
        if usize::from(dst) >= body_len { vec![dst] } else { Vec::new() }
    };
    let pc = u32::try_from(pc).expect("pc fits u32");
    let call = |callee: ConstIdx, generic: bool| match pool.get(usize::from(callee.0)) {
        Some(PoolConst::UopFunc(index)) => answers
            .get(usize::try_from(*index).unwrap_or(usize::MAX))
            .and_then(|facts| facts.as_ref())
            .map_or(0, |facts| match facts.shape {
                AnswerShape::One => 1,
                AnswerShape::Span(n) => usize::from(n),
            }),
        Some(PoolConst::Builtin(index)) => {
            let site = |shape| {
                crate::lower::answer_width(pc, *index, shape, None, generic)
                    .ok()
                    .map_or(0, |kinds| kinds.len())
            };
            if generic {
                GENERIC_NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *index)
                    .map_or(0, |row| site(row.shape))
            } else {
                NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *index)
                    .map_or(0, |row| site(row.shape))
            }
        },
        Some(PoolConst::NativeCall { index, answer }) => {
            let site = |shape| {
                crate::lower::answer_width(pc, *index, shape, Some(answer), generic)
                    .ok()
                    .map_or(0, |kinds| kinds.len())
            };
            if generic {
                GENERIC_NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *index)
                    .map_or(0, |row| site(row.shape))
            } else {
                NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *index)
                    .map_or(0, |row| site(row.shape))
            }
        },
        _ => 0,
    };
    let span = |width: usize| {
        (body_len..body_len + width)
            .map(|slot| u8::try_from(slot).expect("slot fits u8"))
            .collect()
    };
    match inst {
        Inst::Rc(_) => Vec::new(),
        Inst::Uop(uop) => match uop {
            Uop::Funcf { .. }
            | Uop::ErrMark
            | Uop::Jmp { .. }
            | Uop::Jmpif { .. }
            | Uop::JmpifNot { .. }
            | Uop::Ret { .. }
            | Uop::RetSpan { .. }
            | Uop::Halt { .. }
            | Uop::ArenaRestore { .. }
            | Uop::CaptureStore { .. }
            | Uop::Calls { .. } => Vec::new(),
            Uop::CallsSpan { span: kidx, .. } => match pool.get(usize::from(kidx.0)) {
                Some(PoolConst::CallsSpan { answer, .. }) => span(answer.len()),
                _ => Vec::new(),
            },
            Uop::Kimm { dst, .. }
            | Uop::Kconst { dst, .. }
            | Uop::Kstr { dst, .. }
            | Uop::KstrBorrow { dst, .. }
            | Uop::AddI64 { dst, .. }
            | Uop::SubI64 { dst, .. }
            | Uop::MulI64 { dst, .. }
            | Uop::DivI64 { dst, .. }
            | Uop::ModI64 { dst, .. }
            | Uop::WrapAddI64 { dst, .. }
            | Uop::WrapSubI64 { dst, .. }
            | Uop::WrapMulI64 { dst, .. }
            | Uop::ShlI64 { dst, .. }
            | Uop::ShrI64 { dst, .. }
            | Uop::BitAndI64 { dst, .. }
            | Uop::BitXorI64 { dst, .. }
            | Uop::BitOrI64 { dst, .. }
            | Uop::AddF64 { dst, .. }
            | Uop::SubF64 { dst, .. }
            | Uop::MulF64 { dst, .. }
            | Uop::DivF64 { dst, .. }
            | Uop::NegF64 { dst, .. }
            | Uop::EqI64 { dst, .. }
            | Uop::NeqI64 { dst, .. }
            | Uop::LtI64 { dst, .. }
            | Uop::GeI64 { dst, .. }
            | Uop::LeI64 { dst, .. }
            | Uop::GtI64 { dst, .. }
            | Uop::EqF64 { dst, .. }
            | Uop::NeqF64 { dst, .. }
            | Uop::LtF64 { dst, .. }
            | Uop::GeF64 { dst, .. }
            | Uop::LeF64 { dst, .. }
            | Uop::GtF64 { dst, .. }
            | Uop::EqBool { dst, .. }
            | Uop::NeqBool { dst, .. }
            | Uop::EqStr { dst, .. }
            | Uop::NeqStr { dst, .. }
            | Uop::StrCat { dst, .. }
            | Uop::CvtI2F { dst, .. }
            | Uop::CvtF2I { dst, .. }
            | Uop::TagTest { dst, .. }
            | Uop::TagTestNot { dst, .. }
            | Uop::TagNew { dst, .. }
            | Uop::Mov { dst, .. }
            | Uop::ArenaMark { dst }
            | Uop::StrCatArena { dst, .. }
            | Uop::ClosureNew { dst, .. } => one(dst),
            Uop::Call { callee, .. } | Uop::Callt { callee, .. } => span(call(callee, false)),
            Uop::Callg { callee, .. } | Uop::Calltg { callee, .. } => span(call(callee, true)),
        },
    }
}
