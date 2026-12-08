//! The directory provider: the member walk's admission rule, the
//! canonical bundle identity a directory shapes beside its saved twin,
//! and the refusal each broken root answers.

use std::{
    fs,
    path::{Path, PathBuf},
};

use ds_pkg::{BundleError, DirError, MANIFEST_FILE, Package, dir_package, walk_sources};

/// The fixture manifest.
const MANIFEST: &str = "name = \"@walk\"\nversion = \"1.0.0\"\n";

/// The fixture member.
const MEMBER: &str = "pub fn a() -> int {\n1\n}\n";

/// Writes one package tree: a manifest when one is given, then its
/// sources, each created in the order the slice lists them.
fn write_tree(root: &Path, manifest: Option<&str>, members: &[(&str, &str)]) {
    fs::create_dir_all(root).expect("the package root creates");
    if let Some(manifest) = manifest {
        fs::write(root.join(MANIFEST_FILE), manifest).expect("the manifest writes");
    }
    for (path, text) in members {
        let file = root.join(path);
        fs::create_dir_all(file.parent().expect("the member has a parent"))
            .expect("the member dir creates");
        fs::write(file, text).expect("the member writes");
    }
}

/// The walked paths as their `/`-separated spelling below `root`,
/// ascending: the walk itself answers the platform's read order.
fn walked_members(root: &Path) -> Vec<String> {
    let mut members = walk_sources(root)
        .expect("the fixture tree walks")
        .iter()
        .map(|path| {
            path.strip_prefix(root)
                .expect("the walk started at the root")
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect::<Vec<_>>();
    members.sort();
    members
}

/// The bundle a member set frames to without the walk: the saved twin.
fn twin(manifest: &str, members: &[(&str, &str)]) -> Package {
    let manifest = ds_pkg::Manifest::parse(manifest, ds_diag::FileId::new(0))
        .expect("the twin manifest parses");
    Package::new(
        &manifest,
        members
            .iter()
            .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec())),
    )
    .expect("the twin bundle builds")
}

/// The walk admits every `.ds` source below the root at every depth and
/// nothing else, and the package's own `tests/` directory never
/// contributes a member (each file below it is an independent `ds test`
/// entry).
#[test]
fn the_walk_admits_the_member_set_alone() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[
        ("a.ds", MEMBER),
        ("notes.txt", "not a member"),
        ("sub/b.ds", MEMBER),
        ("sub/deeper/c.ds", MEMBER),
        ("tests/case.ds", MEMBER),
    ]);

    assert_eq!(walked_members(&root), vec![
        "a.ds".to_owned(),
        "sub/b.ds".to_owned(),
        "sub/deeper/c.ds".to_owned()
    ]);

    // an empty root walks empty: the walk admits nothing outside the
    // grammar, and the build below is what refuses the no-member tree
    let empty = work.path().join("empty");
    fs::create_dir_all(&empty).expect("the empty root creates");
    assert_eq!(walked_members(&empty), Vec::<String>::new());
}

/// A dot-prefixed name is tooling debris, not package source: the walk
/// skips it at every depth — `.git` trees, a cache `target` tree, a
/// hidden member — so every face reading through the walk admits the
/// same member set.
#[test]
fn the_walk_skips_dot_prefixed_names_at_every_depth() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[
        ("a.ds", MEMBER),
        (".swap.ds", MEMBER),
        (".git/hooks/x.ds", MEMBER),
        (".cache/y.ds", MEMBER),
        ("sub/.hidden/z.ds", MEMBER),
        ("sub/b.ds", MEMBER),
    ]);

    assert_eq!(walked_members(&root), vec![
        "a.ds".to_owned(),
        "sub/b.ds".to_owned()
    ]);
}

/// A directory holding its own `ds.pkg` is a nested package root: the
/// walk stops there, so the vendored tree's files are no members of the
/// declaring root and the root's member set is a pure function of its
/// own tree. A nested root below a nested root stays excluded the same
/// way, and the nested root walked as the root it is frames only its
/// own members.
#[test]
fn a_nested_package_root_closes_the_walks_boundary() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[
        ("a.ds", MEMBER),
        ("sub/b.ds", MEMBER),
        ("vendor/util/util.ds", MEMBER),
        ("vendor/util/deep/d.ds", MEMBER),
        ("vendor/nested/n.ds", MEMBER),
    ]);
    fs::write(root.join("vendor/util/ds.pkg"), MANIFEST).expect("the vendored manifest writes");
    fs::write(root.join("vendor/nested/ds.pkg"), MANIFEST)
        .expect("the second vendored manifest writes");
    fs::write(root.join("vendor/util/deep/ds.pkg"), MANIFEST).expect("the inner manifest writes");

    // ordinary subdirectories still recurse; the two vendored trees and
    // the nested root below the vendored one contribute nothing
    assert_eq!(walked_members(&root), vec![
        "a.ds".to_owned(),
        "sub/b.ds".to_owned()
    ]);

    // the vendored root walked as the package it is frames its own
    // members, the nested root below it closed the same way
    let vendored = root.join("vendor").join("util");
    assert_eq!(
        walked_members(&vendored),
        vec!["util.ds".to_owned()],
        "the nested root below the vendored root stays excluded"
    );

    // a `tests/` directory inside the nested root is the nested
    // package's own skip, judged against the nested root
    fs::create_dir_all(vendored.join("tests")).expect("the nested tests dir creates");
    fs::write(vendored.join("tests/case.ds"), MEMBER).expect("the nested case writes");
    assert_eq!(
        walked_members(&vendored),
        vec!["util.ds".to_owned()],
        "the nested root's tests skip answers the same rule"
    );
}

/// A `.ds` link that resolves to no file inside the root — an escaping
/// link, or a loop the platform refuses to resolve — refuses the tree
/// naming the link, instead of dropping a source the author wrote and
/// leaving the compile to answer an unresolved name far from the cause.
/// A link whose target stays a file inside the root joins the walk as
/// ever.
#[test]
fn a_ds_link_that_leaves_the_root_refuses_naming_it() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[("a.ds", MEMBER)]);
    let outside = work.path().join("outside");
    fs::create_dir_all(&outside).expect("the outside dir creates");
    fs::write(outside.join("x.ds"), MEMBER).expect("the outside member writes");
    let escaped = root.join("escape.ds");
    let created = {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("x.ds"), &escaped).is_ok()
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_file(outside.join("x.ds"), &escaped).is_ok()
        }
    };
    if !created {
        eprintln!("skipping: the platform refuses file links");
        return;
    }

    let error = walk_sources(&root).expect_err("the escaping link refuses the walk");
    assert!(
        matches!(&error, DirError::UnresolvedLink { link, .. } if link.ends_with("escape.ds")),
        "{error}"
    );
    assert_eq!(
        error.to_string(),
        format!(
            "the member link {} does not resolve to a file inside the package root {}",
            escaped.display(),
            root.display()
        )
    );

    // the escaping link gone, a link whose target stays a file inside
    // the root joins the walk
    fs::remove_file(&escaped).expect("the escaping link removes");
    let aliased = root.join("alias.ds");
    let created = {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("a.ds"), &aliased).is_ok()
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_file(root.join("a.ds"), &aliased).is_ok()
        }
    };
    assert!(created, "the platform that linked one file links two");
    assert_eq!(
        walked_members(&root),
        vec!["a.ds".to_owned(), "alias.ds".to_owned()],
        "the inside link joins the walk under its own path"
    );
}

/// Two members whose paths fold together case-insensitively refuse the
/// tree: a case-insensitive filesystem holds one of the two names, so
/// the identity the member set frames is not materializable there. The
/// refusal names the ascending-first colliding pair, the same answer
/// whatever the platform's read order.
#[test]
fn a_case_folded_member_collision_refuses() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[
        ("entry.ds", MEMBER),
        ("sub/A.ds", MEMBER),
    ]);
    // a case-insensitive filesystem holds one of the two names, so the
    // tree cannot even stage the collision there
    if root.join("sub").join("a.ds").exists() {
        eprintln!("skipping: the filesystem folds case");
        return;
    }
    fs::write(root.join("sub").join("a.ds"), MEMBER).expect("the colliding twin writes");

    let error = walk_sources(&root).expect_err("the case-folded collision refuses the walk");
    let DirError::CaseCollision { first, second } = &error else {
        panic!("the collision answers its own refusal: {error}");
    };
    assert_eq!(
        (first.as_str(), second.as_str()),
        ("sub/A.ds", "sub/a.ds"),
        "the pair names the member spellings ascending first: {error}"
    );
    assert_eq!(
        error.to_string(),
        "the members `sub/A.ds` and `sub/a.ds` fold to one member on a case-insensitive filesystem"
    );

    // the fold runs over whole member paths, every depth: a same-named
    // directory spelled in two cases collides the same way
    let other = work.path().join("pkg2");
    write_tree(&other, Some(MANIFEST), &[("Sub/x.ds", MEMBER)]);
    if other.join("sub").exists() {
        eprintln!("skipping: the filesystem folds case");
        return;
    }
    fs::create_dir_all(other.join("sub")).expect("the lower-case dir creates");
    fs::write(other.join("sub").join("x.ds"), MEMBER).expect("the dir twin writes");
    let error = walk_sources(&other).expect_err("the directory-case collision refuses");
    assert!(
        matches!(&error, DirError::CaseCollision { first, second }
            if first == "Sub/x.ds" && second == "sub/x.ds"),
        "{error}"
    );
}

/// A member whose OS path does not spell in UTF-8 text refuses naming
/// the real file, not a lossy spelling of it: the bundle grammar frames
/// member paths as text, so the walk is where the tree answers.
#[test]
fn a_member_name_outside_utf8_refuses_naming_the_real_file() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[("a.ds", MEMBER)]);
    let named = {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let name = std::ffi::OsStr::from_bytes(b"b.\xc3x.ds");
            fs::write(root.join(name), MEMBER).is_ok()
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            // an ill-formed WTF-16 spelling (an unpaired surrogate where
            // a UTF-16 unit of the name would sit); a filesystem that
            // refuses it skips the pin
            let name = std::ffi::OsString::from_wide(&[
                0x62, 0xd800, 0x2e, 0x64, 0x73, // b, surrogate, `.ds`
            ]);
            fs::write(root.join(&name), MEMBER).is_ok()
        }
    };
    if !named {
        eprintln!("skipping: the platform refuses the ill-formed name");
        return;
    }

    let error = walk_sources(&root).expect_err("the non-UTF-8 member name refuses the walk");
    let DirError::MemberName { path } = &error else {
        panic!("the name answers its own refusal: {error}");
    };
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let named = root.join(std::ffi::OsStr::from_bytes(b"b.\xc3x.ds"));
        assert_eq!(
            path.as_os_str().as_bytes(),
            named.as_os_str().as_bytes(),
            "the refusal carries the real OS bytes: {error}"
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        assert!(
            path.as_os_str().encode_wide().any(|unit| unit == 0xd800),
            "the refusal carries the real OS name: {error}"
        );
    }
}

/// A directory shapes the saved twin's bundle: the same canonical bytes
/// over the same members, so the content identity a path dep keys the
/// store with is the identity a `ds save` of the tree reports. A
/// manifest edit that moves no model field (a reordered or re-spaced
/// manifest) keeps the identity, since the build frames the canonical
/// text either spelling parses to.
#[test]
fn a_directory_shapes_the_saved_twins_identity() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[
        ("a.ds", MEMBER),
        ("sub/b.ds", MEMBER),
    ]);
    let members = [("a.ds", MEMBER), ("sub/b.ds", MEMBER)];
    let twin = twin(MANIFEST, &members);
    let built = dir_package(&root).expect("the directory shapes its package");

    assert_eq!(built, twin, "the members and the canonical manifest member");
    assert_eq!(
        built.to_bytes().expect("the fixture frames"),
        twin.to_bytes().expect("the fixture frames"),
        "the bundle bytes are the twin's, whatever the walk's read order"
    );
    assert_eq!(
        built.content_hash().expect("the fixture hashes"),
        twin.content_hash().expect("the fixture hashes")
    );
    assert_eq!(
        built.member_identity().expect("the fixture folds"),
        twin.member_identity().expect("the fixture folds")
    );

    // the same model spelled differently: wider gaps, a blank line the
    // serializer drops
    fs::write(
        root.join(MANIFEST_FILE),
        "name   =   \"@walk\"\n\nversion  =  \"1.0.0\"\n",
    )
    .expect("the respelled manifest writes");
    assert_eq!(
        dir_package(&root)
            .expect("the respelled directory shapes")
            .content_hash()
            .expect("the fixture hashes"),
        twin.content_hash().expect("the fixture hashes"),
        "a model-preserving manifest edit moves no identity"
    );

    // a version bump is a different package
    fs::write(
        root.join(MANIFEST_FILE),
        "name = \"@walk\"\nversion = \"1.1.0\"\n",
    )
    .expect("the bumped manifest writes");
    assert_ne!(
        dir_package(&root)
            .expect("the bumped directory shapes")
            .content_hash()
            .expect("the fixture hashes"),
        twin.content_hash().expect("the fixture hashes")
    );

    // two trees whose members were created in opposite orders frame one
    // identity: the walk's read order is not part of the bundle
    let reversed = work.path().join("reversed");
    write_tree(&reversed, Some(MANIFEST), &[
        ("sub/b.ds", MEMBER),
        ("a.ds", MEMBER),
    ]);
    assert_eq!(
        dir_package(&reversed)
            .expect("the second tree shapes")
            .to_bytes()
            .expect("the fixture frames"),
        twin.to_bytes().expect("the fixture frames")
    );
}

/// A member the compile cannot read as source text refuses the build
/// naming that member, and the bundle never frames: a path dep would
/// otherwise key a store row no compile reads.
#[test]
fn a_member_outside_utf8_refuses_naming_itself() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[("a.ds", MEMBER)]);
    fs::write(root.join("b.ds"), [0xff, 0xfe, 0x00]).expect("the raw member writes");

    let error = dir_package(&root).expect_err("the raw member refuses the build");
    assert!(
        matches!(&error, DirError::MemberText { path } if path == "b.ds"),
        "{error}"
    );
    assert_eq!(
        error.to_string(),
        "package member `b.ds` is not UTF-8 source text"
    );
}

/// Every broken root answers its own refusal: a root that is a file or
/// an unreadable root is the root's refusal, a directory without a
/// manifest is its own, and a shaped-but-empty or drifting tree answers
/// the build's.
#[test]
fn a_broken_root_answers_its_own_refusal() {
    let work = tempfile::tempdir().expect("a temp dir");

    // a root that is a file: the manifest read would report the platform's
    // `Not a directory` naming a file below it
    let file_root = work.path().join("not-a-dir.ds");
    fs::write(&file_root, MEMBER).expect("the file root writes");
    assert!(matches!(
        walk_sources(&file_root),
        Err(DirError::NotDirectory { .. })
    ));
    assert!(matches!(
        dir_package(&file_root),
        Err(DirError::NotDirectory { .. })
    ));

    // a root that is not there: the platform's own refusal
    let missing = work.path().join("ghost");
    let walked = walk_sources(&missing).expect_err("the missing root refuses the walk");
    let built = dir_package(&missing).expect_err("the missing root refuses the build");
    for error in [walked, built] {
        match error {
            DirError::Read { source, .. } => {
                assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
            },
            other => panic!("the missing root refuses as a read: {other}"),
        }
    }

    // an empty directory holds no manifest
    let empty = work.path().join("empty");
    fs::create_dir_all(&empty).expect("the empty root creates");
    let error = dir_package(&empty).expect_err("the manifest-less root refuses");
    assert!(matches!(error, DirError::MissingManifest { .. }), "{error}");
    assert_eq!(
        error.to_string(),
        format!(
            "the package root {} holds no ds.pkg manifest",
            empty.display()
        )
    );

    // a manifest with no member shapes nothing
    let no_members = work.path().join("no-members");
    write_tree(&no_members, Some(MANIFEST), &[]);
    let error = dir_package(&no_members).expect_err("the member-less root refuses");
    assert!(
        matches!(&error, DirError::Bundle(BundleError::NoSources)),
        "{error}"
    );
    assert_eq!(error.to_string(), BundleError::NoSources.to_string());

    // a manifest outside UTF-8 and a manifest that does not parse
    let raw = work.path().join("raw-manifest");
    fs::create_dir_all(&raw).expect("the raw root creates");
    fs::write(raw.join(MANIFEST_FILE), [0xff, 0xfe]).expect("the raw manifest writes");
    assert!(matches!(
        dir_package(&raw),
        Err(DirError::ManifestText { .. })
    ));
    let drifting = work.path().join("drifting");
    write_tree(&drifting, Some("name = 3\n"), &[("a.ds", MEMBER)]);
    match dir_package(&drifting) {
        Err(DirError::ManifestDrift { messages, .. }) => {
            assert!(!messages.is_empty(), "the parse reported no drift message");
        },
        other => panic!("the drifting manifest refuses as drift: {other:?}"),
    }
}

/// The walk answer is a set, not an order: the same tree walked twice
/// frames the same bytes, and a rebuilt walk over an unchanged tree
/// answers the same paths.
#[test]
fn two_walks_of_one_worktree_frame_the_same_bytes() {
    let work = tempfile::tempdir().expect("a temp dir");
    let root: PathBuf = work.path().join("pkg");
    write_tree(&root, Some(MANIFEST), &[
        ("a.ds", MEMBER),
        ("sub/b.ds", MEMBER),
        ("sub/c.ds", MEMBER),
    ]);

    let first = dir_package(&root).expect("the first build shapes");
    let second = dir_package(&root).expect("the second build shapes");
    assert_eq!(
        first.to_bytes().expect("the fixture frames"),
        second.to_bytes().expect("the fixture frames")
    );
    assert_eq!(walked_members(&root), walked_members(&root));
}
