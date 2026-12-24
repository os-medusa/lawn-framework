// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use lawn_files::{
    FilePath, FileSystemUrl, Url,
    listing::{FileEnumerator, FileItem},
    operations::{ConflictPolicy as P, LocalFileSystem as Fs, OperationContext as C},
    trash::TrashStore,
};
use std::{
    ffi::OsStr,
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{PermissionsExt, symlink},
    },
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
fn tmp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}
#[test]
fn paths_and_urls() {
    assert_eq!(FilePath::new("/one/two").unwrap().parent().bytes(), b"/one");
    assert_eq!(
        FilePath::new("/one")
            .unwrap()
            .child("a% b")
            .unwrap()
            .bytes(),
        b"/one/a% b"
    );
    let p = OsStr::from_bytes(b"/a/\xff");
    assert_eq!(FilePath::new(p).unwrap().bytes(), p.as_bytes());
    assert_eq!(Url::from_local_file(p).to_string(), "file:///a/%FF");
    assert!(FilePath::new("x\0y").is_err());
    assert!(FilePath::new("/a").unwrap().child("../x").is_err());
    for s in [
        "https://example.com/file",
        "file://remote/tmp/a",
        "file:/a?",
        "file:/a#",
        "file:///foo%00",
        "file://user@localhost/a",
        "file://localhost:22/a",
    ] {
        assert_eq!(
            FileSystemUrl::new(Url::parse(s))
                .unwrap_err()
                .raw_os_error(),
            Some(libc::ENOTSUP)
        )
    }
    for s in [
        "trash:/../a",
        "trash:/%2e%2e/a",
        "trash:/a",
        "trash:/u2F/a",
        "trash:/u2e2e/a",
        "trash:/u2f2e2e/a",
        "trash:/x2f/a",
    ] {
        assert_eq!(
            FileSystemUrl::new(Url::parse(s))
                .unwrap_err()
                .raw_os_error(),
            Some(libc::EINVAL)
        )
    }
    assert_eq!(
        FileSystemUrl::new(Url::parse("trash:/home/a/b"))
            .unwrap()
            .resolve(Path::new("/sandbox"), 99)
            .unwrap(),
        Path::new("/sandbox/files/a/b")
    );
    assert_eq!(
        FileSystemUrl::new(Url::parse("trash:/s2f/x"))
            .unwrap()
            .resolve(Path::new("/unused"), 99)
            .unwrap(),
        Path::new("/.Trash/99/files/x")
    );
    let u = Url::from_local_file("/tmp/a % # é");
    assert_eq!(u.to_string(), "file:///tmp/a%20%25%20%23%20%C3%A9");
    assert_eq!(Url::parse(&u.to_string()), u);
    assert_eq!(u.up(), Url::from_local_file("/tmp"));
    assert_eq!(
        Url::parse("file://localhost/a").to_local_file().unwrap(),
        Path::new("/a")
    );
}
#[test]
fn enumeration_search_metadata() {
    let t = tmp();
    let p = t.path();
    fs::create_dir(p.join("Folder")).unwrap();
    fs::write(p.join("Folder/Straße report.txt"), b"hello").unwrap();
    fs::write(p.join(".hidden"), b"x").unwrap();
    symlink("missing", p.join("dangling")).unwrap();
    symlink("..", p.join("Folder/loop")).unwrap();
    let i = FileItem::new(Url::from_local_file(p.join("Folder/Straße report.txt"))).unwrap();
    assert!(i.is_file());
    assert!(
        i.time(lawn_files::listing::FileTime::Modification)
            .is_some()
    );
    assert!(
        FileItem::new(Url::from_local_file(p.join("dangling")))
            .unwrap()
            .is_link()
    );
    assert_eq!(
        FileEnumerator::list(&Url::from_local_file(p.join("absent")), true, &C::default())
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ENOENT)
    );
    assert_eq!(i.size(), 5);
    assert_eq!(i.mime_type(), "text/plain");
    let ctx = C::default();
    let u = Url::from_local_file(p);
    assert_eq!(FileEnumerator::list(&u, false, &ctx).unwrap().len(), 2);
    assert_eq!(FileEnumerator::list(&u, true, &ctx).unwrap().len(), 3);
    let v = FileEnumerator::search(&u, &["STRASSE", "report"], false, &ctx, |_| ()).unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].url(), i.url());
}
#[test]
fn recursive_symlinks_permissions_and_size() {
    let t = tmp();
    let p = t.path();
    let s = p.join("source");
    let d = p.join("dest");
    fs::create_dir(&s).unwrap();
    fs::write(s.join("file"), b"a\0b").unwrap();
    fs::set_permissions(s.join("file"), fs::Permissions::from_mode(0o751)).unwrap();
    symlink("absent", s.join("link")).unwrap();
    symlink("..", s.join("loop")).unwrap();
    let mut c = C::default();
    assert_eq!(FileEnumerator::size(&s, &mut c).unwrap(), 3 + 6 + 2);
    Fs::copy(&s, &d, P::Fail, &mut C::default()).unwrap();
    assert_eq!(fs::read(d.join("file")).unwrap(), b"a\0b");
    assert_eq!(
        fs::metadata(d.join("file")).unwrap().permissions().mode() & 0o777,
        0o751
    );
    assert_eq!(fs::read_link(d.join("link")).unwrap(), Path::new("absent"));
    Fs::remove(&d, &mut c).unwrap();
    assert!(s.is_dir());
}
#[test]
fn conflicts_keep_skip_replace_and_race() {
    let t = tmp();
    let p = t.path();
    let s = p.join("a");
    let d = p.join("x.bin");
    fs::write(&s, b"source").unwrap();
    fs::write(&d, b"old").unwrap();
    let mut c = C::default();
    assert!(Fs::copy(&s, &d, P::Skip, &mut c).unwrap().is_none());
    assert_eq!(c.bytes, 0);
    assert_eq!(
        Fs::copy(&s, &d, P::KeepBoth, &mut c).unwrap().unwrap(),
        p.join("x (1).bin")
    );
    assert_eq!(fs::read(&d).unwrap(), b"old");
    let guard = p.join("guard");
    fs::write(&guard, b"keep").unwrap();
    fs::remove_file(&d).unwrap();
    symlink(&guard, &d).unwrap();
    Fs::copy(&s, &d, P::Replace, &mut c).unwrap();
    assert_eq!(fs::read(guard).unwrap(), b"keep");
    assert_eq!(fs::read(&d).unwrap(), b"source");
    let later = p.join("appeared");
    let cb = |_: u64, _: u64| {
        if !later.exists() {
            fs::write(&later, b"racer").unwrap();
        }
    };
    let mut c = C {
        progress: Some(&cb),
        ..Default::default()
    };
    assert_eq!(
        Fs::copy(&s, &later, P::Fail, &mut c).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(later).unwrap(), b"racer");
}
#[test]
fn self_and_overlap_hardlinks_merge() {
    let t = tmp();
    let p = t.path();
    let s = p.join("source");
    fs::create_dir(&s).unwrap();
    let a = s.join("a");
    fs::write(&a, b"data").unwrap();
    let b = p.join("b");
    fs::hard_link(&a, &b).unwrap();
    let mut c = C::default();
    assert!(Fs::move_file(&a, &b, P::Replace, &mut c).is_err());
    assert!(Fs::copy(&s, &s.join("child"), P::Fail, &mut c).is_err());
    assert!(Fs::copy(&s, p, P::Replace, &mut c).is_err());
    let d = p.join("dir");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("keep"), b"prior").unwrap();
    Fs::copy(&s, &d, P::Replace, &mut c).unwrap();
    assert!(c.merged);
    assert_eq!(fs::read(d.join("keep")).unwrap(), b"prior");
}
#[test]
fn cancel_cleans_staging_and_special_files() {
    let t = tmp();
    let p = t.path();
    let s = p.join("s");
    let d = p.join("d");
    fs::write(&s, b"payload").unwrap();
    let flag = Arc::new(AtomicBool::new(false));
    let cb = |_: u64, _: u64| flag.store(true, Ordering::Release);
    let mut c = C {
        canceled: flag.clone(),
        progress: Some(&cb),
        ..Default::default()
    };
    assert_eq!(
        Fs::copy(&s, &d, P::Fail, &mut c)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ECANCELED)
    );
    assert_eq!(fs::read_dir(p).unwrap().count(), 1);
    let sock = p.join("socket");
    let path = std::ffi::CString::new(sock.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    assert_eq!(
        Fs::copy(&sock, &d, P::Fail, &mut C::default())
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ENOTSUP)
    );
}
#[test]
fn trash_restore_recreates_parent_and_rejects_hostile_info() {
    let t = tmp();
    let p = t.path();
    let table = p.join("mountinfo");
    fs::write(&table, b"").unwrap();
    let store = TrashStore::new(p.join("Trash"), table);
    let dir = p.join("folder");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("a #%.txt");
    fs::write(&file, b"safe").unwrap();
    let mut c = C::default();
    let trash = store.trash(&Url::from_local_file(&file), &mut c).unwrap();
    let list = store.list(true, &c).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].original_path.as_ref(), Some(&file));
    assert!(list[0].deletion_time.is_some());
    fs::remove_dir(&dir).unwrap();
    assert_eq!(
        store.restore(&trash, P::Fail, &mut c).unwrap().unwrap(),
        Url::from_local_file(&file)
    );
    assert_eq!(fs::read(&file).unwrap(), b"safe");
    let trash = store.trash(&Url::from_local_file(&file), &mut c).unwrap();
    let info = p.join("Trash/info/a #%.txt.trashinfo");
    fs::remove_file(&info).unwrap();
    symlink(p.join("mountinfo"), &info).unwrap();
    assert!(store.restore(&trash, P::Replace, &mut c).is_err());
    assert!(!file.exists());
    store.empty(&mut c).unwrap();
    assert_eq!(store.list(true, &c).unwrap().len(), 0);
}
