// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Comparisons with the upstream MIME contract. The shared detector is a
//! dependency, not a parallel parser in the framework.
use lawn_toolkit::base::{mime_database::Database, mime_detection::Detection};
use std::{fs, path::PathBuf, process::Command};
#[test]
fn regular_magic_and_name() {
    let t = tempfile::tempdir().unwrap();
    let mut cases = vec![
        ("document", b"%PDF-1.4\n".as_slice(), "application/pdf"),
        ("notes.txt", b"word", "text/plain"),
        ("empty", b"", "application/x-zerosize"),
        ("PHOTO.JPG", b"\xff\xd8\xff\xe0", "image/jpeg"),
        ("binary", b"\x00\x02", "application/octet-stream"),
    ];
    for (n, data, want) in cases.drain(..) {
        let p = t.path().join(n);
        fs::write(&p, data).unwrap();
        assert_eq!(lawn_files::mime::type_for_file(p), want);
    }
}
#[test]
#[ignore = "Pinned Lawn Toolkit Detection::load ignores __NOGLOBS__: keep contract until Toolkit exposes compatible semantics"]
fn user_directory_deletes_system_globs() {
    let t = tempfile::tempdir().unwrap();
    let user = t.path().join("mime");
    fs::create_dir_all(user.join("packages")).unwrap();
    fs::write(user.join("packages/overrides.xml"),r#"<?xml version="1.0"?><mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info"><mime-type type="text/x-makefile"><glob-deleteall/></mime-type><mime-type type="application/x-lawn-test"><glob pattern="*.lawn-test"/></mime-type></mime-info>"#).unwrap();
    let result = Command::new("update-mime-database")
        .arg(&user)
        .output()
        .expect("requires shared-mime-info");
    assert!(result.status.success());
    let dirs = vec![user, PathBuf::from("/usr/share/mime")];
    let d = Detection::load(&dirs);
    let db = Database::load(&dirs);
    let p = t.path().join("Makefile");
    fs::write(&p, b"all:\n").unwrap();
    assert_eq!(
        d.type_for_file(&p, &db),
        "text/plain",
        "local glob deletion must win over the installed lower-priority entry"
    );
}
