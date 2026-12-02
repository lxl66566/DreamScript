use super::*;
use crate::worker::guarded;

/// The panic harness answers an internal error instead of unwinding,
/// so a panicking command cannot kill the worker thread.
#[test]
fn a_panicking_command_answers_an_internal_error() {
    let answer = guarded(|| -> Result<(), String> { panic!("an engine bug") });
    assert_eq!(answer.unwrap_err(), "internal error: the command panicked");
}

/// Positions past every bound answer instead of panicking: the clamp
/// covers the hover, definition, and completion seams alike.
#[test]
fn extreme_positions_answer_instead_of_panicking() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const one = 1\n");
    assert!(
        session
            .hover(Path::new("a.ds"), file, u32::MAX, u32::MAX)
            .is_ok(),
        "hover survives a u32::MAX position"
    );
    assert!(
        session.definition(file, u32::MAX, u32::MAX).is_ok(),
        "definition survives a u32::MAX position"
    );
    assert!(
        session.completion(file, u32::MAX, u32::MAX).is_ok(),
        "completion survives a u32::MAX position"
    );
    assert!(
        session.references(file, u32::MAX, u32::MAX, true).is_ok(),
        "references survive a u32::MAX position"
    );
    assert!(
        session.prepare_rename(file, u32::MAX, u32::MAX).is_ok(),
        "prepare-rename survives a u32::MAX position"
    );
    assert!(
        session.rename(file, u32::MAX, u32::MAX, "x").is_ok(),
        "rename survives a u32::MAX position"
    );
    assert!(
        session
            .on_type_format(file, u32::MAX, u32::MAX, "\n")
            .is_ok(),
        "on-type formatting survives a u32::MAX position"
    );
}
