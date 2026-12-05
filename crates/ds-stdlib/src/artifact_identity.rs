//! The checked-in dsmod artifacts' header identity: the std-owned fold
//! both `ambient.dsmod` and `std.dsmod` commit to at their 16-byte
//! headers, and the serving seam validates them against.

use ds_mod::{FORMAT_VERSION, Hash128};

use crate::{AMBIENT_SOURCE, STD_MEMBER_IDENTITY};

/// The checked-in `ambient.dsmod`/`std.dsmod` headers' identity: one
/// deterministic fold over the std-owned inputs alone — the merged
/// ambient source, the `@std` bundle's member identity, and the dsmod
/// format version — under a domain tag of its own. No build-scoped
/// state joins: the dsmod artifacts are embedded per build and can
/// never cross builds, so their headers have no cross-build staleness
/// to guard against, while a build-digest fold would re-key them on
/// every landing anywhere in the workspace and refuse a clean checkout
/// whose checked-in bytes another tree generated. A landing touching no
/// std-owned input answers the same identity in every worktree, and the
/// checked-in artifacts keep verifying everywhere without a reseat; a
/// std-owned edit moves the identity, so the drift gates keep forcing
/// the regeneration. The script-cache disk keys fold the build digest
/// deliberately — those artifacts do cross builds through a shared
/// cache root — and that tier is where the build fold lives.
#[must_use]
pub fn artifact_identity() -> Hash128 {
    fold_artifact_identity(AMBIENT_SOURCE, STD_MEMBER_IDENTITY, FORMAT_VERSION, "")
}

/// The fold [`artifact_identity`] applies, over explicit inputs so the
/// gates can feed shifted std inputs and pin exactly what moves the
/// answer. `build_digest` is the slot the fold deliberately drops: the
/// gates pass two different digests (two worktrees' build states) and
/// require one answer, so re-widening the fold back to the build scope
/// fails the pin in the same edit that widens it. Every real input is
/// length-framed or fixed-width, so no boundary between fields can
/// splice.
fn fold_artifact_identity(
    ambient_source: &str,
    member_identity: Hash128,
    format_version: u8,
    build_digest: &str,
) -> Hash128 {
    let _ = build_digest;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"ds-dsmod-artifact-v1");
    bytes.extend_from_slice(&[format_version]);
    bytes.extend_from_slice(&(ambient_source.len() as u64).to_le_bytes());
    bytes.extend_from_slice(ambient_source.as_bytes());
    bytes.extend_from_slice(member_identity.as_bytes());
    Hash128::compute(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The identity answers the tree's own constants: the serving seam
    /// validates the checked-in bytes against exactly this fold, so the
    /// constants' wiring is the artifact's whole claim to verify.
    #[test]
    fn the_identity_answers_the_tree_constants() {
        assert_eq!(
            artifact_identity(),
            fold_artifact_identity(AMBIENT_SOURCE, STD_MEMBER_IDENTITY, FORMAT_VERSION, "")
        );
    }

    /// The identity is a function of the std-owned inputs and of nothing
    /// else. Two builds whose non-std crates differ — the two build
    /// digests below — fold the same identity, so landings touching no
    /// std input keep the checked-in artifacts verifying in every
    /// worktree; each std-owned input moves it, so the drift gates keep
    /// their meaning.
    #[test]
    fn the_identity_answers_std_inputs_only() {
        let digest_a = "blake3 worktree one";
        let digest_b = "blake3 worktree two";
        assert_eq!(
            fold_artifact_identity(
                AMBIENT_SOURCE,
                STD_MEMBER_IDENTITY,
                FORMAT_VERSION,
                digest_a
            ),
            fold_artifact_identity(
                AMBIENT_SOURCE,
                STD_MEMBER_IDENTITY,
                FORMAT_VERSION,
                digest_b
            ),
            "a build-scoped fold re-keys the artifacts on every unrelated landing"
        );
        assert_ne!(
            fold_artifact_identity(
                AMBIENT_SOURCE,
                STD_MEMBER_IDENTITY,
                FORMAT_VERSION,
                digest_a
            ),
            fold_artifact_identity(
                "tag other {}",
                STD_MEMBER_IDENTITY,
                FORMAT_VERSION,
                digest_a
            ),
            "an ambient-source edit must move the identity"
        );
        assert_ne!(
            fold_artifact_identity(
                AMBIENT_SOURCE,
                STD_MEMBER_IDENTITY,
                FORMAT_VERSION,
                digest_a
            ),
            fold_artifact_identity(
                AMBIENT_SOURCE,
                Hash128::new([7; 16]),
                FORMAT_VERSION,
                digest_a
            ),
            "a bundle-member edit must move the identity"
        );
        assert_ne!(
            fold_artifact_identity(
                AMBIENT_SOURCE,
                STD_MEMBER_IDENTITY,
                FORMAT_VERSION,
                digest_a
            ),
            fold_artifact_identity(
                AMBIENT_SOURCE,
                STD_MEMBER_IDENTITY,
                FORMAT_VERSION + 1,
                digest_a
            ),
            "a dsmod format bump must move the identity"
        );
    }
}
