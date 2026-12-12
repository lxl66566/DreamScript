//! The answer faces: the house renderings the CLI prints values through.
//!
//! The top face is the answer's own line: a string prints its text the
//! way interpolation encodes it (the raw face `str` answers), a tag the
//! label the running module's tag table records, and a heap object its
//! container face when one answers — bytes the byte list, a list its
//! elements, a map its rows in entry order, every part rendering through
//! the part face (a string part the quoted, escaped spelling `show`
//! answers, so the parts read back as the construction form and a raw
//! newline never splices into the structure). Every other heap kind keeps
//! the object-table index the faces have always printed for it. The
//! faces bound themselves: a container renders at most [`PARTS`] parts
//! before one elision part names the remainder's count, and nesting past
//! [`DEPTH`] container levels renders the elision part — a very large
//! answer elides with an explicit marker instead of flooding the
//! terminal.

use std::fmt::Write as _;

use ds_vm::{ModuleVersion, Value, Vm, value::RefId};

/// The parts one container renders before the elision part names the
/// rest.
const PARTS: usize = 20;

/// The container levels the faces descend before a deeper container
/// renders the elision part alone.
const DEPTH: usize = 8;

/// The depth cut's marker: a container past the bound renders this in
/// its parent's part row, the nesting named rather than descended.
const ELLIPSIS: &str = "...";

/// One answer value's top face: the line the REPL's answer, `ds run
/// --print-result`, and the dev echo print. The string stays the raw
/// face it has always printed; only the container kinds gained a face.
pub(crate) fn answer_value(vm: &Vm, module: &str, value: &Value) -> String {
    match value {
        Value::Ref(word) => ref_face(vm, module, *word, 0, false),
        _ => word_face(vm, module, value),
    }
}

/// One value's part face inside a rendered container: a string the
/// quoted construction form, the containers their own faces one level
/// deeper.
fn part_value(vm: &Vm, module: &str, value: &Value, depth: usize) -> String {
    match value {
        Value::Ref(word) => ref_face(vm, module, *word, depth, true),
        _ => word_face(vm, module, value),
    }
}

/// One word's typed part face, the checker's atom naming the part: a
/// `char` atom spells the code point its word carries, a tag atom falls
/// back to the case the type names when the tag table answers nothing —
/// the checked part's own label — and every other word the part face.
pub(crate) fn typed_part_value(vm: &Vm, module: &str, value: &Value, atom: &str) -> String {
    if atom == "char"
        && let Value::I64(code) = value
        && let Ok(code) = u32::try_from(*code)
        && let Some(spelled) = char::from_u32(code)
    {
        return spelled.to_string();
    }
    if let Value::Tag(tag) = value {
        let named = tag_label(vm, module, *tag).filter(|name| !name.is_empty());
        return named.unwrap_or_else(|| atom.to_owned());
    }
    part_value(vm, module, value, 1)
}

/// The face of one non-reference word: the scalars their value spellings
/// (a float the str spelling's own — `nan`/`inf` lowercase, the shortest
/// round-tripping decimal with its dot — the face the show machinery
/// answers, never the Debug word a bare float answer has always
/// printed), a tag the table's label.
fn word_face(vm: &Vm, module: &str, value: &Value) -> String {
    match value {
        Value::I64(v) => v.to_string(),
        Value::F64(v) => {
            if v.is_nan() {
                "nan".to_owned()
            } else {
                format!("{v:?}")
            }
        },
        Value::Bool(v) => v.to_string(),
        Value::Tag(tag) => tag_label(vm, module, *tag)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("<tag {tag}>")),
        // the reference and callable words never reach here: `answer_value`
        // and `part_value` route them to the heap faces first
        Value::Ref(word) => format!("<object {}>", word.id()),
        Value::Arena(_) => "<arena>".to_owned(),
        Value::Fn(f) => format!("<fn {}:{}>", f.module(), f.func()),
    }
}

/// The label the running module's tag table records for one tag word,
/// `None` when no row answers (a defless structural atom's case).
fn tag_label(vm: &Vm, module: &str, tag: u8) -> Option<String> {
    vm.registry()
        .current_version(module)
        .map(ModuleVersion::tags)
        .unwrap_or_default()
        .iter()
        .find(|row| row.id == tag)
        .map(|row| row.name.clone())
}

/// The face of one heap reference: the string its text (the raw face at
/// the top, the quoted construction form inside a container), bytes the
/// byte list, a list its element rows, a map its `key: value` rows, and
/// every other heap kind the object-table index — the placeholder the
/// faces have always printed for the kinds no container face answers.
fn ref_face(vm: &Vm, module: &str, word: RefId, depth: usize, quoted: bool) -> String {
    let objects = vm.objects_of(word);
    let id = word.id();
    if let Ok(text) = objects.str_at(id) {
        return if quoted { format!("{text:?}") } else { text.to_owned() };
    }
    if depth >= DEPTH {
        return ELLIPSIS.to_owned();
    }
    if let Ok(bytes) = objects.bytes_at(id) {
        return bytes_face(bytes);
    }
    if let Ok((elements, stride)) = objects.list_parts(id) {
        return rows_face("[", "]", elements, stride, 0, vm, module, depth);
    }
    if let Ok((rows, stride)) = objects.map_entries(id) {
        return rows_face("{", "}", &rows, stride, 1, vm, module, depth);
    }
    format!("<object {id}>")
}

/// One container's face over its flat word rows: the list's elements and
/// the map's `key: value` rows render alike — `rows` holds `count`
/// consecutive `stride`-word rows, the map's key riding `key_words` of
/// each row (the map payload's own one-word keys), the rest of the row
/// the value's span — inside the `open`/`close` construction spelling,
/// at most [`PARTS`] rows before the elision part names the rest.
fn rows_face(
    open: &str,
    close: &str,
    rows: &[Value],
    stride: usize,
    key_words: usize,
    vm: &Vm,
    module: &str,
    depth: usize,
) -> String {
    let mut text = String::from(open);
    let stride = stride.max(1);
    let count = rows.len() / stride;
    let shown = count.min(PARTS);
    for at in 0..shown {
        if at > 0 {
            text.push_str(", ");
        }
        let row = &rows[at * stride..(at + 1) * stride];
        if key_words > 0 {
            text.push_str(&part_value(vm, module, &row[0], depth + 1));
            text.push_str(": ");
            text.push_str(&span_face(&row[key_words..], vm, module, depth));
        } else {
            text.push_str(&span_face(row, vm, module, depth));
        }
    }
    let rest = count - shown;
    if rest > 0 {
        if shown > 0 {
            text.push_str(", ");
        }
        let _ = write!(text, "... +{rest} more");
    }
    text.push_str(close);
    text
}

/// One element's face over its word span: one word the part face, a
/// wider span the parenthesized word row — the tuple's construction
/// shape (a record's fields read the same words, no record face the
/// faces could answer).
fn span_face(words: &[Value], vm: &Vm, module: &str, depth: usize) -> String {
    if words.len() == 1 {
        return part_value(vm, module, &words[0], depth + 1);
    }
    let parts: Vec<String> = words
        .iter()
        .map(|word| part_value(vm, module, word, depth + 1))
        .collect();
    format!("({})", parts.join(", "))
}

/// The bytes face, the show impl's own: one decimal per payload byte
/// over the byte-list bridge, empty printing `bytes[]`, at most
/// [`PARTS`] bytes before the elision part names the rest.
fn bytes_face(bytes: &[u8]) -> String {
    let mut text = String::from("bytes[");
    let shown = bytes.len().min(PARTS);
    for (at, byte) in bytes.iter().enumerate().take(shown) {
        if at > 0 {
            text.push_str(", ");
        }
        text.push_str(&byte.to_string());
    }
    let rest = bytes.len() - shown;
    if rest > 0 {
        if shown > 0 {
            text.push_str(", ");
        }
        let _ = write!(text, "... +{rest} more");
    }
    text.push(']');
    text
}
