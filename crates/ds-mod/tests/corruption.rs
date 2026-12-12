//! Reader rejection: every corruption class fails with the right
//! diagnostic.

use ds_diag::{Diagnostic, ErrorCode, FileId, Severity};
use ds_mod::{
    BODY_AT, BODY_DIGEST_LEN, Constant, FORMAT_VERSION, FuncRefKey, Hash128, MAGIC, MemberTag,
    Module, ReadError, SectionKind, TargetClass, read, read_checked, write,
};

const SOURCE: &[u8] = b"const x = 1";

fn module_bytes(with_spans: bool) -> Vec<u8> {
    let module = Module::new("m", TargetClass::Bytecode, Hash128::compute(SOURCE));
    let module = if with_spans {
        // the module carries no functions, so the table holds the file
        // row alone: the section's presence is what the framing tests
        // corrupt against
        module.with_pc_spans(ds_mod::SpanTable {
            files: vec!["m.ds".to_owned()],
            funcs: Vec::new(),
        })
    } else {
        module
    };
    write(&module)
}

/// The first directory entry's kind byte: fixed header (48) + name "m" (2)
/// + dep count (1) + source hash (16) + directory count (1). The framing is locked, so this
///   position is stable for these fixtures.
const FIRST_KIND_BYTE: usize = 48 + 2 + 1 + 16 + 1;

/// Stamps the body digest over the mutated bytes: a fixture that damages
/// the body must carry the digest of its damaged self, so the test
/// isolates the corruption class it pins instead of tripping the digest
/// door first.
fn restamp(bytes: &mut [u8]) {
    let digest = Hash128::compute(&bytes[BODY_AT..]);
    let at = BODY_AT - BODY_DIGEST_LEN;
    bytes[at..BODY_AT].copy_from_slice(digest.as_bytes());
}

fn assert_diagnostic(error: &ReadError, code: ErrorCode) {
    assert_eq!(error.code(), code, "error {error:?}");
    let diagnostic = error.diagnostic(FileId::new(0));
    let Diagnostic {
        severity,
        code: got,
        message,
        ..
    } = &diagnostic;
    assert_eq!(*got, code);
    assert_eq!(*severity, Severity::Error);
    assert_ne!(message, "");
}

#[test]
fn bad_magic_rejected() {
    let mut bytes = module_bytes(true);
    bytes[0] = b'X';
    let error = read(&bytes).expect_err("bad magic");
    assert_eq!(error, ReadError::BadMagic);
    assert_diagnostic(&error, ErrorCode::ModuleBadMagic);
    assert_eq!(error.offset(), Some(0));
    // Empty input is a magic failure, not an EOF.
    assert_eq!(read(&[]), Err(ReadError::BadMagic));
}

#[test]
fn bad_version_rejected() {
    let mut bytes = module_bytes(true);
    bytes[4] = 9;
    let error = read(&bytes).expect_err("bad version");
    assert_eq!(error, ReadError::UnsupportedVersion { found: 9 });
    assert_diagnostic(&error, ErrorCode::ModuleVersionUnsupported);
    // Format versions 1 (before the module-level scalars), 2 (before the FuncRef
    // constants kind), 3 (pre selector-led FuncRef keys), 4 (pre
    // entry-table retirement), 5 (pre templates), 6 (pre the
    // module-level constants section's removal), and 7 (pre the body
    // digest) are rejected too.
    for version in 1..=7 {
        bytes[4] = version;
        assert_eq!(
            read(&bytes).expect_err(&format!("version {version} rejected")),
            ReadError::UnsupportedVersion { found: version }
        );
    }
    // A bare magic runs out of bytes at the version position.
    assert!(matches!(
        read(b"\0DSM"),
        Err(ReadError::UnexpectedEof { at: 4 })
    ));
}

#[test]
fn bad_target_class_rejected() {
    let mut bytes = module_bytes(true);
    bytes[5] = 9;
    let error = read(&bytes).expect_err("bad target class");
    assert_eq!(error, ReadError::BadTargetClass { tag: 9 });
    assert_diagnostic(&error, ErrorCode::ModuleBadTargetClass);
}

/// The target-class byte is refused where it sits: a file ending right after
/// an unknown class tag answers that tag, not the end of input behind it, and
/// the earlier byte wins over a corrupt flags byte.
#[test]
fn bad_target_class_refused_at_its_own_byte() {
    let mut prefix = MAGIC.to_vec();
    prefix.extend([FORMAT_VERSION, 9]);
    let error = read(&prefix).expect_err("an unknown class tag");
    assert_eq!(error, ReadError::BadTargetClass { tag: 9 });
    assert_eq!(error.offset(), Some(5));
    assert_diagnostic(&error, ErrorCode::ModuleBadTargetClass);

    let mut bytes = module_bytes(false);
    bytes[5] = 9;
    bytes[6] |= 0x80;
    assert_eq!(
        read(&bytes).expect_err("class before flags"),
        ReadError::BadTargetClass { tag: 9 }
    );
}

#[test]
fn unknown_flag_bits_rejected() {
    let mut bytes = module_bytes(true);
    bytes[6] |= 0x80;
    let error = read(&bytes).expect_err("unknown flag bits");
    assert_eq!(error, ReadError::UnknownFlags { unknown: 0x80 });
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

#[test]
fn every_truncation_is_rejected() {
    let bytes = module_bytes(true);
    for cut in 0..bytes.len() {
        let Err(error) = read(&bytes[..cut]) else {
            panic!("prefix of len {cut} must not read as valid")
        };
        assert_diagnostic(&error, error.code());
    }
}

#[test]
fn hash_mismatch_reported_by_checked_read() {
    let bytes = module_bytes(true);
    read_checked(&bytes, SOURCE).expect("matching source");
    let error = read_checked(&bytes, b"const x = 2").expect_err("edited source");
    let ReadError::HashMismatch { stored, computed } = &error else {
        panic!("expected HashMismatch, got {error:?}");
    };
    assert_eq!(*stored, Hash128::compute(SOURCE));
    assert_eq!(*computed, Hash128::compute(b"const x = 2"));
    assert_diagnostic(&error, ErrorCode::ModuleHashMismatch);
    assert_eq!(error.offset(), None);
}

/// One flipped body byte refuses as the corrupt-artifact class: the
/// digest is verified before anything behind its slot parses, so the
/// poisoned byte never decodes to a wrong module. The audit probe's
/// shape — a flipped constants-pool byte serving a warm run a wrong
/// answer — refuses here at the reader's front door.
#[test]
fn a_flipped_body_byte_refuses_as_a_digest_mismatch() {
    let clean = module_bytes(true);
    let mut bytes = clean.clone();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    let error = read(&bytes).expect_err("a flipped body byte");
    let ReadError::BodyDigestMismatch { stored, computed } = &error else {
        panic!("expected BodyDigestMismatch, got {error:?}");
    };
    assert_eq!(*stored, Hash128::compute(&clean[BODY_AT..]));
    assert_eq!(*computed, Hash128::compute(&bytes[BODY_AT..]));
    assert_ne!(stored, computed);
    // The refusal names the class and points at the slot.
    assert!(error.to_string().contains("digest"), "{error}");
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
    assert_eq!(error.offset(), Some(BODY_AT - BODY_DIGEST_LEN));
    // The checked door carries the same refusal.
    assert_eq!(
        read_checked(&bytes, SOURCE),
        Err(ReadError::BodyDigestMismatch {
            stored: *stored,
            computed: *computed,
        })
    );
}

#[test]
fn section_overrun_rejected() {
    let mut bytes = module_bytes(true);
    bytes.truncate(bytes.len() - 1);
    restamp(&mut bytes);
    // Debug spans are the last section; cutting the file's final byte
    // (its digest restamped over the shortened body) leaves the directory
    // claiming a length past end of file.
    let error = read(&bytes).expect_err("payload truncated");
    let ReadError::SectionOverrun { kind, .. } = &error else {
        panic!("expected SectionOverrun, got {error:?}");
    };
    assert_eq!(*kind, SectionKind::DebugSpans);
    assert_diagnostic(&error, ErrorCode::ModuleSectionMalformed);
}

#[test]
fn duplicate_section_rejected() {
    let mut bytes = module_bytes(true);
    // Point the blocks entry at the type-metadata kind: type metadata twice.
    bytes[FIRST_KIND_BYTE] = SectionKind::TypeMetadata.tag();
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("duplicate section");
    assert_eq!(error, ReadError::DuplicateSection {
        kind: SectionKind::TypeMetadata,
        at: FIRST_KIND_BYTE + 3,
    });
    assert_eq!(error.offset(), Some(FIRST_KIND_BYTE + 3));
    assert_diagnostic(&error, ErrorCode::ModuleSectionMalformed);
}

#[test]
fn missing_section_rejected() {
    let mut bytes = module_bytes(false);
    // Four-section module (no debug spans): relabel the blocks entry as
    // debug spans, so blocks is the missing required section.
    bytes[FIRST_KIND_BYTE] = SectionKind::DebugSpans.tag();
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("missing section");
    assert_eq!(error, ReadError::MissingSection {
        kind: SectionKind::Blocks
    });
    assert_diagnostic(&error, ErrorCode::ModuleSectionMalformed);
}

/// The retired layout pinned at both doors: a genuine v6 artifact (the
/// constants section still in its directory) refuses at the version byte
/// naming the revision this reader supports, and a directory row carrying
/// the retired kind on a validly digested current artifact refuses as an
/// unknown section kind — bumping a stale directory's version byte cannot
/// smuggle the retired row past.
#[test]
fn a_stale_v6_constants_section_artifact_refuses() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&[6, 0, 0, 0]); // version 6, target tag, flags, collector flags
    bytes.extend_from_slice(&[0u8; 16]); // collector hook slots
    bytes.extend_from_slice(&0u32.to_le_bytes()); // max call depth
    bytes.extend_from_slice(&0u32.to_le_bytes()); // IR-version checksum
    bytes.extend_from_slice(&[1, b'm']); // module name
    bytes.push(0); // dependency count
    bytes.extend_from_slice(Hash128::ZERO.as_bytes()); // source hash
    bytes.push(5); // section directory count: the v6 layout's five kinds
    let dir_entries_at = bytes.len();
    bytes.extend_from_slice(&[0u8; 15]); // five 3-byte entries, patched below
    let blocks_at = bytes.len();
    // blocks payload v6: zero functions, chains, and tags
    bytes.extend_from_slice(&[6, 0, 0, 0]);
    let blocks_len = bytes.len() - blocks_at;
    let constants_at = bytes.len();
    bytes.push(0); // the dead section's own payload: zero constants
    let type_metadata_at = bytes.len();
    bytes.extend_from_slice(&[0, 0]); // placeholder payload v0 + reserved 0
    let effect_rows_at = bytes.len();
    bytes.extend_from_slice(&[0, 0]);
    let templates_at = bytes.len();
    bytes.extend_from_slice(&[1, 0]); // templates payload v1, zero rows
    // Directory rows in canonical v6 order: kind byte, offset uleb, length
    // uleb — every value stays under 128, so each entry is exactly three
    // bytes as reserved above.
    let rows = [
        (SectionKind::Blocks.tag(), blocks_at, blocks_len),
        (1, constants_at, 1), // the retired constants kind
        (SectionKind::TypeMetadata.tag(), type_metadata_at, 2),
        (SectionKind::EffectRows.tag(), effect_rows_at, 2),
        (SectionKind::Templates.tag(), templates_at, 2),
    ];
    let mut at = dir_entries_at;
    for (kind, offset, len) in rows {
        bytes[at] = kind;
        bytes[at + 1] = u8::try_from(offset).expect("offset under 128");
        bytes[at + 2] = u8::try_from(len).expect("length under 128");
        at += 3;
    }

    // The stale revision itself: refused at the version byte, naming the
    // layout revision this reader carries.
    let error = read(&bytes).expect_err("a v6 artifact");
    assert_eq!(error, ReadError::UnsupportedVersion { found: 6 });
    assert_eq!(error.offset(), Some(4));
    assert_diagnostic(&error, ErrorCode::ModuleVersionUnsupported);

    // The retired kind byte under the current layout: a directory row
    // carrying it on a validly digested current artifact refuses as an
    // unknown section kind, never a section.
    let mut restamped = module_bytes(false);
    restamped[FIRST_KIND_BYTE] = 1;
    restamp(&mut restamped);
    let error = read(&restamped).expect_err("the retired kind byte");
    assert_eq!(error, ReadError::UnknownSectionKind {
        tag: 1,
        at: FIRST_KIND_BYTE,
    });
    assert_eq!(error.offset(), Some(FIRST_KIND_BYTE));
    assert_diagnostic(&error, ErrorCode::ModuleSectionMalformed);
}

#[test]
fn unknown_section_kind_rejected() {
    let mut bytes = module_bytes(true);
    bytes[FIRST_KIND_BYTE] = 7;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("unknown section kind");
    assert_eq!(error, ReadError::UnknownSectionKind {
        tag: 7,
        at: FIRST_KIND_BYTE
    });
    assert_diagnostic(&error, ErrorCode::ModuleSectionMalformed);
}

#[test]
fn non_canonical_section_order_rejected() {
    // Swap the kind bytes of directory rows 1 and 2 (type-metadata and
    // effect-rows): identical two-byte payloads, so the file still tiles
    // and both payloads parse — only the order differs from the writer's,
    // and re-serialization would produce different bytes.
    let mut bytes = module_bytes(false);
    let (row_a, row_b) = (FIRST_KIND_BYTE + 3, FIRST_KIND_BYTE + 6);
    bytes.swap(row_a, row_b);
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("transposed directory rows");
    assert_eq!(error, ReadError::NonCanonicalSectionOrder {
        kind: SectionKind::EffectRows,
        expected: SectionKind::TypeMetadata,
        at: row_a,
    });
    assert_diagnostic(&error, ErrorCode::ModuleSectionMalformed);
    assert_eq!(error.offset(), Some(row_a));
    // Non-adjacent transposition (rows 0 and 3): unequal payload lengths,
    // so tiling would also fail, but the kind order is checked first.
    let mut bytes = module_bytes(false);
    bytes.swap(FIRST_KIND_BYTE, FIRST_KIND_BYTE + 9);
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("transposed end rows");
    assert_eq!(error, ReadError::NonCanonicalSectionOrder {
        kind: SectionKind::Templates,
        expected: SectionKind::Blocks,
        at: FIRST_KIND_BYTE,
    });
    // A five-section module (debug spans present): moving the strippable
    // section off the last position is rejected the same way.
    let mut bytes = module_bytes(true);
    let row_c = FIRST_KIND_BYTE + 9;
    bytes.swap(row_c, row_c + 3);
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("debug spans out of last position");
    assert_eq!(error, ReadError::NonCanonicalSectionOrder {
        kind: SectionKind::DebugSpans,
        expected: SectionKind::Templates,
        at: row_c,
    });
    assert_diagnostic(&error, ErrorCode::ModuleSectionMalformed);
}

/// The campaign-found reproducer: a committed corpus seed with the
/// type-metadata and effect-rows directory rows transposed over identical
/// payloads. The seed must stay rejected; accepting it would break the
/// byte-stable reader contract.
#[test]
fn fuzz_reproducer_section_row_swap_rejected() {
    let path = "../../fuzz/corpus/fuzz_read_dsmod/section-row-swap.dsmod";
    let bytes = std::fs::read(path).unwrap_or_else(|err| panic!("{path}: {err}"));
    let error = read(&bytes).expect_err("row-swapped directory must be rejected");
    assert_eq!(error, ReadError::NonCanonicalSectionOrder {
        kind: SectionKind::EffectRows,
        expected: SectionKind::TypeMetadata,
        at: 70,
    });
    assert_diagnostic(&error, ErrorCode::ModuleSectionMalformed);
    assert_eq!(error.offset(), Some(70));
}

#[test]
fn gapped_section_layout_rejected() {
    let mut bytes = module_bytes(true);
    // Open a one-byte gap between the blocks and type-metadata payloads
    // by bumping the second entry's offset. All section ranges stay in
    // bounds and non-overlapping, but the layout is not the writer's
    // compact tiling, so the reader must reject it (strict canonical
    // framing). Fixture offsets and lengths are below 128, so every
    // directory entry is exactly three bytes: kind, offset uleb, length
    // uleb.
    let gap_offset_byte = FIRST_KIND_BYTE + 3 + 1;
    assert!(
        bytes[gap_offset_byte] < 0x7f && bytes[gap_offset_byte] & 0x80 == 0,
        "fixture offset must be a single-byte uleb"
    );
    bytes[gap_offset_byte] += 1;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("gapped layout");
    assert!(matches!(error, ReadError::Malformed {
        reason: "non-contiguous section layout",
        ..
    }));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

#[test]
fn constant_payload_corruption_rejected() {
    use ds_abi::{FrameLayout, Uop};
    use ds_mod::Function;
    // The pool encoding lives in the function records: one function whose
    // pool carries the distinctive string.
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_function(
        Function::new(
            "f",
            FrameLayout::new(vec![ds_abi::SlotType::I64], 1, 0).expect("layout"),
            vec![Constant::Str("ZQXZQX".to_owned())],
            vec![Uop::Ret { src: 0 }],
        )
        .expect("fixture validates"),
    );
    let mut bytes = write(&module);
    let needle = b"ZQXZQX";
    let pos = bytes
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("constant bytes present");
    // The uleb length and the Str tag (3) sit directly before the bytes.
    bytes[pos - 2] = 9;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("bad constant tag");
    assert!(matches!(error, ReadError::Malformed {
        reason: "unknown constant tag",
        ..
    }));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

#[test]
fn funcref_dep_position_past_the_dep_list_rejected() {
    use ds_abi::{FrameLayout, Uop};
    use ds_mod::Function;
    // One dependency entry, so position 2 addresses no module: the
    // builder accepts the value (the writer is not a validator), the
    // reader refuses it.
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO)
        .with_dep("std", Hash128::ZERO)
        .with_function(
            Function::new(
                "f",
                FrameLayout::new(vec![ds_abi::SlotType::I64], 1, 0).expect("layout"),
                vec![Constant::FuncRef {
                    key: FuncRefKey::Dep(2),
                    func: 0,
                }],
                vec![Uop::Ret { src: 0 }],
            )
            .expect("fixture validates"),
        );
    let error = read(&write(&module)).expect_err("dangling dep position");
    assert!(matches!(error, ReadError::Malformed {
        reason: "FuncRef dep position past the dependency list",
        ..
    }));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

#[test]
fn unknown_funcref_selector_rejected() {
    use ds_abi::{FrameLayout, Uop};
    use ds_mod::Function;
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_function(
        Function::new(
            "f",
            FrameLayout::new(vec![ds_abi::SlotType::I64], 1, 0).expect("layout"),
            vec![Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 7,
            }],
            vec![Uop::Ret { src: 0 }],
        )
        .expect("fixture validates"),
    );
    let mut bytes = write(&module);
    // The lone FuncRef constant is tag 4, selector 0, position 0, func 7:
    // the selector is the byte after the tag.
    let needle: &[u8] = &[4, 0, 0, 7];
    let pos = bytes
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("funcref constant present");
    bytes[pos + 1] = 2;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("unknown selector");
    assert!(matches!(error, ReadError::Malformed {
        reason: "unknown FuncRef key selector",
        ..
    }));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

#[test]
fn bad_code_word_rejected() {
    use ds_abi::{FrameLayout, Uop, uop::ConstIdx};
    use ds_mod::Function;
    // One function whose code is [KIMM r0 <- k0; RET r0]: the RET word is
    // the distinctive needle; corrupt its opcode byte to the reserved
    // major 0xF (0xE decodes: it is the RC pair).
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_function(
        Function::new(
            "f",
            FrameLayout::new(vec![ds_abi::SlotType::I64], 1, 0).expect("layout"),
            vec![Constant::I64(0)],
            vec![
                Uop::Kimm {
                    dst: 0,
                    kidx: ConstIdx(0),
                },
                Uop::Ret { src: 0 },
            ],
        )
        .expect("fixture validates"),
    );
    let mut bytes = write(&module);
    let needle = 0xa2u32.to_le_bytes(); // RET { src: 0 }
    let pos = bytes
        .windows(4)
        .position(|w| w == needle)
        .expect("code word present");
    bytes[pos] = 0xf0; // reserved major: no instruction decodes
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("bad code word");
    assert!(matches!(error, ReadError::Malformed {
        reason: "code word does not decode to an instruction",
        ..
    }));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// The single decode pass owns the jump-target bound: a target one word
/// past the body surfaces as the spanned `Malformed` reason at the jump
/// word, in the same error class every other malformed body word uses.
#[test]
fn jump_out_of_body_rejected() {
    use ds_abi::{FrameLayout, Uop};
    use ds_mod::Function;
    // Code [FUNCF 1; JMP -> 1] (a legal self-jump, field BIAS_J - 1); patch
    // the field to BIAS_J + 0 so the target becomes 2, one past the body.
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_function(
        Function::new(
            "j",
            FrameLayout::new(vec![ds_abi::SlotType::I64], 1, 0).expect("layout"),
            Vec::new(),
            vec![Uop::Funcf { frame_slots: 1 }, Uop::Jmp { target: 1 }],
        )
        .expect("fixture validates"),
    );
    let mut bytes = write(&module);
    let needle = Uop::Jmp { target: 1 }
        .encode(1)
        .expect("encodable")
        .to_le_bytes();
    let pos = bytes
        .windows(4)
        .position(|w| w == needle)
        .expect("jump word present");
    // Retarget to 2: offset 0 relative to next_pc, field exactly BIAS_J.
    // The word is computed with the encoder itself (it is un-buildable as a
    // Function, which is the point of the corruption).
    let patched = Uop::Jmp { target: 2 }
        .encode(1)
        .expect("biased field encodable at pc 1");
    bytes[pos..pos + 4].copy_from_slice(&patched.to_le_bytes());
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("jump escapes body");
    assert!(matches!(&error, ReadError::Malformed {
        reason: "jump target escapes the function body",
        at,
    } if *at == pos));
    assert_eq!(error.offset(), Some(pos));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
    assert!(
        error
            .to_string()
            .contains("jump target escapes the function body"),
        "the error must name the escaping jump: {error}"
    );
}

#[test]
fn duplicate_tag_rows_rejected() {
    // a repeated id is the wire corruption; a repeated label (two files
    // of one module sharing it) is the legal shadow, so only the id row
    // refuses — the id is the row's identity
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO)
        .with_tag("a.ds", "a", "a", 3u8)
        .with_tag("a.ds", "a", "b", 3u8);
    let error = read(&write(&module)).expect_err("duplicate tag row");
    assert!(matches!(&error, ReadError::Malformed { reason, .. } if reason.contains("tag-table")));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);

    // the same-label shadow reads back with both rows intact
    // the two same-label rows carry distinct declaring files: the file is
    // the identity that keeps the shadow's rows distinct for a consumer
    // re-keying them
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO)
        .with_tag("a.ds", "a", "same", 0u8)
        .with_tag("b.ds", "b", "same", 1u8);
    let read_back = read(&write(&module)).expect("the shadow rows read");
    assert_eq!(read_back.tags(), [
        MemberTag {
            decl: "a".to_owned(),
            file: "a.ds".to_owned(),
            name: "same".to_owned(),
            id: 0
        },
        MemberTag {
            decl: "b".to_owned(),
            file: "b.ds".to_owned(),
            name: "same".to_owned(),
            id: 1
        },
    ]);
}

/// A blocks payload declaring 2^32 code words: the count itself must
/// reject as malformed data — a pc beyond u32 is unrepresentable, and the
/// reader never panics on any input. No writer can emit this file, so it
/// is hand-assembled: the minimal four-section module.
#[test]
fn code_word_count_beyond_u32_rejected() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&[FORMAT_VERSION, 0, 0, 0]); // version, target tag, flags, collector flags
    bytes.extend_from_slice(&[0u8; 16]); // collector hook slots
    bytes.extend_from_slice(&0u32.to_le_bytes()); // max call depth
    bytes.extend_from_slice(&0u32.to_le_bytes()); // IR-version checksum
    bytes.extend_from_slice(&[0u8; BODY_DIGEST_LEN]); // body digest slot, stamped before the read
    bytes.extend_from_slice(&[1, b'm']); // module name
    bytes.push(0); // dependency count
    bytes.extend_from_slice(Hash128::ZERO.as_bytes()); // source hash
    bytes.push(4); // section directory count
    let dir_entries_at = bytes.len();
    bytes.extend_from_slice(&[0u8; 12]); // four 3-byte entries, patched below
    let blocks_at = bytes.len();
    // blocks payload v8: one function "f" with no params, slots, or
    // pool entries, then the over-range code count uleb (2^32) — the
    // count rejects before the trailing tables are reached
    bytes.extend_from_slice(&[8, 1, 1, b'f', 0, 0, 0, 0]);
    bytes.extend_from_slice(&[0x80, 0x80, 0x80, 0x80, 0x10]);
    let blocks_len = bytes.len() - blocks_at;
    let type_metadata_at = bytes.len();
    bytes.extend_from_slice(&[0, 0]); // placeholder payload v0 + reserved 0
    let effect_rows_at = bytes.len();
    bytes.extend_from_slice(&[0, 0]);
    let templates_at = bytes.len();
    bytes.extend_from_slice(&[1, 0]); // templates payload v1, zero rows
    // Directory rows in canonical order: kind byte, offset uleb, length
    // uleb — every value stays under 128, so each entry is exactly three
    // bytes as reserved above.
    let rows = [
        (SectionKind::Blocks.tag(), blocks_at, blocks_len),
        (SectionKind::TypeMetadata.tag(), type_metadata_at, 2),
        (SectionKind::EffectRows.tag(), effect_rows_at, 2),
        (SectionKind::Templates.tag(), templates_at, 2),
    ];
    let mut at = dir_entries_at;
    for (kind, offset, len) in rows {
        bytes[at] = kind;
        bytes[at + 1] = u8::try_from(offset).expect("offset under 128");
        bytes[at + 2] = u8::try_from(len).expect("length under 128");
        at += 3;
    }
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("declared count beyond u32 must be rejected");
    // 64-bit hosts reject the count as malformed; 32-bit hosts reject the
    // same uleb one step earlier, as a count too large to address memory
    assert!(matches!(
        error,
        ReadError::Malformed {
            reason: "code word count exceeds the u32 pc range",
            ..
        } | ReadError::MalformedUleb { .. }
    ));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A dependency count far past the payload: the capacity hint clamps to the
/// bytes left, so the reader rejects the stream at its first absent byte
/// instead of reserving room for the declared count.
#[test]
fn huge_declared_count_rejected() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&[FORMAT_VERSION, 0, 0, 0]); // version, target tag, flags, collector flags
    bytes.extend_from_slice(&[0u8; 16]); // collector hook slots
    bytes.extend_from_slice(&0u32.to_le_bytes()); // max call depth
    bytes.extend_from_slice(&0u32.to_le_bytes()); // IR-version checksum
    bytes.extend_from_slice(&[0u8; BODY_DIGEST_LEN]); // body digest slot, stamped before the read
    bytes.extend_from_slice(&[1, b'm']); // module name
    bytes.extend_from_slice(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x20]); // dep count 2^40
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("the first dependency is absent");
    assert_eq!(error, ReadError::UnexpectedEof { at: bytes.len() });
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A chain-table count far past the payload: the capacity hint clamps to
/// the bytes left, so the reader rejects the stream at its first absent
/// chain record instead of reserving room for the declared table.
#[test]
fn huge_chain_count_rejected() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&[FORMAT_VERSION, 0, 0, 0]); // version, target tag, flags, collector flags
    bytes.extend_from_slice(&[0u8; 16]); // collector hook slots
    bytes.extend_from_slice(&0u32.to_le_bytes()); // max call depth
    bytes.extend_from_slice(&0u32.to_le_bytes()); // IR-version checksum
    bytes.extend_from_slice(&[0u8; BODY_DIGEST_LEN]); // body digest slot, stamped before the read
    bytes.extend_from_slice(&[1, b'm']); // module name
    bytes.push(0); // dependency count
    bytes.extend_from_slice(Hash128::ZERO.as_bytes()); // source hash
    bytes.push(4); // section directory count
    let dir_entries_at = bytes.len();
    bytes.extend_from_slice(&[0u8; 12]); // four 3-byte entries, patched below
    let blocks_at = bytes.len();
    // blocks payload v8: zero functions, then the chain count uleb (2^40)
    // — the first chain record is absent, so the stream ends there
    bytes.extend_from_slice(&[8, 0]);
    bytes.extend_from_slice(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x20]);
    let blocks_len = bytes.len() - blocks_at;
    let type_metadata_at = bytes.len();
    bytes.extend_from_slice(&[0, 0]); // placeholder payload v0 + reserved 0
    let effect_rows_at = bytes.len();
    bytes.extend_from_slice(&[0, 0]);
    let templates_at = bytes.len();
    bytes.extend_from_slice(&[1, 0]); // templates payload v1, zero rows
    // Directory rows in canonical order: kind byte, offset uleb, length
    // uleb — every value stays under 128, so each entry is exactly three
    // bytes as reserved above.
    let rows = [
        (SectionKind::Blocks.tag(), blocks_at, blocks_len),
        (SectionKind::TypeMetadata.tag(), type_metadata_at, 2),
        (SectionKind::EffectRows.tag(), effect_rows_at, 2),
        (SectionKind::Templates.tag(), templates_at, 2),
    ];
    let mut at = dir_entries_at;
    for (kind, offset, len) in rows {
        bytes[at] = kind;
        bytes[at + 1] = u8::try_from(offset).expect("offset under 128");
        bytes[at + 2] = u8::try_from(len).expect("length under 128");
        at += 3;
    }
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("the first chain record is absent");
    assert_eq!(error, ReadError::UnexpectedEof {
        at: type_metadata_at
    });
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// One minimal function so the spans rows have a real function table to
/// name, with the given pc-span table attached: the writer serializes
/// whatever rows the table carries, so the reader's own bounds stay the
/// only gate.
fn spans_module(spans: ds_mod::SpanTable) -> Module {
    use ds_abi::{FrameLayout, Uop};
    let function = ds_mod::Function::new(
        "f",
        FrameLayout::new(vec![ds_abi::SlotType::I64], 1, 0).expect("layout"),
        Vec::new(),
        vec![Uop::Ret { src: 0 }],
    )
    .expect("fixture validates");
    Module::new("m", TargetClass::Bytecode, Hash128::ZERO)
        .with_function(function)
        .with_pc_spans(spans)
}

/// The debug-spans payload's start: needle-searched from the file table's
/// lone entry, so each row's byte position is measured from the payload,
/// not the section tiling.
fn spans_payload_at(bytes: &[u8]) -> usize {
    let needle = b"\x01\x04m.ds";
    bytes
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("span file table present")
        - 2
}

/// The payload prefix before the first function row: version, reserved,
/// the file table, and the function count.
const SPANS_FUNC_ROW_AT: usize = 9;

/// A span function index one past u32's range refuses at the row's own
/// first byte, not the section's.
#[test]
fn a_span_function_index_over_u32_refuses_at_its_row() {
    let module = spans_module(ds_mod::SpanTable {
        files: vec!["m.ds".to_owned()],
        funcs: vec![ds_mod::FuncSpans {
            func: u32::MAX,
            regions: Vec::new(),
        }],
    });
    let mut bytes = write(&module);
    // u32::MAX encodes as the five-byte uleb ending 0x0F; raising the tail
    // to 0x10 names 2^32, one past the index word — no writer emits the
    // patched value, the same hand-damage the reader must refuse.
    let needle = [0xff, 0xff, 0xff, 0xff, 0x0f];
    let pos = bytes
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("index uleb present");
    bytes[pos + 4] = 0x10;
    restamp(&mut bytes);
    let at = spans_payload_at(&bytes) + SPANS_FUNC_ROW_AT;
    let error = read(&bytes).expect_err("index beyond u32");
    assert!(
        matches!(&error, ReadError::Malformed {
            reason: "a span function index overflows u32",
            at: row,
        } if *row == at),
        "the refusal lands on the offending row: {error:?}"
    );
    assert_eq!(error.offset(), Some(at));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A function row whose index repeats its predecessor's refuses at the
/// second row's first byte, not the section's.
#[test]
fn span_function_rows_out_of_order_refuse_at_the_second_row() {
    let module = spans_module(ds_mod::SpanTable {
        files: vec!["m.ds".to_owned()],
        funcs: vec![
            ds_mod::FuncSpans {
                func: 0,
                regions: Vec::new(),
            },
            ds_mod::FuncSpans {
                func: 0,
                regions: Vec::new(),
            },
        ],
    });
    let bytes = write(&module);
    let error = read(&bytes).expect_err("repeated function row");
    // One row (index uleb, region count) sits before the offending one.
    let at = spans_payload_at(&bytes) + SPANS_FUNC_ROW_AT + 2;
    assert!(
        matches!(&error, ReadError::Malformed {
            reason: "span function rows out of order",
            at: row,
        } if *row == at),
        "the refusal lands on the offending row: {error:?}"
    );
    assert_eq!(error.offset(), Some(at));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A function row naming an index past the module's own function table
/// refuses at the row's first byte, not the section's.
#[test]
fn a_span_row_past_the_function_table_refuses_at_its_row() {
    // One function in the module, so index 1 addresses no function.
    let module = spans_module(ds_mod::SpanTable {
        files: vec!["m.ds".to_owned()],
        funcs: vec![ds_mod::FuncSpans {
            func: 1,
            regions: Vec::new(),
        }],
    });
    let bytes = write(&module);
    let error = read(&bytes).expect_err("function past the table");
    let at = spans_payload_at(&bytes) + SPANS_FUNC_ROW_AT;
    assert!(
        matches!(&error, ReadError::Malformed {
            reason: "a span row names a function past the table",
            at: row,
        } if *row == at),
        "the refusal lands on the offending row: {error:?}"
    );
    assert_eq!(error.offset(), Some(at));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// One section's directory row position and payload range: the fixture's
/// directory starts after the fixed prefix (32 header bytes, the 2-byte name
/// `m`, the dependency count, the 16-byte source hash, and the row count),
/// and every fixture value below 128 encodes as one uleb byte, so each row is
/// three bytes.
fn section_row(bytes: &[u8], kind: SectionKind) -> (usize, usize, usize) {
    for position in 0..5 {
        let at = FIRST_KIND_BYTE + position * 3;
        let (tag, offset, len) = (bytes[at], bytes[at + 1], bytes[at + 2]);
        assert!(
            offset & 0x80 == 0 && len & 0x80 == 0,
            "the fixture's directory values are single-byte ulebs"
        );
        if tag == kind.tag() {
            return (at, usize::from(offset), usize::from(len));
        }
    }
    panic!("the fixture carries no {kind} row");
}

/// The payload range of one section.
fn section_range(bytes: &[u8], kind: SectionKind) -> (usize, usize) {
    let (_, offset, len) = section_row(bytes, kind);
    (offset, len)
}

/// One function fixture the payload byte patches start from: the
/// writer's own bytes, so the reader's framing checks stay satisfied.
fn one_function() -> Module {
    use ds_abi::{FrameLayout, SlotType::I64, Uop};
    let function = ds_mod::Function::new(
        "f",
        FrameLayout::new(vec![I64], 1, 0).expect("fixture layout"),
        Vec::new(),
        vec![Uop::Ret { src: 0 }],
    )
    .expect("the fixture body validates");
    Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_function(function)
}

/// The one-function record's bytes from the name length to the slot tag:
/// `f` and its three counts stay below 128, so each is one byte.
const FUNCTION_HEAD: [u8; 6] = [1, b'f', 1, 0, 1, 1];

/// The single occurrence of `needle` in `bytes`.
fn locate(bytes: &[u8], needle: &[u8]) -> usize {
    let mut found = bytes
        .windows(needle.len())
        .enumerate()
        .filter(|(_, window)| *window == needle)
        .map(|(at, _)| at);
    let at = found.next().expect("the fixture carries the needle");
    assert!(found.next().is_none(), "the needle is unique");
    at
}

/// A chain row addresses a function of this module's own table and a tail
/// index addresses the chain table: the builder carries any value the
/// lowerer's splice produces, so the reader's two bounds are the gates.
#[test]
fn chain_rows_past_their_tables_rejected() {
    let module =
        Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_chain(ds_mod::EvidenceChain {
            func: 0,
            dep: None,
            next: Vec::new(),
            keyed: Vec::new(),
        });
    let error = read(&write(&module)).expect_err("chain past the function table");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("chain function index escapes")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);

    let module = one_function().with_chain(ds_mod::EvidenceChain {
        func: 0,
        dep: None,
        next: vec![2],
        keyed: Vec::new(),
    });
    let error = read(&write(&module)).expect_err("chain tail past the chain table");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("chain tail index escapes")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A template row's two name fields are its identity and its declaring
/// file: an empty or repeated body name and an empty file name refuse,
/// so a consumer never re-instantiates a body it cannot address.
#[test]
fn template_row_rules_rejected() {
    let empty_name = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_template(
        "",
        "m.ds",
        vec![1],
        vec![2],
    );
    let error = read(&write(&empty_name)).expect_err("an empty template name");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. } if reason.contains("empty template name")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);

    let repeated = Module::new("m", TargetClass::Bytecode, Hash128::ZERO)
        .with_template("sift", "a.ds", vec![1], vec![2])
        .with_template("sift", "b.ds", vec![3], vec![4]);
    let error = read(&write(&repeated)).expect_err("a repeated template name");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("repeated template name")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);

    let empty_file = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_template(
        "sift",
        "",
        vec![1],
        vec![2],
    );
    let error = read(&write(&empty_file)).expect_err("an empty template file name");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("empty template file name")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A span region must name a position inside the covered body and a file
/// of the section's own table, and the rows must ascend: the writer
/// serializes whatever table the lowerer hands it, so the reader's bounds
/// stay the only gate.
#[test]
fn span_region_classes_rejected() {
    let files = || vec!["m.ds".to_owned()];
    let region = |pc: u32, file: u16, line: u32| {
        vec![ds_mod::FuncSpans {
            func: 0,
            regions: vec![ds_mod::SpanRegion {
                pc,
                at: ds_mod::SpanLocation { file, line, col: 1 },
            }],
        }]
    };
    // the fixture body is one word, so pc 1 is past it
    let past_body = spans_module(ds_mod::SpanTable {
        files: files(),
        funcs: region(1, 0, 1),
    });
    let error = read(&write(&past_body)).expect_err("a region past the body");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("a region pc past its function's code")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);

    let past_files = spans_module(ds_mod::SpanTable {
        files: files(),
        funcs: region(0, 1, 1),
    });
    let error = read(&write(&past_files)).expect_err("a region past the file table");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("a span region names a file past the table")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);

    // a source position is 1-based: a zero line names no byte
    let zero_line = spans_module(ds_mod::SpanTable {
        files: files(),
        funcs: region(0, 0, 0),
    });
    let error = read(&write(&zero_line)).expect_err("a zero line");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("zero line or column")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);

    // two regions sharing a start: the table's lookup would answer one
    let repeated = spans_module(ds_mod::SpanTable {
        files: files(),
        funcs: vec![ds_mod::FuncSpans {
            func: 0,
            regions: vec![
                ds_mod::SpanRegion {
                    pc: 0,
                    at: ds_mod::SpanLocation {
                        file: 0,
                        line: 1,
                        col: 1,
                    },
                },
                ds_mod::SpanRegion {
                    pc: 0,
                    at: ds_mod::SpanLocation {
                        file: 0,
                        line: 2,
                        col: 1,
                    },
                },
            ],
        }],
    });
    let error = read(&write(&repeated)).expect_err("repeated region starts");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("span regions out of order")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A slot byte outside the eight the ABI assigns refuses at its own byte,
/// and so does a parameter count the slot list cannot cover.
#[test]
fn frame_layout_bytes_rejected() {
    let mut bytes = write(&one_function());
    let at = locate(&bytes, &FUNCTION_HEAD);
    bytes[at + 5] = 8;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("unknown slot type");
    assert!(
        matches!(&error, ReadError::Malformed {
            reason: "unknown frame slot type",
            at: slot,
        } if *slot == at + 5),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);

    let mut bytes = write(&one_function());
    let at = locate(&bytes, &FUNCTION_HEAD);
    // one slot, five parameters: no layout can read that frame
    bytes[at + 2] = 5;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("a layout wider than its slots");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("frame layout overruns its slots")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// The entry-descriptor pair is the loader's: the on-disk words are zero,
/// and a module carrying a filled word is one a loader wrote.
#[test]
fn nonzero_entry_descriptor_rejected() {
    let mut bytes = write(&one_function());
    let (offset, len) = section_range(&bytes, SectionKind::Blocks);
    // the two trailing counts (chains, tags) follow the lone function
    // record, whose entry pair closes it
    let entry_at = offset + len - 10;
    bytes[entry_at] = 1;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("a filled entry descriptor");
    assert!(
        matches!(&error, ReadError::Malformed {
            reason: "entry descriptor words must be zero on disk",
            at: word,
        } if *word == entry_at),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A bound extern's return byte is the marshaling word the FFI face
/// reads: an unknown one refuses instead of choosing a word.
#[test]
fn unknown_bound_return_rejected() {
    use ds_abi::{FrameLayout, Uop};
    use ds_mod::Function;
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_function(
        Function::new(
            "f",
            FrameLayout::new(vec![ds_abi::SlotType::I64], 1, 0).expect("layout"),
            vec![Constant::Bound {
                module: "harness-artifact".to_owned(),
                index: 0,
                ret: ds_abi::BoundRet::Int,
                params: Vec::new(),
            }],
            vec![Uop::Ret { src: 0 }],
        )
        .expect("fixture validates"),
    );
    let mut bytes = write(&module);
    let mut needle = vec![5];
    needle.extend_from_slice(b"\x10harness-artifact\x00\x01");
    let at = locate(&bytes, &needle);
    bytes[at + needle.len() - 1] = 11;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("an unknown marshaling word");
    assert!(
        matches!(&error, ReadError::Malformed { reason, .. }
            if reason.contains("unknown bound return marshaling word")),
        "{error:?}"
    );
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// The minimal ULEB128 encoding of `value`.
fn uleb(value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = value;
    while rest >= 0x80 {
        out.push(u8::try_from(rest & 0x7f).expect("low seven bits") | 0x80);
        rest >>= 7;
    }
    out.push(u8::try_from(rest).expect("high bits"));
    out
}

/// Replaces the fixture's templates payload, keeping the writer's framing:
/// every fixture offset and length stays below 128, so the replaced row is
/// still three bytes wide and the payloads behind it keep their offsets.
fn with_templates_payload(bytes: &[u8], payload: &[u8]) -> Vec<u8> {
    let (row, offset, len) = section_row(bytes, SectionKind::Templates);
    let mut out = bytes[..offset].to_vec();
    out.extend_from_slice(payload);
    out.extend_from_slice(&bytes[offset + len..]);
    out[row + 2] = u8::try_from(payload.len()).expect("the payload fits a one-byte uleb");
    out
}

/// A declared count the payload cannot hold refuses at the count: a
/// reservation sized off the declared number would end the process instead of
/// answering a diagnostic, so the name set is sized off the bytes left.
#[test]
fn fabricated_template_count_refuses_at_the_count() {
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_template(
        "sift",
        "m.ds",
        vec![1],
        vec![2],
    );
    let bytes = write(&module);
    let (offset, _) = section_range(&bytes, SectionKind::Templates);
    let mut payload = vec![bytes[offset]];
    payload.extend(uleb(u64::MAX));
    let mut bytes = with_templates_payload(&bytes, &payload);
    restamp(&mut bytes);

    let error = read(&bytes).expect_err("a fabricated template count");
    assert_eq!(error, ReadError::UnexpectedEof {
        at: offset + payload.len()
    });
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A bool constant's value byte is the byte at fault: the tag beside it is a
/// legal one, so the refusal must name the patched byte, not the entry's tag.
#[test]
fn an_invalid_bool_constant_byte_refuses_at_its_own_byte() {
    use ds_abi::{FrameLayout, Uop};
    use ds_mod::Function;
    let module = Module::new("m", TargetClass::Bytecode, Hash128::ZERO).with_function(
        Function::new(
            "f",
            FrameLayout::new(vec![ds_abi::SlotType::I64], 1, 0).expect("layout"),
            vec![Constant::Bool(true)],
            vec![Uop::Ret { src: 0 }],
        )
        .expect("fixture validates"),
    );
    let mut bytes = write(&module);
    // The function record: FUNCTION_HEAD (name, params, arg area, slot
    // count, slot byte), then the pool — the count uleb, the tag byte
    // (2 = bool), then the value byte.
    let at = locate(&bytes, &FUNCTION_HEAD);
    let value_at = at + FUNCTION_HEAD.len() + 2;
    bytes[value_at] = 2;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("an invalid bool byte");
    assert!(
        matches!(&error, ReadError::Malformed {
            reason: "invalid bool constant byte",
            at: value,
        } if *value == value_at),
        "the refusal lands on the value byte: {error:?}"
    );
    assert_eq!(error.offset(), Some(value_at));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}

/// A placeholder payload's reserved word is the byte at fault: the version
/// byte behind its section start is a legal one, so the refusal must name the
/// reserved word itself.
#[test]
fn a_nonzero_reserved_word_refuses_at_its_own_byte() {
    for kind in [SectionKind::TypeMetadata, SectionKind::EffectRows] {
        let mut bytes = module_bytes(true);
        let (offset, _) = section_range(&bytes, kind);
        // payload version 0 plus the reserved uleb
        bytes[offset + 1] = 1;
        restamp(&mut bytes);
        let error = read(&bytes).expect_err("a nonzero reserved word");
        assert!(
            matches!(&error, ReadError::Malformed {
                reason: "nonzero reserved field",
                at: word,
            } if *word == offset + 1),
            "{kind}: the refusal lands on the reserved word: {error:?}"
        );
        assert_eq!(error.offset(), Some(offset + 1));
        assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
    }
}

/// The debug-spans payload's reserved word is the byte at fault, beside the
/// placeholder sections' own.
#[test]
fn a_nonzero_span_reserved_word_refuses_at_its_own_byte() {
    let mut bytes = module_bytes(true);
    let (offset, _) = section_range(&bytes, SectionKind::DebugSpans);
    bytes[offset + 1] = 1;
    restamp(&mut bytes);
    let error = read(&bytes).expect_err("a nonzero reserved word");
    assert!(
        matches!(&error, ReadError::Malformed {
            reason: "nonzero reserved field",
            at: word,
        } if *word == offset + 1),
        "the refusal lands on the reserved word: {error:?}"
    );
    assert_eq!(error.offset(), Some(offset + 1));
    assert_diagnostic(&error, ErrorCode::BytecodeMalformed);
}
