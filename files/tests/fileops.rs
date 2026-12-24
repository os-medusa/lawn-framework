// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use lawn_files::{
    Url,
    listing::FileItem,
    mime,
    operations::{ConflictPolicy as P, LocalFileSystem as Fs, OperationContext as C},
    trash::TrashStore,
};
use std::{
    cell::Cell,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
};
fn mode(p: &Path) -> u32 {
    p.metadata().unwrap().mode() & 0o7777
}
fn chmod(p: &Path, m: u32) {
    fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap()
}
fn u(p: impl AsRef<Path>) -> Url {
    Url::from_local_file(p)
}
#[test]
fn sparse_file_across_five_gib_and_holes() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    let s = p.join("src");
    let n = (5u64 << 30) + 17;
    let mut f = File::create(&s).unwrap();
    f.set_len(n).unwrap();
    f.seek(SeekFrom::End(-4)).unwrap();
    f.write_all(b"tail").unwrap();
    f.seek(SeekFrom::Start(128 << 10)).unwrap();
    f.write_all(b"between").unwrap();
    f.sync_all().unwrap();
    use std::os::fd::AsRawFd;
    // Do not allocate gigabytes on a filesystem without sparse-extent queries.
    assert!(
        unsafe { libc::lseek(f.as_raw_fd(), 0, libc::SEEK_DATA) } > 0,
        "sparse fixture FS required"
    );
    drop(f);
    let mut c = C::default();
    let d = p.join("out");
    Fs::copy(&s, &d, P::Fail, &mut c).unwrap();
    assert_eq!(c.bytes, n);
    let mut f = File::open(d).unwrap();
    assert_eq!(f.metadata().unwrap().len(), n);
    assert!(f.metadata().unwrap().blocks() * 512 < 4 << 20);
    for (offset, expected) in [
        (0, b"\0\0\0\0".as_slice()),
        (128 << 10, b"between"),
        (n - 4, b"tail"),
    ] {
        let mut v = vec![0; expected.len()];
        f.seek(SeekFrom::Start(offset)).unwrap();
        f.read_exact(&mut v).unwrap();
        assert_eq!(v, expected);
    }
}
#[test]
fn shared_group_permissions_bundle_atomic_replace() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let app = p.join("Editor.app");
    let data = app.join("Contents/Info.plist");
    fs::create_dir_all(data.parent().unwrap()).unwrap();
    fs::write(&data, b"new").unwrap();
    chmod(&data, 0o444);
    chmod(data.parent().unwrap(), 0o555);
    let shared = p.join("shared");
    fs::create_dir(&shared).unwrap();
    chmod(&shared, 0o2775);
    let dest = shared.join("Editor.app");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("obsolete"), b"old").unwrap();
    let mut ctx = C::default();
    Fs::copy(&app, &dest, P::Replace, &mut ctx).unwrap();
    assert!(!ctx.merged);
    assert!(!dest.join("obsolete").exists());
    assert_eq!(mode(&dest.join("Contents/Info.plist")) & 0o777, 0o464);
    assert_eq!(mode(&dest.join("Contents")) & 0o777, 0o575);
    let f = p.join("f");
    fs::write(&f, b"move").unwrap();
    chmod(&f, 0o644);
    Fs::move_file(&f, &shared.join("moved"), P::Fail, &mut ctx).unwrap();
    assert_eq!(mode(&shared.join("moved")) & 0o777, 0o664);
    assert_eq!(mode(&data), 0o444);
    let incoming = p.join("incoming");
    fs::create_dir(&incoming).unwrap();
    fs::write(incoming.join("new"), b"new").unwrap();
    chmod(&incoming.join("new"), 0o600);
    let merged = shared.join("merged");
    fs::create_dir(&merged).unwrap();
    fs::write(merged.join("private"), b"not imported").unwrap();
    chmod(&merged.join("private"), 0o600);
    Fs::copy(&incoming, &merged, P::Replace, &mut C::default()).unwrap();
    assert_eq!(mode(&merged.join("private")) & 0o777, 0o600);
    assert_eq!(mode(&merged.join("new")) & 0o777, 0o620);
    chmod(data.parent().unwrap(), 0o755);
    chmod(&dest.join("Contents"), 0o775);
}
#[test]
fn canceled_before_mutation_and_permission_errors() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let a = p.join("a");
    fs::write(&a, b"keep").unwrap();
    let mut c = C::default();
    c.cancel();
    for r in [
        Fs::copy(&a, &p.join("b"), P::Fail, &mut c).map(|_| ()),
        Fs::move_file(&a, &p.join("c"), P::Fail, &mut c).map(|_| ()),
        Fs::remove(&a, &mut c),
    ] {
        assert_eq!(r.unwrap_err().raw_os_error(), Some(libc::ECANCELED))
    }
    assert_eq!(fs::read_dir(p).unwrap().count(), 1);
    if unsafe { libc::getuid() } != 0 {
        let locked = p.join("locked");
        fs::create_dir(&locked).unwrap();
        chmod(&locked, 0o555);
        let r = Fs::copy(&a, &locked.join("dst"), P::Fail, &mut C::default());
        chmod(&locked, 0o755);
        assert_eq!(r.unwrap_err().raw_os_error(), Some(libc::EACCES))
    }
}
#[test]
fn cross_device_move_and_changed_source_is_preserved() {
    let t = tempfile::tempdir().unwrap();
    let alt = tempfile::Builder::new()
        .prefix("lawn-files-")
        .tempdir_in("/dev/shm")
        .unwrap();
    if t.path().metadata().unwrap().dev() == alt.path().metadata().unwrap().dev() {
        return;
    }
    let s = t.path().join("folder");
    fs::create_dir(&s).unwrap();
    fs::write(s.join("file"), b"abc").unwrap();
    fs::hard_link(s.join("file"), s.join("twin")).unwrap();
    let dest = alt.path().join("dest");
    assert_eq!(
        Fs::move_file(&s, &dest, P::Fail, &mut C::default()).unwrap(),
        Some(dest.clone())
    );
    assert!(!s.exists());
    assert_eq!(fs::read(dest.join("file")).unwrap(), b"abc");
    assert_eq!(fs::read(dest.join("twin")).unwrap(), b"abc");
    fs::create_dir(&s).unwrap();
    fs::write(s.join("file"), b"original").unwrap();
    let once = Cell::new(false);
    let change = |_, _| {
        if !once.replace(true) {
            fs::write(s.join("arrived"), b"new-data").unwrap()
        }
    };
    let mut c = C {
        progress: Some(&change),
        ..Default::default()
    };
    assert_eq!(
        Fs::move_file(&s, &alt.path().join("race"), P::Fail, &mut c)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ESTALE)
    );
    assert_eq!(fs::read(s.join("arrived")).unwrap(), b"new-data");
    assert_eq!(fs::read(s.join("file")).unwrap(), b"original");
}
fn store(p: &Path) -> TrashStore {
    let table = p.join("table");
    fs::write(&table, b"").unwrap();
    TrashStore::new(p.join("Trash"), table)
}
#[test]
fn trash_conflicts_duplicates_sizes_orphans_and_long_names() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let store = store(p);
    let mut c = C::default();
    let first = p.join("a folder");
    fs::create_dir(&first).unwrap();
    fs::write(first.join("data"), b"one").unwrap();
    let a = store.trash(&u(&first), &mut c).unwrap();
    fs::create_dir(&first).unwrap();
    fs::write(first.join("other"), b"two").unwrap();
    let b = store.trash(&u(&first), &mut c).unwrap();
    assert_ne!(a, b);
    let sizes = p.join("Trash/directorysizes");
    fs::write(&sizes, "4096 123 a%20folder\n8192 123 kept\n").unwrap();
    store.restore(&a, P::Fail, &mut c).unwrap();
    assert_eq!(fs::read(&sizes).unwrap(), b"8192 123 kept\n");
    assert!(store.restore(&b, P::Fail, &mut c).is_err());
    assert!(store.restore(&b, P::Skip, &mut c).unwrap().is_none());
    let kept = store
        .restore(&b, P::KeepBoth, &mut c)
        .unwrap()
        .unwrap()
        .to_local_file()
        .unwrap();
    assert_eq!(fs::read(kept.join("other")).unwrap(), b"two");
    let a = store.trash(&u(&first), &mut c).unwrap();
    fs::write(&sizes, "1 2 a%20folder\n3 4 x\n").unwrap();
    store
        .remove(&a.child("data".as_ref()).unwrap(), &mut c)
        .unwrap();
    assert!(p.join("Trash/info/a folder.trashinfo").exists());
    store.remove(&a, &mut c).unwrap();
    assert_eq!(fs::read(&sizes).unwrap(), b"3 4 x\n");
    let long = p.join("a".repeat(250));
    fs::write(&long, b"long").unwrap();
    let v = store.trash(&u(&long), &mut c).unwrap();
    assert_eq!(store.restore(&v, P::Fail, &mut c).unwrap(), Some(u(long)));
    fs::write(p.join("Trash/info/orphan.trashinfo"), b"bad").unwrap();
    store.empty(&mut c).unwrap();
    assert!(!sizes.exists());
    assert_eq!(fs::read_dir(p.join("Trash/info")).unwrap().count(), 0);
}
#[test]
fn volume_metadata_limits_duplicates_and_unsafe_paths() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let disk = p.join("drive");
    let alias = p.join("alias");
    let remote = p.join("remote");
    let outside = p.join("outside");
    for v in [&disk, &remote, &outside] {
        fs::create_dir(v).unwrap()
    }
    symlink(&disk, &alias).unwrap();
    symlink(&outside, disk.join("escape")).unwrap();
    let mt = p.join("table");
    let line =
        |i, top: &Path, typ| format!("{i} 1 0:8 / {} rw - {typ} fixture rw\n", top.display());
    fs::write(
        &mt,
        format!(
            "{}{}{}",
            line(30, &disk, "ext4"),
            line(31, &alias, "ext4"),
            line(32, &remote, "nfs")
        ),
    )
    .unwrap();
    let store = TrashStore::new(p.join("Trash"), mt);
    let bin = |p: &Path| p.join(format!(".Trash-{}", unsafe { libc::getuid() }));
    let rb = bin(&remote);
    fs::create_dir_all(rb.join("files")).unwrap();
    fs::write(rb.join("files/keep"), b"remote").unwrap();
    let b = bin(&disk);
    fs::create_dir_all(b.join("files")).unwrap();
    fs::create_dir_all(b.join("info")).unwrap();
    for (n, orig) in [
        ("unsafe", outside.join("no")),
        ("climb", PathBuf::from("../no")),
        ("linked", PathBuf::from("escape/no")),
        ("valid", PathBuf::from("docs/file")),
    ] {
        fs::write(b.join("files").join(n), n).unwrap();
        fs::write(
            b.join("info").join(format!("{n}.trashinfo")),
            format!(
                "[Trash Info]\nPath={}\nDeletionDate=1970-01-01T03:30:01.234+03:30\n",
                orig.display()
            ),
        )
        .unwrap()
    }
    let mut c = C::default();
    let items = store.list(true, &c).unwrap();
    assert_eq!(items.len(), 4);
    for i in &items {
        assert_eq!(i.deletion_time, Some(1234));
        let n = i.name().to_str().unwrap();
        if n == "valid" {
            assert_eq!(
                store.restore(i.url(), P::Fail, &mut c).unwrap(),
                Some(u(disk.join("docs/file")))
            );
        } else {
            assert_eq!(
                store
                    .restore(i.url(), P::Replace, &mut c)
                    .unwrap_err()
                    .raw_os_error(),
                Some(if n == "linked" {
                    libc::EXDEV
                } else {
                    libc::EINVAL
                })
            );
        }
    }
    store.empty(&mut c).unwrap();
    assert!(!outside.join("no").exists());
    assert!(rb.join("files/keep").exists());
}
#[test]
fn translated_descriptions_aliases_and_icon_delegates() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    fs::create_dir(p.join("text")).unwrap();
    fs::write(
        p.join("text/plain.xml"),
        "<mime-type><comment>A &amp; B</comment><comment xml:lang='ru'>Текст</comment></mime-type>",
    )
    .unwrap();
    assert_eq!(
        mime::description_for("text/plain", "ru_RU", &[p.into()]),
        "Текст"
    );
    assert_eq!(
        mime::description_for("text/plain", "C", &[p.into()]),
        "A & B"
    );
    assert_eq!(
        mime::description_for("../secret", "C", &[p.into()]),
        "../secret"
    );
    let file = p.join("notes.txt");
    fs::write(&file, b"word").unwrap();
    let item = FileItem::new(u(file)).unwrap();
    assert_eq!(item.mime_type(), "text/plain");
    assert!(!item.type_description().is_empty());
    assert_eq!(item.icon_name(), "text-plain");
    assert!(mime::inherits("application/x-shellscript", "text/plain"));
    assert_eq!(
        mime::canonical_name("application/x-pdf"),
        Some("application/pdf")
    );
}

#[test]
fn mutating_callback_cannot_unlink_or_replace_a_different_file() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let s = p.join("source");
    let b = p.join("backup");
    fs::write(&s, b"original").unwrap();
    let seen = Cell::new(0);
    let cb = |path: &Path| {
        if path == s {
            let n = seen.get() + 1;
            seen.set(n);
            if n == 3 {
                fs::rename(&s, &b).unwrap();
                fs::write(&s, b"replacement").unwrap()
            }
        }
    };
    let mut c = C {
        current_item: Some(&cb),
        ..Default::default()
    };
    assert_eq!(
        Fs::remove(&s, &mut c).unwrap_err().raw_os_error(),
        Some(libc::ESTALE)
    );
    assert_eq!(fs::read(&s).unwrap(), b"replacement");
    assert_eq!(fs::read(&b).unwrap(), b"original");
    let d = p.join("dest");
    fs::write(&d, b"existing").unwrap();
    let confirm = |_: &Path, _: &Path| {
        fs::rename(&d, p.join("old-target")).unwrap();
        fs::write(&d, b"late").unwrap();
        P::Replace
    };
    let mut c = C {
        conflict: Some(&confirm),
        ..Default::default()
    };
    assert_eq!(
        Fs::move_file(&s, &d, P::Ask, &mut c)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ESTALE)
    );
    assert_eq!(fs::read(&s).unwrap(), b"replacement");
    assert_eq!(fs::read(&d).unwrap(), b"late");
    let target = p.join("empty");
    let once = Cell::new(false);
    let cb = |path: &Path| {
        if path == target && !once.replace(true) {
            fs::rename(&s, p.join("old-source")).unwrap();
            fs::write(&s, b"late source").unwrap()
        }
    };
    let mut c = C {
        current_item: Some(&cb),
        ..Default::default()
    };
    assert_eq!(
        Fs::move_file(&s, &target, P::Fail, &mut c)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ESTALE)
    );
    assert_eq!(fs::read(s).unwrap(), b"late source");
    assert!(!target.exists());
}

#[test]
fn trash_on_another_filesystem_without_mounting() {
    use std::os::unix::fs::MetadataExt;
    let t = tempfile::tempdir().unwrap();
    let h = tempfile::tempdir_in("/dev/shm").unwrap();
    let disk = t.path().join("volume");
    fs::create_dir(&disk).unwrap();
    if h.path().metadata().unwrap().dev() == disk.metadata().unwrap().dev() {
        return;
    }
    let mt = t.path().join("mountinfo");
    let table = |typ, src| {
        fs::write(
            &mt,
            format!("30 1 0:9 / {} rw - {typ} {src} rw\n", disk.display()),
        )
        .unwrap()
    };
    let store = TrashStore::new(h.path().join("Trash"), mt.clone());
    let mut c = C::default();
    let photo = disk.join("photo");
    fs::write(&photo, b"photo").unwrap();
    table("fuse.cutefish-mountd", "mtp://phone");
    assert_eq!(
        store.trash(&u(&photo), &mut c).unwrap_err().raw_os_error(),
        Some(libc::EXDEV)
    );
    assert!(photo.exists());
    table("nfs", "remote");
    let n = store.trash(&u(&photo), &mut c).unwrap();
    assert_eq!(n.path(), "/home/photo");
    assert_eq!(store.restore(&n, P::Fail, &mut c).unwrap(), Some(u(&photo)));
    table("ext4", "fixture");
    if unsafe { libc::getuid() } != 0 {
        let sub = disk.join("sub");
        fs::create_dir(&sub).unwrap();
        chmod(&disk, 0o555);
        let sent = sub.join("sent");
        fs::write(&sent, b"fallback").unwrap();
        let result = store.trash(&u(&sent), &mut c);
        chmod(&disk, 0o755);
        let fallback = result.unwrap();
        assert_eq!(fallback.path(), "/home/sent");
        assert!(!sent.exists());
        let item = store.item(fallback.clone()).unwrap();
        assert_eq!(item.original_path(), Some(sent.as_path()));
        assert!(item.deletion_time().is_some());
        store.restore(&fallback, P::Fail, &mut c).unwrap();
    }
    let own = store.trash(&u(&photo), &mut c).unwrap();
    assert!(own.path().to_string_lossy().starts_with("/u"));
    let private = disk.join(format!(".Trash-{}", unsafe { libc::getuid() }));
    assert_eq!(mode(&private), 0o700);
    assert_eq!(fs::read(private.join("files/photo")).unwrap(), b"photo");
    assert!(
        fs::read_to_string(private.join("info/photo.trashinfo"))
            .unwrap()
            .contains("Path=photo\n")
    );
    store.restore(&own, P::Fail, &mut c).unwrap();
    let shared = disk.join(".Trash");
    fs::create_dir(&shared).unwrap();
    chmod(&shared, 0o755);
    let own = store.trash(&u(&photo), &mut c).unwrap();
    assert!(own.path().to_string_lossy().starts_with("/u"));
    store.restore(&own, P::Fail, &mut c).unwrap();
    if unsafe { libc::getuid() } != 0 {
        chmod(&shared, 0o1555);
        let own = store.trash(&u(&photo), &mut c).unwrap();
        assert!(own.path().to_string_lossy().starts_with("/u"));
        store.restore(&own, P::Fail, &mut c).unwrap();
    }
    chmod(&shared, 0o1777);
    let both = store.trash(&u(&photo), &mut c).unwrap();
    assert!(both.path().to_string_lossy().starts_with("/s"));
    let secured = shared.join(unsafe { libc::getuid() }.to_string());
    assert_eq!(mode(&secured), 0o700);
    assert_eq!(fs::read(secured.join("files/photo")).unwrap(), b"photo");
    store.restore(&both, P::Fail, &mut c).unwrap();
    fs::rename(&shared, disk.join(".orig")).unwrap();
    symlink(".orig", &shared).unwrap();
    let own = store.trash(&u(&photo), &mut c).unwrap();
    assert!(own.path().to_string_lossy().starts_with("/u"));
    assert_eq!(
        store
            .trash(&u(private.join("files/photo")), &mut c)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::EINVAL)
    );
    store.empty(&mut c).unwrap();
    assert!(store.list(true, &c).unwrap().is_empty());
}
#[test]
fn malformed_fifo_symlink_and_restore_replace() {
    use std::os::unix::ffi::OsStrExt;
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let store = store(p);
    let mut ctx = C::default();
    let mut urls = vec![];
    for n in ["piped", "linked", "malformed", "plain"] {
        fs::write(p.join(n), n).unwrap();
        urls.push(store.trash(&u(p.join(n)), &mut ctx).unwrap())
    }
    let info = p.join("Trash/info");
    for n in ["piped", "linked"] {
        fs::remove_file(info.join(format!("{n}.trashinfo"))).unwrap()
    }
    let fifo = info.join("piped.trashinfo");
    let c = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    symlink(&fifo, info.join("linked.trashinfo")).unwrap();
    fs::write(
        info.join("malformed.trashinfo"),
        b"[Trash Info]\nPath=relative\n",
    )
    .unwrap();
    let items = store.list(true, &ctx).unwrap();
    assert_eq!(items.len(), 4);
    for i in items {
        assert_eq!(i.original_path.is_some(), i.name() == "plain")
    }
    for (i, code) in [(0, libc::EACCES), (1, libc::EACCES), (2, libc::EINVAL)] {
        assert_eq!(
            store
                .restore(&urls[i], P::Fail, &mut ctx)
                .unwrap_err()
                .raw_os_error(),
            Some(code)
        );
        assert!(store.local_path(&urls[i]).unwrap().exists())
    }
    fs::write(p.join("plain"), b"replacement").unwrap();
    assert_eq!(
        store.restore(&urls[3], P::Replace, &mut ctx).unwrap(),
        Some(u(p.join("plain")))
    );
    assert_eq!(fs::read(p.join("plain")).unwrap(), b"plain");
    store.empty(&mut ctx).unwrap();
    assert_eq!(fs::read_dir(info).unwrap().count(), 0);
}
#[test]
fn dense_data_around_sparse_hole_round_trips() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let head = (0..9 * 1024 * 1024 + 3usize)
        .map(|i| (i * 7 + i / 4099) as u8)
        .collect::<Vec<_>>();
    let tail = (0..5 * 1024 * 1024 + 11usize)
        .map(|i| (i * 13 + i / 8191) as u8)
        .collect::<Vec<_>>();
    let gap = 64 * 1024 * 1024;
    let s = p.join("source");
    let d = p.join("target");
    let mut file = File::create(&s).unwrap();
    file.write_all(&head).unwrap();
    file.seek(SeekFrom::Current(gap as i64)).unwrap();
    file.write_all(&tail).unwrap();
    drop(file);
    let last = Cell::new(0);
    let progress = |n, _| {
        assert!(n >= last.get());
        last.set(n)
    };
    let mut c = C {
        progress: Some(&progress),
        ..Default::default()
    };
    Fs::copy(&s, &d, P::Fail, &mut c).unwrap();
    let bytes = fs::read(&d).unwrap();
    assert_eq!(c.bytes, bytes.len() as u64);
    assert_eq!(&bytes[..head.len()], &head);
    assert!(bytes[head.len()..head.len() + gap].iter().all(|b| *b == 0));
    assert_eq!(&bytes[head.len() + gap..], &tail);
    assert!(fs::metadata(&d).unwrap().blocks() * 512 < (bytes.len() - gap / 2) as u64);
}

#[test]
fn public_item_overrides_and_nested_keep_both() {
    use lawn_files::listing::{supports_deleting, supports_moving};
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let null = FileItem::default();
    assert!(null.is_null());
    assert!(null.icon_name().is_empty());
    assert!(null.mime_type().is_empty());
    assert!(!null.is_local_file());
    assert!(!supports_deleting(&[null]));
    let outer = p.join("b");
    let inner = outer.join("b");
    fs::create_dir_all(inner.join("b")).unwrap();
    fs::write(inner.join("b/inside"), b"x").unwrap();
    let mut item = FileItem::new(u(&inner)).unwrap();
    assert!(!item.is_null() && item.is_local_file());
    assert_eq!(item.most_local_url(), u(&inner));
    assert!(Fs::can_change(&outer));
    assert!(supports_moving(&[item.clone()]));
    let original = item.clone();
    item.set_icon_name("editor");
    item.set_display_name("Display");
    item.set_target_url(u(&outer));
    item.set_mime_type("application/x-example".into());
    assert_eq!(item.target_url(), u(&outer));
    assert_eq!(item.text(), "Display");
    assert_eq!(item.icon_name(), "editor");
    assert_eq!(item.mime_type(), "application/x-example");
    assert_eq!(original.text(), "b");
    assert_eq!(original.icon_name(), "folder");
    assert!(original.target_url().is_empty());
    let mut c = C::default();
    for res in [
        Fs::copy(&inner, &outer, P::Replace, &mut c),
        Fs::move_file(&inner, &outer, P::Replace, &mut c),
    ] {
        assert_eq!(res.unwrap_err().raw_os_error(), Some(libc::EINVAL))
    }
    assert_eq!(fs::read(inner.join("b/inside")).unwrap(), b"x");
    assert_eq!(
        Fs::move_file(&inner, &outer, P::KeepBoth, &mut c).unwrap(),
        Some(p.join("b (1)"))
    );
    assert_eq!(fs::read(p.join("b (1)/b/inside")).unwrap(), b"x");
}

#[test]
fn nested_merge_cancellation_and_denied_read() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let a = p.join("src");
    let b = p.join("dst");
    fs::create_dir_all(a.join("sub")).unwrap();
    fs::create_dir_all(b.join("sub")).unwrap();
    fs::write(a.join("sub/new"), b"new").unwrap();
    fs::write(b.join("sub/old"), b"old").unwrap();
    Fs::copy(&a, &b, P::Replace, &mut C::default()).unwrap();
    assert_eq!(fs::read(b.join("sub/new")).unwrap(), b"new");
    assert_eq!(fs::read(b.join("sub/old")).unwrap(), b"old");
    let s = p.join("large");
    let d = p.join("existing");
    fs::write(&s, vec![0x5a; 8 * 1024 * 1024]).unwrap();
    fs::write(&d, b"keep").unwrap();
    let canceled = Arc::new(AtomicBool::new(false));
    let cb = |bytes, _| {
        if bytes >= 1024 * 1024 {
            canceled.store(true, Ordering::Release)
        }
    };
    let mut c = C {
        canceled: canceled.clone(),
        progress: Some(&cb),
        ..Default::default()
    };
    assert_eq!(
        Fs::copy(&s, &d, P::Replace, &mut c)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ECANCELED)
    );
    assert_eq!(fs::read(&d).unwrap(), b"keep");
    assert_eq!(s.metadata().unwrap().len(), 8 * 1024 * 1024);
    assert!(!fs::read_dir(p).unwrap().any(|x| {
        x.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".lawn-file-")
    }));
    if unsafe { libc::getuid() } != 0 {
        chmod(&s, 0);
        let res = Fs::copy(&s, &p.join("target"), P::Fail, &mut C::default());
        chmod(&s, 0o600);
        assert_eq!(res.unwrap_err().raw_os_error(), Some(libc::EACCES));
    }
    assert!(Fs::copy(&s, &s, P::Replace, &mut C::default()).is_err());
    let alias = p.join("alias");
    symlink(&a, &alias).unwrap();
    assert_eq!(
        Fs::move_file(&a, &alias.join("child"), P::Fail, &mut C::default())
            .unwrap_err()
            .raw_os_error(),
        Some(libc::EINVAL)
    );
}
