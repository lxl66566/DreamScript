//! Reading a library's exported C symbols straight off its bytes: the
//! PE export directory and the ELF64 dynamic symbol table, parsed
//! dependency-free so `ds bind` reports what a linked library offers
//! without a binary-format crate. The reader is total: a file that is
//! not a recognized shared object refuses naming why, a malformed table
//! refuses naming the offset that ran past the image, and an export
//! name outside UTF-8 refuses naming its bytes — a report over untrusted
//! library bytes never panics, with every address-sized sum over the
//! library's own fields checked against overflow. The
//! narrowing of u32 fields stays unchecked where the value cannot
//! exceed the host address space on the supported matrix
//! (windows-msvc, linux x86_64/aarch64); a 32-bit port needs those
//! audits redone.
//!
//! Each answered row also carries the callable/object kind the object
//! format records beside the name. ELF carries one in the symbol
//! entry's type; the PE export directory and the Mach-O exports trie
//! carry none, and their rows answer the honest [`ExportKind::Unknown`]
//! — a data export on those formats stays indistinguishable from a
//! callable at this reader, the documented blind spot no speculative
//! filter papers over. The admission filter itself never reads the
//! kind: a recorded type narrows nothing here, because a filter on
//! `STT_FUNC` alone would drop a linker alias or a hand-written
//! assembly symbol (`STT_NOTYPE`) that binds and calls correctly — the
//! refusal for a recorded data kind lives at the bound call site, where
//! the bytes and the live loader meet.

/// Why a library's exported symbols cannot enumerate.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// The bytes are neither a PE image nor an ELF shared object.
    #[error("the library is neither a PE image nor an ELF shared object")]
    UnknownFormat,
    /// A Mach-O library this reader does not serve: a 32-bit class, a
    /// big-endian image, or a universal (fat) container, naming which.
    #[error("an unsupported Mach-O shape: {detail}")]
    MachOUnsupported {
        /// Which shape refused.
        detail: String,
    },
    /// A 32-bit ELF library: the reader parses ELF64 alone.
    #[error("a 32-bit ELF library refuses: the reader reads ELF64 alone")]
    Elf32,
    /// The format's export tables do not read: a length or offset that
    /// runs past the image.
    #[error("the {format} export table does not read: {detail}")]
    Malformed {
        /// The format whose table refused.
        format: &'static str,
        /// What ran past the image.
        detail: String,
    },
    /// An exported name whose bytes are not UTF-8: the loader spells a
    /// symbol as a byte string, while every consumer of this enumeration
    /// (the bound module's index space, `ds bind`'s report, the loader's
    /// own lookup) spells names as text, so the read refuses naming the
    /// bytes. The Mach-O leg refuses ahead of any name read, so this
    /// refusal names the PE and ELF64 tables alone.
    #[error("the {format} export name {name:02x?} is not UTF-8")]
    NotUtf8 {
        /// The format whose table refused.
        format: &'static str,
        /// The name's own bytes, unterminated.
        name: Vec<u8>,
    },
}

/// The callable/object fact an object format records beside an export's
/// name. ELF carries one in the symbol entry's type; the PE export
/// directory and the Mach-O exports trie carry none, so their every row
/// answers [`ExportKind::Unknown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    /// The format records a callable: ELF's `STT_FUNC` or
    /// `STT_GNU_IFUNC` (the loader hands the implementation the resolver
    /// selected).
    Function,
    /// The format records a data object: ELF's `STT_OBJECT`. The
    /// resolved address is data, and calling it would transmute that
    /// address into a function pointer — the kind the bound tier
    /// refuses its own call site over.
    Object,
    /// The format records a thread-local object: ELF's `STT_TLS`. The
    /// resolved word is a TLS offset, never a callable.
    Tls,
    /// The format records no callable/object fact: ELF's `STT_NOTYPE`
    /// (a linker alias or a hand-written assembly symbol — legitimately
    /// callable, admitted on the declaration's own claim) and every
    /// other unclassified ELF type, and the kind-less formats whole.
    Unknown,
}

impl ExportKind {
    /// The recorded kind's spelling for a diagnostic: the ELF type's own
    /// name where the format carries one, the honest absence where it
    /// carries none.
    #[must_use]
    pub fn recorded(self) -> &'static str {
        match self {
            Self::Function => "STT_FUNC",
            Self::Object => "STT_OBJECT",
            Self::Tls => "STT_TLS",
            Self::Unknown => "no recorded kind",
        }
    }
}

/// One enumerated export: the loader-facing name and the kind the
/// object format records beside it. A same-named pair of table rows
/// dedups onto one row, the first recorded kind kept — the loader
/// resolves one address for the name, and a disagreement between the
/// two rows' kinds is a pathological table no consumer can serve twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    /// The export's name as the loader spells it.
    pub name: String,
    /// The kind the object format records beside the name.
    pub kind: ExportKind,
}

/// The library bytes' exported C symbols with the kinds their object
/// format records, deduplicated and sorted by name — the rows a bound
/// module installs and `ds bind` reports.
///
/// # Errors
///
/// Every [`ExportError`] variant: an unrecognized or refused format, a
/// malformed export table naming the offset that failed, and a name
/// whose bytes are not UTF-8 naming its bytes.
pub fn exports(bytes: &[u8]) -> Result<Vec<Export>, ExportError> {
    if bytes.starts_with(b"MZ") {
        return pe(bytes);
    }
    if bytes.starts_with(&[0x7f, b'E', b'L', b'F']) {
        return elf(bytes);
    }
    if bytes.starts_with(&MH_MAGIC_64) {
        return macho(bytes);
    }
    // every other Mach-O shape names itself instead of reading as an
    // unknown format: a 32-bit header, a big-endian image, or a fat
    // container carrying several architectures
    for (magic, detail) in [
        (
            MH_MAGIC_32,
            "a 32-bit Mach-O image refuses: the reader reads the 64-bit class",
        ),
        (
            MH_CIGAM_64,
            "a big-endian Mach-O image refuses: the reader reads little-endian",
        ),
        (
            MH_CIGAM_32,
            "a big-endian 32-bit Mach-O image refuses: the reader reads the 64-bit little-endian \
             class",
        ),
        (
            FAT_MAGIC,
            "a universal (fat) Mach-O container refuses: the reader reads one thin image",
        ),
        (
            FAT_CIGAM,
            "a universal (fat) Mach-O container refuses: the reader reads one thin image",
        ),
    ] {
        if bytes.starts_with(&magic) {
            return Err(ExportError::MachOUnsupported {
                detail: detail.to_owned(),
            });
        }
    }
    Err(ExportError::UnknownFormat)
}

/// The library bytes' exported C symbol names, deduplicated and sorted —
/// the names a linker or a bound extern can address. The recorded kinds
/// ride the rows [`exports`] answers; this projection keeps the
/// name-only report face.
///
/// # Errors
///
/// Every [`ExportError`] variant, exactly as [`exports`] spells them.
pub fn enumerate(bytes: &[u8]) -> Result<Vec<String>, ExportError> {
    Ok(exports(bytes)?
        .into_iter()
        .map(|export| export.name)
        .collect())
}

/// One bounds-checked little-endian read position.
struct Reader<'a> {
    bytes: &'a [u8],
}

// the ELF constants the reader names: program-header types, dynamic
// tags, and the symbol bindings the enumeration admits
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const DT_NULL: i64 = 0;
const DT_HASH: i64 = 4;
const DT_STRTAB: i64 = 5;
const DT_SYMTAB: i64 = 6;
const DT_STRSZ: i64 = 10;
const DT_GNU_HASH: i64 = 0x6fff_fef5;
const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;
// the symbol types the kind classification names: the callable pair,
// the data pair, and NOTYPE the admission keeps whole
const STT_FUNC: u8 = 2;
const STT_OBJECT: u8 = 1;
const STT_TLS: u8 = 6;
const STT_GNU_IFUNC: u8 = 10;

// the Mach-O magics as their on-disk bytes, and the load commands the
// reader names
const MH_MAGIC_64: [u8; 4] = [0xcf, 0xfa, 0xed, 0xfe];
const MH_MAGIC_32: [u8; 4] = [0xce, 0xfa, 0xed, 0xfe];
const MH_CIGAM_64: [u8; 4] = [0xfe, 0xed, 0xfa, 0xcf];
const MH_CIGAM_32: [u8; 4] = [0xfe, 0xed, 0xfa, 0xce];
const FAT_MAGIC: [u8; 4] = [0xca, 0xfe, 0xba, 0xbe];
const FAT_CIGAM: [u8; 4] = [0xbe, 0xba, 0xfe, 0xca];
const LC_DYLD_INFO_ONLY: u32 = 0x8000_0022;
const LC_DYLD_EXPORTS_TRIE: u32 = 0x8000_0033;
/// The 64-bit header through its command count and command bytes.
const MACHO_HEADER: usize = 32;

/// A library's own address-sized field narrowed to usize: a value wider
/// than the host's address space refuses the read instead of panicking,
/// keeping the untrusted-bytes contract on 32-bit hosts too.
fn checked_usize(value: u64) -> Result<usize, String> {
    usize::try_from(value).map_err(|_| "a segment address exceeds the address space".to_owned())
}

impl Reader<'_> {
    fn u16_at(&self, at: usize) -> Result<u16, String> {
        let end = at
            .checked_add(2)
            .ok_or_else(|| "the offset overflows".to_owned())?;
        let raw = self
            .bytes
            .get(at..end)
            .ok_or_else(|| format!("a u16 at {at} runs past the image"))?;
        Ok(u16::from_le_bytes(raw.try_into().expect("two bytes")))
    }

    fn u32_at(&self, at: usize) -> Result<u32, String> {
        let end = at
            .checked_add(4)
            .ok_or_else(|| "the offset overflows".to_owned())?;
        let raw = self
            .bytes
            .get(at..end)
            .ok_or_else(|| format!("a u32 at {at} runs past the image"))?;
        Ok(u32::from_le_bytes(raw.try_into().expect("four bytes")))
    }

    fn u64_at(&self, at: usize) -> Result<u64, String> {
        let end = at
            .checked_add(8)
            .ok_or_else(|| "the offset overflows".to_owned())?;
        let raw = self
            .bytes
            .get(at..end)
            .ok_or_else(|| format!("a u64 at {at} runs past the image"))?;
        Ok(u64::from_le_bytes(raw.try_into().expect("eight bytes")))
    }

    /// The NUL-terminated byte string at `at`, bounded by `until`.
    fn cstr_at(&self, at: usize, until: usize) -> Result<&[u8], String> {
        let rest = self
            .bytes
            .get(at..until)
            .ok_or_else(|| format!("a name at {at} runs past its bound"))?;
        let end = rest
            .iter()
            .position(|byte| *byte == 0)
            .ok_or_else(|| format!("a name at {at} carries no terminator"))?;
        Ok(&rest[..end])
    }
}

/// One export name's bytes as the bind surface's spelling: a name the
/// consumers cannot spell as text refuses rather than leaving the
/// enumeration.
fn name_text(name: &[u8], format: &'static str) -> Result<String, ExportError> {
    std::str::from_utf8(name)
        .map(str::to_owned)
        .map_err(|_| ExportError::NotUtf8 {
            format,
            name: name.to_vec(),
        })
}

/// The PE export directory's named exports. The directory carries no
/// symbol kind: every row answers [`ExportKind::Unknown`], a data export
/// on this format staying indistinguishable from a callable at this
/// reader — the documented blind spot, no signal invented.
fn pe(bytes: &[u8]) -> Result<Vec<Export>, ExportError> {
    let read = Reader { bytes };
    let malformed = |detail: String| ExportError::Malformed {
        format: "PE",
        detail,
    };
    let pe_offset = usize::try_from(read.u32_at(0x3c).map_err(malformed)?).expect("u32 fits usize");
    if bytes.get(pe_offset..pe_offset.saturating_add(4)) != Some(b"PE\0\0") {
        return Err(malformed("the PE signature is absent".to_owned()));
    }
    let coff = pe_offset + 4;
    let sections = usize::from(read.u16_at(coff + 2).map_err(malformed)?);
    let optional_size = usize::from(read.u16_at(coff + 16).map_err(malformed)?);
    let optional = coff + 20;
    let directory = match read.u16_at(optional).map_err(malformed)? {
        0x10b => optional + 96,
        0x20b => optional + 112,
        magic => {
            return Err(malformed(format!(
                "the optional header's magic {magic:#x} names neither PE32 nor PE32+"
            )))
        },
    };
    let export_rva = read.u32_at(directory).map_err(malformed)?;
    if export_rva == 0 {
        return Ok(Vec::new());
    }
    // RVA to file offset through the section table: each 40-byte header
    // carries the virtual address and the raw-data position
    let section_table = optional + optional_size;
    let rva = |rva: u32| -> Result<usize, String> {
        let rva = usize::try_from(rva).expect("u32 fits usize");
        for index in 0..sections {
            let header = section_table + index * 40;
            let virtual_address =
                usize::try_from(read.u32_at(header + 12)?).expect("u32 fits usize");
            let raw_size = usize::try_from(read.u32_at(header + 16)?).expect("u32 fits usize");
            let raw_pointer = usize::try_from(read.u32_at(header + 20)?).expect("u32 fits usize");
            if raw_size > 0 && rva >= virtual_address && rva < virtual_address + raw_size {
                return Ok(raw_pointer + (rva - virtual_address));
            }
        }
        Err(format!(
            "the rva {rva:#x} maps into no section with raw data"
        ))
    };
    let directory = rva(export_rva).map_err(malformed)?;
    let name_count = read.u32_at(directory + 24).map_err(malformed)?;
    let names = rva(read.u32_at(directory + 32).map_err(malformed)?).map_err(malformed)?;
    let mut out = Vec::new();
    for index in 0..usize::try_from(name_count).expect("a u32 count fits usize") {
        let name_rva = read.u32_at(names + index * 4).map_err(malformed)?;
        let name = rva(name_rva)
            .and_then(|at| read.cstr_at(at, bytes.len()))
            .map_err(malformed)?;
        out.push(Export {
            name: name_text(name, "PE")?,
            kind: ExportKind::Unknown,
        });
    }
    out.sort_by(|left, right| left.name.cmp(&right.name));
    out.dedup_by(|left, right| left.name == right.name);
    Ok(out)
}

/// The ELF64 dynamic symbol table's defined, global-or-weak symbols,
/// each with the type its entry records.
fn elf(bytes: &[u8]) -> Result<Vec<Export>, ExportError> {
    let read = Reader { bytes };
    let malformed = |detail: String| ExportError::Malformed {
        format: "ELF64",
        detail,
    };
    if bytes.len() < 6 {
        return Err(malformed(
            "the header is shorter than its class and data bytes".to_owned(),
        ));
    }
    // the class/data pair: ELF64 little-endian reads, any 32-bit class
    // refuses, a big-endian ELF64 names its endianness, and every other
    // pair names itself
    match (bytes[4], bytes[5]) {
        (2, 1) => {},
        (1, _) => return Err(ExportError::Elf32),
        (2, 2) => {
            return Err(malformed(
                "a big-endian ELF64 library refuses: the reader reads little-endian alone"
                    .to_owned(),
            ))
        },
        (class, data) => {
            return Err(malformed(format!(
                "the ELF class byte {class} and data byte {data} name no little-endian ELF64 \
                 library"
            )))
        },
    }
    let phoff = checked_usize(read.u64_at(0x20).map_err(malformed)?).map_err(malformed)?;
    let phentsize = usize::from(read.u16_at(0x36).map_err(malformed)?);
    let phnum = usize::from(read.u16_at(0x38).map_err(malformed)?);
    let mut loads = Vec::new();
    let mut dynamic = None;
    for index in 0..phnum {
        let header = phoff
            .checked_add(index.checked_mul(phentsize).ok_or_else(|| {
                malformed("the program header table overflows the address space".to_owned())
            })?)
            .ok_or_else(|| {
                malformed("the program header table overflows the address space".to_owned())
            })?;
        match read.u32_at(header).map_err(malformed)? {
            PT_LOAD => {
                let offset = read.u64_at(header + 8).map_err(malformed)?;
                let vaddr = read.u64_at(header + 16).map_err(malformed)?;
                let filesz = read.u64_at(header + 32).map_err(malformed)?;
                // a kept segment maps inside the image: every later
                // address mapped through the table stays a valid in-image
                // offset, so the unchecked small additions over mapped
                // offsets cannot overflow
                let offset = checked_usize(offset).map_err(malformed)?;
                let filesz = checked_usize(filesz).map_err(malformed)?;
                let end = offset
                    .checked_add(filesz)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| malformed("a PT_LOAD segment runs past the image".to_owned()))?;
                loads.push((end - filesz, vaddr, filesz));
            },
            PT_DYNAMIC => dynamic = Some(read.u64_at(header + 8).map_err(malformed)?),
            _ => {},
        }
    }
    let vaddr = |address: u64| -> Result<usize, String> {
        let address = checked_usize(address)?;
        for &(offset, vaddr, filesz) in &loads {
            // the segment rows validated at parse time keep the file-side
            // fields inside the image, so the mapped offset stays
            // in-bounds by construction; a virtual address whose span
            // overflows the host's address space contains nothing, so
            // the comparison never forms the overflowing sum
            let Some(vaddr) = usize::try_from(vaddr).ok() else {
                continue;
            };
            let Some(span) = vaddr.checked_add(filesz) else {
                continue;
            };
            if address >= vaddr && address < span {
                return Ok(offset + (address - vaddr));
            }
        }
        Err(format!("the address {address:#x} maps into no PT_LOAD"))
    };
    // the dynamic table: DT_STRTAB, DT_SYMTAB, DT_STRSZ, and one of the
    // hash tables that bounds the symbol count
    let dynamic = dynamic.ok_or_else(|| malformed("no PT_DYNAMIC segment".to_owned()))?;
    let mut strtab = None;
    let mut symtab = None;
    let mut strsz = 0usize;
    let mut hash = None;
    let mut gnu_hash = None;
    let mut at = checked_usize(dynamic).map_err(malformed)?;
    loop {
        let tag = i64::try_from(read.u64_at(at).map_err(malformed)?)
            .map_err(|_| malformed("a dynamic tag exceeds the signed range".to_owned()))?;
        let value = read
            .u64_at(at.checked_add(8).ok_or_else(|| {
                malformed("the dynamic table overflows the address space".to_owned())
            })?)
            .map_err(malformed)?;
        match tag {
            DT_NULL => break,
            DT_STRTAB => strtab = Some(value),
            DT_SYMTAB => symtab = Some(value),
            DT_STRSZ => strsz = checked_usize(value).map_err(malformed)?,
            DT_HASH => hash = Some(value),
            DT_GNU_HASH => gnu_hash = Some(value),
            _ => {},
        }
        at = at
            .checked_add(16)
            .ok_or_else(|| malformed("the dynamic table overflows the address space".to_owned()))?;
    }
    let strtab =
        vaddr(strtab.ok_or_else(|| malformed("no DT_STRTAB".to_owned()))?).map_err(malformed)?;
    let strtab_end = strtab
        .checked_add(strsz)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| malformed("the string table runs past the image".to_owned()))?;
    let symtab =
        vaddr(symtab.ok_or_else(|| malformed("no DT_SYMTAB".to_owned()))?).map_err(malformed)?;
    // the symbol count: System V hash tables carry it as nchain; a GNU
    // hash table names the last hashed symbol, recovered by walking the
    // chain array until a terminal entry
    let count = if let Some(hash) = hash {
        usize::try_from(
            read.u32_at(vaddr(hash).map_err(malformed)? + 4)
                .map_err(malformed)?,
        )
        .expect("u32 fits usize")
    } else if let Some(gnu) = gnu_hash {
        let gnu = vaddr(gnu).map_err(malformed)?;
        let buckets =
            usize::try_from(read.u32_at(gnu).map_err(malformed)?).expect("u32 fits usize");
        let first = usize::try_from(read.u32_at(gnu + 4).map_err(malformed)?).expect("u32 fits");
        let bloom = usize::try_from(read.u32_at(gnu + 8).map_err(malformed)?).expect("u32 fits");
        let bucket_array = gnu + 16 + bloom * 8;
        let mut last = 0;
        for index in 0..buckets {
            last = last.max(
                usize::try_from(read.u32_at(bucket_array + index * 4).map_err(malformed)?)
                    .expect("u32 fits usize"),
            );
        }
        if last < first {
            first
        } else {
            let chains = bucket_array + buckets * 4;
            loop {
                let word = read
                    .u32_at(chains + (last - first) * 4)
                    .map_err(malformed)?;
                if word & 1 == 1 {
                    break;
                }
                last += 1;
            }
            last + 1
        }
    } else {
        return Err(malformed(
            "neither DT_HASH nor DT_GNU_HASH bounds the symbol table".to_owned(),
        ));
    };
    let mut out = Vec::new();
    for index in 0..count {
        let entry = symtab + index * 24;
        let name_offset = read.u32_at(entry).map_err(malformed)? as usize;
        let info = *bytes
            .get(entry + 4)
            .ok_or_else(|| malformed(format!("a symbol at {entry} runs past the image")))?;
        let shndx = read.u16_at(entry + 6).map_err(malformed)?;
        let value = read.u64_at(entry + 8).map_err(malformed)?;
        let bind = info >> 4;
        if shndx == 0 || value == 0 || (bind != STB_GLOBAL && bind != STB_WEAK) {
            continue;
        }
        // the recorded kind rides the type nibble: the callable pair and
        // the data pair name themselves, NOTYPE and every unclassified
        // type answer Unknown — the admission filter stays on the
        // binding and definition alone, so an alias or an assembly
        // symbol keeps its row
        let kind = match info & 0xf {
            STT_FUNC | STT_GNU_IFUNC => ExportKind::Function,
            STT_OBJECT => ExportKind::Object,
            STT_TLS => ExportKind::Tls,
            _ => ExportKind::Unknown,
        };
        let name = read
            .cstr_at(strtab + name_offset, strtab_end)
            .map_err(|_| malformed("the symbol name runs past the string table".to_owned()))?;
        out.push(Export {
            name: name_text(name, "ELF64")?,
            kind,
        });
    }
    out.sort_by(|left, right| left.name.cmp(&right.name));
    out.dedup_by(|left, right| left.name == right.name);
    Ok(out)
}

/// The Mach-O 64-bit little-endian export names.
///
/// The export table is a trie the dynamic loader walks: a node carries a
/// terminal size (zero for an interior node), then its child count, then
/// one edge label and child-node offset per child. An exported symbol's
/// name is the concatenation of the edge labels from the root, so the
/// walk answers every node whose terminal size is nonzero. `LC_DYLD_EXPORTS_TRIE`
/// is the modern carrier; an image that predates it keeps the same trie
/// in `LC_DYLD_INFO_ONLY`, which this leg reads as the fallback. The
/// trie's terminal flags carry a coarse symbol kind this leg does not
/// read: every row answers [`ExportKind::Unknown`], the unread flags a
/// recorded residual beside the blind spot the PE leg shares.
fn macho(bytes: &[u8]) -> Result<Vec<Export>, ExportError> {
    let read = Reader { bytes };
    let malformed = |detail: String| ExportError::Malformed {
        format: "Mach-O",
        detail,
    };
    let commands = usize::try_from(read.u32_at(16).map_err(malformed)?).expect("u32 fits usize");
    let mut trie = None;
    let mut fallback = None;
    let mut at = MACHO_HEADER;
    for _ in 0..commands {
        let command = read.u32_at(at).map_err(malformed)?;
        let size = usize::try_from(read.u32_at(at + 4).map_err(malformed)?).expect("u32 fits");
        if size < 8 {
            return Err(malformed(format!(
                "the load command at {at} declares {size} bytes, short of its header"
            )));
        }
        match command {
            LC_DYLD_EXPORTS_TRIE => trie = Some((at + 8, size)),
            // the ten u32 fields the command carries: the export trie's
            // position and size are the last pair
            LC_DYLD_INFO_ONLY => fallback = Some((at + 8 + 32, size)),
            _ => {},
        }
        at = at.checked_add(size).ok_or_else(|| {
            malformed("the load-command table overflows the address space".to_owned())
        })?;
    }
    let Some((fields, _)) = trie.or(fallback) else {
        // an image exporting nothing carries no trie at all
        return Ok(Vec::new());
    };
    let data = usize::try_from(read.u32_at(fields).map_err(malformed)?).expect("u32 fits usize");
    let size =
        usize::try_from(read.u32_at(fields + 4).map_err(malformed)?).expect("u32 fits usize");
    let end = data
        .checked_add(size)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| malformed("the export trie runs past the image".to_owned()))?;
    if size == 0 {
        // a present command with a zero size carries an empty table: the
        // image exports nothing
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut stack = vec![(0usize, Vec::<u8>::new())];
    // a node's children name offsets relative to the trie's own start, so
    // tracking visited positions keeps a self-referential trie from
    // looping instead of reading a bounded walk
    let mut seen = std::collections::HashSet::new();
    while let Some((node, prefix)) = stack.pop() {
        let node = data
            .checked_add(node)
            .filter(|at| *at < end)
            .ok_or_else(|| malformed("a trie node sits past the export table".to_owned()))?;
        if !seen.insert(node) {
            return Err(malformed(format!("the trie revisits the node at {node}")));
        }
        let (terminal, used) = uleb(&read, node, end).map_err(malformed)?;
        let mut at = node + used;
        if terminal > 0 {
            let terminal = usize::try_from(terminal).map_err(|_| {
                malformed("a trie terminal size exceeds the address space".to_owned())
            })?;
            at = at
                .checked_add(terminal)
                .filter(|at| *at <= end)
                .ok_or_else(|| {
                    malformed("a trie terminal runs past the export table".to_owned())
                })?;
            // the Mach-O symbol convention prefixes every C name with an
            // underscore the loader adds back itself, so the answered
            // spelling stays the `dlsym` one every other leg carries
            let text = name_text(&prefix, "Mach-O")?;
            out.push(Export {
                name: text.strip_prefix('_').map_or(text.clone(), str::to_owned),
                kind: ExportKind::Unknown,
            });
        }
        let children = *bytes
            .get(at)
            .filter(|_| at < end)
            .ok_or_else(|| malformed(format!("a trie node at {node} runs past the table")))?;
        at += 1;
        for _ in 0..children {
            let label = read.cstr_at(at, end).map_err(malformed)?;
            at = at
                .checked_add(label.len() + 1)
                .ok_or_else(|| malformed("a trie edge overflows the address space".to_owned()))?;
            let (child, used) = uleb(&read, at, end).map_err(malformed)?;
            at = at
                .checked_add(used)
                .ok_or_else(|| malformed("a trie edge overflows the address space".to_owned()))?;
            let child = usize::try_from(child).map_err(|_| {
                malformed("a trie child offset exceeds the address space".to_owned())
            })?;
            let mut name = prefix.clone();
            name.extend_from_slice(label);
            stack.push((child, name));
        }
    }
    out.sort_by(|left, right| left.name.cmp(&right.name));
    out.dedup_by(|left, right| left.name == right.name);
    Ok(out)
}

/// The unsigned LEB128 value at `at`, bounded by `end`: the trie spells
/// its terminal sizes and child offsets this way.
fn uleb(read: &Reader<'_>, mut at: usize, end: usize) -> Result<(u64, usize), String> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *read
            .bytes
            .get(at)
            .filter(|_| at < end)
            .ok_or_else(|| format!("a uleb128 at {at} runs past its bound"))?;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok((value, 1 + shift / 7));
        }
        at += 1;
    }
    Err(format!("a uleb128 at {at} does not fit 64 bits"))
}
