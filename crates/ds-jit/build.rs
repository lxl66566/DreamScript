//! The stencil build: compiles the C stencil source, extracts each
//! function's machine code, verifies the compiled shape against the paste
//! contract, and emits the stencil table the word-1 writer pastes from.
//!
//! A target the step cannot verify ships the empty table: the writer then
//! refuses every function and execution stays interpreted. The stencil
//! build is verified for x86-64 Linux, where a failed extraction fails the
//! build: a compiler that stops satisfying the paste contract is a
//! build-host regression, not an unsupported target. Every other target
//! configuration takes the empty-table degradation rather than failing the
//! build. The quarry compile answers to the contract's own flag set alone,
//! deaf to the environment's C flags, its sanitizers, and the rustc codegen
//! flags, so a sanitizer-instrumented world quarries the same bytes a
//! release build ships. The gate below is also the cfg the writer's modules
//! compile under, so one expression names the verified target for both sides.

use std::{env, fmt::Write as _, fs, path::Path};

use object::read::{Object, ObjectSection, ObjectSymbol};

// the gate's decision lives beside the crate's sources so its faces stay
// unit-pinned by the workspace test suite; the build script compiles the
// same module
#[path = "src/stencil_target.rs"]
mod stencil_target;

/// One stencil's extraction contract. `ops` lists the operand roles the C
/// body references, in declaration order; the generated ids and magic
/// constants derive from the same manifest, so the C source and this table
/// cannot drift apart.
struct StencilSpec {
    name: &'static str,
    /// How the compiled function ends, deciding what the paste cuts.
    end: End,
    /// Operand roles, each occupying one hole.
    ops: &'static [&'static str],
    /// Whether the body holds internal branches: a checked stencil reads
    /// its trap edge through them, and the compiler's own branch count is
    /// its layout business, so the shape takes any count at or above one
    /// (a lost check also loses its holes, which the hole count refuses).
    checked: bool,
    /// Whether the body holds an indirect call: a calling stencil joins
    /// the call stencil's exception class — at most one indirect call,
    /// host-stack moves in balanced pairs (or pushes it pops), no
    /// persistent-register clobber past the restore, and relocation-free
    /// bytes. The paste stays stack-neutral: a shim's frame lives below
    /// the host stack pointer at the call site, the budget the
    /// page-to-page call already rides, and the SysV entry invariant
    /// owns the alignment.
    calls: bool,
}

/// The trailing control flow the paste contract accepts.
enum End {
    /// The function ends in `ret`; the paste cuts it (execution falls into
    /// the next stencil).
    CutRet,
    /// The function ends in an indirect jump whose target is a hole.
    Goto,
    /// The function ends in `ret`; the paste keeps it (the exit).
    KeepRet,
}

/// How the paste computes one operand role's value.
#[derive(Clone, Copy)]
enum RoleKind {
    /// A scratch slot index.
    Slot,
    /// A raw immediate word.
    Imm,
    /// An absolute paste address: the taken arm.
    Tgt,
    /// An absolute paste address: the not-taken arm.
    Alt,
}

/// Every operand role, one spelling for the manifest, the generated C
/// header, and the extraction's hole encoding. A role's position is its
/// magic code, so an insert renumbers the C constants and the extraction
/// together.
const OPS: &[(&str, RoleKind)] = &[
    ("IDX", RoleKind::Imm),
    ("SPILL_OFF", RoleKind::Imm),
    ("SRC", RoleKind::Slot),
    ("DST", RoleKind::Slot),
    ("LHS", RoleKind::Slot),
    ("RHS", RoleKind::Slot),
    ("COND", RoleKind::Slot),
    ("TGT", RoleKind::Tgt),
    ("ALT", RoleKind::Alt),
    ("IMM", RoleKind::Imm),
    ("SPILL", RoleKind::Slot),
    ("REGION", RoleKind::Slot),
    ("ANSWER", RoleKind::Slot),
    ("ENTRY", RoleKind::Imm),
    ("DSTOFF", RoleKind::Imm),
    ("BASE", RoleKind::Imm),
    ("PC", RoleKind::Imm),
    ("FN", RoleKind::Imm),
    ("EXIT", RoleKind::Tgt),
    ("LINK", RoleKind::Imm),
    ("CALLER_FN", RoleKind::Slot),
    ("CALLER_PC", RoleKind::Slot),
    ("CTX_DST", RoleKind::Slot),
    ("KIDX", RoleKind::Imm),
    ("SHIM", RoleKind::Imm),
    ("PAYLOAD", RoleKind::Slot),
    // The span call-out's parked window base: the slot the shim reads the
    // staged span from, patched like every slot hole (the addressing's
    // scale is the compiler's own choice, the extraction records it).
    ("SPAN_BASE", RoleKind::Slot),
    // The guarded self-call's pair: the depth bound the gate reads the
    // frame's hop counter against, the hop's two counts (the staged
    // argument copy and the child frame's answer word position, both raw
    // words the patch writes), and the gate's past-the-hop target (the
    // trip arm's answer lands in the destination slot, so it skips the
    // hop paste that the under-bound arm falls into).
    ("OVER", RoleKind::Tgt),
    ("BOUND", RoleKind::Imm),
    ("COUNT", RoleKind::Imm),
    ("ANSWER_AT", RoleKind::Imm),
    // The hop's child boundary mark word: the slot index when the body
    // carries the frame boundary bracket (the hop serves the mark the
    // skipped entry pastes), the u64::MAX sentinel where it does not.
    // Appended past the guarded pair, so every baked offset stays stable.
    ("BOUNDARY", RoleKind::Imm),
    // The back-edge stop door's sampling pair: the door's own position
    // through the observation shim's argument pair, the clean
    // observation's sampling record reading the words the record arm
    // carries. The record arm's PC/FN magics cannot repeat (the
    // extraction matches each role's magic exactly once), so the
    // argument pair holds its own roles. Appended past the boundary
    // word, so every baked offset stays stable.
    ("SAMPLE_PC", RoleKind::Imm),
    ("SAMPLE_FN", RoleKind::Imm),
];

/// The Rust spelling of one operand role: the manifest's spelling with
/// each `_`-separated segment capitalized, so the role table and the paste
/// share one source.
fn role_ident(role: &str) -> String {
    let mut out = String::new();
    for segment in role.split('_') {
        let mut chars = segment.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars.flat_map(char::to_lowercase));
        }
    }
    out
}

/// The C spelling of one trap kind variant: the variant's camel case split
/// into screaming snake, so the header keeps its `TRAP_K_*` names.
fn screaming_snake(name: &str) -> String {
    let mut out = String::new();
    for (at, ch) in name.chars().enumerate() {
        if at > 0 && ch.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(ch.to_ascii_uppercase());
    }
    out
}

/// A role's magic code and hole encoding.
fn operand_role(role: &str) -> Result<(u64, RoleKind), String> {
    let at = OPS
        .iter()
        .position(|(spelling, _)| *spelling == role)
        .ok_or_else(|| format!("the operand role {role} is unknown"))?;
    Ok((at as u64, OPS[at].1))
}

/// The manifest's own contract: a row the extraction or the paste would
/// misread fails the build here, before any compiler's output is
/// consulted. The extraction's shape checks judge the emitted bytes; these
/// judge the table that instructs them.
fn validate_manifest() -> Result<(), String> {
    for (at, spec) in STENCILS.iter().enumerate() {
        if STENCILS[..at].iter().any(|seen| seen.name == spec.name) {
            return Err(format!("the stencil name {} repeats", spec.name));
        }
        for (index, role) in spec.ops.iter().enumerate() {
            let _ = operand_role(role).map_err(|problem| format!("{}: {problem}", spec.name))?;
            if spec.ops[..index].contains(role) {
                return Err(format!(
                    "{}: the operand role {role} repeats, so one magic names two holes",
                    spec.name
                ));
            }
        }
        let target = spec
            .ops
            .iter()
            .filter(|role| matches!(**role, "TGT" | "EXIT"))
            .count();
        let alt = spec.ops.contains(&"ALT");
        match spec.end {
            // a straight-line stencil's paste keeps no jump hole: a body
            // that branches there contradicts the shape it declares
            End::CutRet | End::KeepRet => {
                if target > 0 || alt {
                    return Err(format!(
                        "{}: a straight-line stencil names a jump hole",
                        spec.name
                    ));
                }
            },
            // the paste patches one target hole per arm: the exit or the
            // taken arm, and the conditional transfer's fallthrough
            End::Goto => {
                if target != 1 {
                    return Err(format!(
                        "{}: a goto stencil names one target role",
                        spec.name
                    ));
                }
            },
        }
        // a checked row's trap arm leaves through the exit hole and its
        // clean arm falls through the fallthrough hole; the take shares
        // the shape without reading a trap edge
        if spec.checked && (!spec.ops.contains(&"EXIT") || !alt) {
            return Err(format!(
                "{}: a checked stencil traps through the exit hole and falls through ALT",
                spec.name
            ));
        }
    }
    validate_trap_record()
}

/// The trap record's shape: the generated C header, the generated Rust
/// module, and the writer's slot arithmetic all derive its width from these
/// rows, so a slot added without its width, or two kind codes sharing a
/// word's meaning, corrupts a report silently.
fn validate_trap_record() -> Result<(), String> {
    let mut slots = Vec::new();
    let mut words = None;
    for (name, value) in TRAP_SLOTS {
        if name.ends_with("_SLOT") {
            slots.push(*value);
        } else if *name == "WORDS" {
            words = Some(*value);
        } else {
            return Err(format!("the trap record row {name} names no slot"));
        }
    }
    let words = words.ok_or("the trap record carries its width")?;
    slots.sort_unstable();
    if slots != (0..u64::try_from(slots.len()).expect("a row count fits u64")).collect::<Vec<_>>() {
        return Err("the trap record's slots are not indices from zero".to_owned());
    }
    if words != u64::try_from(slots.len()).expect("a row count fits u64") {
        return Err("the trap record's width disagrees with its slots".to_owned());
    }
    let mut kinds = Vec::new();
    for (at, (name, code)) in TRAP_KINDS.iter().enumerate() {
        if !name.starts_with(|c: char| c.is_ascii_uppercase())
            || !name.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return Err(format!("the trap kind {name} is not a Rust variant name"));
        }
        if TRAP_KINDS[..at].iter().any(|seen| seen.0 == *name) {
            return Err(format!("the trap kind {name} repeats"));
        }
        kinds.push(*code);
    }
    kinds.sort_unstable();
    if kinds.contains(&0) || kinds.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("the trap kind codes are distinct and nonzero".to_owned());
    }
    Ok(())
}

/// The trap record's slot positions, shared by the stencil C, the writer,
/// and the VM call seam: the header carries the C spelling, the generated
/// trap module the Rust one, so the three cannot drift. The record's first
/// three words name the trapping position, the next two the calling page's
/// call site (its row in a trap report), the sixth the callee base a
/// trapped take propagated from (the chain's link), the seventh the
/// per-entry heap context the entering seam stamps, the entry leaves
/// standing, and a page-to-page call forwards, and the eighth the
/// back-edge stop door's tick count: the entry clears it, every pasted
/// back edge increments it, and the threshold hands the edge to the
/// interpreter's own observation.
/// The page's own word span the scratch budget admits past the trap
/// record: sized over the real kernel mains' measured demand (the
/// interpolated loop bodies run about 166 words at the reuse-pooled
/// walk's own worst), the C stencil unit and the generated Rust module
/// both reading this one spelling. The guarded self-call's hop frame
/// and the VM call seam's staged buffer grow with it, and the writer
/// refuses past the same formula.
const PAGE_OWN_WORDS: u64 = 176;

const TRAP_SLOTS: &[(&str, u64)] = &[
    ("KIND_SLOT", 0),
    ("PC_SLOT", 1),
    ("FN_SLOT", 2),
    ("CALLER_FN_SLOT", 3),
    ("CALLER_PC_SLOT", 4),
    ("LINK_SLOT", 5),
    ("CTX_SLOT", 6),
    ("EDGES_SLOT", 7),
    ("WORDS", 8),
];

/// The trap kind codes, one `TrapKind` variant per row: the generated enum
/// makes the VM seam's kind-to-trap map exhaustive, so a new kind fails the
/// seam's build instead of reaching a wildcard at runtime. The C define
/// derives from the variant name (`DivideByZero` spells
/// `TRAP_K_DIVIDE_BY_ZERO`).
/// The heap shims' failure codes ride the same record: a shim answers its
/// kind with the payload in the answer word, the calling stencil writes
/// the record, and the VM seam's kind-to-trap map stays exhaustive.
const TRAP_KINDS: &[(&str, u64)] = &[
    ("DivideByZero", 1),
    ("IntegerOverflow", 2),
    ("OversizedShift", 3),
    ("CvtOutOfRange", 4),
    ("PoolKind", 5),
    ("UnknownObject", 6),
    ("StopInterrupt", 7),
    ("StopOutOfFuel", 8),
    ("StopOutOfHeap", 9),
    ("StopCargoPark", 10),
    ("StopCancelCut", 11),
    ("StopTeardownRefused", 12),
    // The generic call-out's honest surfaces: a claimed container refusing
    // the copy its producer body makes, and a corrupted evidence word.
    // Each payload is one word riding the record the seam maps.
    ("ClaimCopy", 13),
    ("UnknownInstance", 14),
    // The callable generic rows' honest trap: the hosted drive refused or
    // the user body trapped. Zero payload on the record — the full trap
    // and the kept reentry rows ride the VM slot the shim stashed, which
    // the seam reads and clears.
    ("HostedTrap", 15),
    // The arena bracket trio's honest surfaces: a packed-handle field
    // filling at the mark, the concat, or the restore's pack, and a
    // cursor naming memory the arena cannot serve or rewind to. Each
    // payload one word: the field's code, the misuse class's code.
    ("ArenaExhausted", 16),
    ("ArenaHandle", 17),
    // The mixed-domain concatenation's corrupted-content tripwire: every
    // string source is UTF-8 by construction, so only hand-corrupted
    // bytes can reach it. Zero payload.
    ("Utf8Content", 18),
    // The closure construction's capture-block tripwire: a staged
    // deinit-carrying capture whose trailing stamp the strip cannot
    // decode. Zero payload — the strip answers none.
    ("MalformedHookStamp", 19),
    // The covered platform rows' sink-write failure: the console pair's
    // one honest-input trap beside the corrupted-receiver one. Zero
    // payload — the record's one word cannot spell an io error's own
    // kind, so the variant alone crosses and the payload reads zero.
    ("OutputWrite", 20),
    // The dev host's suspension request the back-edge door observes: the
    // door shim answers the kind, the stop-door paste forwards it through
    // the record, and the VM seam maps it to the ride-end park the
    // calling arm answers. Zero payload — the park names the door's own
    // pc and fn.
    ("StopSuspendPark", 21),
    // The fires door's refused drain: a queued hook fired at the call
    // boundary refused (parked, died, trapped) or a held count released
    // corrupt. Zero payload — the full trap rides the VM slot the door
    // shim stashed, which the seam reads and clears, the hosted-trap
    // face's own spelling.
    ("FiresTrap", 22),
    // The back-edge door's fair OSR exit: the eligibility-gated turn
    // ceiling of an entry-seam page. The door shim answers the kind only
    // for the entered function's own back edges (the OSR-armed shim and
    // the marked function, both stamped by the entry seams), the ride
    // ending at the door's own back edge with the live set spilled to
    // the standing frame — the resume is mid-body interpreted, never a
    // whole-body restart (the level-based wait would re-bite it).
    // Zero payload — the park names the door's own pc and fn.
    ("StopFairOsr", 23),
];

/// The hole immediate a magic occupies: distinct high bits per stencil so
/// no address-difference folding applies inside one function.
const fn magic(stencil: u64, op: u64) -> u64 {
    0x6a00_0000_0000_0000 | (stencil << 48) | (op << 40) | 0x51
}

const STENCILS: &[StencilSpec] = &[
    StencilSpec {
        name: "entry",
        end: End::CutRet,
        ops: &[],
        checked: false,
        calls: false,
    },
    // One tail transfer's elision: the frame's own count grows by the hop.
    // The transfer is the pasted jump that follows its site.
    StencilSpec {
        name: "tail_count",
        end: End::CutRet,
        ops: &[],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "move",
        end: End::CutRet,
        ops: &["DST", "LHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "load_i64",
        end: End::CutRet,
        ops: &["DST", "IMM"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "load_f64",
        end: End::CutRet,
        ops: &["DST", "IMM"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "load_bool",
        end: End::CutRet,
        ops: &["DST", "IMM"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "load_zero",
        end: End::CutRet,
        ops: &["DST", "IMM"],
        checked: false,
        calls: false,
    },
    // Tag construction: the discriminant word is a scalar, so the stencil
    // reaches no heap and no fiber.
    StencilSpec {
        name: "tag_new",
        end: End::CutRet,
        ops: &["DST", "IMM"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "wrap_add",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "wrap_sub",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "wrap_mul",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "bit_and",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "bit_xor",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "bit_or",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "fadd",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "fsub",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "fmul",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "fdiv",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "eq_i64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "neq_i64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "lt_i64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "le_i64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "gt_i64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "ge_i64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "eq_f64_bits",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "neq_f64_bits",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "lt_f64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "le_f64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "gt_f64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "ge_f64",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "eq_bool",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "neq_bool",
        end: End::CutRet,
        ops: &["DST", "LHS", "RHS"],
        checked: false,
        calls: false,
    },
    // The tag tests: the discriminant word against the case's tag.
    StencilSpec {
        name: "tag_test",
        end: End::CutRet,
        ops: &["DST", "LHS", "IMM"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "tag_test_not",
        end: End::CutRet,
        ops: &["DST", "LHS", "IMM"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "i2f",
        end: End::CutRet,
        ops: &["DST", "LHS"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "jmp",
        end: End::Goto,
        ops: &["TGT"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "jmpif",
        end: End::Goto,
        ops: &["COND", "TGT", "ALT"],
        checked: false,
        calls: false,
    },
    StencilSpec {
        name: "ret_one",
        end: End::KeepRet,
        ops: &["LHS"],
        checked: false,
        calls: false,
    },
    // The page-to-page plain call, the first calling stencil: the trap
    // record's context word forwards beside the staged arguments, so a
    // chain of pages rides one entry's context.
    StencilSpec {
        name: "call",
        end: End::CutRet,
        ops: &[
            "SPILL",
            "SPILL_OFF",
            "REGION",
            "ANSWER",
            "ENTRY",
            "DSTOFF",
            "BASE",
            "PC",
            "FN",
            "CALLER_FN",
            "CALLER_PC",
            "CTX_DST",
        ],
        checked: false,
        calls: true,
    },
    // The checked i64 arithmetic and the f64-to-i64 conversion: the trap
    // arm writes the trap record words (the kind code, the word's stream pc,
    // the owning function's table index) and jumps to the page's trap
    // exit; the clean arm falls through to the next pasted byte.
    StencilSpec {
        name: "add_i64",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: false,
    },
    StencilSpec {
        name: "sub_i64",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: false,
    },
    StencilSpec {
        name: "mul_i64",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: false,
    },
    StencilSpec {
        name: "div_i64",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: false,
    },
    StencilSpec {
        name: "mod_i64",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: false,
    },
    StencilSpec {
        name: "shl_i64",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: false,
    },
    StencilSpec {
        name: "shr_i64",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: false,
    },
    StencilSpec {
        name: "f2i",
        end: End::Goto,
        ops: &["DST", "LHS", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: false,
    },
    // The heap shims: the string load and the two string comparisons.
    // The load row serves both intern shapes — the SHIM hole names the
    // op, the borrow intern's table offset for a borrowed load, the
    // claiming intern's for a claiming one (the page's placed count moves
    // release the claim, so a claiming body compiles the same shape).
    // Each loads the context word the entry leaves standing,
    // calls the one shim its op names through the context's table, and
    // takes the checked shape on the return code: zero stores the answer
    // word into the destination and falls through, a kind code writes the
    // record (the payload riding the answer word) and exits. The stencils
    // hold the calling class: one indirect call, the persistent registers
    // saved and restored around it (the SysV callee may clobber them, so
    // the restore is pinned with an empty asm a dead store would lose).
    StencilSpec {
        name: "kstr_intern",
        end: End::Goto,
        ops: &["DST", "KIDX", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
    StencilSpec {
        name: "eq_str",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
    StencilSpec {
        name: "neq_str",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
    // The placed RC pair: the shim moves the count the operand word
    // carries (routed by owner, the claim ledger, the cross-heap
    // settling) and answers no result word — the count effect is the
    // whole op. The same checked shape carries the shim's failure: a
    // nonzero code writes the record (the payload riding the answer
    // word) and exits; the clean arm falls through having moved the
    // count. Appended past the string pair, so every baked table offset
    // stays stable.
    StencilSpec {
        name: "rc_inc",
        end: End::Goto,
        ops: &["LHS", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
    StencilSpec {
        name: "rc_dec",
        end: End::Goto,
        ops: &["LHS", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
    // The concatenation: the shim joins the operands' bytes on the
    // running fiber's store and spends the produced row's claim through
    // the claims face — the produced row's count is the producer's own,
    // the one claim a compiled body may hold. The string pair's checked
    // shape carries the shim's failure. Appended past the RC pair, so
    // every baked table offset stays stable.
    StencilSpec {
        name: "str_cat",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
    // The back edge's stop door: ticks the record's edge counter and, at
    // the threshold, calls the observation shim through the context's
    // table, the door's own position riding the shim's argument pair so
    // the clean observation's sampling record names it (the pair's own
    // roles: the record arm's PC/FN magics cannot repeat). A zero answer
    // means the run continues (the counter is already reset); a stop kind
    // code writes the record — the door's own pc and fn name the position
    // — and takes the page's trap exit, the same propagation a shim trap
    // rides. The calling class: one indirect call, the persistent
    // registers preserved by the wrapper.
    StencilSpec {
        name: "stop_door",
        end: End::Goto,
        ops: &[
            "IMM",
            "SHIM",
            "PC",
            "FN",
            "EXIT",
            "ALT",
            "SAMPLE_PC",
            "SAMPLE_FN",
        ],
        checked: true,
        calls: true,
    },
    // The native call-out: one checked calling stencil over the covered
    // builtin rows. The row's shim pointer rides the context's per-row
    // slot (the SHIM hole carries the byte offset the writer bakes from
    // the row's list position), the two operand words pass in the shim
    // class's registers, and the answer span address passes where the
    // other shims take the answer word — the covered rows write one word
    // or a discriminant-free span contiguously from there, so the clean
    // arm copies nothing. A nonzero code writes the record with the call
    // site's own pc and fn, the payload riding the span's first word, and
    // takes the trap exit. Appended past the stop door, so every baked
    // table offset stays stable.
    StencilSpec {
        name: "native_call",
        end: End::Goto,
        ops: &[
            "DST", "LHS", "RHS", "PAYLOAD", "SHIM", "PC", "FN", "EXIT", "ALT",
        ],
        checked: true,
        calls: true,
    },
    // The span call-out: one checked calling stencil over the covered
    // span rows (the list store's hooked pushes). The staged span is
    // parked beforehand into consecutive scratch words with a trailing
    // kinds word the writer packs from the staged vregs' kinds; this
    // stencil passes the window's base address and the span's word count
    // through the shim class's two registers, and the answer word lands
    // in the destination overlay the shim writes through. The same
    // checked shape as the register call-out: a nonzero code writes the
    // record (the payload riding the destination word) and takes the trap
    // exit; the clean arm falls through. Appended past the register
    // call-out, so every baked table offset stays stable.
    StencilSpec {
        name: "native_call_span",
        end: End::Goto,
        ops: &[
            "DST",
            "SPAN_BASE",
            "IMM",
            "PAYLOAD",
            "SHIM",
            "PC",
            "FN",
            "EXIT",
            "ALT",
        ],
        checked: true,
        calls: true,
    },
    // The generic call-out: one checked calling stencil over the covered
    // generic rows (the pure CALLG bodies the writer's covered list names).
    // The staged words — the real arguments, then the evidence words, the
    // overlay order the CALLG site stages — were parked beforehand into
    // consecutive scratch words with a trailing kinds word the writer
    // packed; this stencil passes the window's base address and one packed
    // immediate through the shim class's two registers, the staged word
    // count in the immediate's low half and the answer's overlay width in
    // the high half. The answer words land in the destination overlay the
    // shim writes through. The same checked shape as the other call-outs:
    // a nonzero code writes the record (the payload riding the destination
    // word) and takes the trap exit; the clean arm falls through. Appended
    // past the span call-out, so every baked table offset stays stable.
    StencilSpec {
        name: "generic_call",
        end: End::Goto,
        ops: &[
            "DST",
            "SPAN_BASE",
            "IMM",
            "PAYLOAD",
            "SHIM",
            "PC",
            "FN",
            "EXIT",
            "ALT",
        ],
        checked: true,
        calls: true,
    },
    // The post-call trap take: reads the callee's record where its scratch
    // array sits (the caller's region words), copies it verbatim into this
    // page's own record, records the callee base's offset as the chain
    // link, and exits; a clean callee falls through.
    StencilSpec {
        name: "trap_take",
        end: End::Goto,
        ops: &["DST", "LHS", "RHS", "PAYLOAD", "LINK", "EXIT", "ALT"],
        checked: false,
        calls: false,
    },
    // The page's trap exit: one bare return every gate and take jumps to.
    StencilSpec {
        name: "trap_exit",
        end: End::KeepRet,
        ops: &[],
        checked: false,
        calls: false,
    },
    // The arena bracket trio, appended past the trap exit so every baked
    // table offset stays stable. The mark reads the running fiber's arena
    // cursor through the context's arena face and answers the packed
    // position; the restore takes the cursor word back. Both carry the
    // same checked calling shape as the other heap shims: a nonzero code
    // writes the record (the payload riding the answer word) and takes
    // the trap exit; the clean arm falls through.
    StencilSpec {
        name: "arena_mark",
        end: End::Goto,
        ops: &["DST", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
    StencilSpec {
        name: "arena_restore",
        end: End::Goto,
        ops: &["LHS", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
    // The domain-carrying concatenation, appended past the pair: the
    // operand words and the site's domain byte were parked beforehand
    // into consecutive scratch words (lhs, rhs, domains trailing), the
    // window's base address passes where the other shims take an operand
    // word, and the answer lands in the destination word the shim writes
    // through. The same checked shape as the span call-out; the shim
    // slot names the answer's domain (the arena handle or the fresh
    // claimed row).
    StencilSpec {
        name: "strcat_domain",
        end: End::Goto,
        ops: &[
            "DST",
            "SPAN_BASE",
            "PAYLOAD",
            "SHIM",
            "PC",
            "FN",
            "EXIT",
            "ALT",
        ],
        checked: true,
        calls: true,
    },
    // The closure construction: one checked calling stencil over the
    // CLOSURE_NEW form. The header word and the capture block were parked
    // beforehand into consecutive scratch words with a trailing kinds word
    // the writer packed from the captures' static kinds; this stencil
    // passes the window's base address and the capture count through the
    // shim class's two registers, and the fresh closure's Ref lands in
    // the destination word the shim writes through. A nonzero code writes
    // the record (the payload riding the destination word, the same
    // spelling the other shims answer) and takes the trap exit; the clean
    // arm falls through. Appended past the domain concat, so every baked
    // table offset stays stable.
    StencilSpec {
        name: "closure_new",
        end: End::Goto,
        ops: &[
            "DST",
            "SPAN_BASE",
            "IMM",
            "PAYLOAD",
            "SHIM",
            "PC",
            "FN",
            "EXIT",
            "ALT",
        ],
        checked: true,
        calls: true,
    },
    // The guarded self-call's depth gate: the plain self-call a compiled
    // cycle would otherwise ride the host stack unbounded through. The
    // gate reads the frame's hop counter (the elision register, the
    // entry ABI's fifth argument: the entry clears it once, the hop
    // grows it) against the baked bound; under it the hop paste that
    // follows takes the call, over it the trip shim runs the callee
    // interpreted through the hosted call seam and the answer lands in
    // the destination slot directly, the OVER jump skipping the hop
    // paste that the under-bound arm falls into. A trap kind code writes
    // the record and exits, the propagation a shim trap rides. The
    // calling class: one
    // indirect call, the persistent registers preserved by the wrapper.
    StencilSpec {
        name: "rec_gate",
        end: End::Goto,
        ops: &[
            "BOUND",
            "SHIM",
            "DST",
            "SPAN_BASE",
            "COUNT",
            "PAYLOAD",
            "PC",
            "FN",
            "EXIT",
            "OVER",
            "ALT",
        ],
        checked: true,
        calls: true,
    },
    // The guarded self-call's hop: one fresh scratch frame below the
    // host stack pointer per level — the recursion never grows the
    // caller's own scratch window — the child's record words stamped
    // (the entry's work: the trap words cleared, the context forwarded,
    // the caller row), the staged arguments copied into the child's
    // parameter slots, and the callee's body entered past its entry with
    // the hop counted into the frame's counter and restored after. A
    // child kind word left standing is the child's trap: this frame
    // joins the chain with the link to the child's base and exits. The
    // calling class: one indirect call, the persistent registers live
    // across it (the compiler preserves the register variables it reads
    // past the call), the stack moves balanced.
    StencilSpec {
        name: "rec_hop",
        end: End::Goto,
        ops: &[
            "COUNT",
            "SPAN_BASE",
            "ENTRY",
            "ANSWER_AT",
            "DST",
            "PC",
            "FN",
            // the boundary mark's shim: the hop serves the child's
            // boundary mark through the same ctx-slot read every shim
            // call rides (the writer fills the ARENA_MARK row's offset;
            // the guard below skips the call when BOUNDARY is the
            // sentinel)
            "SHIM",
            // the child's boundary mark word: the slot index when the
            // body carries the frame boundary bracket, the u64::MAX
            // sentinel where it does not (the guard skips the mark call).
            // Appended past the body call's operands, so every baked
            // offset stays stable.
            "BOUNDARY",
            "EXIT",
            "ALT",
        ],
        checked: true,
        calls: true,
    },
    // The span answer's store: one word of the function's span answer
    // through the answer address the entry pair leaves standing, at its
    // own word offset. Straight-line by contract: the paste order is the
    // execution order, the stores falling into the exit's kept return
    // (RET_ONE carries the head word and ends the page), so the span
    // answer is stores for words 1.. beside RET_ONE for word 0. Appended
    // past the guarded hop, so every baked table offset stays stable.
    StencilSpec {
        name: "ans_store",
        end: End::CutRet,
        ops: &["IDX", "SRC"],
        checked: false,
        calls: false,
    },
    // The fires door: one checked calling stencil pasted before every
    // covered call site (the plain call, the guarded self-call, and the
    // native and platform call-outs the interpreter's OP_CALL boundary
    // serves). The IMM hole carries the queued-fire stamp's context byte
    // offset; a zero stamp jumps the door, a nonzero one hands the
    // boundary to the drain shim the context names — the interpreter's
    // own boundary drain body — whose refusal writes the record with the
    // site's pc and fn and takes the trap exit, the trap stashed whole on
    // the VM behind the FiresTrap kind. The clean arm falls through into
    // the paste that follows. The calling class: one indirect call, the
    // persistent registers preserved by the wrapper.
    StencilSpec {
        name: "fires_door",
        end: End::Goto,
        ops: &["IMM", "SHIM", "PC", "FN", "EXIT", "ALT"],
        checked: true,
        calls: true,
    },
];

fn main() {
    println!("cargo:rerun-if-changed=stencil/x86_64.c");
    println!("cargo:rerun-if-changed=build.rs");
    if let Err(problem) = validate_manifest() {
        panic!("the stencil manifest is malformed: {problem}");
    }
    // The target gate: this expression decides whether the stencil build
    // runs and whether the cfg below compiles the writer's modules, so the
    // table and the modules that paste it name one target class.
    println!("cargo:rustc-check-cfg=cfg(ds_jit_stencil_target)");
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let attempt = stencil_target::is_verified_target(&arch, &os);
    if attempt {
        println!("cargo:rustc-cfg=ds_jit_stencil_target");
    }
    let extracted = match attempt.then(extract) {
        Some(Ok(stencils)) => {
            // the verified target pastes every manifest row: a table that
            // lost a row would silently empty the compiled subset
            assert_eq!(
                stencils.len(),
                STENCILS.len(),
                "the stencil build lost a manifest row"
            );
            Some(stencils)
        },
        // a verified target's failure is a build-host regression, not an
        // unsupported target: fail here instead of shipping the empty
        // table behind a warning a warm target dir never replays. A host
        // that merely cross-builds for the verified target compiles the
        // stencil with its own toolchain, so its extraction answer says
        // nothing about the paste contract: that shape warns and degrades.
        Some(Err(reason)) => {
            let host = env::var("HOST").unwrap_or_default();
            let target = env::var("TARGET").unwrap_or_default();
            // the assert answers false exactly on the regression face: a
            // failure on the build host's own target fails the build here
            // instead of shipping the empty table behind a warning a warm
            // target dir never replays. The cross-build's own toolchain
            // answers for its codegen, so that face warns and degrades.
            assert!(
                !stencil_target::failure_is_regression(&host, &target),
                "the stencil build failed on the verified target: {reason}"
            );
            println!(
                "cargo:warning=the stencil build answers nothing for {target} from this host: \
                 {reason}"
            );
            None
        },
        None => None,
    };
    let out = emit_table(extracted);
    let path = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("word1_stencils.rs");
    fs::write(path, out).expect("the build writes its generated table");
    let trap = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("word1_trap.rs");
    fs::write(trap, emit_trap()).expect("the build writes its generated trap facts");
    let gate = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("word1_gate.rs");
    fs::write(gate, emit_gate(attempt)).expect("the build writes its target gate");
}

/// The target gate as a constant: the crate asserts the cfg it compiled
/// under against the decision that ran the stencil build.
fn emit_gate(verified: bool) -> String {
    format!("pub(super) const STENCIL_TARGET: bool = {verified};\n")
}

/// The trap facts the whole crate shares: record slot positions, one `pub`
/// constant per manifest row, and the kind enum. Generated whatever the
/// target so the VM call seam compiles wherever the writer does not.
fn emit_trap() -> String {
    let mut out = String::new();
    for (name, value) in TRAP_SLOTS {
        // one spelling with the C header's defines: TRAP_*_SLOT record
        // positions
        let _ = writeln!(out, "pub const TRAP_{name}: usize = {value};");
    }
    // one spelling with the C header's DS_WORD1_PAGE_OWN: the scratch
    // budget and the hop frame width share the one constant
    let _ = writeln!(
        out,
        "/// The page's own word span the scratch budget admits past the trap record.\npub const \
         PAGE_OWN_WORDS: usize = {PAGE_OWN_WORDS};"
    );
    out.push_str("/// One trap kind a compiled page reports in its record's kind word.\n");
    out.push_str(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(u64)]\npub enum TrapKind {\n",
    );
    for (name, code) in TRAP_KINDS {
        let _ = writeln!(out, "    {name} = {code},");
    }
    out.push_str("}\n\nimpl TrapKind {\n");
    out.push_str("    /// The kind a record's kind word names; `None` for a word no\n");
    out.push_str("    /// manifest row spells.\n");
    out.push_str("    #[must_use]\n    pub const fn from_code(code: u64) -> Option<Self> {\n");
    out.push_str("        match code {\n");
    for (name, code) in TRAP_KINDS {
        let _ = writeln!(out, "            {code} => Some(Self::{name}),");
    }
    out.push_str("            _ => None,\n        }\n    }\n}\n");
    out
}

/// The stencil compile is a quarry, not a link: the object's bytes are cut
/// and pasted, so the compile answers to the contract's flag set alone. cc
/// inherits the environment's C flags, the sanitizers cargo reports for the
/// Rust code (the channel a sanitizer-instrumented build rides in), and the
/// rustc codegen flags, and any of the three can reshape the bytes the paste
/// contract must judge. Stripped here, before cc snapshots the environment,
/// so a fuzzing build quarries the same bytes a release build ships.
fn hermetic_env() {
    // the target read stays outside the strip: cc consults the spellings
    // below through the target's name
    let target = env::var("TARGET").unwrap_or_default();
    // safe: the build script is single-threaded here, before any compiler
    // child exists, so no other thread reads the environment being
    // stripped
    unsafe {
        for var in [
            "CARGO_CFG_SANITIZE",
            "CARGO_ENCODED_RUSTFLAGS",
            "CFLAGS",
            "TARGET_CFLAGS",
            "HOST_CFLAGS",
        ] {
            env::remove_var(var);
        }
        // cc's target-suffixed spellings ride the same inheritance
        env::remove_var(format!("CFLAGS_{target}"));
        env::remove_var(format!("CFLAGS_{}", target.replace('-', "_")));
    }
}

/// Compiles and verifies the stencils, answering the generated Rust table.
/// `None` is the unverified target's empty table: the writer refuses every
/// function and no compiled code exists to mistrust.
fn emit_table(extracted: Option<Vec<ExtractedStencil>>) -> String {
    // the holes' role names, generated from the one operand table so a
    // paste names its operands instead of relying on declaration order
    let mut out =
        String::from("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub(super) enum Role {\n");
    for (code, (role, _)) in OPS.iter().enumerate() {
        let _ = writeln!(out, "    {} = {code},", role_ident(role));
    }
    out.push_str("}\n");
    out.push_str(match extracted {
        Some(_) => {
            "pub(super) const AVAILABLE: bool = true;\npub(super) static TABLE: &[Stencil] = &[\n"
        },
        None => {
            "pub(super) const AVAILABLE: bool = false;\npub(super) static TABLE: &[Stencil] = \
             &[];\n"
        },
    });
    let Some(extracted) = extracted else {
        // the ids land in the empty table too, so a degraded stencil
        // build still compiles and the writer refuses through the
        // availability gate alone
        for (id, spec) in STENCILS.iter().enumerate() {
            let _ = writeln!(
                out,
                "pub(super) const {}: usize = {};",
                spec.name.to_uppercase(),
                id
            );
        }
        out.push_str(&emit_checked());
        return out;
    };
    // the rows and the ids both derive from the manifest: the caller
    // checked the length, so a row cannot land under another's id
    for (id, stencil) in extracted.iter().enumerate() {
        let name = STENCILS[id].name;
        let _ = writeln!(out, "    // {name}");
        let _ = write!(out, "    Stencil {{ len: {}, bytes: &[", stencil.len);
        for byte in &stencil.bytes[..stencil.len] {
            let _ = write!(out, "{byte},");
        }
        out.push_str("], holes: &[");
        for hole in &stencil.holes {
            let kind = match hole.kind {
                HoleKind::Slot { scaled } => format!("HoleKind::Slot {{ scaled: {scaled} }}"),
                HoleKind::Imm => "HoleKind::Imm".to_owned(),
                HoleKind::Tgt => "HoleKind::Tgt".to_owned(),
                HoleKind::Alt => "HoleKind::Alt".to_owned(),
            };
            let role = role_ident(STENCILS[id].ops[hole.role]);
            let _ = write!(
                out,
                "Hole {{ at: {}, role: Role::{role}, kind: {kind} }},",
                hole.at
            );
        }
        out.push_str("] },\n");
    }
    out.push_str("];\n");
    // the table index of every stencil, generated beside the bytes so the
    // writer's references cannot drift from the emitted order
    for (id, spec) in STENCILS.iter().enumerate() {
        let _ = writeln!(
            out,
            "pub(super) const {}: usize = {};",
            spec.name.to_uppercase(),
            id
        );
    }
    out.push_str(&emit_checked());
    out
}

/// Which rows carry a trap edge, the manifest's fact: the writer chooses
/// the trap paste from this table instead of keeping its own list of the
/// trapping operations.
fn emit_checked() -> String {
    let mut out = String::from("pub(super) const CHECKED: [bool; ");
    let _ = write!(out, "{}] = [", STENCILS.len());
    for spec in STENCILS {
        let _ = write!(out, "{},", spec.checked);
    }
    out.push_str("];\n");
    out
}

/// One extracted hole: the byte offset of its immediate inside the pasted
/// bytes, and how the patch computes the value.
#[derive(Debug)]
struct ExtractedHole {
    at: usize,
    kind: HoleKind,
    /// The operand this hole patches: the emitted table names the role, so
    /// the paste looks it up rather than reading declaration order.
    role: usize,
}

#[derive(Clone, Copy, Debug)]
enum HoleKind {
    /// A scratch slot index; `scaled` records that the immediate holds the
    /// address `8 * index` and the addressing mode carries no scale.
    Slot { scaled: bool },
    /// A raw immediate word.
    Imm,
    /// An absolute paste address: the taken arm.
    Tgt,
    /// An absolute paste address: the not-taken arm.
    Alt,
}

struct ExtractedStencil {
    /// The pasted byte count, after any trailing cut.
    len: usize,
    /// The compiled function's bytes, at least `len` long.
    bytes: Vec<u8>,
    holes: Vec<ExtractedHole>,
}

fn extract() -> Result<Vec<ExtractedStencil>, String> {
    let out_dir = Path::new(&env::var("OUT_DIR").map_err(|_| "OUT_DIR")?).to_path_buf();
    write_ids_header(&out_dir.join("stencil_ids.h"))?;
    hermetic_env();
    let mut build = cc::Build::new();
    // The flags below are GCC-family dialect end to end: the stencil
    // source speaks GCC C (file-scope register variables, computed goto),
    // some flags are GCC-only, and a clang-family compiler rejects both
    // before the extraction could judge anything. The musl cross builds
    // therefore pin CC_x86_64_unknown_linux_musl to musl-gcc (the release
    // workflow) and leave zig on linking only.
    build
        .file("stencil/x86_64.c")
        .include(&out_dir)
        .flag("-O2")
        // signed overflow wraps: the wrapping arithmetic stencils must not
        // ride undefined behavior
        .flag("-fwrapv")
        // the double-punning stencils read f64 words out of the u64 array
        .flag("-fno-strict-aliasing")
        .flag("-fomit-frame-pointer")
        .flag("-fno-pic")
        // a computed-goto stencil must stay in one section: hot/cold
        // partitioning splits it across a fallthrough neither the paste
        // nor the extraction can honor
        .flag("-fno-reorder-blocks-and-partition")
        // adjacency-based vectorization reads word pairs past the array
        .flag("-fno-tree-slp-vectorize")
        .flag("-fno-stack-protector")
        // the paste's contract holds no callee-saved register: a calling
        // stencil's terminal computed gotos drop an epilogue a prologue
        // save would ride (the trap jump would leave the host's
        // registers clobbered), so the allocator never sees them
        .flag("-ffixed-rbx")
        .flag("-ffixed-r12")
        .flag("-ffixed-r13")
        .flag("-ffixed-r14")
        .flag("-ffixed-r15")
        .flag("-ffixed-rbp")
        // the bracketing asm moves the stack pointer, so the compiler's
        // red-zone spills (below its own assumed pointer) would land in
        // the call's pushed words
        .flag("-mno-red-zone")
        .flag("-fno-asynchronous-unwind-tables")
        .flag("-fcf-protection=none")
        .flag("-ffunction-sections")
        .debug(false)
        .opt_level(2);
    let objects = build
        .try_compile_intermediates()
        .map_err(|e| e.to_string())?;
    let obj = objects
        .first()
        .cloned()
        .ok_or("the stencil compiled to no object")?;
    let data = fs::read(&obj).map_err(|e| e.to_string())?;
    verify(&data)
}

/// Writes the id/magic header the stencil C includes. The magic arithmetic
/// here and in the extraction is one spelling.
fn write_ids_header(path: &Path) -> Result<(), String> {
    let mut text = String::from(
        "#pragma once\n#define MAGIC(id, op) (0x6a00000000000000ULL | ((unsigned long long)(id) \
         << 48) | ((unsigned long long)(op) << 40) | 0x51ULL)\n",
    );
    for (code, (op, _)) in OPS.iter().enumerate() {
        let _ = writeln!(text, "#define OP_{op} {code}");
    }
    text.push_str("#define M(name, op) MAGIC(S_##name##_ID, OP_##op)\n");
    for (id, spec) in STENCILS.iter().enumerate() {
        let _ = writeln!(text, "#define S_{}_ID {}", spec.name, id);
    }
    for (name, value) in TRAP_SLOTS {
        // one spelling with the generated Rust module: TRAP_*_SLOT record
        // positions
        let _ = writeln!(text, "#define TRAP_{name} {value}");
    }
    // the guarded self-call's fresh frame width, the writer's own budget:
    // the hop's frame must hold any child the writer admits, and the
    // writer refuses past this same formula
    let _ = writeln!(text, "#define DS_WORD1_PAGE_OWN {PAGE_OWN_WORDS}");
    let _ = writeln!(
        text,
        "#define DS_WORD1_SCRATCH (TRAP_WORDS + DS_WORD1_PAGE_OWN)"
    );
    for (name, value) in TRAP_KINDS {
        // the C define derives from the generated variant name
        let _ = writeln!(text, "#define TRAP_K_{} {value}", screaming_snake(name));
    }
    fs::write(path, text).map_err(|e| e.to_string())
}

/// Extracts and verifies every stencil from the compiled object.
fn verify(data: &[u8]) -> Result<Vec<ExtractedStencil>, String> {
    let file = object::File::parse(data).map_err(|e| e.to_string())?;
    let mut stencils = Vec::with_capacity(STENCILS.len());
    for (id, spec) in STENCILS.iter().enumerate() {
        stencils.push(extract_one(&file, id, spec)?);
    }
    Ok(stencils)
}

fn extract_one(
    file: &object::File,
    id: usize,
    spec: &StencilSpec,
) -> Result<ExtractedStencil, String> {
    let symbol_name = format!("s_{}", spec.name);
    let mut found = None;
    for symbol in file.symbols() {
        let Ok(name) = symbol.name() else { continue };
        if name == symbol_name {
            found = Some(symbol);
            break;
        }
    }
    let symbol = found.ok_or_else(|| format!("{}: the stencil symbol is missing", spec.name))?;
    let section_index = symbol
        .section_index()
        .ok_or_else(|| format!("{}: the stencil has no section", spec.name))?;
    let section = file
        .section_by_index(section_index)
        .map_err(|e| format!("{}: {e}", spec.name))?;
    let data = section.data().map_err(|e| format!("{}: {e}", spec.name))?;
    let start = usize::try_from(symbol.address())
        .map_err(|_| format!("{}: the stencil's address fits", spec.name))?;
    let size = usize::try_from(symbol.size())
        .map_err(|_| format!("{}: the stencil's size fits", spec.name))?;
    let bytes = data
        .get(start..start + size)
        .ok_or_else(|| format!("{}: the stencil's section bytes are missing", spec.name))?;
    if section.relocations().next().is_some() {
        return Err(format!(
            "{}: the stencil's own bytes must be relocation-free",
            spec.name
        ));
    }
    verify_shape(bytes, id, spec)
}

/// Verifies one compiled stencil against the paste contract and answers
/// its holes. The checks are whole-failure: any surprise refuses the build
/// rather than pasting bytes the contract cannot reason about, and every
/// refusal names the row.
fn verify_shape(bytes: &[u8], id: usize, spec: &StencilSpec) -> Result<ExtractedStencil, String> {
    use iced_x86::{Decoder, DecoderOptions, FlowControl, Instruction, Mnemonic, OpKind, Register};

    let mut expected: Vec<Option<u64>> = Vec::with_capacity(spec.ops.len());
    for role in spec.ops {
        let (code, _) = operand_role(role).expect("the manifest validated");
        expected.push(Some(magic(id as u64, code)));
    }
    let mut holes: Vec<ExtractedHole> = Vec::new();
    let mut decoder = Decoder::new(64, bytes, DecoderOptions::NONE);
    let mut last: Option<Instruction> = None;
    let mut pos = 0usize;
    let mut indirect = 0usize;
    let mut conditional = 0usize;
    // every decoded instruction's offset, and every internal branch target:
    // a branch keeps the paste's byte layout, so it must land on an
    // instruction the extraction saw
    let mut starts: Vec<usize> = Vec::new();
    let mut branches: Vec<u64> = Vec::new();
    let is_call = spec.calls;
    // the call stencil's own stack discipline: every call it makes is
    // stack-neutral (the shims' wrappers carry their own saves), and every
    // stack pointer move or callee-saved save the paste itself makes stays
    // balanced inside the stencil so the paste stays stack-neutral
    let mut calls = 0usize;
    let mut stack_delta: i64 = 0;
    let mut saved = 0usize;
    while decoder.can_decode() {
        let ins = decoder.decode();
        let offset = pos;
        pos += ins.len();
        let len = ins.len();
        let at_end = offset + len >= bytes.len();
        starts.push(offset);
        // the persistent registers and the stack are the paste's state: no
        // stencil may clobber either side (the entry is the one setter of
        // the base and answer pair, the answer return its one reader, and
        // the elision counter has its own guard below). A calling
        // stencil's exception covers the transient frame it builds below
        // the host stack pointer around its calls — spill slots and
        // saves the balance accounting below tracks — never the frame
        // pointer, which would turn the paste into a frame.
        if ins.memory_base() == Register::RBP || (ins.memory_base() == Register::RSP && !is_call) {
            return Err(format!(
                "{}: a stencil touches the stack: {}",
                spec.name, ins
            ));
        }
        // a calling stencil's own class covers its register restores: the
        // SysV callee may clobber the persistent registers, so the stencil
        // writes them back, and the write-back is the shape's business
        if spec.name != "entry"
            && !is_call
            && ins.op0_kind() == OpKind::Register
            && matches!(ins.op0_register(), Register::R10 | Register::R11)
            && !matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test)
        {
            return Err(format!(
                "{}: a stencil clobbers a persistent register: {}",
                spec.name, ins
            ));
        }
        // the elision count is the third persistent register: only the
        // entry (clearing it), the tail site (counting one hop), the
        // call boundary (stamping the frame's count into the row), and a
        // calling stencil's restores around its calls may address it
        if !matches!(spec.name, "entry" | "tail_count")
            && !is_call
            && (ins.memory_base() == Register::R8
                || (ins.op0_kind() == OpKind::Register && ins.op0_register() == Register::R8))
        {
            return Err(format!(
                "{}: a stencil touches the elision counter",
                spec.name
            ));
        }
        match ins.mnemonic() {
            Mnemonic::Push if is_call => saved += 1,
            Mnemonic::Pop if is_call => {
                if saved == 0 {
                    return Err(format!(
                        "{}: a stencil pops a register it did not save",
                        spec.name
                    ));
                }
                saved -= 1;
            },
            Mnemonic::Call if is_call => calls += 1,
            Mnemonic::Sub
                if is_call
                    && ins.op0_kind() == OpKind::Register
                    && ins.op0_register() == Register::RSP
                    && ins.op1_kind() == OpKind::Immediate8to64 =>
            {
                stack_delta -= ins.immediate8to64();
            },
            Mnemonic::Add
                if is_call
                    && ins.op0_kind() == OpKind::Register
                    && ins.op0_register() == Register::RSP
                    && ins.op1_kind() == OpKind::Immediate8to64 =>
            {
                stack_delta += ins.immediate8to64();
            },
            Mnemonic::Push
            | Mnemonic::Pop
            | Mnemonic::Call
            | Mnemonic::Leave
            | Mnemonic::Int
            | Mnemonic::Int3
            | Mnemonic::Ud0
            | Mnemonic::Endbr64 => return Err("a stencil holds a forbidden instruction".into()),
            other => {
                if other == Mnemonic::Mov
                    && ins.op0_kind() == OpKind::Register
                    && ins.op1_kind() == OpKind::Immediate64
                {
                    // the one hole carrier: a mov r64, imm64 whose
                    // immediate is the magic, the last 8 bytes of the
                    // instruction
                    let imm = u64::from_le_bytes(
                        bytes[offset + len - 8..offset + len]
                            .try_into()
                            .expect("8 bytes stand"),
                    );
                    let role = expected
                        .iter()
                        .position(|want| want.is_some_and(|value| value == imm))
                        .or_else(|| {
                            expected.iter().position(|want| {
                                want.is_some_and(|value| value.wrapping_mul(8) == imm)
                            })
                        })
                        .ok_or_else(|| {
                            format!(
                                "an unknown hole immediate {} (0x{:x}) in {}",
                                imm, imm, spec.name
                            )
                        })?;
                    let scaled = expected[role].is_some_and(|value| value.wrapping_mul(8) == imm);
                    expected[role] = None;
                    let (_, kind) = operand_role(spec.ops[role]).expect("the manifest validated");
                    holes.push(ExtractedHole {
                        at: offset + len - 8,
                        role,
                        kind: match kind {
                            RoleKind::Slot => HoleKind::Slot { scaled },
                            RoleKind::Imm => HoleKind::Imm,
                            RoleKind::Tgt => HoleKind::Tgt,
                            RoleKind::Alt => HoleKind::Alt,
                        },
                    });
                }
            },
        }
        match ins.flow_control() {
            FlowControl::Next => {},
            FlowControl::IndirectCall if is_call => {},
            FlowControl::ConditionalBranch => {
                branches.push(ins.near_branch_target());
                conditional += 1;
            },
            // a checked stencil may share its record-write tail through an
            // internal direct jump
            FlowControl::UnconditionalBranch if spec.checked => {
                branches.push(ins.near_branch_target());
            },
            FlowControl::IndirectBranch => indirect += 1,
            FlowControl::Return => {
                if !at_end {
                    return Err(format!("{}: a stencil returns before its end", spec.name));
                }
            },
            _ => return Err(format!("{}: an unexpected control flow kind", spec.name)),
        }
        last = Some(ins);
    }
    let last = last.ok_or("the stencil compiled to nothing")?;
    if expected.iter().any(Option::is_some) {
        return Err(format!(
            "{}: a stencil lost a hole to constant folding",
            spec.name
        ));
    }
    if holes.len() != spec.ops.len() {
        return Err(format!(
            "{}: a stencil's holes disagree with its operands",
            spec.name
        ));
    }
    // the trailing control flow: what the paste cuts or keeps
    let (len, want_indirect) = match spec.end {
        End::CutRet | End::KeepRet => {
            if last.mnemonic() != Mnemonic::Ret || pos != bytes.len() {
                return Err(format!(
                    "{}: a straight-line stencil must end in ret",
                    spec.name
                ));
            }
            let len = match spec.end {
                End::CutRet => pos - last.len(),
                End::KeepRet | End::Goto => bytes.len(),
            };
            (len, 0)
        },
        End::Goto => {
            if last.flow_control() != FlowControl::IndirectBranch || pos != bytes.len() {
                return Err(format!(
                    "{}: a goto stencil must end in an indirect jump",
                    spec.name
                ));
            }
            // the arms' jumps: one per target-family role the manifest
            // names (the gate and the take hold two like the conditional
            // transfer, the plain transfer one, the guarded gate three)
            (
                bytes.len(),
                spec.ops
                    .iter()
                    .filter(|op| matches!(&***op, "EXIT" | "ALT" | "OVER" | "TGT"))
                    .count(),
            )
        },
    };
    if indirect != want_indirect {
        return Err(format!(
            "{}: a stencil's indirect jumps disagree with its contract",
            spec.name
        ));
    }
    // the pasted region is `len` bytes: a hole or an internal branch that
    // reaches past it would patch or jump into the next pasted stencil
    for target in &branches {
        let Ok(target) = usize::try_from(*target) else {
            return Err(format!("{}: a stencil's branch target fits", spec.name));
        };
        if target >= len {
            return Err(format!(
                "{}: a stencil's internal branch escapes its pasted bytes",
                spec.name
            ));
        }
        if starts.binary_search(&target).is_err() {
            return Err(format!(
                "{}: a stencil's internal branch lands inside an instruction",
                spec.name
            ));
        }
    }
    for hole in &holes {
        if hole.at.saturating_add(8) > len {
            return Err(format!(
                "{}: a stencil's hole escapes its pasted bytes",
                spec.name
            ));
        }
    }
    if spec.checked && conditional == 0 {
        return Err(format!(
            "{}: a checked stencil lost its trap branch",
            spec.name
        ));
    }
    if !spec.checked && conditional != usize::from(spec.ops.contains(&"ALT")) {
        return Err(format!(
            "{}: the stencil's branches disagree with its contract",
            spec.name
        ));
    }
    // a calling stencil's balance: the class calls at least once (a
    // non-calling row none), every call stack-neutral, and every
    // callee-saved save undone inside the bytes — a stencil serving a
    // second shim call rides the same wrappers, so the count itself is
    // the class's floor, not a ceiling
    if calls < usize::from(is_call) || stack_delta != 0 || saved != 0 {
        return Err(format!(
            "{}: the call stencil leaves the host stack unbalanced",
            spec.name
        ));
    }
    holes.sort_unstable_by_key(|hole| hole.role);
    Ok(ExtractedStencil {
        len,
        bytes: bytes.to_vec(),
        holes,
    })
}
