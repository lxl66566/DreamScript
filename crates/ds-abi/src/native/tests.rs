use super::*;

/// Every module's rows are one-to-one with their reserved indices, in index order, with unique
/// names.
/// Every consuming-door mark sits inside the row's own staged words: a
/// position under the named params, or exactly at the variadic tail's
/// first word (`map_set`'s value stages wholly in the tail). A mark
/// naming the row names a lowered row — a door is a source call's
/// staging contract, no host splice carries one — and a door-carrying
/// row resolves through the member adapter, so the marks and the
/// retired free spellings stay one vocabulary.
#[test]
fn the_door_marks_stay_within_the_staged_words() {
    for row in NATIVES.iter().filter(|row| !row.doors.is_empty()) {
        assert!(
            row.routing == NativeRouting::Lowered,
            "{} carries doors on a non-lowered row",
            row.name
        );
        for &door in row.doors {
            let door = usize::from(door);
            assert!(
                door < row.params.len() || (door == row.params.len() && row.variadic),
                "{} marks door {} outside its staged words ({} params, variadic: {})",
                row.name,
                door,
                row.params.len(),
                row.variadic
            );
        }
    }
}

#[test]
fn the_rows_are_dense_and_unique() {
    for module in [
        NativeModule::Builtin,
        NativeModule::Platform,
        NativeModule::Comptime,
    ] {
        let table: Vec<&Native> = rows(module).collect();
        assert!(!table.is_empty(), "{module:?} carries rows");
        for pair in table.windows(2) {
            assert!(
                pair[0].index < pair[1].index,
                "{} and {} are not in index order",
                pair[0].name,
                pair[1].name
            );
        }
        for row in &table {
            assert_eq!(
                table.iter().filter(|other| other.name == row.name).count(),
                1,
                "{} is tabled once",
                row.name
            );
            // a lowered name resolves onto its row; an installed-only
            // one never does, so the lowering cannot route a splice
            match row.routing {
                NativeRouting::Lowered => {
                    let found = lookup(row.name).expect("a lowered row resolves");
                    assert_eq!(found.index, row.index, "{}'s index", row.name);
                },
                NativeRouting::Installed => {
                    assert!(lookup(row.name).is_none(), "{} stays unrouted", row.name);
                },
            }
        }
    }
    // the platform rows are the whole fixed run, densely indexed: an
    // op outside it would be unservable, a gap inside it unaddressable
    let platform: Vec<&Native> = rows(NativeModule::Platform).collect();
    assert_eq!(platform.len(), OP_COUNT as usize);
    for (at, row) in platform.iter().enumerate() {
        assert_eq!(row.index as usize, at, "{}'s op index", row.name);
    }
}

/// The builtin table's length is one entry past its highest row: the VM
/// installs each row into that fixed array by index, so a row landing on the
/// length would index off the table at install time.
#[test]
fn the_builtin_table_len_covers_every_row() {
    let highest = rows(NativeModule::Builtin)
        .map(|row| row.index)
        .max()
        .expect("the builtin core carries rows");
    assert_eq!(BUILTIN_TABLE_LEN, highest + 1, "the reserved run's end");
}

/// The generic rows address the builtin core alone, and no generic row shares its slot with a
/// lowered row: the slot a CALLG site addresses must stay a trap.
#[test]
fn the_generic_rows_stay_on_reserved_builtin_slots() {
    for row in GENERIC_NATIVES {
        assert_eq!(row.module, NativeModule::Builtin, "{}'s surface", row.name);
        let found = lookup_generic(row.name).expect("a generic row resolves");
        assert_eq!(found.index, row.index, "{}'s index", row.name);
        assert!(
            rows(NativeModule::Builtin).all(|other| other.index != row.index),
            "{}'s slot carries a monomorphic row",
            row.name
        );
    }
}

/// A fallible row's failure word is its class's own: the io, net, and utf8 classes carry a
/// message `Ref`, the parse reader and the deadline an inert number, and every fallible answer
/// spans the two-word platform span.
#[test]
fn the_failure_words_match_their_classes() {
    for row in NATIVES {
        let (NativeShape::Fallible {
            family,
            fail_payload,
            ..
        }
        | NativeShape::FallibleByResultType {
            family,
            fail_payload,
        }) = row.shape
        else {
            continue;
        };
        let want = match family {
            FailureClasses::Io
            | FailureClasses::Net
            | FailureClasses::Utf8
            | FailureClasses::NetUtf8 => SlotType::Ref,
            FailureClasses::Parse | FailureClasses::TimedOut | FailureClasses::NoneMiss => {
                SlotType::I64
            },
        };
        assert_eq!(fail_payload, want, "{}'s failure word", row.name);
        assert_eq!(row.shape.result_words(), 2, "{}'s span", row.name);
    }
}
