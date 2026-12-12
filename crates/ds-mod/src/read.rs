//! Validating reader: rejects every corruption class with a typed
//! [`ReadError`] that maps to a structured ds-diag [`Diagnostic`].

use std::collections::HashSet;

use ds_abi::{FrameLayout, Inst, uop::MAX_FRAME_SLOTS};
use ds_diag::{Diagnostic, ErrorCode, FileId, Span};

use crate::{
    BODY_AT, BODY_DIGEST_LEN, FORMAT_VERSION, MAGIC,
    hash::Hash128,
    header::{CollectorHooks, Dep, Flags, SectionKind, TargetClass},
    module::{
        Constant, EvidenceChain, FuncRefKey, FuncSpans, Function, MemberTag, Module, SpanLocation,
        SpanRegion, SpanTable, Template, bound_param_from_tag, bound_ret_from_tag, jump_target_of,
        slot_from_tag,
    },
    write::{BLOCKS_PAYLOAD_VERSION, SPANS_PAYLOAD_VERSION, TEMPLATES_PAYLOAD_VERSION},
};

/// Everything that can be wrong with a dsmod byte stream, or with a
/// load's demand on one.
///
/// Each variant maps to one stable error code ([`ReadError::code`]) and one
/// structured diagnostic ([`ReadError::diagnostic`]).
#[derive(Clone, PartialEq, Debug, thiserror::Error)]
pub enum ReadError {
    /// The file does not start with the dsmod magic (DS4002).
    #[error("file does not start with the dsmod magic `\\0DSM`")]
    BadMagic,
    /// The format version byte is not the one this reader supports (DS4003).
    #[error("dsmod format version {found} is not supported (supported: {supported})", supported = FORMAT_VERSION)]
    UnsupportedVersion {
        /// The version byte found at offset 4.
        found: u8,
    },
    /// The target-class byte is not a member of the target enum (DS4007).
    #[error("target-class byte {tag} is not a member of the target enum")]
    BadTargetClass {
        /// The unknown tag found at offset 5.
        tag: u8,
    },
    /// The flags byte carries bits no format-version-1 reader knows (DS4004).
    #[error("unknown dsmod flag bits 0x{unknown:02x}")]
    UnknownFlags {
        /// The unknown bits found at offset 6.
        unknown: u8,
    },
    /// Input ended while more bytes were required (DS4004).
    #[error("input ended while more bytes were required (at byte {at})")]
    UnexpectedEof {
        /// Offset at which the stream ran out.
        at: usize,
    },
    /// A ULEB128 integer is over-long, overflowing, or non-canonical (DS4004).
    #[error("malformed or non-canonical ULEB128 integer at byte {at}")]
    MalformedUleb {
        /// Offset of the first byte of the integer.
        at: usize,
    },
    /// A string field is not valid UTF-8 (DS4004).
    #[error("string field is not valid UTF-8 (at byte {at})")]
    InvalidUtf8 {
        /// Offset of the first byte of the string.
        at: usize,
    },
    /// Structural corruption not covered by a more specific variant (DS4004):
    /// unknown constant tags, nonzero reserved fields, span starts past ends,
    /// non-contiguous section layouts, trailing bytes, and similar.
    #[error("malformed dsmod data at byte {at}: {reason}")]
    Malformed {
        /// Offset of the offending byte.
        at: usize,
        /// What is wrong there.
        reason: &'static str,
    },
    /// The stored source hash does not match the actual source (DS4001).
    #[error("stored source hash {stored} does not match the actual source hash {computed}")]
    HashMismatch {
        /// The hash stored in the header.
        stored: Hash128,
        /// The hash computed from the presented source bytes.
        computed: Hash128,
    },
    /// The artifact body does not match the digest its header slot
    /// stores (DS4004): the bytes behind the slot changed since the
    /// writer stamped them — one flipped byte, a truncated or spliced
    /// body, bit rot. The reader refuses before parsing anything behind
    /// the slot, so corruption answers as the corrupt-artifact class a
    /// cache miss-and-repair flow recompiles over, never as a wrong
    /// module.
    #[error("the artifact body does not match its digest (stored {stored}, computed {computed})")]
    BodyDigestMismatch {
        /// The digest the header slot stores.
        stored: Hash128,
        /// The digest computed over the bytes behind the slot.
        computed: Hash128,
    },
    /// The artifact's target class is not the class the loading tier
    /// expects (DS4031): the bytes are a valid dsmod file of another
    /// class, so the load door refusing them names both classes.
    #[error(
        "stored target class {stored} does not match the loading tier's expected class {expected}"
    )]
    TargetClassMismatch {
        /// The class the artifact's header carries.
        stored: TargetClass,
        /// The class the loading tier demanded.
        expected: TargetClass,
    },
    /// A directory entry names a kind no format-version-1 reader knows (DS4008).
    #[error("unknown section kind {tag} at byte {at}")]
    UnknownSectionKind {
        /// The unknown kind tag.
        tag: u8,
        /// Offset of the kind byte.
        at: usize,
    },
    /// One section kind appears more than once in the directory (DS4008).
    #[error("section {kind} appears more than once")]
    DuplicateSection {
        /// The duplicated kind.
        kind: SectionKind,
        /// Offset of the second entry's kind byte.
        at: usize,
    },
    /// A section required in every dsmod file is absent (DS4008).
    #[error("required section {kind} is missing")]
    MissingSection {
        /// The absent kind.
        kind: SectionKind,
    },
    /// A section range escapes the region after the directory, overlaps the
    /// header, or extends past end of file (DS4008).
    #[error("section {kind} at offset {offset} with length {len} escapes the file bounds")]
    SectionOverrun {
        /// The offending kind.
        kind: SectionKind,
        /// Directory-declared payload offset.
        offset: usize,
        /// Directory-declared payload length.
        len: usize,
    },
    /// The directory's kinds are not in the writer's canonical order
    /// (DS4008). Transposed rows with equal-length payloads still tile, but
    /// the writer re-emits canonical order, so accepting them would break
    /// byte stability.
    #[error("section {kind} at byte {at} is out of canonical order (expected {expected})")]
    NonCanonicalSectionOrder {
        /// The kind found at the off-position.
        kind: SectionKind,
        /// The kind the canonical order places at that position.
        expected: SectionKind,
        /// Offset of the offending kind byte.
        at: usize,
    },
}

impl ReadError {
    /// The stable registry code for this error class.
    #[must_use]
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::BadMagic => ErrorCode::ModuleBadMagic,
            Self::UnsupportedVersion { .. } => ErrorCode::ModuleVersionUnsupported,
            Self::BadTargetClass { .. } => ErrorCode::ModuleBadTargetClass,
            Self::HashMismatch { .. } => ErrorCode::ModuleHashMismatch,
            Self::TargetClassMismatch { .. } => ErrorCode::ModuleTargetClassMismatch,
            Self::BodyDigestMismatch { .. }
            | Self::UnknownFlags { .. }
            | Self::UnexpectedEof { .. }
            | Self::MalformedUleb { .. }
            | Self::InvalidUtf8 { .. }
            | Self::Malformed { .. } => ErrorCode::BytecodeMalformed,
            Self::UnknownSectionKind { .. }
            | Self::DuplicateSection { .. }
            | Self::MissingSection { .. }
            | Self::SectionOverrun { .. }
            | Self::NonCanonicalSectionOrder { .. } => ErrorCode::ModuleSectionMalformed,
        }
    }

    /// The byte offset the error points at, when the reader knows it.
    #[must_use]
    pub const fn offset(&self) -> Option<usize> {
        match self {
            Self::BadMagic => Some(0),
            Self::UnsupportedVersion { .. } => Some(4),
            Self::BadTargetClass { .. } | Self::TargetClassMismatch { .. } => Some(5),
            Self::UnknownFlags { .. } => Some(6),
            Self::BodyDigestMismatch { .. } => Some(BODY_AT - BODY_DIGEST_LEN),
            Self::UnexpectedEof { at }
            | Self::MalformedUleb { at }
            | Self::InvalidUtf8 { at }
            | Self::Malformed { at, .. }
            | Self::UnknownSectionKind { at, .. }
            | Self::NonCanonicalSectionOrder { at, .. }
            | Self::DuplicateSection { at, .. } => Some(*at),
            Self::HashMismatch { .. } | Self::MissingSection { .. } => None,
            Self::SectionOverrun { offset, .. } => Some(*offset),
        }
    }

    /// Builds the structured diagnostic for this error, with spans over the
    /// dsmod file registered under `file`.
    #[must_use]
    pub fn diagnostic(&self, file: FileId) -> Diagnostic {
        let mut diagnostic = Diagnostic::error(self.code(), self.to_string());
        if let Some(at) = self.offset() {
            let at = u32::try_from(at).unwrap_or(u32::MAX);
            diagnostic = diagnostic.with_primary(Span::new(file, at, at), "invalid dsmod data");
        }
        diagnostic
    }
}

/// Parses and validates a dsmod module from `bytes`.
///
/// Validates the magic, format version, target class, flags, ULEB bounds,
/// section framing (canonical kind order, bounds, tiling), and every
/// payload. The checked source hash is verified
/// separately by [`read_checked`], because the source bytes are not part of
/// the module file.
///
/// # Errors
///
/// Returns the first [`ReadError`] found; the reader never panics on any
/// input.
pub fn read(bytes: &[u8]) -> Result<Module, ReadError> {
    if bytes.first_chunk::<4>() != Some(&MAGIC) {
        return Err(ReadError::BadMagic);
    }
    let mut p = Cursor::new(bytes);
    p.pos = 4;
    let version = p.u8()?;
    if version != FORMAT_VERSION {
        return Err(ReadError::UnsupportedVersion { found: version });
    }
    let tag = p.u8()?;
    // The class is refused at its own byte: an unknown tag must not answer
    // as some field behind it ending the input.
    let class = TargetClass::from_tag(tag).ok_or(ReadError::BadTargetClass { tag })?;
    let flags = Flags::from_bits(p.u8()?).map_err(|unknown| ReadError::UnknownFlags { unknown })?;
    let collector_flags = p.u8()?;
    let slot0 = p.u64le()?;
    let slot1 = p.u64le()?;
    let collector = CollectorHooks::from_raw(slot0, slot1, collector_flags);
    let max_call_depth = p.u32le()?;
    let ir_checksum = p.u32le()?;
    // The body digest: verified over every byte behind its slot before
    // any field behind it parses, so a flipped byte anywhere in the
    // artifact refuses as the corrupt-artifact class instead of decoding
    // to a wrong module. The slot sits at the fixed prefix's end; the
    // hash16 read above proves the file carries it whole.
    let stored = p.hash16()?;
    let computed = Hash128::compute(&bytes[BODY_AT..]);
    if stored != computed {
        return Err(ReadError::BodyDigestMismatch { stored, computed });
    }
    // The variable header fields follow the fixed prefix; the triple string
    // comes first among them, before the module name.
    let target = match class {
        TargetClass::Triple(_) => TargetClass::Triple(p.utf8()?.to_owned()),
        class => class,
    };
    let name = p.utf8()?.to_owned();
    let dep_count = p.count()?;
    let mut deps = Vec::with_capacity(p.capacity_for(dep_count, 17));
    for _ in 0..dep_count {
        let name = p.utf8()?.to_owned();
        let content_hash = p.hash16()?;
        deps.push(Dep { name, content_hash });
    }
    let source_hash = p.hash16()?;

    // Section directory: (kind byte offset, kind, payload offset, length).
    let section_count = p.count()?;
    // one slot per kind, sized off the kind table so a new kind cannot
    // index past it
    let mut sections: [Option<(usize, usize)>; SectionKind::ALL.len()] =
        [None; SectionKind::ALL.len()];
    let mut entries: Vec<(usize, SectionKind, usize, usize)> =
        Vec::with_capacity(p.capacity_for(section_count, 3));
    for _ in 0..section_count {
        let at = p.abs();
        let tag = p.u8()?;
        let Some(kind) = SectionKind::from_tag(tag) else {
            return Err(ReadError::UnknownSectionKind { tag, at });
        };
        let offset = p.count()?;
        let len = p.count()?;
        if sections[kind.index()].is_some() {
            return Err(ReadError::DuplicateSection { kind, at });
        }
        sections[kind.index()] = Some((offset, len));
        entries.push((at, kind, offset, len));
    }
    let dir_end = p.abs();

    // Framing: every section lives after the directory and inside the file.
    for &(_, kind, offset, len) in &entries {
        let end = offset.checked_add(len);
        if offset < dir_end || end.is_none_or(|end| end > bytes.len()) {
            return Err(ReadError::SectionOverrun { kind, offset, len });
        }
    }
    for kind in [
        SectionKind::Blocks,
        SectionKind::TypeMetadata,
        SectionKind::EffectRows,
        SectionKind::Templates,
    ] {
        if sections[kind.index()].is_none() {
            return Err(ReadError::MissingSection { kind });
        }
    }
    // Canonical kind order: the writer emits kinds in `SectionKind::ALL`
    // order (DebugSpans last and optional), and a directory holds at most
    // five distinct kinds, so zipping against `ALL` walks every entry.
    // Transposed rows with equal-length payloads still tile below, but the
    // writer re-emits canonical order, so they must not be accepted.
    for (&(at, kind, ..), &expected) in entries.iter().zip(SectionKind::ALL.iter()) {
        if kind != expected {
            return Err(ReadError::NonCanonicalSectionOrder { kind, expected, at });
        }
    }
    // Canonical layout: payloads tile the region after the directory
    // exactly, in directory order, with no gaps, no overlaps, and no
    // trailing bytes. This is the writer's layout, so any accepted file is
    // byte-identical to its re-serialization by construction.
    let mut expected = dir_end;
    for &(_, _, offset, len) in &entries {
        if offset != expected {
            return Err(ReadError::Malformed {
                at: offset,
                reason: "non-contiguous section layout",
            });
        }
        expected += len;
    }
    if expected != bytes.len() {
        return Err(ReadError::Malformed {
            at: expected,
            reason: "trailing bytes after the last section",
        });
    }

    // Payloads.
    let (offset, len) = sections[SectionKind::Blocks.index()].expect("checked above");
    let (functions, chains, tags) = parse_blocks(bytes, offset, len, dep_count)?;
    for kind in [SectionKind::TypeMetadata, SectionKind::EffectRows] {
        let (offset, len) = sections[kind.index()].expect("checked above");
        parse_placeholder(bytes, offset, len)?;
    }
    let (offset, len) = sections[SectionKind::Templates.index()].expect("checked above");
    let templates = parse_templates(bytes, offset, len)?;
    let pc_spans = sections[SectionKind::DebugSpans.index()]
        .map(|(offset, len)| {
            let code_lens: Vec<u32> = functions
                .iter()
                .map(|function| u32::try_from(function.code().len()).expect("code length fits u32"))
                .collect();
            parse_debug_spans(bytes, offset, len, &code_lens)
        })
        .transpose()?;

    Ok(Module {
        target,
        flags,
        name,
        deps,
        source_hash,
        collector,
        max_call_depth,
        ir_checksum,
        functions,
        chains,
        tags,
        templates,
        pc_spans,
    })
}

/// Parses the templates payload, version 1: per declared generic body
/// its plan name, declaring file name, derive-expanded tree, and
/// checked-records bundle. The names name a declared body the function
/// table addresses only through its instances, so they must be unique;
/// the tree and records payloads are opaque here (the producer encodes
/// them, the consumer decodes them) and the reader only bounds them.
fn parse_templates(bytes: &[u8], offset: usize, len: usize) -> Result<Vec<Template>, ReadError> {
    let mut p = Cursor::section(bytes, offset, len);
    if p.u8()? != TEMPLATES_PAYLOAD_VERSION {
        return Err(malformed(offset, "unsupported section payload version"));
    }
    let count = p.count()?;
    let mut templates = Vec::with_capacity(p.capacity_for(count, 8));
    // the declared count runs ahead of the rows it counts, so the reservation
    // holds no more than the bytes left can spell
    let mut seen: HashSet<&str> = HashSet::with_capacity(p.capacity_for(count, 4));
    for _ in 0..count {
        let name_at = p.abs();
        let name = p.utf8()?;
        if name.is_empty() {
            return Err(malformed(name_at, "an empty template name"));
        }
        if !seen.insert(name) {
            return Err(malformed(name_at, "a repeated template name"));
        }
        let file_at = p.abs();
        let file = p.utf8()?;
        if file.is_empty() {
            return Err(malformed(file_at, "an empty template file name"));
        }
        let tree = p.bytes()?.to_vec();
        let records = p.bytes()?.to_vec();
        templates.push(Template {
            name: name.to_owned(),
            file: file.to_owned(),
            tree,
            records,
        });
    }
    p.exhausted("trailing bytes in templates section")?;
    Ok(templates)
}

/// Like [`read`], then verifies the checked source hash against `source`
/// (PEP 552 style hash validation, never mtime).
///
/// # Errors
///
/// Returns [`ReadError::HashMismatch`] when the stored hash does not match
/// the source, plus every structural error [`read`] can return.
pub fn read_checked(bytes: &[u8], source: &[u8]) -> Result<Module, ReadError> {
    let module = read(bytes)?;
    let computed = Hash128::compute(source);
    if module.source_hash() != computed {
        return Err(ReadError::HashMismatch {
            stored: module.source_hash(),
            computed,
        });
    }
    Ok(module)
}

/// One constants-pool entry in the locked encoding.
fn parse_constant(p: &mut Cursor<'_>, dep_count: usize) -> Result<Constant, ReadError> {
    let at = p.abs();
    let tag = p.u8()?;
    match tag {
        0 => Ok(Constant::I64(i64::from_le_bytes(p.array::<8>()?))),
        1 => Ok(Constant::F64(f64::from_bits(u64::from_le_bytes(
            p.array::<8>()?,
        )))),
        2 => {
            let value_at = p.abs();
            match p.u8()? {
                0 => Ok(Constant::Bool(false)),
                1 => Ok(Constant::Bool(true)),
                _ => Err(malformed(value_at, "invalid bool constant byte")),
            }
        },
        3 => Ok(Constant::Str(p.utf8()?.to_owned())),
        4 => {
            let key = parse_funcref_key(p, at, dep_count)?;
            let func = p.uleb()?;
            let func = u32::try_from(func)
                .map_err(|_| malformed(at, "FuncRef function index exceeds u32"))?;
            Ok(Constant::FuncRef { key, func })
        },
        5 => {
            let module = p.utf8()?.to_owned();
            let index = p.uleb()?;
            let index = u32::try_from(index)
                .map_err(|_| malformed(at, "bound symbol index exceeds u32"))?;
            let ret_at = p.abs();
            let ret = bound_ret_from_tag(p.u8()?)
                .ok_or_else(|| malformed(ret_at, "unknown bound return marshaling word"))?;
            let params_at = p.abs();
            let count = p.uleb()?;
            let count = u8::try_from(count).map_err(|_| {
                malformed(
                    params_at,
                    "bound parameter crossing count exceeds the frame's parameter bound",
                )
            })?;
            let count = usize::from(count);
            let mut params = Vec::with_capacity(count);
            for _ in 0..count {
                let tag_at = p.abs();
                let tag = p.u8()?;
                params.push(
                    bound_param_from_tag(tag)
                        .ok_or_else(|| malformed(tag_at, "unknown bound parameter crossing"))?,
                );
            }
            Ok(Constant::Bound {
                module,
                index,
                ret,
                params,
            })
        },
        6 => {
            let key = parse_funcref_key(p, at, dep_count)?;
            let func = p.uleb()?;
            let func = u32::try_from(func)
                .map_err(|_| malformed(at, "a native call's row index exceeds u32"))?;
            let count_at = p.abs();
            let count = p.uleb()?;
            let count = usize::try_from(count)
                .ok()
                .filter(|&count| (1..=usize::from(MAX_FRAME_SLOTS)).contains(&count))
                .ok_or_else(|| {
                    malformed(count_at, "a native call's answer span is empty or too wide")
                })?;
            let bytes = p.run(count, 1)?;
            let mut answer = Vec::with_capacity(count);
            for (index, &tag) in bytes.iter().enumerate() {
                answer.push(
                    slot_from_tag(tag).ok_or_else(|| {
                        malformed(count_at + 1 + index, "unknown answer word type")
                    })?,
                );
            }
            Ok(Constant::NativeCall { key, func, answer })
        },
        7 => {
            let nargs_at = p.abs();
            let nargs = p.uleb()?;
            let nargs = u8::try_from(nargs)
                .map_err(|_| malformed(nargs_at, "a callable call's argument count exceeds u8"))?;
            let count_at = p.abs();
            let count = p.uleb()?;
            let count = usize::try_from(count)
                .ok()
                .filter(|&count| (1..=usize::from(MAX_FRAME_SLOTS)).contains(&count))
                .ok_or_else(|| {
                    malformed(
                        count_at,
                        "a callable call's answer span is empty or too wide",
                    )
                })?;
            let bytes = p.run(count, 1)?;
            let mut answer = Vec::with_capacity(count);
            for (index, &tag) in bytes.iter().enumerate() {
                answer.push(
                    slot_from_tag(tag).ok_or_else(|| {
                        malformed(count_at + 1 + index, "unknown answer word type")
                    })?,
                );
            }
            Ok(Constant::CallsSpan { nargs, answer })
        },
        _ => Err(malformed(at, "unknown constant tag")),
    }
}

/// One `FuncRef` key selector: a dependency-list position or a native-surface
/// name.
fn parse_funcref_key(
    p: &mut Cursor<'_>,
    at: usize,
    dep_count: usize,
) -> Result<FuncRefKey, ReadError> {
    let key_at = p.abs();
    let key = match p.u8()? {
        0 => {
            let position_at = p.abs();
            let position = p.uleb()?;
            let position = u32::try_from(position)
                .map_err(|_| malformed(at, "FuncRef dep position exceeds u32"))?;
            if !usize::try_from(position).is_ok_and(|position| position <= dep_count) {
                return Err(malformed(
                    position_at,
                    "FuncRef dep position past the dependency list",
                ));
            }
            FuncRefKey::Dep(position)
        },
        1 => FuncRefKey::Native(p.utf8()?.to_owned()),
        _ => return Err(malformed(key_at, "unknown FuncRef key selector")),
    };
    Ok(key)
}

/// The parsed blocks payload's tables: the function records, the
/// evidence chains, and the tag table.
type BlocksTables = (Vec<Function>, Vec<EvidenceChain>, Vec<MemberTag>);

/// Parses the blocks payload, version 7: per-function records, then the
/// module-level evidence-chain table (each chain's serving body, its tail
/// indices, and its member-keyed dispatch pairs) and the tag table (each
/// row the declaring declaration name, the declaring declaration's file
/// name, the label, and the id). Each body
/// word is decoded once — every word must decode canonically at its pc, and
/// every jump must land inside the function's own body — and the stored
/// words are what the loader takes. Every chain's function index must
/// address the function list and every tail index the chain table
/// itself; the tag table must spell unique tag ids (two files of one
/// module may share a label, so rows may repeat a declaring name or a
/// label).
fn parse_blocks(
    bytes: &[u8],
    offset: usize,
    len: usize,
    dep_count: usize,
) -> Result<BlocksTables, ReadError> {
    let mut p = Cursor::section(bytes, offset, len);
    let at = p.abs();
    if p.u8()? != BLOCKS_PAYLOAD_VERSION {
        return Err(malformed(at, "unsupported section payload version"));
    }
    let count = p.count()?;
    let mut functions = Vec::with_capacity(p.capacity_for(count, 14));
    for _ in 0..count {
        let record_at = p.abs();
        let name = p.utf8()?.to_owned();
        let params_len = p.count()?;
        let arg_area_len = p.count()?;
        let slot_count = p.count()?;
        let slots_at = p.abs();
        let slot_bytes = p.run(slot_count, 1)?;
        let mut slots = Vec::with_capacity(slot_count);
        for (index, &tag) in slot_bytes.iter().enumerate() {
            let at = slots_at + index;
            slots.push(slot_from_tag(tag).ok_or_else(|| malformed(at, "unknown frame slot type"))?);
        }
        let layout = FrameLayout::new(slots, params_len, arg_area_len)
            .map_err(|_| malformed(record_at, "frame layout overruns its slots"))?;
        let const_count = p.count()?;
        let mut constants = Vec::with_capacity(p.capacity_for(const_count, 2));
        for _ in 0..const_count {
            constants.push(parse_constant(&mut p, dep_count)?);
        }
        let count_at = p.abs();
        let code_count = p.count()?;
        // pcs are u32; a larger declared count is malformed data, not a
        // mid-loop panic (the reader never panics on any input)
        let code_count = u32::try_from(code_count)
            .map_err(|_| malformed(count_at, "code word count exceeds the u32 pc range"))?;
        let code_len = usize::try_from(code_count)
            .map_err(|_| malformed(count_at, "code word count exceeds usize"))?;
        let code_at = p.abs();
        let code_bytes = p.run(code_len, 4)?;
        let mut code = Vec::with_capacity(code_len);
        let mut at = code_at;
        let (chunks, _) = code_bytes.as_chunks::<4>();
        for (pc, chunk) in (0..code_count).zip(chunks) {
            let word = u32::from_le_bytes(*chunk);
            let inst = Inst::decode(pc, word)
                .map_err(|_| malformed(at, "code word does not decode to an instruction"))?;
            if let Inst::Uop(uop) = inst
                && let Some(target) = jump_target_of(uop)
                && target >= code_count
            {
                return Err(malformed(at, "jump target escapes the function body"));
            }
            code.push(word);
            at += 4;
        }
        // Entry-descriptor placeholder word pair: zero on disk; the loader
        // fills the tier pointers at install time.
        let entry_at = p.abs();
        if p.u32le()? != 0 || p.u32le()? != 0 {
            return Err(malformed(
                entry_at,
                "entry descriptor words must be zero on disk",
            ));
        }
        functions.push(Function::from_words(name, layout, constants, code));
    }
    let chain_count = p.count()?;
    let mut chains = Vec::with_capacity(p.capacity_for(chain_count, 2));
    for _ in 0..chain_count {
        let chain_at = p.abs();
        let dep = if p.u8()? == 0 {
            None
        } else {
            let at = p.abs();
            let dep = p.uleb()?;
            let dep =
                u32::try_from(dep).map_err(|_| malformed(at, "chain dep position exceeds u32"))?;
            Some(dep)
        };
        let func = p.uleb()?;
        let func = u32::try_from(func)
            .map_err(|_| malformed(chain_at, "chain function index exceeds u32"))?;
        if dep.is_none() && !usize::try_from(func).is_ok_and(|func| func < functions.len()) {
            return Err(malformed(
                chain_at,
                "chain function index escapes the function table",
            ));
        }
        let tail_count = p.count()?;
        let mut next = Vec::with_capacity(tail_count.min(p.remaining()));
        for _ in 0..tail_count {
            let tail_at = p.abs();
            let tail = p.uleb()?;
            let tail = u32::try_from(tail)
                .map_err(|_| malformed(tail_at, "chain tail index exceeds u32"))?;
            if !usize::try_from(tail).is_ok_and(|tail| tail < chain_count) {
                return Err(malformed(
                    tail_at,
                    "chain tail index escapes the chain table",
                ));
            }
            next.push(tail);
        }
        let keyed_count = p.count()?;
        let mut keyed = Vec::with_capacity(keyed_count.min(p.remaining()));
        for _ in 0..keyed_count {
            let pair_at = p.abs();
            let tag = p.u8()?;
            let tail = p.uleb()?;
            let tail = u32::try_from(tail)
                .map_err(|_| malformed(pair_at, "keyed chain index exceeds u32"))?;
            if !usize::try_from(tail).is_ok_and(|tail| tail < chain_count) {
                return Err(malformed(
                    pair_at,
                    "keyed chain index escapes the chain table",
                ));
            }
            keyed.push((tag, tail));
        }
        chains.push(EvidenceChain {
            func,
            dep,
            next,
            keyed,
        });
    }
    let tag_count = p.count()?;
    let mut tags = Vec::with_capacity(p.capacity_for(tag_count, 2));
    let mut ids = HashSet::new();
    for _ in 0..tag_count {
        let decl = p.utf8()?.to_owned();
        let file = p.utf8()?.to_owned();
        let name = p.utf8()?.to_owned();
        let id_at = p.abs();
        let id = p.uleb()?;
        let id = u8::try_from(id).map_err(|_| malformed(id_at, "tag id exceeds u8"))?;
        // the id is the identity: two files of one module may declare one
        // label (distinct atoms, distinct ids), so rows may repeat a
        // declaring name or a label — only the id space is unique
        if !ids.insert(id) {
            return Err(malformed(id_at, "duplicate tag-table id"));
        }
        tags.push(MemberTag {
            decl,
            file,
            name,
            id,
        });
    }
    p.exhausted("trailing bytes in blocks section")?;
    Ok((functions, chains, tags))
}

/// Parses a versioned placeholder payload (type metadata, effect rows):
/// payload version 0 plus a reserved zero uleb, inside
/// the locked framing.
fn parse_placeholder(bytes: &[u8], offset: usize, len: usize) -> Result<(), ReadError> {
    let mut p = Cursor::section(bytes, offset, len);
    let at = p.abs();
    if p.u8()? != 0 {
        return Err(malformed(at, "unsupported section payload version"));
    }
    let reserved_at = p.abs();
    if p.uleb()? != 0 {
        return Err(malformed(reserved_at, "nonzero reserved field"));
    }
    p.exhausted("trailing bytes in placeholder section")
}

/// Parses the strippable debug-spans payload: the pc-to-span table.
/// `code_lens` maps each function's table index to its body length, so a
/// region naming a pc past its function's own code refuses here — the
/// section never serves a position no instruction occupies.
fn parse_debug_spans(
    bytes: &[u8],
    offset: usize,
    len: usize,
    code_lens: &[u32],
) -> Result<SpanTable, ReadError> {
    let mut p = Cursor::section(bytes, offset, len);
    if p.u8()? != SPANS_PAYLOAD_VERSION {
        return Err(malformed(offset, "unsupported section payload version"));
    }
    let reserved_at = p.abs();
    if p.uleb()? != 0 {
        return Err(malformed(reserved_at, "nonzero reserved field"));
    }
    let file_count = p.count()?;
    let mut files = Vec::with_capacity(file_count.min(4096));
    for _ in 0..file_count {
        let name_at = p.abs();
        let name = p.utf8()?;
        if name.is_empty() {
            return Err(malformed(name_at, "an empty span file name"));
        }
        files.push(name.to_owned());
    }
    let func_count = p.count()?;
    let mut funcs = Vec::with_capacity(func_count.min(4096));
    let mut prev_func = None;
    for _ in 0..func_count {
        let row_at = p.abs();
        let func = u32::try_from(p.count()?)
            .map_err(|_| malformed(row_at, "a span function index overflows u32"))?;
        if let Some(prev) = prev_func
            && func <= prev
        {
            return Err(malformed(row_at, "span function rows out of order"));
        }
        prev_func = Some(func);
        let Some(code_len) = code_lens
            .get(
                usize::try_from(func)
                    .map_err(|_| malformed(row_at, "a span function index overflows usize"))?,
            )
            .copied()
        else {
            return Err(malformed(
                row_at,
                "a span row names a function past the table",
            ));
        };
        let region_count = p.count()?;
        let mut regions = Vec::with_capacity(region_count.min(4096));
        let mut prev_pc = None;
        for _ in 0..region_count {
            let at = p.abs();
            let pc = u32::try_from(p.count()?)
                .map_err(|_| malformed(at, "a region pc overflows u32"))?;
            if let Some(prev) = prev_pc
                && pc <= prev
            {
                return Err(malformed(at, "span regions out of order"));
            }
            prev_pc = Some(pc);
            if pc >= code_len {
                return Err(malformed(at, "a region pc past its function's code"));
            }
            let file = u16::try_from(p.count()?)
                .map_err(|_| malformed(at, "a span region's file index overflows u16"))?;
            if usize::from(file) >= files.len() {
                return Err(malformed(at, "a span region names a file past the table"));
            }
            let line = u32::try_from(p.count()?)
                .map_err(|_| malformed(at, "a region line overflows u32"))?;
            let col = u32::try_from(p.count()?)
                .map_err(|_| malformed(at, "a region column overflows u32"))?;
            if line == 0 || col == 0 {
                return Err(malformed(at, "a span region carries a zero line or column"));
            }
            regions.push(SpanRegion {
                pc,
                at: SpanLocation { file, line, col },
            });
        }
        funcs.push(FuncSpans { func, regions });
    }
    p.exhausted("trailing bytes in debug-spans section")?;
    Ok(SpanTable { files, funcs })
}

fn malformed(at: usize, reason: &'static str) -> ReadError {
    ReadError::Malformed { at, reason }
}

/// Bounds-checked forward cursor over the whole file or one section.
///
/// `pos` is relative to `buf`; `abs()` converts to a whole-file offset so
/// diagnostics point at real bytes.
struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
    origin: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self {
            buf,
            pos: 0,
            origin: 0,
        }
    }

    fn section(buf: &'a [u8], offset: usize, len: usize) -> Self {
        Self {
            buf: &buf[offset..offset + len],
            pos: 0,
            origin: offset,
        }
    }

    fn abs(&self) -> usize {
        self.origin + self.pos
    }

    /// Bytes left in this cursor's buffer.
    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    /// A presized capacity for a declared count, clamped to what the
    /// remaining bytes can hold at `min_elem` bytes per element: a corrupt
    /// count cannot allocate ahead of the loop that rejects it.
    fn capacity_for(&self, count: usize, min_elem: usize) -> usize {
        count.min(self.remaining() / min_elem)
    }

    /// The next `n` bytes, or `UnexpectedEof` when the run escapes the
    /// buffer.
    fn take(&mut self, n: usize) -> Result<&'a [u8], ReadError> {
        let at = self.abs();
        // A `wrapping_add` lands below `pos` only on overflow, and `get`
        // rejects that reversed range like any other over-long one.
        let end = self.pos.wrapping_add(n);
        let bytes = self
            .buf
            .get(self.pos..end)
            .ok_or(ReadError::UnexpectedEof { at })?;
        self.pos = end;
        Ok(bytes)
    }

    fn u8(&mut self) -> Result<u8, ReadError> {
        Ok(self.take(1)?[0])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], ReadError> {
        self.take(N).map(|bytes| {
            let mut out = [0; N];
            out.copy_from_slice(bytes);
            out
        })
    }

    /// A run of `count` fixed-size elements of `elem` bytes each, taken in
    /// one bounds check and walked from the returned slice.
    fn run(&mut self, count: usize, elem: usize) -> Result<&'a [u8], ReadError> {
        let at = self.abs();
        let len = count
            .checked_mul(elem)
            .ok_or(ReadError::UnexpectedEof { at })?;
        self.take(len)
    }

    fn u32le(&mut self) -> Result<u32, ReadError> {
        Ok(u32::from_le_bytes(self.array::<4>()?))
    }

    fn u64le(&mut self) -> Result<u64, ReadError> {
        Ok(u64::from_le_bytes(self.array::<8>()?))
    }

    fn hash16(&mut self) -> Result<Hash128, ReadError> {
        self.array::<16>().map(Hash128::new)
    }

    /// Decodes a canonical ULEB128 integer: at most ten bytes, no u64
    /// overflow, no redundant trailing zero byte.
    fn uleb(&mut self) -> Result<u64, ReadError> {
        let at = self.abs();
        let mut value = 0u64;
        for i in 0..10 {
            let byte = self.u8()?;
            if i == 9 {
                // Tenth byte: a single value bit remains.
                if byte & 0x7f > 1 || byte & 0x80 != 0 || byte == 0 {
                    return Err(ReadError::MalformedUleb { at });
                }
                return Ok(value | (u64::from(byte & 0x7f) << 63));
            }
            value |= u64::from(byte & 0x7f) << (i * 7);
            if byte & 0x80 == 0 {
                if i > 0 && byte == 0 {
                    return Err(ReadError::MalformedUleb { at });
                }
                return Ok(value);
            }
        }
        unreachable!("loop returns within ten bytes")
    }

    /// A count or offset field: a uleb small enough to address memory.
    fn count(&mut self) -> Result<usize, ReadError> {
        usize::try_from(self.uleb()?).map_err(|_| ReadError::MalformedUleb { at: self.abs() - 1 })
    }

    fn bytes(&mut self) -> Result<&'a [u8], ReadError> {
        let len = self.count()?;
        self.take(len)
    }

    fn utf8(&mut self) -> Result<&'a str, ReadError> {
        let len = self.count()?;
        let at = self.abs();
        let bytes = self.take(len)?;
        core::str::from_utf8(bytes).map_err(|_| ReadError::InvalidUtf8 { at })
    }

    fn exhausted(&self, reason: &'static str) -> Result<(), ReadError> {
        if self.pos == self.buf.len() { Ok(()) } else { Err(malformed(self.abs(), reason)) }
    }
}
