//! The entry verdict: the drive's classification of the entry's answer
//! by the entry's declared return type, carried from the compile's own
//! solved tables into the run. A declared `()` answer exits 0 silent; a
//! declared `int` answer is the exit code; a member of the standard
//! failure family landing on the boundary renders the failure line the
//! folded script entry prints plus the armed error trace, exit 1; every
//! other declared answer is data (it prints under `--print-result` and
//! exits 0). The raw answer words never classify anything on their own.

use std::collections::{BTreeMap, HashMap};

use ds_check::{Analyzed, DefId, TypeId};
use ds_lower::Lowered;
use ds_mod::MemberTag;
use ds_vm::{Value, Vm};

/// How one failure member's line renders: exactly the folded
/// script entry's own spelling.
enum FailureLine {
    /// A string payload rides the span's first payload word:
    /// `<prefix> <text>`.
    Message { prefix: &'static str },
    /// A bare member renders its own label: `<prefix><label>`.
    Label { prefix: &'static str },
    /// The parse position rides the span's first payload word.
    Position { prefix: &'static str },
    /// The box's message field rides the member's last payload word,
    /// verbatim.
    BoxMessage,
}

/// Which of a member's declared payload fields a failure line reads.
enum PayloadPick {
    /// The member's first declared payload field.
    First,
    /// The member's last declared payload field.
    Last,
}

impl FailureLine {
    /// The member's payload field the line reads; `None` for a bare
    /// member's label.
    const fn payload_pick(&self) -> Option<PayloadPick> {
        match self {
            FailureLine::Message { .. } | FailureLine::Position { .. } => Some(PayloadPick::First),
            FailureLine::BoxMessage => Some(PayloadPick::Last),
            FailureLine::Label { .. } => None,
        }
    }
}

/// One standard failure family member: the ambient declaration family
/// it belongs to, the member's label, and the line it renders.
struct FailureWord {
    /// The declaring family's name (`io_err`, `net_err`, `parse_err`,
    /// `utf8_err`, `box_err`).
    family: &'static str,
    /// The family's own word in the halt note (`io`, `net`, ...).
    note: &'static str,
    /// The member's declared label — the tag-table row it spells.
    label: &'static str,
    /// The failure line's recipe.
    line: FailureLine,
}

/// The standard failure families' member table. The indices are the
/// verdict sidecar's own encoding; a taxonomy member the table does not
/// spell stays data at the boundary.
const FAMILY: &[FailureWord] = &[
    FailureWord {
        family: "io_err",
        note: "io",
        label: "not_found",
        line: FailureLine::Message {
            prefix: "io error: ",
        },
    },
    FailureWord {
        family: "io_err",
        note: "io",
        label: "permission_denied",
        line: FailureLine::Message {
            prefix: "io error: ",
        },
    },
    FailureWord {
        family: "io_err",
        note: "io",
        label: "already_exists",
        line: FailureLine::Message {
            prefix: "io error: ",
        },
    },
    FailureWord {
        family: "io_err",
        note: "io",
        label: "timed_out",
        line: FailureLine::Label {
            prefix: "io error: ",
        },
    },
    FailureWord {
        family: "io_err",
        note: "io",
        label: "unexpected_eof",
        line: FailureLine::Label {
            prefix: "io error: ",
        },
    },
    FailureWord {
        family: "io_err",
        note: "io",
        label: "io_other",
        line: FailureLine::Message {
            prefix: "io error: ",
        },
    },
    FailureWord {
        family: "net_err",
        note: "net",
        label: "timeout",
        line: FailureLine::Label {
            prefix: "net error: ",
        },
    },
    FailureWord {
        family: "net_err",
        note: "net",
        label: "refused",
        line: FailureLine::Label {
            prefix: "net error: ",
        },
    },
    FailureWord {
        family: "net_err",
        note: "net",
        label: "addr_in_use",
        line: FailureLine::Label {
            prefix: "net error: ",
        },
    },
    FailureWord {
        family: "net_err",
        note: "net",
        label: "reset",
        line: FailureLine::Label {
            prefix: "net error: ",
        },
    },
    FailureWord {
        family: "net_err",
        note: "net",
        label: "net_other",
        line: FailureLine::Message {
            prefix: "net error: ",
        },
    },
    FailureWord {
        family: "parse_err",
        note: "parse",
        label: "parse_err",
        line: FailureLine::Position {
            prefix: "parse error: at position ",
        },
    },
    FailureWord {
        family: "utf8_err",
        note: "utf8",
        label: "utf8_err",
        line: FailureLine::Label {
            prefix: "utf8 error: ",
        },
    },
    FailureWord {
        family: "box_err",
        note: "box",
        label: "box_err",
        line: FailureLine::BoxMessage,
    },
];

/// One compile's per-entry verdicts, keyed by the callable's name.
pub(crate) type EntryVerdicts = BTreeMap<String, EntryVerdict>;

/// How the drive treats the entry's answer, keyed on the entry's
/// declared return type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EntryVerdict {
    /// A declared `()` answer: the run exits 0, silent either way.
    Unit,
    /// A declared `int` answer: the value is the exit code, a value
    /// outside 0..=255 clamping to 255; the value still prints under
    /// `--print-result` (printing and the verdict are orthogonal).
    Int,
    /// The declared return carries standard failure members: one
    /// landing on the boundary renders the failure line plus the armed
    /// error trace, exit 1. `tagged` says the return's member set is
    /// wider than one, so the answer carries its head tag word; a
    /// single-member return's answer carries the member's words alone
    /// (the elided discriminant).
    Failure {
        /// Whether the answer's head word is the member's tag.
        tagged: bool,
        /// The family members the declared return carries.
        members: Vec<FailureMember>,
    },
    /// Every other declared answer: data. It prints under
    /// `--print-result` and the run exits 0.
    Data,
}

/// One standard failure member of the entry's declared return, as the
/// run path holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FailureMember {
    /// The member's row in [`FAMILY`].
    word: usize,
    /// The module's tag id for the member; `None` when the module mints
    /// no row for it — a member only answering through a single-member
    /// return never mints one (its construction carries no tag word).
    pub(crate) id: Option<u8>,
    /// The answer word the member's rendered payload rides: the lowered
    /// return layout's declared field offset (a union's answer opens
    /// with its head tag word, a single-member return's does not).
    /// `None` when the layout answers no payload word for a member whose
    /// line needs one, so the drive refuses rather than reading a
    /// neighbouring member's word.
    pub(crate) payload: Option<u8>,
}

impl FailureMember {
    /// The family's own word in the halt note.
    pub(crate) fn note(&self) -> &'static str {
        FAMILY[self.word].note
    }

    /// The member's declared label — the spelling the failure line
    /// renders for a bare member.
    pub(crate) fn label(&self) -> &'static str {
        FAMILY[self.word].label
    }

    /// Whether the member's line reads a payload word, which the
    /// lowered return layout must then answer.
    pub(crate) fn needs_payload(&self) -> bool {
        FAMILY[self.word].line.payload_pick().is_some()
    }
}

/// The module's tag id for one family member: the lowest-id row
/// spelling its label. The ambient's own mint precedes every user mint —
/// its externs' failure spans mint the taxonomy at the ambient walk's
/// start — so a user declaration sharing a member's label never wins
/// the row.
fn tag_of(tags: &[MemberTag], label: &str) -> Option<u8> {
    tags.iter()
        .filter(|row| row.name == label)
        .map(|row| row.id)
        .min()
}

/// The ambient's own declaration of one family by name: the ambient
/// band's def, or — for the box face, which the shrunk core a declaring
/// package compile registers does not carry — the reserved package's
/// ambient-shared def.
fn family_def(analyzed: &Analyzed, name: &str, ambient_files: usize) -> Option<DefId> {
    analyzed
        .package
        .defs()
        .enumerate()
        .filter(|(_, def)| def.name == name && (def.span.file.as_u32() as usize) < ambient_files)
        .map(|(index, _)| DefId::from_raw(u32::try_from(index).expect("def count fits u32")))
        .next()
        .or_else(|| analyzed.package.shared_foreign_type_def(name))
}

/// The ambient's failure member atoms mapped to their [`FAMILY`] rows:
/// the taxonomy's enum cases through their declaring enum's def, the
/// free-standing tags and the box through their own defs. The atom is
/// the identity the declared return's members compare against — a
/// user's or a linked package's same-named declaration is another atom
/// and never classifies.
fn family_atoms(analyzed: &Analyzed, ambient_files: usize) -> HashMap<TypeId, usize> {
    let mut map = HashMap::new();
    if ambient_files == 0 {
        return map;
    }
    let package = &analyzed.package;
    let decls = &analyzed.decls;
    let row_of = |family: &str, label: &str| {
        FAMILY
            .iter()
            .position(|word| word.family == family && word.label == label)
    };
    for word in FAMILY {
        let Some(def) = family_def(analyzed, word.family, ambient_files) else {
            continue;
        };
        match word.family {
            // The enum families: every case of the declaring enum.
            "io_err" | "net_err" => {
                for (case_def, case) in &decls.cases {
                    if case.enum_def != def {
                        continue;
                    }
                    let label = package.def(*case_def).name.clone();
                    if let (Some(atom), Some(row)) = (
                        decls.atoms.get(case_def).copied(),
                        row_of(word.family, &label),
                    ) {
                        map.insert(atom, row);
                    }
                }
            },
            // The free-standing tags and the box: the def's own atom.
            _ => {
                if let (Some(atom), Some(row)) = (
                    decls.atoms.get(&def).copied(),
                    row_of(word.family, word.label),
                ) {
                    map.insert(atom, row);
                }
            },
        }
    }
    map
}

/// One analyzed compile's per-entry verdicts, keyed by the callable's
/// name over its solved return type: every own-member top-level
/// callable binding with a solved fn type — the ambient's definitions
/// and the linked import surfaces' member texts never run as entries —
/// resolved against the lowered module's tag rows and the declared
/// return's recorded payload words. Entries whose name holds no row (a
/// hand-built module, a generic the table cannot solve) stay data at
/// the drive.
pub(crate) fn classify(
    analyzed: &Analyzed,
    ambient_files: usize,
    member_files: usize,
    lowered: &Lowered,
) -> BTreeMap<String, EntryVerdict> {
    let tags = lowered.tags();
    let universe = &analyzed.decls.universe;
    let unit = universe.tuple_lookup(&[]);
    let int = universe.atom_by_name("int");
    let families = family_atoms(analyzed, ambient_files);
    let own_band = ambient_files + member_files;
    let mut map = BTreeMap::new();
    for (def, ty) in &analyzed.checked.def_types {
        let declared = analyzed.package.def(*def);
        let file = declared.span.file.as_u32() as usize;
        if file < ambient_files || file >= own_band {
            // the ambient's definitions and the linked surfaces' member
            // texts sit outside the entry session's own member band
            continue;
        }
        let [atom] = universe.members(*ty) else {
            continue; // a callable's fn type is a single-atom set
        };
        let Some((_, ret)) = universe.fn_sig(*atom) else {
            continue; // a data binding, not a callable
        };
        let members = universe.members(ret);
        let verdict = if members.len() == 1 && Some(members[0]) == int {
            EntryVerdict::Int
        } else if members.len() == 1 && Some(members[0]) == unit {
            EntryVerdict::Unit
        } else {
            let tagged = members.len() > 1;
            let layout = lowered.return_payloads(&declared.name);
            let failures: Vec<FailureMember> = members
                .iter()
                .filter_map(|member| {
                    let word = families.get(member).copied()?;
                    let payload = FAMILY[word].line.payload_pick().and_then(|pick| {
                        let payload = layout?.get(member)?;
                        Some(match pick {
                            PayloadPick::First => payload.first,
                            PayloadPick::Last => payload.last,
                        })
                    });
                    Some(FailureMember {
                        word,
                        id: tag_of(tags, FAMILY[word].label),
                        payload,
                    })
                })
                .collect();
            if failures.is_empty() {
                EntryVerdict::Data
            } else {
                EntryVerdict::Failure {
                    tagged,
                    members: failures,
                }
            }
        };
        map.insert(declared.name.clone(), verdict);
    }
    map
}

/// The verdict sidecar's framing tag, pinned against any earlier or
/// foreign spelling.
const BLOB: &[u8] = b"ds-verdict-v2";

/// The sidecar's no-payload marker: a member whose line reads no payload
/// word carries none. A payload offset never reaches the byte's top
/// value (spans are far under it), so the marker stays unambiguous.
const NO_PAYLOAD: u8 = u8::MAX;

/// The verdict map's sidecar bytes: the run cache stores them beside the
/// module artifact, so a warm run reads the classification a cold
/// compile recorded. The failure members' tag ids never ride the bytes —
/// they re-resolve against the served module's own tag rows.
pub(crate) fn encode(verdicts: &BTreeMap<String, EntryVerdict>) -> Vec<u8> {
    let kind = |verdict: &EntryVerdict| match verdict {
        EntryVerdict::Data => 0u8,
        EntryVerdict::Unit => 1,
        EntryVerdict::Int => 2,
        EntryVerdict::Failure { tagged: true, .. } => 3,
        EntryVerdict::Failure { tagged: false, .. } => 4,
    };
    let mut bytes = BLOB.to_vec();
    bytes.extend_from_slice(
        &u16::try_from(verdicts.len())
            .expect("entry count fits u16")
            .to_le_bytes(),
    );
    for (name, verdict) in verdicts {
        bytes.extend_from_slice(
            &u16::try_from(name.len())
                .expect("entry names fit u16")
                .to_le_bytes(),
        );
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(kind(verdict));
        if let EntryVerdict::Failure { members, .. } = verdict {
            bytes.push(u8::try_from(members.len()).expect("family rows fit u8"));
            for member in members {
                bytes.push(u8::try_from(member.word).expect("family rows fit u8"));
                bytes.push(member.payload.unwrap_or(NO_PAYLOAD));
            }
        }
    }
    bytes
}

/// The sidecar's decode over a served module's tag rows. `None` for any
/// framing disagreement — a sidecar the decode refuses is a miss the
/// run path answers with the data verdict, never a wrong classification.
pub(crate) fn decode(bytes: &[u8], tags: &[MemberTag]) -> Option<BTreeMap<String, EntryVerdict>> {
    fn take<'a>(rest: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
        let (head, tail) = rest.split_at_checked(len)?;
        *rest = tail;
        Some(head)
    }
    fn take_u16(rest: &mut &[u8], len: usize) -> Option<u16> {
        let head = take(rest, len)?;
        match len {
            1 => Some(u16::from(head[0])),
            2 => Some(u16::from_le_bytes(head.try_into().expect("two bytes"))),
            _ => None,
        }
    }
    let mut rest = bytes.strip_prefix(BLOB)?;
    let count = take_u16(&mut rest, 2)? as usize;
    let mut map = BTreeMap::new();
    for _ in 0..count {
        let name_len = take_u16(&mut rest, 2)? as usize;
        let name = std::str::from_utf8(take(&mut rest, name_len)?)
            .ok()?
            .to_owned();
        let kind = take(&mut rest, 1)?[0];
        let verdict = match kind {
            0 => EntryVerdict::Data,
            1 => EntryVerdict::Unit,
            2 => EntryVerdict::Int,
            3 | 4 => {
                let rows = take(&mut rest, 1)?[0] as usize;
                let members = (0..rows)
                    .map(|_| {
                        let word = usize::from(take(&mut rest, 1)?[0]);
                        let label = FAMILY.get(word)?.label;
                        let payload = take(&mut rest, 1)?[0];
                        Some(FailureMember {
                            word,
                            id: tag_of(tags, label),
                            payload: (payload != NO_PAYLOAD).then_some(payload),
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                EntryVerdict::Failure {
                    tagged: kind == 3,
                    members,
                }
            },
            _ => return None,
        };
        map.insert(name, verdict);
    }
    if rest.is_empty() { Some(map) } else { None }
}

/// The failure line the answer's failure member renders — exactly the folded
/// script entry's own spelling, read off the answer's words at the
/// member's lowered payload offset. `None` when the answer's words
/// disagree with the recipe — a shape the declared type never answers,
/// rendered as data instead.
pub(crate) fn failure_line(vm: &Vm, answer: &[Value], member: &FailureMember) -> Option<String> {
    let word = &FAMILY[member.word];
    let payload = || answer.get(usize::from(member.payload?));
    match word.line {
        FailureLine::Message { prefix } => {
            let Value::Ref(text) = payload()? else {
                return None;
            };
            Some(format!("{prefix}{}", vm.delivered_str(*text)?))
        },
        FailureLine::Label { prefix } => Some(format!("{prefix}{}", word.label)),
        FailureLine::Position { prefix } => {
            let Value::I64(pos) = payload()? else {
                return None;
            };
            Some(format!("{prefix}{pos}"))
        },
        FailureLine::BoxMessage => {
            let Value::Ref(text) = payload()? else {
                return None;
            };
            Some(vm.delivered_str(*text)?.to_owned())
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sidecar carries each failure member's payload word: encoding
    /// and decoding answer the same offsets, and the no-payload marker
    /// stays distinct from the zeroth answer word.
    #[test]
    fn the_sidecar_round_trips_member_payloads() {
        let member = |word, id, payload| FailureMember { word, id, payload };
        let verdicts = BTreeMap::from([("main".to_owned(), EntryVerdict::Failure {
            tagged: true,
            members: vec![
                member(0, Some(9), Some(2)),
                member(3, Some(10), None),
                member(13, Some(11), Some(1)),
            ],
        })]);
        let tags = [
            MemberTag {
                decl: "io_err".to_owned(),
                file: "error.ds".to_owned(),
                name: "not_found".to_owned(),
                id: 9,
            },
            MemberTag {
                decl: "io_err".to_owned(),
                file: "error.ds".to_owned(),
                name: "timed_out".to_owned(),
                id: 10,
            },
            MemberTag {
                decl: "box_err".to_owned(),
                file: "error.ds".to_owned(),
                name: "box_err".to_owned(),
                id: 11,
            },
        ];
        let bytes = encode(&verdicts);
        assert_eq!(decode(&bytes, &tags), Some(verdicts));
    }
}
