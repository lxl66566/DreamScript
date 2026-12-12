//! Byte-stable writer: the same [`Module`] value always serializes to the
//! same bytes.

use crate::{
    BODY_AT, BODY_DIGEST_LEN, FORMAT_VERSION, MAGIC,
    hash::Hash128,
    header::{SectionKind, TargetClass},
    module::{
        Constant, EvidenceChain, FuncRefKey, Function, MemberTag, Module, SpanTable, Template,
        bound_param_tag, bound_ret_tag, slot_tag,
    },
    varint::{put_uleb, uleb_len},
};

/// The blocks-section payload version this crate writes and reads.
/// Version 2 appends the module-level evidence-chain table after the
/// function records; version 3 appends the tag table; version 4 drops the
/// entry staging table; version 5 carries each tag
/// row's declaring declaration name beside the label; version 6 appends
/// the member-keyed dispatch table to each evidence chain; version 7
/// carries each tag row's declaring declaration file beside the name,
/// the declaring identity two same-label declarations in one package
/// need to stay distinct rows a consumer can re-key.
pub(crate) const BLOCKS_PAYLOAD_VERSION: u8 = 8;

/// The templates section's payload version: one row per declared generic
/// body. Version 1 is the section's first producer; a later reshape
/// bumps it.
pub(crate) const TEMPLATES_PAYLOAD_VERSION: u8 = 1;

/// The debug-spans section's payload version: the pc-to-span table's
/// encoding (the file table plus per-function regions). Version 1 is
/// the section's first real producer; no earlier encoding ever shipped,
/// so the version byte starts here and a later reshape bumps it.
pub(crate) const SPANS_PAYLOAD_VERSION: u8 = 1;

/// Serializes `module` deterministically: equal modules produce equal
/// bytes, and reading the output back yields a module that serializes to
/// the identical bytes again. The body digest is stamped last, over the
/// finished bytes behind its slot.
#[must_use]
pub fn write(module: &Module) -> Vec<u8> {
    // Section payload lengths in canonical (directory) order. Measuring runs
    // the same encoders over a counting sink, so the output buffer is
    // allocated once at its exact length and every payload lands in it
    // directly.
    let placeholder_len = measure(placeholder_into);
    let mut entries: Vec<(SectionKind, usize)> = Vec::with_capacity(5);
    entries.push((
        SectionKind::Blocks,
        measure(|out| {
            blocks_into(out, module.functions(), module.chains(), module.tags());
        }),
    ));
    entries.push((SectionKind::TypeMetadata, placeholder_len));
    entries.push((SectionKind::EffectRows, placeholder_len));
    entries.push((
        SectionKind::Templates,
        measure(|out| templates_into(out, module.templates())),
    ));
    if let Some(spans) = module.pc_spans() {
        entries.push((
            SectionKind::DebugSpans,
            measure(|out| spans_into(out, spans)),
        ));
    }

    // The directory size depends on the offsets it assigns, which depend on
    // its own size; both grow monotonically, so iterate to the fixed point.
    let base = measure(|out| header_into(out, module));
    let count = u64::try_from(entries.len()).expect("section count fits u64");
    let mut dir_end = base + uleb_len(count) + entries.len() * 3;
    let mut offsets = Vec::with_capacity(entries.len());
    let mut stable = false;
    for _ in 0..8 {
        offsets.clear();
        let mut offset = dir_end;
        for &(_, len) in &entries {
            offsets.push(offset);
            offset += len;
        }
        let size = uleb_len(count)
            + entries
                .iter()
                .zip(&offsets)
                .map(|(&(_, len), &offset)| 1 + uleb_len(uleb64(offset)) + uleb_len(uleb64(len)))
                .sum::<usize>();
        if base + size == dir_end {
            stable = true;
            break;
        }
        dir_end = base + size;
    }
    assert!(stable, "section directory size did not stabilize");

    let mut out = Vec::with_capacity(dir_end + entries.iter().map(|&(_, len)| len).sum::<usize>());
    header_into(&mut out, module);
    // Section directory.
    out.uleb(count);
    for (&(kind, len), &offset) in entries.iter().zip(&offsets) {
        out.push(kind.tag());
        out.uleb(uleb64(offset));
        out.uleb(uleb64(len));
    }
    debug_assert_eq!(
        out.len(),
        dir_end,
        "directory must end where payloads begin"
    );
    // Payloads, in directory order.
    for (position, &(kind, len)) in entries.iter().enumerate() {
        debug_assert_eq!(
            out.len(),
            offsets[position],
            "{kind} payload must start at its directory offset"
        );
        match kind {
            SectionKind::Blocks => {
                blocks_into(&mut out, module.functions(), module.chains(), module.tags());
            },
            SectionKind::TypeMetadata | SectionKind::EffectRows => placeholder_into(&mut out),
            SectionKind::Templates => templates_into(&mut out, module.templates()),
            SectionKind::DebugSpans => {
                let spans = module
                    .pc_spans()
                    .expect("a listed debug-spans section is present");
                spans_into(&mut out, spans);
            },
        }
        debug_assert_eq!(
            out.len(),
            offsets[position] + len,
            "{kind} payload must fill its directory range"
        );
    }
    // The body digest, stamped over everything the fixed header prefix
    // does not carry: the variable header fields, the section directory,
    // and every payload — the whole artifact behind its own slot.
    let digest = Hash128::compute(&out[BODY_AT..]);
    let at = BODY_AT - BODY_DIGEST_LEN;
    out[at..BODY_AT].copy_from_slice(digest.as_bytes());
    out
}

/// Counts the bytes one payload encoder produces.
fn measure(encode: impl FnOnce(&mut Sizing)) -> usize {
    let mut sizing = Sizing::default();
    encode(&mut sizing);
    sizing.0
}

/// The byte sink the header and payload encoders run over: the output
/// buffer itself, or a counter that produces no bytes.
trait Sink {
    /// Appends one byte.
    fn push(&mut self, byte: u8);

    /// Appends a byte run.
    fn put(&mut self, bytes: &[u8]);

    /// Appends the minimal ULEB128 encoding of `value`.
    fn uleb(&mut self, value: u64);
}

impl Sink for Vec<u8> {
    fn push(&mut self, byte: u8) {
        Vec::push(self, byte);
    }

    fn put(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }

    fn uleb(&mut self, value: u64) {
        put_uleb(self, value);
    }
}

/// The length-only sink: counts what [`Vec<u8>`] would store.
#[derive(Default)]
struct Sizing(usize);

impl Sink for Sizing {
    fn push(&mut self, _byte: u8) {
        self.0 += 1;
    }

    fn put(&mut self, bytes: &[u8]) {
        self.0 += bytes.len();
    }

    fn uleb(&mut self, value: u64) {
        self.0 += uleb_len(value);
    }
}

/// Converts an in-memory length or offset to its uleb value; lengths come
/// from memory, so they always fit u64.
fn uleb64(value: usize) -> u64 {
    u64::try_from(value).expect("length or offset fits u64")
}

/// Encodes the fixed header prefix and the variable header fields
/// (target triple, name, dependency list, source hash). The digest slot
/// is written zero here and stamped over the finished bytes by [`write`].
fn header_into<S: Sink>(out: &mut S, module: &Module) {
    out.put(&MAGIC);
    out.push(FORMAT_VERSION);
    out.push(module.target().tag());
    out.push(module.flags().bits());
    let (slot0, slot1, collector_flags) = module.collector().raw();
    out.push(collector_flags);
    out.put(&slot0.to_le_bytes());
    out.put(&slot1.to_le_bytes());
    out.put(&module.max_call_depth().to_le_bytes());
    out.put(&module.ir_checksum().to_le_bytes());
    out.put(&[0u8; BODY_DIGEST_LEN]);
    if let TargetClass::Triple(triple) = module.target() {
        put_str(out, triple);
    }
    put_str(out, module.name());
    out.uleb(uleb64(module.deps().len()));
    for dep in module.deps() {
        put_str(out, &dep.name);
        out.put(dep.content_hash.as_bytes());
    }
    out.put(module.source_hash().as_bytes());
}

fn put_str<S: Sink>(out: &mut S, s: &str) {
    put_bytes(out, s.as_bytes());
}

fn put_bytes<S: Sink>(out: &mut S, bytes: &[u8]) {
    out.uleb(uleb64(bytes.len()));
    out.put(bytes);
}

/// Versioned placeholder payload for the type-metadata and effect-rows
/// sections: payload version 0 plus a reserved zero uleb, completed
/// inside the locked framing by a payload-version bump.
fn placeholder_into<S: Sink>(out: &mut S) {
    out.push(0);
    out.uleb(0);
}

/// The blocks payload, version 7: per-function records (each with its own
/// constants pool, the locked encoding's only home) over the uop set and
/// frame layouts, then the module-level evidence-chain table and the tag
/// table. See the crate docs for the byte layout.
fn blocks_into<S: Sink>(
    out: &mut S,
    functions: &[Function],
    chains: &[EvidenceChain],
    tags: &[MemberTag],
) {
    out.push(BLOCKS_PAYLOAD_VERSION);
    out.uleb(uleb64(functions.len()));
    for function in functions {
        put_str(out, function.name());
        out.uleb(uleb64(function.layout().params_len()));
        out.uleb(uleb64(function.layout().arg_area_len()));
        let slots = function.layout().slots();
        out.uleb(uleb64(slots.len()));
        for slot in slots {
            out.push(slot_tag(*slot));
        }
        out.uleb(uleb64(function.constants().len()));
        for constant in function.constants() {
            put_constant(out, constant);
        }
        out.uleb(uleb64(function.code().len()));
        for word in function.code() {
            out.put(&word.to_le_bytes());
        }
        // Entry-descriptor placeholder word pair: the loader fills the
        // tier pointers at install time; the bytes are zero on disk.
        out.put(&[0u8; 8]);
    }
    out.uleb(uleb64(chains.len()));
    for chain in chains {
        // the serving body's home: the form byte fronts every row, so a
        // dep row's linked position rides behind its own marker and a
        // local row's fields keep their order
        out.push(u8::from(chain.dep.is_some()));
        if let Some(dep) = chain.dep {
            out.uleb(u64::from(dep));
        }
        out.uleb(u64::from(chain.func));
        out.uleb(uleb64(chain.next.len()));
        for tail in &chain.next {
            out.uleb(u64::from(*tail));
        }
        out.uleb(uleb64(chain.keyed.len()));
        for (tag, tail) in &chain.keyed {
            out.push(*tag);
            out.uleb(u64::from(*tail));
        }
    }
    out.uleb(uleb64(tags.len()));
    for tag in tags {
        put_str(out, &tag.decl);
        put_str(out, &tag.file);
        put_str(out, &tag.name);
        out.uleb(u64::from(tag.id));
    }
}

/// The templates payload, version 1: per declared generic body its plan
/// name, its declaring file name, the derive-expanded tree, and the
/// checked-records bundle (opaque here; the replay slice encodes it).
fn templates_into<S: Sink>(out: &mut S, templates: &[Template]) {
    out.push(TEMPLATES_PAYLOAD_VERSION);
    out.uleb(uleb64(templates.len()));
    for template in templates {
        put_str(out, &template.name);
        put_str(out, &template.file);
        put_bytes(out, &template.tree);
        put_bytes(out, &template.records);
    }
}

/// One constants-pool entry in the locked encoding: a type tag byte then
/// the value.
fn put_constant<S: Sink>(out: &mut S, constant: &Constant) {
    match constant {
        Constant::I64(v) => {
            out.push(0);
            out.put(&v.to_le_bytes());
        },
        Constant::F64(v) => {
            out.push(1);
            out.put(&v.to_bits().to_le_bytes());
        },
        Constant::Bool(v) => {
            out.push(2);
            out.push(u8::from(*v));
        },
        Constant::Str(s) => {
            out.push(3);
            put_str(out, s);
        },
        Constant::FuncRef { key, func } => {
            out.push(4);
            put_funcref_key(out, key);
            out.uleb(u64::from(*func));
        },
        Constant::Bound {
            module,
            index,
            ret,
            params,
        } => {
            out.push(5);
            put_str(out, module);
            out.uleb(u64::from(*index));
            out.push(bound_ret_tag(*ret));
            out.uleb(u64::try_from(params.len()).expect("parameter crossings fit u64"));
            for param in params {
                out.push(bound_param_tag(*param));
            }
        },
        Constant::NativeCall { key, func, answer } => {
            out.push(6);
            put_funcref_key(out, key);
            out.uleb(u64::from(*func));
            out.uleb(uleb64(answer.len()));
            for slot in answer {
                out.push(slot_tag(*slot));
            }
        },
        Constant::CallsSpan { nargs, answer } => {
            out.push(7);
            out.uleb(u64::from(*nargs));
            out.uleb(uleb64(answer.len()));
            for slot in answer {
                out.push(slot_tag(*slot));
            }
        },
    }
}

/// One `FuncRef` key selector: a dependency-list position or a native-surface
/// name.
fn put_funcref_key<S: Sink>(out: &mut S, key: &FuncRefKey) {
    match key {
        FuncRefKey::Dep(position) => {
            out.push(0);
            out.uleb(u64::from(*position));
        },
        FuncRefKey::Native(name) => {
            out.push(1);
            put_str(out, name);
        },
    }
}

/// The pc-to-span table: payload version and reserved word, the file
/// names, then per covered function (ascending index) its regions
/// (ascending pc) as uleb sextets.
fn spans_into<S: Sink>(out: &mut S, spans: &SpanTable) {
    out.push(SPANS_PAYLOAD_VERSION);
    out.uleb(0);
    out.uleb(uleb64(spans.files.len()));
    for file in &spans.files {
        out.uleb(uleb64(file.len()));
        out.put(file.as_bytes());
    }
    out.uleb(uleb64(spans.funcs.len()));
    for func in &spans.funcs {
        out.uleb(uleb64(
            usize::try_from(func.func).expect("func index fits usize"),
        ));
        out.uleb(uleb64(func.regions.len()));
        for region in &func.regions {
            out.uleb(uleb64(usize::try_from(region.pc).expect("pc fits usize")));
            out.uleb(uleb64(usize::from(region.at.file)));
            out.uleb(uleb64(
                usize::try_from(region.at.line).expect("line fits usize"),
            ));
            out.uleb(uleb64(
                usize::try_from(region.at.col).expect("column fits usize"),
            ));
        }
    }
}
