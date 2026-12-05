//! The Mach-O export trie: a 64-bit little-endian image built as bytes in
//! memory exercises the reader on a host that cannot produce one, so the
//! released darwin triple's export table is judged by the same gates as
//! the PE and ELF legs.

use ds_ffi::{ExportError, enumerate};

/// The trie's own edge encoding: one unsigned LEB128 value.
fn uleb(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// One trie node: its terminal size (zero = interior), then its child
/// count, then one edge label and absolute child offset per child.
fn node(terminal: &[u8], children: &[(&[u8], usize)]) -> Vec<u8> {
    let mut out = Vec::new();
    uleb(
        u64::try_from(terminal.len()).expect("a terminal fits u64"),
        &mut out,
    );
    out.extend_from_slice(terminal);
    out.push(u8::try_from(children.len()).expect("a node's children fit u8"));
    for (label, offset) in children {
        out.extend_from_slice(label);
        out.push(0);
        uleb(
            u64::try_from(*offset).expect("an offset fits u64"),
            &mut out,
        );
    }
    out
}

/// A root naming two labels, each child exporting under its own label.
/// Terminals carry the flags word and the symbol address, the shape a
/// regular export uses.
fn two_name_trie() -> Vec<u8> {
    let root = node(&[], &[(b"ds_add", 0x40), (b"ds_scale", 0x60)]);
    let mut trie = vec![0u8; 0x40];
    trie[..root.len()].copy_from_slice(&root);
    let add = node(&[0x00, 0x01, 0x02], &[]);
    trie.resize(0x40 + add.len(), 0);
    trie[0x40..0x40 + add.len()].copy_from_slice(&add);
    let scale = node(&[0x00, 0x03, 0x04], &[]);
    trie.resize(0x60 + scale.len(), 0);
    trie[0x60..0x60 + scale.len()].copy_from_slice(&scale);
    trie
}

/// A thin 64-bit little-endian image carrying `command` with `payload`
/// appended, and every other load command absent.
fn macho_image(command: u32, payload: &[u8]) -> Vec<u8> {
    let size = u32::try_from(8 + payload.len()).expect("a command fits u32");
    let mut image = Vec::new();
    // magic, cputype, cpusubtype, filetype, ncmds, sizeofcmds, flags, reserved
    for word in [
        0xfeed_facfu32,
        0x0100_0007,
        0x0000_0003,
        6,
        1,
        size + 8,
        0,
        0,
    ] {
        image.extend_from_slice(&word.to_le_bytes());
    }
    image.extend_from_slice(&command.to_le_bytes());
    image.extend_from_slice(&size.to_le_bytes());
    image.extend_from_slice(payload);
    image
}

/// The trie's file position and byte count as the two fields the export
/// commands carry; `at` is where the trie lands in the assembled image.
fn placed(trie: &[u8], at: usize) -> (Vec<u8>, Vec<u8>) {
    let mut out = Vec::new();
    out.extend_from_slice(&u32::try_from(at).expect("an offset fits u32").to_le_bytes());
    out.extend_from_slice(
        &u32::try_from(trie.len())
            .expect("a size fits u32")
            .to_le_bytes(),
    );
    (out, trie.to_vec())
}

/// A thin image whose single `LC_DYLD_EXPORTS_TRIE` command names `trie`,
/// placed right after the command.
fn image_around(trie: &[u8]) -> Vec<u8> {
    // the command's own header, then the pair of fields, then the trie
    // right after the command
    let at = 32 + 8 + 8;
    let mut payload = vec![0u8; 8];
    payload[..4].copy_from_slice(&u32::try_from(at).expect("an offset fits u32").to_le_bytes());
    payload[4..].copy_from_slice(
        &u32::try_from(trie.len())
            .expect("a size fits u32")
            .to_le_bytes(),
    );
    let mut image = macho_image(0x8000_0033, &payload);
    image.extend_from_slice(trie);
    image
}

fn image_with(command: u32, field_offset: usize) -> Vec<u8> {
    let trie = two_name_trie();
    // the command's own header plus the fields ahead of the trie's pair
    let at = 32 + 8 + field_offset + 8;
    let (fields, trie) = placed(&trie, at);
    let mut payload = vec![0u8; field_offset];
    payload.extend_from_slice(&fields);
    let mut image = macho_image(command, &payload);
    image.extend_from_slice(&trie);
    image
}

#[test]
fn the_exports_trie_enumerates_both_names() {
    let image = image_with(0x8000_0033, 0);
    assert_eq!(
        enumerate(&image).expect("the trie reads"),
        vec!["ds_add".to_owned(), "ds_scale".to_owned()],
        "the walk answers every terminal's accumulated edge labels"
    );
}

#[test]
fn the_dyld_info_command_carries_the_same_trie() {
    // ten u32 fields: the export pair is the last, eight fields in
    let image = image_with(0x8000_0022, 32);
    assert_eq!(
        enumerate(&image).expect("the fallback trie reads"),
        vec!["ds_add".to_owned(), "ds_scale".to_owned()],
        "an image predating LC_DYLD_EXPORTS_TRIE reads through its own command"
    );
}

#[test]
fn an_image_exporting_nothing_answers_no_name() {
    let image = macho_image(0x0000_0019, &[]); // LC_SEGMENT_64 without a trie
    assert_eq!(
        enumerate(&image).expect("an image without a trie reads"),
        Vec::<String>::new(),
        "no export command means no exported name"
    );
}

#[test]
fn a_trie_walk_past_the_table_refuses() {
    let mut image = image_with(0x8000_0033, 0);
    // the trie's size field sits at 32 + 8 + 4
    let size = 32 + 8 + 4;
    image[size..size + 4].copy_from_slice(&4u32.to_le_bytes());
    let error = enumerate(&image).expect_err("a trie shorter than its nodes refuses");
    assert!(
        matches!(&error, ExportError::Malformed { format, .. } if *format == "Mach-O"),
        "the refusal names the Mach-O table: {error:?}"
    );
}

#[test]
fn a_self_referential_trie_refuses_instead_of_looping() {
    // a lone child whose offset names its own node
    let mut trie = node(&[], &[(b"loop", 0)]);
    trie.resize(0x20, 0);
    let image = image_around(&trie);
    let error = enumerate(&image).expect_err("a cyclic trie refuses");
    assert!(
        matches!(&error, ExportError::Malformed { detail, .. } if detail.contains("revisits")),
        "the refusal names the revisited node: {error:?}"
    );
}

#[test]
fn a_non_utf8_export_name_answers_its_bytes() {
    let mut trie = node(&[], &[(&[0xff, 0xfe], 0x40)]);
    trie.resize(0x40, 0);
    let child = node(&[0x00, 0x01, 0x02], &[]);
    trie.resize(0x40 + child.len(), 0);
    trie[0x40..0x40 + child.len()].copy_from_slice(&child);
    let image = image_around(&trie);
    let error = enumerate(&image).expect_err("a name outside UTF-8 refuses");
    match error {
        ExportError::NotUtf8 { format, name } => {
            assert_eq!(format, "Mach-O");
            assert_eq!(name, vec![0xff, 0xfe]);
        },
        other => panic!("expected the UTF-8 refusal, got {other:?}"),
    }
}

#[test]
fn a_truncated_command_table_refuses() {
    let mut image = macho_image(0x0000_0019, &[]);
    // the command count claims two commands where one stands
    image[16..20].copy_from_slice(&2u32.to_le_bytes());
    let error = enumerate(&image).expect_err("a truncated table refuses");
    assert!(
        matches!(&error, ExportError::Malformed { format, .. } if *format == "Mach-O"),
        "the refusal names the Mach-O table: {error:?}"
    );
}

#[test]
fn the_symbol_prefix_underscore_is_not_part_of_the_name() {
    // the Mach-O convention prefixes C symbols; the reader answers the
    // loader's own spelling so a bound extern keeps one name everywhere
    let mut trie = node(&[], &[(b"_ds_add", 0x40)]);
    trie.resize(0x40, 0);
    let child = node(&[0x00, 0x01, 0x02], &[]);
    trie.resize(0x40 + child.len(), 0);
    trie[0x40..0x40 + child.len()].copy_from_slice(&child);
    let image = image_around(&trie);
    assert_eq!(enumerate(&image).expect("the trie reads"), vec![
        "ds_add".to_owned()
    ]);
}

/// A child offset spelled wider than the host's address space refuses
/// the read instead of panicking: the wide host carries the offset but
/// refuses the node it names past the table.
#[test]
fn an_off_the_address_space_child_offset_refuses() {
    let mut trie = vec![0u8, 1]; // an interior root with one child
    trie.extend_from_slice(b"far");
    trie.push(0);
    uleb(u64::MAX, &mut trie);
    trie.resize(0x20, 0);
    let image = image_around(&trie);
    let error = enumerate(&image).expect_err("an oversized child offset refuses");
    assert!(
        matches!(&error, ExportError::Malformed { format, .. } if *format == "Mach-O"),
        "the refusal names the Mach-O table: {error:?}"
    );
}

/// A terminal size spelled wider than the host's address space refuses
/// the read on the narrow host and the skip past the table on the wide
/// one — never a panic over the uleb's own u64 answer.
#[test]
fn an_off_the_address_space_terminal_refuses() {
    let mut trie = Vec::new();
    uleb(u64::MAX, &mut trie);
    trie.resize(0x20, 0);
    let image = image_around(&trie);
    let error = enumerate(&image).expect_err("an oversized terminal refuses");
    assert!(
        matches!(&error, ExportError::Malformed { format, .. } if *format == "Mach-O"),
        "the refusal names the Mach-O table: {error:?}"
    );
}

/// A command present with a zero trie size answers no name: the empty
/// table is an image exporting nothing, not a malformed one.
#[test]
fn a_zero_size_trie_answers_no_name() {
    let image = image_around(&[]);
    assert_eq!(
        enumerate(&image).expect("an empty trie reads"),
        Vec::<String>::new(),
        "no trie byte means no exported name"
    );
}

/// A node whose child-count byte sits past the trie's own end refuses
/// there even when the file keeps bytes past the table: the count reads
/// inside the trie region alone.
#[test]
fn a_child_count_past_the_trie_end_refuses() {
    // a root carrying only its terminal size; the declared table ends
    // right after it, while the file's own bytes continue past the end
    let mut image = image_around(&[0u8, 0, 0, 0]);
    let size_field = 32 + 8 + 4;
    image[size_field..size_field + 4].copy_from_slice(&1u32.to_le_bytes());
    let error = enumerate(&image).expect_err("a node outside the trie refuses");
    assert!(
        matches!(&error, ExportError::Malformed { detail, .. } if detail.contains("runs past the table")),
        "the refusal names the node past the table: {error:?}"
    );
}
