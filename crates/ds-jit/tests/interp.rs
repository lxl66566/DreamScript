//! The test-only SSA interpreter: a direct walk of [`ds_jit::LoweredModule`]
//! over a small deterministic heap, so the differential harness can run one
//! fixture body on both tiers and compare answers.
//!
//! The interpreter models exactly the vocabulary the entry slice lowers: the
//! scalar words, tag words, interned pool strings, the minted callable
//! words the CALLS seam resolves, the list and map objects
//! the checked container natives answer, and the trapping edges the tier-1
//! dispatch carries (overflow, zero divide, the shift window, the f64-to-i64
//! range). Counts do not exist here: RC words are ordered effects the walk
//! skips, and the interpreter heap drops with the machine.

use std::collections::HashMap;

use ds_abi::native::{
    OP_PRINT, OP_PRINTLN, PLATFORM_IO_OK, PLATFORM_NONE, PLATFORM_PARSE_ERR, PLATFORM_UTF8_ERR,
};
use ds_jit::{Bin, Callee, Cvt, Ins, LoweredModule, SsaFunction, Term, Vreg};

/// The builtin row indices the modeled natives occupy.
mod rows {
    pub const LIST_NEW: u32 = ds_abi::native::BUILTIN_LIST_NEW;
    pub const LIST_LEN: u32 = ds_abi::native::BUILTIN_LIST_LEN;
    pub const LIST_GET: u32 = ds_abi::native::BUILTIN_LIST_GET;
    pub const LIST_PUSH: u32 = ds_abi::native::BUILTIN_LIST_PUSH;
    pub const MAP_NEW: u32 = ds_abi::native::BUILTIN_MAP_NEW;
    pub const MAP_GET: u32 = ds_abi::native::BUILTIN_MAP_GET;
    pub const MAP_SET: u32 = ds_abi::native::BUILTIN_MAP_SET;
    pub const MAP_LEN: u32 = ds_abi::native::BUILTIN_MAP_LEN;
    pub const MAP_CONTAINS: u32 = ds_abi::native::BUILTIN_MAP_CONTAINS;
    /// The str rows: the checked reads, the parse, and the splits.
    pub const SUBSTRING: u32 = ds_abi::native::BUILTIN_SUBSTRING;
    pub const PARSE_INT: u32 = ds_abi::native::BUILTIN_PARSE_INT;
    pub const SPLIT: u32 = ds_abi::native::BUILTIN_SPLIT;
    pub const CHAR_AT: u32 = ds_abi::native::BUILTIN_CHAR_AT;
    pub const INDEX_OF: u32 = ds_abi::native::BUILTIN_INDEX_OF;
    pub const REPLACE: u32 = ds_abi::native::BUILTIN_REPLACE;
    pub const STR_BYTE_LEN: u32 = ds_abi::native::BUILTIN_STR_BYTE_LEN;
    /// The world-op slice's pure native rows: the compare and hash
    /// families, the trim/case pair, the width bridges and checked
    /// constructions, the bytes family, the utf8 bridges, and the bare
    /// trap row.
    pub const TO_LOWER: u32 = ds_abi::native::BUILTIN_TO_LOWER;
    pub const TRIM: u32 = ds_abi::native::BUILTIN_TRIM;
    pub const TOTAL_COMPARE: u32 = ds_abi::native::BUILTIN_TOTAL_COMPARE;
    pub const STR_COMPARE: u32 = ds_abi::native::BUILTIN_STR_COMPARE;
    pub const CHAR_COMPARE: u32 = ds_abi::native::BUILTIN_CHAR_COMPARE;
    pub const BYTE_COMPARE: u32 = ds_abi::native::BUILTIN_BYTE_COMPARE;
    pub const STR_HASH: u32 = ds_abi::native::BUILTIN_STR_HASH;
    pub const FLOAT_HASH: u32 = ds_abi::native::BUILTIN_FLOAT_HASH;
    pub const CHAR_HASH: u32 = ds_abi::native::BUILTIN_CHAR_HASH;
    pub const CHAR_OF: u32 = ds_abi::native::BUILTIN_CHAR_OF;
    pub const CODE_OF: u32 = ds_abi::native::BUILTIN_CODE_OF;
    pub const BYTE_OF: u32 = ds_abi::native::BUILTIN_BYTE_OF;
    pub const INT_OF_BYTE: u32 = ds_abi::native::BUILTIN_INT_OF_BYTE;
    pub const U32_OF: u32 = ds_abi::native::BUILTIN_U32_OF;
    pub const INT_OF_U32: u32 = ds_abi::native::BUILTIN_INT_OF_U32;
    pub const BYTES_OF: u32 = ds_abi::native::BUILTIN_BYTES_OF;
    pub const BYTE_LIST: u32 = ds_abi::native::BUILTIN_BYTE_LIST;
    pub const BYTE_AT: u32 = ds_abi::native::BUILTIN_BYTE_AT;
    pub const BYTES_COMPARE: u32 = ds_abi::native::BUILTIN_BYTES_COMPARE;
    pub const BYTES_HASH: u32 = ds_abi::native::BUILTIN_BYTES_HASH;
    pub const BYTES_CONCAT: u32 = ds_abi::native::BUILTIN_BYTES_CONCAT;
    pub const BYTES_INDEX_OF: u32 = ds_abi::native::BUILTIN_BYTES_INDEX_OF;
    pub const BYTES_JOIN: u32 = ds_abi::native::BUILTIN_BYTES_JOIN;
    pub const UTF8_ENCODE: u32 = ds_abi::native::BUILTIN_UTF8_ENCODE;
    pub const UTF8_DECODE: u32 = ds_abi::native::BUILTIN_UTF8_DECODE;
    pub const TRAP: u32 = ds_abi::native::BUILTIN_TRAP;
    /// `coll_len`, the one body per instance the evidence word selects.
    pub const COLL_LEN: u32 = ds_abi::native::BUILTIN_LEN;
}

/// One word, the interpreter's value vocabulary.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// An i64 word.
    I64(i64),
    /// An f64 word.
    F64(f64),
    /// A bool word.
    Bool(bool),
    /// A union discriminant word.
    Tag(u8),
    /// A heap reference: the owning machine's object index.
    Ref(usize),
    /// A minted callable word: the module's function at this table index.
    /// A frame word only — the comparable-answer guards refuse it at any
    /// answer.
    Fn(u32),
    /// An arena temporary: the byte range `[at, at + len)` of the
    /// machine's one bump buffer, the model of the fiber arena's packed
    /// handle. Countless, so no RC traffic touches it.
    Arena {
        /// The range's first byte.
        at: usize,
        /// The range's byte count.
        len: usize,
    },
}

/// One heap object.
enum Obj {
    /// A pool string (contents equality is the only observable).
    Str(String),
    /// A list: element words at a one-word stride, entry order kept.
    List(Vec<Value>),
    /// A map: rows in first-store order; a re-store replaces in place.
    Map(Vec<(Value, Vec<Value>)>),
    /// A byte string: the bytes family's counted payloads.
    Bytes(Box<[u8]>),
}

/// Why a walk cannot proceed — the trap edges the tier-1 dispatch carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    /// Checked i64 arithmetic overflowed.
    Overflow,
    /// Zero divide.
    DivideByZero,
    /// A shift amount left `0..64`.
    ShiftRange,
    /// An f64-to-i64 conversion out of range (NaN included).
    CvtRange,
    /// A word's kind disagrees with its operation.
    Type,
    /// A call's argument count disagrees with the callee's parameters.
    Arity,
    /// A builtin row the interpreter does not model.
    UnknownNative,
    /// An arena cursor or handle named memory the buffer cannot serve or
    /// rewind to: a negative cursor, a range past the bump position, a
    /// restore below zero. The tier-1 dispatch's own arena classes.
    ArenaHandle,
    /// An arena position hit the packed handle's field limit.
    ArenaExhausted,
    /// The bare trap row's edge: the native never answers, the drive
    /// halts with its message (the message itself lives on the tier-1
    /// drives the trap legs compare, not on this model).
    Die,
}

/// A run's answer: one word or a whole span.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// One word (`RET`).
    One(Value),
    /// The span's words, overlay order (`RETSPAN`).
    Span(Vec<Value>),
}

/// The interpreter: one heap, one drive at a time.
pub struct Machine {
    heap: Vec<Obj>,
    interns: HashMap<String, usize>,
    /// The bump buffer behind every arena word: appends allocate,
    /// restores truncate, and a handle naming a truncated range traps —
    /// the fiber arena's cursor discipline at model scale.
    arena: Vec<u8>,
    /// The console model's captured stream: the covered platform rows'
    /// writes, the answer the differential legs compare against the
    /// tier-1 sink.
    printed: Vec<u8>,
}

/// One activation: the function, the walk position, the register values.
struct Frame<'m> {
    func: &'m SsaFunction,
    block: u32,
    /// The index into the block's instruction list the walk sits at.
    at: usize,
    /// One value per register of the function's register table.
    vals: Vec<Option<Value>>,
}

impl<'m> Frame<'m> {
    fn entry(func: &'m SsaFunction, args: &[Value]) -> Result<Self, Trap> {
        let mut vals: Vec<Option<Value>> = vec![None; func.vregs.len()];
        if args.len() != func.params_len {
            return Err(Trap::Arity);
        }
        let params = &func.blocks[0].params;
        for (param, value) in params.iter().zip(args) {
            vals[param.index()] = Some(value.clone());
        }
        Ok(Self {
            func,
            block: 0,
            at: 0,
            vals,
        })
    }

    /// Enters a block: its parameters bind the incoming environment, one
    /// value per body slot in slot order.
    fn enter_block(&mut self, block: u32, incoming: &[Value]) -> Result<(), Trap> {
        let params = self.func.blocks[block as usize].params.as_slice();
        if params.len() != incoming.len() {
            return Err(Trap::Type);
        }
        for (param, value) in params.iter().zip(incoming) {
            self.vals[param.index()] = Some(value.clone());
        }
        self.block = block;
        self.at = 0;
        Ok(())
    }

    fn reg(&self, v: Vreg) -> Value {
        self.vals[v.index()]
            .clone()
            .expect("every register binds before its read")
    }
}

/// What one executed instruction does to the walk.
enum Flow {
    /// Nothing: the walk continues inside the block.
    Next,
    /// The frame returns its answer to its caller.
    Return(Answer),
    /// The whole drive stops and reports the word (the HALT edge).
    Halt(Value),
}

impl Machine {
    /// A fresh machine with an empty heap.
    #[must_use]
    pub fn new() -> Self {
        Self {
            heap: Vec::new(),
            interns: HashMap::new(),
            arena: Vec::new(),
            printed: Vec::new(),
        }
    }

    /// The console model's captured stream.
    #[must_use]
    pub fn printed(&self) -> &[u8] {
        &self.printed
    }

    fn alloc(&mut self, obj: Obj) -> Value {
        let id = self.heap.len();
        self.heap.push(obj);
        Value::Ref(id)
    }

    fn obj<'a>(heap: &'a [Obj], v: &Value) -> Result<&'a Obj, Trap> {
        let Value::Ref(id) = v else {
            return Err(Trap::Type);
        };
        heap.get(*id).ok_or(Trap::Type)
    }

    fn obj_mut<'a>(heap: &'a mut [Obj], v: &Value) -> Result<&'a mut Obj, Trap> {
        let Value::Ref(id) = v else {
            return Err(Trap::Type);
        };
        heap.get_mut(*id).ok_or(Trap::Type)
    }

    /// The byte string behind a `Ref` word: the bytes family's operand
    /// reader.
    fn bytes<'a>(heap: &'a [Obj], v: &Value) -> Result<&'a [u8], Trap> {
        match Self::obj(heap, v)? {
            Obj::Bytes(payload) => Ok(payload),
            _ => Err(Trap::Type),
        }
    }

    /// Drives one function to its `RET`/`HALT`, answers whole.
    ///
    /// # Errors
    ///
    /// [`Trap`] on the walk's trap edges, mirroring the tier-1 dispatch's
    /// own.
    pub fn run(
        &mut self,
        module: &LoweredModule,
        func: u32,
        args: &[Value],
    ) -> Result<Answer, Trap> {
        let entry = module
            .function(usize::try_from(func).expect("index"))
            .ok_or(Trap::UnknownNative)?;

        let mut frame = Frame::entry(entry, args)?;
        let mut stack: Vec<Frame> = Vec::new();
        loop {
            match self.advance(&mut frame, module)? {
                Flow::Next => {},
                Flow::Return(answer) => {
                    let Some(caller) = stack.pop() else {
                        return Ok(answer);
                    };
                    frame = caller;
                    let words = match answer {
                        Answer::One(v) => vec![v],
                        Answer::Span(ws) => ws,
                    };
                    Self::write_call_results(&mut frame, &words)?;
                },
                Flow::Halt(v) => return Ok(Answer::One(v)),
            }
        }
    }

    /// Steps one instruction, or runs the current block's terminator when
    /// the instruction list is done.
    fn advance(&mut self, frame: &mut Frame, module: &LoweredModule) -> Result<Flow, Trap> {
        let block = &frame.func.blocks[frame.block as usize];
        if frame.at < block.insts.len() {
            let inst = block.insts[frame.at].clone();
            frame.at += 1;
            return self.step(&inst, frame, module);
        }
        let term = block.term.clone();
        Ok(match term {
            Term::Jmp { target, args, .. } => {
                let incoming = Self::edge_args(&args, frame);
                frame.enter_block(target.0, &incoming)?;
                Flow::Next
            },
            Term::Jmpif {
                cond,
                target,
                targs,
                otherwise,
                oargs,
                ..
            } => {
                let Value::Bool(pick) = frame.reg(cond) else {
                    return Err(Trap::Type);
                };
                let (next, args) = if pick { (target, targs) } else { (otherwise, oargs) };
                let incoming = Self::edge_args(&args, frame);
                frame.enter_block(next.0, &incoming)?;
                Flow::Next
            },
            Term::Ret { word } => Flow::Return(Answer::One(frame.reg(word))),
            Term::RetSpan { words } => {
                let mut vals = Vec::with_capacity(words.len());
                for w in &words {
                    vals.push(frame.reg(*w));
                }
                Flow::Return(Answer::Span(vals))
            },
            Term::Halt { word } => Flow::Halt(frame.reg(word)),
        })
    }

    /// Materializes an edge's argument values: the named registers, with
    /// the entry's never-written reference local transferring the frame's
    /// zero word (the tier-1 value stack's grow default).
    fn edge_args(args: &[Vreg], frame: &Frame) -> Vec<Value> {
        args.iter().map(|v| Self::val_of(frame, *v)).collect()
    }

    fn val_of(frame: &Frame, v: Vreg) -> Value {
        frame.vals[v.index()].clone().unwrap_or(Value::I64(0))
    }

    /// Writes a call's answer words into the caller's result registers, in
    /// the order the call instruction declared them. The walk sits exactly
    /// past the call instruction.
    fn write_call_results(frame: &mut Frame, results: &[Value]) -> Result<(), Trap> {
        let at = frame.at.checked_sub(1).ok_or(Trap::Type)?;
        let dsts = match &frame.func.blocks[frame.block as usize].insts[at] {
            Ins::Call { dst, .. } => vec![*dst],
            Ins::CallSpan { dsts, .. }
            | Ins::CallGeneric { dsts, .. }
            | Ins::Calls { dsts, .. } => dsts.clone(),
            _ => return Err(Trap::Type),
        };
        if dsts.len() != results.len() {
            return Err(Trap::Arity);
        }
        for (dst, value) in dsts.iter().zip(results) {
            frame.vals[dst.index()] = Some(value.clone());
        }
        Ok(())
    }

    /// The string bytes behind one operand word by its domain: a heap
    /// reference reads its own store object, an arena word reads the bump
    /// buffer's range — a truncated range is the tier-1 dispatch's
    /// handle-misuse face.
    fn string_bytes(&self, v: &Value) -> Result<Vec<u8>, Trap> {
        match v {
            Value::Ref(id) => match self.heap.get(*id) {
                Some(Obj::Str(text)) => Ok(text.as_bytes().to_vec()),
                _ => Err(Trap::Type),
            },
            Value::Arena { at, len } => {
                let end = at.checked_add(*len).ok_or(Trap::ArenaHandle)?;
                if end > self.arena.len() {
                    return Err(Trap::ArenaHandle);
                }
                Ok(self.arena[*at..end].to_vec())
            },
            _ => Err(Trap::Type),
        }
    }

    /// Executes one non-effect instruction.
    fn step(
        &mut self,
        inst: &Ins,
        frame: &mut Frame,
        module: &LoweredModule,
    ) -> Result<Flow, Trap> {
        match inst {
            Ins::LoadI64 { dst, imm } => {
                frame.vals[dst.index()] = Some(Value::I64(*imm));
            },
            Ins::LoadF64 { dst, imm } => {
                frame.vals[dst.index()] = Some(Value::F64(*imm));
            },
            Ins::LoadBool { dst, imm } => {
                frame.vals[dst.index()] = Some(Value::Bool(*imm));
            },
            Ins::LoadZero { dst } => {
                // the frame-entry zero word: the value stack's grow default
                // (a zero i64 whatever the slot's kind reads it as)
                frame.vals[dst.index()] = Some(Value::I64(0));
            },
            Ins::LoadFunc { dst, func } => {
                // the minted callable word: the module's function at this
                // table index (the CALLS seam resolves its target from it)
                frame.vals[dst.index()] = Some(Value::Fn(*func));
            },
            // the claim is the writer's call choice; the reader's heap interns
            // one object per content for either shape
            Ins::LoadStr {
                dst,
                pool,
                claim: _,
                pc: _,
            } => {
                // the operand names the version-wide pool, the merged
                // table the string loads' rebased operands index
                let ds_jit::PoolConst::Str(text) = &module.pool[*pool as usize] else {
                    return Err(Trap::Type);
                };
                let id = if let Some(&id) = self.interns.get(text) {
                    id
                } else {
                    let id = self.heap.len();
                    self.heap.push(Obj::Str(text.clone()));
                    self.interns.insert(text.clone(), id);
                    id
                };
                frame.vals[dst.index()] = Some(Value::Ref(id));
            },
            Ins::Binary {
                dst,
                op,
                lhs,
                rhs,
                pc: _,
            } => {
                let x = frame.reg(*lhs);
                let y = frame.reg(*rhs);
                let v = self.binary(*op, x, y)?;
                frame.vals[dst.index()] = Some(v);
            },
            Ins::Cvt {
                dst,
                op,
                src,
                pc: _,
            } => {
                let x = frame.reg(*src);
                let v = match (op, x) {
                    #[allow(clippy::cast_precision_loss)]
                    (Cvt::I2F, Value::I64(x)) => Value::F64(x as f64),
                    (Cvt::F2I, Value::F64(x)) => {
                        // the tier-1 predicate: NaN and the magnitudes at or
                        // past 2^63 trap; -2^63 itself converts
                        const EDGE: f64 = 9_223_372_036_854_775_808.0;
                        if x.is_nan() || x >= EDGE || x < -EDGE {
                            return Err(Trap::CvtRange);
                        }
                        #[allow(clippy::cast_possible_truncation)]
                        Value::I64(x as i64)
                    },
                    _ => return Err(Trap::Type),
                };
                frame.vals[dst.index()] = Some(v);
            },
            Ins::TagTest { dst, src, tag } => {
                let word = frame.reg(*src);
                let Value::Tag(word) = word else {
                    return Err(Trap::Type);
                };
                frame.vals[dst.index()] = Some(Value::Bool(word == *tag));
            },
            Ins::TagTestNot { dst, src, tag } => {
                let word = frame.reg(*src);
                let Value::Tag(word) = word else {
                    return Err(Trap::Type);
                };
                frame.vals[dst.index()] = Some(Value::Bool(word != *tag));
            },
            Ins::TagNew { dst, tag } => {
                frame.vals[dst.index()] = Some(Value::Tag(*tag));
            },
            Ins::Call {
                dst, callee, args, ..
            } => {
                let answer = self.dispatch(*callee, args, &[], frame, module)?;
                let Answer::One(v) = answer else {
                    return Err(Trap::Type);
                };
                frame.vals[dst.index()] = Some(v);
            },
            Ins::CallSpan {
                dsts, callee, args, ..
            } => {
                let words = match self.dispatch(*callee, args, &[], frame, module)? {
                    Answer::One(v) => vec![v],
                    Answer::Span(words) => words,
                };
                if words.len() != dsts.len() {
                    return Err(Trap::Type);
                }
                for (dst, v) in dsts.iter().zip(words) {
                    frame.vals[dst.index()] = Some(v);
                }
            },
            Ins::CallGeneric {
                dsts,
                callee,
                args,
                evidence,
                ..
            } => {
                let words = match self.dispatch(*callee, args, evidence, frame, module)? {
                    // a user generic body's RET answers one word through the
                    // same generic instruction
                    Answer::One(v) => vec![v],
                    Answer::Span(words) => words,
                };
                if words.len() != dsts.len() {
                    return Err(Trap::Type);
                }
                for (dst, v) in dsts.iter().zip(words) {
                    frame.vals[dst.index()] = Some(v);
                }
            },
            // the dynamic callable-call: the callee register holds the
            // word's table index (the reader's frames carry no closures,
            // so the Ref half of the dispatch stays the real-VM legs'
            // face), driven like the plain call its minted shape answers
            Ins::Calls {
                callee, args, dsts, ..
            } => {
                let Value::Fn(index) = frame.reg(*callee) else {
                    return Err(Trap::Type);
                };
                let mut arg_words: Vec<Value> = Vec::with_capacity(args.len());
                for v in args {
                    arg_words.push(frame.reg(*v));
                }
                let callee_fn = module
                    .function(usize::try_from(index).expect("index"))
                    .ok_or(Trap::UnknownNative)?;
                if arg_words.len() != callee_fn.params_len {
                    return Err(Trap::Arity);
                }
                let words = match self.drive_callee(module, index, &arg_words)? {
                    Answer::One(v) => vec![v],
                    Answer::Span(words) => words,
                };
                if words.len() != dsts.len() {
                    return Err(Trap::Type);
                }
                for (dst, v) in dsts.iter().zip(words) {
                    frame.vals[dst.index()] = Some(v);
                }
            },
            // the loop-head mark: the cursor is the bump position, the
            // i64 spelling tier 1's mark word carries
            Ins::ArenaMark { dst, .. } => {
                let cursor = Value::I64(
                    i64::try_from(self.arena.len()).expect("the bump buffer fits an i64"),
                );
                frame.vals[dst.index()] = Some(cursor);
            },
            // the back-edge restore: the buffer rewinds to the cursor, and
            // every handle naming a truncated range traps at its read —
            // the reclamation is the whole op
            Ins::ArenaRestore { src, .. } => {
                let Value::I64(cursor) = frame.reg(*src) else {
                    return Err(Trap::Type);
                };
                let Ok(at) = usize::try_from(cursor) else {
                    return Err(Trap::ArenaHandle);
                };
                if at > self.arena.len() {
                    return Err(Trap::ArenaHandle);
                }
                self.arena.truncate(at);
            },
            // the designated temporary: the operands' bytes joined into
            // the bump buffer across both string domains, the range
            // handle the answer — countless, so no claim work
            Ins::ArenaConcat { dst, lhs, rhs, .. } => {
                let x = frame.reg(*lhs);
                let y = frame.reg(*rhs);
                let xb = self.string_bytes(&x)?;
                let yb = self.string_bytes(&y)?;
                let total = xb.len().checked_add(yb.len()).ok_or(Trap::ArenaExhausted)?;
                let at = self.arena.len();
                self.arena.extend_from_slice(&xb);
                self.arena.extend_from_slice(&yb);
                frame.vals[dst.index()] = Some(Value::Arena { at, len: total });
            },
            // the closure construction stays off the SSA leg: its
            // fixtures answer scalars only, the construction riding the
            // real-VM pair legs
            Ins::ClosureNew { .. } => return Err(Trap::Type),
            // ordered effects the walk skips: a placed RC word (the
            // dup/drop balance) and the error trace mark (the ring record
            // is tier-1 state)
            Ins::Rc { .. } | Ins::ErrMark => {},
        }
        Ok(Flow::Next)
    }

    fn binary(&mut self, op: Bin, x: Value, y: Value) -> Result<Value, Trap> {
        match op {
            Bin::AddI64 => int2(x, y, |a, b| a.checked_add(b).ok_or(Trap::Overflow)),
            Bin::SubI64 => int2(x, y, |a, b| a.checked_sub(b).ok_or(Trap::Overflow)),
            Bin::MulI64 => int2(x, y, |a, b| a.checked_mul(b).ok_or(Trap::Overflow)),
            Bin::DivI64 => int2(x, y, |a, b| {
                if b == 0 {
                    Err(Trap::DivideByZero)
                } else {
                    a.checked_div(b).ok_or(Trap::Overflow)
                }
            }),
            Bin::ModI64 => int2(x, y, |a, b| {
                if b == 0 {
                    Err(Trap::DivideByZero)
                } else {
                    a.checked_rem(b).ok_or(Trap::Overflow)
                }
            }),
            Bin::WrapAddI64 => int2(x, y, |a, b| Ok(a.wrapping_add(b))),
            Bin::WrapSubI64 => int2(x, y, |a, b| Ok(a.wrapping_sub(b))),
            Bin::WrapMulI64 => int2(x, y, |a, b| Ok(a.wrapping_mul(b))),
            Bin::ShlI64 => int2(x, y, |a, b| {
                let shift = u32::try_from(b)
                    .ok()
                    .filter(|&s| s < 64)
                    .ok_or(Trap::ShiftRange)?;
                Ok(a << shift)
            }),
            Bin::ShrI64 => int2(x, y, |a, b| {
                let shift = u32::try_from(b)
                    .ok()
                    .filter(|&s| s < 64)
                    .ok_or(Trap::ShiftRange)?;
                Ok(a >> shift)
            }),
            Bin::BitAndI64 => int2(x, y, |a, b| Ok(a & b)),
            Bin::BitXorI64 => int2(x, y, |a, b| Ok(a ^ b)),
            Bin::BitOrI64 => int2(x, y, |a, b| Ok(a | b)),
            Bin::AddF64 => float2(x, y, |a, b| a + b),
            Bin::SubF64 => float2(x, y, |a, b| a - b),
            Bin::MulF64 => float2(x, y, |a, b| a * b),
            Bin::DivF64 => float2(x, y, |a, b| a / b),
            Bin::EqI64 => icmp(x, y, |a, b| a == b),
            Bin::NeqI64 => icmp(x, y, |a, b| a != b),
            Bin::LtI64 => icmp(x, y, |a, b| a < b),
            Bin::GeI64 => icmp(x, y, |a, b| a >= b),
            Bin::LeI64 => icmp(x, y, |a, b| a <= b),
            Bin::GtI64 => icmp(x, y, |a, b| a > b),
            Bin::EqF64 => float_bits(x, y, |a, b| a.to_bits() == b.to_bits()),
            Bin::NeqF64 => float_bits(x, y, |a, b| a.to_bits() != b.to_bits()),
            Bin::LtF64 => float_cmp(x, y, |a, b| a < b),
            Bin::GeF64 => float_cmp(x, y, |a, b| a >= b),
            Bin::LeF64 => float_cmp(x, y, |a, b| a <= b),
            Bin::GtF64 => float_cmp(x, y, |a, b| a > b),
            Bin::EqBool => Ok(Value::Bool(x == y)),
            Bin::NeqBool => Ok(Value::Bool(x != y)),
            Bin::StrCat => {
                let xb = self.string_bytes(&x)?;
                let yb = self.string_bytes(&y)?;
                let joined = String::from_utf8([xb, yb].concat()).map_err(|_| Trap::Type)?;
                Ok(self.alloc(Obj::Str(joined)))
            },
            Bin::EqStr | Bin::NeqStr => {
                let (xb, yb) = (self.string_bytes(&x)?, self.string_bytes(&y)?);
                let hit = x == y || xb == yb;
                Ok(Value::Bool(if op == Bin::EqStr { hit } else { !hit }))
            },
        }
    }

    /// Dispatches one call: a uop function of the module, or a modeled
    /// builtin row. `evidence` is empty for the plain forms.
    fn dispatch(
        &mut self,
        callee: Callee,
        args: &[Vreg],
        evidence: &[Vreg],
        frame: &Frame,
        module: &LoweredModule,
    ) -> Result<Answer, Trap> {
        let mut arg_words: Vec<Value> = Vec::with_capacity(args.len());
        for v in args {
            arg_words.push(frame.reg(*v));
        }
        match callee {
            Callee::Uop(index) => {
                let callee_fn = module
                    .function(usize::try_from(index).expect("index"))
                    .ok_or(Trap::UnknownNative)?;
                if evidence.is_empty() {
                    if arg_words.len() != callee_fn.params_len {
                        return Err(Trap::Arity);
                    }
                    return self.drive_callee(module, index, &arg_words);
                }
                // a user generic body: the evidence words are the callee's
                // trailing parameter slots
                for v in evidence {
                    arg_words.push(frame.reg(*v));
                }
                if arg_words.len() != callee_fn.params_len {
                    return Err(Trap::Arity);
                }
                self.drive_callee(module, index, &arg_words)
            },
            Callee::Native(index) => self.native(index, &arg_words),
            Callee::Platform(index) => self.platform(index, &arg_words),
            Callee::GenericNative(index) => {
                let ev_words: Vec<Value> = {
                    let mut words = Vec::with_capacity(evidence.len());
                    for v in evidence {
                        words.push(frame.reg(*v));
                    }
                    words
                };
                self.generic_native(index, &arg_words, &ev_words)
            },
        }
    }

    /// Drives a uop callee as a nested activation of the same machine.
    fn drive_callee(
        &mut self,
        module: &LoweredModule,
        index: u32,
        args: &[Value],
    ) -> Result<Answer, Trap> {
        let callee_fn = module
            .function(usize::try_from(index).expect("index"))
            .ok_or(Trap::UnknownNative)?;
        let mut frame = Frame::entry(callee_fn, args)?;
        loop {
            match self.advance(&mut frame, module)? {
                Flow::Next => {},
                Flow::Return(answer) => return Ok(answer),
                Flow::Halt(word) => return Ok(Answer::One(word)),
            }
        }
    }

    /// The modeled builtin natives: the list and map basics the fixtures
    /// use, the checked reads answering the ok/none span shape.
    fn native(&mut self, index: u32, args: &[Value]) -> Result<Answer, Trap> {
        match index {
            rows::LIST_NEW => Ok(Answer::One(self.alloc(Obj::List(Vec::new())))),
            rows::LIST_PUSH => {
                let receiver = args[0].clone();
                let elems = args[1..].to_vec();
                match Self::obj_mut(&mut self.heap, &receiver)? {
                    Obj::List(xs) => xs.extend(elems),
                    Obj::Str(_) | Obj::Map(_) | Obj::Bytes(_) => return Err(Trap::Type),
                }
                // the receiver's word is the answer (the fixture discipline
                // keeps every list single-owner)
                Ok(Answer::One(receiver))
            },
            rows::MAP_NEW => Ok(Answer::One(self.alloc(Obj::Map(Vec::new())))),
            rows::MAP_SET => {
                let key = args[1].clone();
                let value = args[2..].to_vec();
                let receiver = args[0].clone();
                match Self::obj_mut(&mut self.heap, &receiver)? {
                    Obj::Map(rows) => {
                        // first-store order; a re-store replaces in place
                        match rows.iter_mut().find(|(k, _)| *k == key) {
                            Some(row) => row.1 = value,
                            None => rows.push((key, value)),
                        }
                    },
                    Obj::Str(_) | Obj::List(_) | Obj::Bytes(_) => return Err(Trap::Type),
                }
                Ok(Answer::One(receiver))
            },
            rows::MAP_CONTAINS => {
                let key = args[1].clone();
                let hit = match Self::obj(&self.heap, &args[0])? {
                    Obj::Map(rows) => rows.iter().any(|(k, _)| *k == key),
                    Obj::Str(_) | Obj::List(_) | Obj::Bytes(_) => return Err(Trap::Type),
                };
                Ok(Answer::One(Value::Bool(hit)))
            },
            // the str rows: the checked reads answering the ok/none span,
            // the parse its ok/parse_err span, the split and the
            // replacement one word — the same surfaces the builtin
            // bodies serve, over the model heap's own strings
            rows::STR_BYTE_LEN => {
                let Obj::Str(text) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(Value::I64(
                    i64::try_from(text.len()).map_err(|_| Trap::Overflow)?,
                )))
            },
            rows::SUBSTRING => {
                let Value::I64(start) = args[1] else {
                    return Err(Trap::Type);
                };
                let Value::I64(end) = args[2] else {
                    return Err(Trap::Type);
                };
                let Obj::Str(text) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                let chars: Vec<char> = text.chars().collect();
                let n = i64::try_from(chars.len()).map_err(|_| Trap::Overflow)?;
                if !(0 <= start && start <= end && end <= n) {
                    return Ok(Answer::Span(vec![
                        Value::Tag(PLATFORM_NONE),
                        Value::I64(start),
                    ]));
                }
                let part: String = chars[usize::try_from(start).map_err(|_| Trap::Type)?
                    ..usize::try_from(end).map_err(|_| Trap::Type)?]
                    .iter()
                    .collect();
                Ok(Answer::Span(vec![
                    Value::Tag(PLATFORM_IO_OK),
                    self.alloc(Obj::Str(part)),
                ]))
            },
            rows::PARSE_INT => {
                let Obj::Str(text) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                Ok(match text.parse::<i64>() {
                    Ok(v) => Answer::Span(vec![Value::Tag(PLATFORM_IO_OK), Value::I64(v)]),
                    Err(_) => Answer::Span(vec![
                        Value::Tag(PLATFORM_PARSE_ERR),
                        Value::I64(int_stop(text.as_str())),
                    ]),
                })
            },
            rows::CHAR_AT => {
                let Value::I64(index) = args[1] else {
                    return Err(Trap::Type);
                };
                let Obj::Str(text) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                let chars: Vec<char> = text.chars().collect();
                if index < 0 || usize::try_from(index).unwrap_or(usize::MAX) >= chars.len() {
                    return Ok(Answer::Span(vec![
                        Value::Tag(PLATFORM_NONE),
                        Value::I64(index),
                    ]));
                }
                let code = i64::from(u32::from(
                    chars[usize::try_from(index).map_err(|_| Trap::Type)?],
                ));
                Ok(Answer::Span(vec![
                    Value::Tag(PLATFORM_IO_OK),
                    Value::I64(code),
                ]))
            },
            rows::INDEX_OF => {
                let Obj::Str(needle) = Self::obj(&self.heap, &args[1])? else {
                    return Err(Trap::Type);
                };
                let Obj::Str(haystack) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                Ok(match haystack.find(needle.as_str()) {
                    Some(byte) => Answer::Span(vec![
                        Value::Tag(PLATFORM_IO_OK),
                        Value::I64(
                            i64::try_from(haystack[..byte].chars().count())
                                .map_err(|_| Trap::Overflow)?,
                        ),
                    ]),
                    None => Answer::Span(vec![Value::Tag(PLATFORM_NONE), Value::I64(0)]),
                })
            },
            rows::REPLACE => {
                let Obj::Str(needle) = Self::obj(&self.heap, &args[1])? else {
                    return Err(Trap::Type);
                };
                let Obj::Str(with) = Self::obj(&self.heap, &args[2])? else {
                    return Err(Trap::Type);
                };
                let Obj::Str(haystack) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(self.alloc(Obj::Str(
                    haystack.replace(needle.as_str(), with.as_str()),
                ))))
            },
            rows::SPLIT => {
                // the separator union's staged span: exactly one region
                // word holds each kind (the text Ref and the code point
                // I64, either order), the char member's own tag id
                // trailing — the model reads the live member the way the
                // builtin body does
                let (text_at, code) = match (&args[2], &args[3]) {
                    (Value::Ref(_), Value::I64(code)) => (2, *code),
                    (Value::I64(code), Value::Ref(_)) => (3, *code),
                    _ => return Err(Trap::Type),
                };
                let Value::I64(char_tag) = args[4] else {
                    return Err(Trap::Type);
                };
                #[allow(clippy::match_like_matches_macro)]
                let is_char = match &args[1] {
                    Value::Tag(tag) => i64::from(*tag) == char_tag,
                    _ => false,
                };
                let Obj::Str(borrowed) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                let text = borrowed.clone();
                let sep: String = if is_char {
                    char::from_u32(u32::try_from(code).map_err(|_| Trap::Type)?)
                        .ok_or(Trap::Type)?
                        .to_string()
                } else {
                    let Obj::Str(sep) = Self::obj(&self.heap, &args[text_at])? else {
                        return Err(Trap::Type);
                    };
                    sep.clone()
                };
                let parts: Vec<Value> = if sep.is_empty() {
                    // the empty separator splits per char
                    text.chars()
                        .map(|c| self.alloc(Obj::Str(c.to_string())))
                        .collect()
                } else {
                    text.split(sep.as_str())
                        .map(|part| self.alloc(Obj::Str(part.to_owned())))
                        .collect()
                };
                Ok(Answer::One(self.alloc(Obj::List(parts))))
            },
            _ => self.world_native(index, args),
        }
    }

    /// The world-op slice's modeled native rows: the compare and hash
    /// families, the trim/case pair, the width bridges, the bytes
    /// family, the utf8 bridges, and the bare trap row — the builtin
    /// bodies' own answers over the model heap.
    fn world_native(&mut self, index: u32, args: &[Value]) -> Result<Answer, Trap> {
        match index {
            rows::TO_LOWER => {
                let Obj::Str(text) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(self.alloc(Obj::Str(text.to_lowercase()))))
            },
            rows::TRIM => {
                let Obj::Str(text) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(self.alloc(Obj::Str(text.trim().to_owned()))))
            },
            rows::TOTAL_COMPARE => {
                let (Value::F64(a), Value::F64(b)) = (args[0].clone(), args[1].clone()) else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(Value::I64(order_word(a.total_cmp(&b)))))
            },
            rows::STR_COMPARE => {
                let Obj::Str(a) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                let Obj::Str(b) = Self::obj(&self.heap, &args[1])? else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(Value::I64(
                    match a.as_bytes().cmp(b.as_bytes()) {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    },
                )))
            },
            rows::CHAR_COMPARE | rows::BYTE_COMPARE => {
                let (Value::I64(a), Value::I64(b)) = (args[0].clone(), args[1].clone()) else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(Value::I64(match a.cmp(&b) {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                })))
            },
            rows::STR_HASH => {
                let Obj::Str(text) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(Value::I64(fnv1a(text.as_bytes()))))
            },
            rows::FLOAT_HASH => {
                let Value::F64(f) = args[0].clone() else {
                    return Err(Trap::Type);
                };
                // the fold: -0.0 shares +0.0's bits and every NaN payload
                // the one canonical NaN's
                let canonical = if f.is_nan() {
                    f64::NAN
                } else if f == 0.0 {
                    0.0
                } else {
                    f
                };
                Ok(Answer::One(Value::I64(fnv1a(
                    &canonical.to_bits().to_le_bytes(),
                ))))
            },
            rows::CHAR_HASH => {
                let Value::I64(code) = args[0].clone() else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(Value::I64(
                    match char::from_u32(u32::try_from(code).unwrap_or(u32::MAX)) {
                        Some(c) => {
                            let mut buf = [0u8; 4];
                            fnv1a(c.encode_utf8(&mut buf).as_bytes())
                        },
                        None => fnv1a(&code.to_le_bytes()),
                    },
                )))
            },
            // the width bridges: the checked constructions answer the
            // ok/none span, the plain reads hand the integer straight
            // back
            rows::CHAR_OF => {
                let Value::I64(code) = args[0].clone() else {
                    return Err(Trap::Type);
                };
                let hit = u32::try_from(code).ok().and_then(char::from_u32).is_some();
                Ok(Answer::Span(vec![
                    Value::Tag(if hit { PLATFORM_IO_OK } else { PLATFORM_NONE }),
                    Value::I64(code),
                ]))
            },
            rows::BYTE_OF => {
                let Value::I64(n) = args[0].clone() else {
                    return Err(Trap::Type);
                };
                let hit = u8::try_from(n).is_ok();
                Ok(Answer::Span(vec![
                    Value::Tag(if hit { PLATFORM_IO_OK } else { PLATFORM_NONE }),
                    Value::I64(n),
                ]))
            },
            rows::U32_OF => {
                let Value::I64(n) = args[0].clone() else {
                    return Err(Trap::Type);
                };
                let hit = u32::try_from(n).is_ok();
                Ok(Answer::Span(vec![
                    Value::Tag(if hit { PLATFORM_IO_OK } else { PLATFORM_NONE }),
                    Value::I64(n),
                ]))
            },
            rows::CODE_OF | rows::INT_OF_BYTE | rows::INT_OF_U32 => {
                let Value::I64(n) = args[0].clone() else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(Value::I64(n)))
            },
            // the bytes family: the byte string's own construction and
            // read seams over the model heap's counted payloads
            rows::BYTES_OF => {
                let elems = match Self::obj(&self.heap, &args[0])? {
                    Obj::List(elems) => elems.clone(),
                    _ => return Err(Trap::Type),
                };
                let mut payload = Vec::with_capacity(elems.len());
                for word in elems {
                    let Value::I64(byte) = word else {
                        return Err(Trap::Type);
                    };
                    let byte = u8::try_from(byte).map_err(|_| Trap::Type)?;
                    payload.push(byte);
                }
                Ok(Answer::One(
                    self.alloc(Obj::Bytes(payload.into_boxed_slice())),
                ))
            },
            rows::BYTE_LIST => {
                let payload = Self::bytes(&self.heap, &args[0])?.to_vec();
                let elems: Vec<Value> = payload
                    .iter()
                    .map(|byte| Value::I64(i64::from(*byte)))
                    .collect();
                Ok(Answer::One(self.alloc(Obj::List(elems))))
            },
            rows::BYTE_AT => {
                let payload = Self::bytes(&self.heap, &args[0])?.to_vec();
                let Value::I64(index) = args[1].clone() else {
                    return Err(Trap::Type);
                };
                let hit = usize::try_from(index)
                    .ok()
                    .filter(|&at| at < payload.len())
                    .map(|at| i64::from(payload[at]));
                Ok(Answer::Span(match hit {
                    Some(byte) => vec![Value::Tag(PLATFORM_IO_OK), Value::I64(byte)],
                    None => vec![Value::Tag(PLATFORM_NONE), Value::I64(index)],
                }))
            },
            rows::BYTES_COMPARE => {
                let a = Self::bytes(&self.heap, &args[0])?;
                let b = Self::bytes(&self.heap, &args[1])?;
                Ok(Answer::One(Value::I64(match a.cmp(b) {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                })))
            },
            rows::BYTES_HASH => {
                let payload = Self::bytes(&self.heap, &args[0])?;
                Ok(Answer::One(Value::I64(fnv1a(payload))))
            },
            rows::BYTES_CONCAT => {
                let a = Self::bytes(&self.heap, &args[0])?.to_vec();
                let b = Self::bytes(&self.heap, &args[1])?.to_vec();
                let mut joined = a;
                joined.extend_from_slice(&b);
                Ok(Answer::One(
                    self.alloc(Obj::Bytes(joined.into_boxed_slice())),
                ))
            },
            rows::BYTES_INDEX_OF => {
                let haystack = Self::bytes(&self.heap, &args[0])?.to_vec();
                let needle = Self::bytes(&self.heap, &args[1])?.to_vec();
                let at = if needle.is_empty() {
                    Some(0)
                } else {
                    haystack.windows(needle.len()).position(|w| w == needle)
                };
                Ok(Answer::Span(match at {
                    Some(at) => vec![
                        Value::Tag(PLATFORM_IO_OK),
                        Value::I64(i64::try_from(at).map_err(|_| Trap::Overflow)?),
                    ],
                    None => vec![Value::Tag(PLATFORM_NONE), Value::I64(0)],
                }))
            },
            rows::BYTES_JOIN => {
                let elems = match Self::obj(&self.heap, &args[0])? {
                    Obj::List(elems) => elems.clone(),
                    _ => return Err(Trap::Type),
                };
                let mut joined = Vec::new();
                for part in elems {
                    joined.extend_from_slice(Self::bytes(&self.heap, &part)?);
                }
                Ok(Answer::One(
                    self.alloc(Obj::Bytes(joined.into_boxed_slice())),
                ))
            },
            rows::UTF8_ENCODE => {
                let Obj::Str(text) = Self::obj(&self.heap, &args[0])? else {
                    return Err(Trap::Type);
                };
                Ok(Answer::One(self.alloc(Obj::Bytes(
                    text.as_bytes().to_vec().into_boxed_slice(),
                ))))
            },
            rows::UTF8_DECODE => {
                let payload = Self::bytes(&self.heap, &args[0])?.to_vec();
                Ok(match String::from_utf8(payload) {
                    Ok(text) => {
                        Answer::Span(vec![Value::Tag(PLATFORM_IO_OK), self.alloc(Obj::Str(text))])
                    },
                    Err(_) => Answer::Span(vec![
                        Value::Tag(PLATFORM_UTF8_ERR),
                        self.alloc(Obj::Str("invalid utf-8 payload".to_owned())),
                    ]),
                })
            },
            // the bare trap row: the native never answers
            rows::TRAP => Err(Trap::Die),
            _ => Err(Trap::UnknownNative),
        }
    }

    /// The CALLG rows: the length bodies per their evidence instances, and
    /// the checked reads answering the ok/none span shape.
    /// The modeled platform rows: the console pair, the tail transfers'
    /// seam. `println` appends the line to the captured stream, `print`
    /// the text alone, and both answer the unit word — the same i64 the
    /// installed platform's console bodies answer.
    fn platform(&mut self, index: u32, args: &[Value]) -> Result<Answer, Trap> {
        match index {
            OP_PRINTLN | OP_PRINT => {
                let text = self.string_bytes(args.first().ok_or(Trap::Arity)?)?;
                self.printed.extend_from_slice(&text);
                if index == OP_PRINTLN {
                    self.printed.push(b'\n');
                }
                Ok(Answer::One(Value::I64(0)))
            },
            _ => Err(Trap::UnknownNative),
        }
    }

    fn generic_native(
        &mut self,
        index: u32,
        args: &[Value],
        _evidence: &[Value],
    ) -> Result<Answer, Trap> {
        match index {
            rows::COLL_LEN | rows::LIST_LEN | rows::MAP_LEN => {
                let n = match Self::obj(&self.heap, &args[0])? {
                    Obj::List(xs) => xs.len(),
                    Obj::Map(rows) => rows.len(),
                    Obj::Str(_) | Obj::Bytes(_) => return Err(Trap::Type),
                };
                let n = i64::try_from(n).map_err(|_| Trap::Overflow)?;
                Ok(Answer::One(Value::I64(n)))
            },
            rows::LIST_GET => {
                let Value::I64(at) = args[1] else {
                    return Err(Trap::Type);
                };
                let hit = match Self::obj(&self.heap, &args[0])? {
                    Obj::List(xs) => usize::try_from(at)
                        .ok()
                        .filter(|&a| a < xs.len())
                        .map(|a| xs[a].clone()),
                    Obj::Str(_) | Obj::Map(_) | Obj::Bytes(_) => return Err(Trap::Type),
                };
                Ok(Answer::Span(match hit {
                    Some(word) => vec![Value::Tag(PLATFORM_IO_OK), word],
                    None => vec![Value::Tag(PLATFORM_NONE), Value::I64(at)],
                }))
            },
            rows::MAP_GET => {
                let key = args[1].clone();
                let hit = match Self::obj(&self.heap, &args[0])? {
                    Obj::Map(rows) => rows
                        .iter()
                        .find(|(k, _)| *k == key)
                        .map(|(_, v)| v[0].clone()),
                    Obj::Str(_) | Obj::List(_) | Obj::Bytes(_) => return Err(Trap::Type),
                };
                Ok(Answer::Span(match hit {
                    Some(word) => vec![Value::Tag(PLATFORM_IO_OK), word],
                    None => vec![Value::Tag(PLATFORM_NONE), key],
                }))
            },
            _ => Err(Trap::UnknownNative),
        }
    }
}

impl Default for Machine {
    fn default() -> Self {
        Self::new()
    }
}

/// The position an integer reader gives up at, the builtin body's own
/// rule: the sign passes, the digit run consumes, the stop names the
/// first refused byte (a byte index over ASCII spellings, the position
/// the fixtures' clean digits keep at the text's end).
fn int_stop(text: &str) -> i64 {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
        i += 1;
    }
    let digits = bytes[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return i64::try_from(i).unwrap_or(0);
    }
    i64::try_from(i + digits).unwrap_or(0)
}

/// The hash family's one content-hash scheme: FNV-1a over the bytes,
/// the same pair the builtin bodies fold through.
#[allow(clippy::cast_possible_wrap)]
fn fnv1a(bytes: &[u8]) -> i64 {
    let mut hash = 14_695_981_039_346_656_037u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(1_099_511_628_211);
    }
    hash as i64
}

/// The compare rows' order word: the ordering's own -1/0/1 spelling.
fn order_word(order: std::cmp::Ordering) -> i64 {
    match order {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

fn int2(
    lhs: Value,
    rhs: Value,
    compute: impl FnOnce(i64, i64) -> Result<i64, Trap>,
) -> Result<Value, Trap> {
    let (Value::I64(left), Value::I64(right)) = (lhs, rhs) else {
        return Err(Trap::Type);
    };
    compute(left, right).map(Value::I64)
}

fn icmp(lhs: Value, rhs: Value, compare: impl FnOnce(i64, i64) -> bool) -> Result<Value, Trap> {
    let (Value::I64(left), Value::I64(right)) = (lhs, rhs) else {
        return Err(Trap::Type);
    };
    Ok(Value::Bool(compare(left, right)))
}

fn float2(lhs: Value, rhs: Value, compute: impl FnOnce(f64, f64) -> f64) -> Result<Value, Trap> {
    let (Value::F64(left), Value::F64(right)) = (lhs, rhs) else {
        return Err(Trap::Type);
    };
    Ok(Value::F64(compute(left, right)))
}

fn float_bits(
    lhs: Value,
    rhs: Value,
    compare: impl FnOnce(f64, f64) -> bool,
) -> Result<Value, Trap> {
    let (Value::F64(left), Value::F64(right)) = (lhs, rhs) else {
        return Err(Trap::Type);
    };
    Ok(Value::Bool(compare(left, right)))
}

fn float_cmp(
    lhs: Value,
    rhs: Value,
    compare: impl FnOnce(f64, f64) -> bool,
) -> Result<Value, Trap> {
    let (Value::F64(left), Value::F64(right)) = (lhs, rhs) else {
        return Err(Trap::Type);
    };
    Ok(Value::Bool(compare(left, right)))
}
