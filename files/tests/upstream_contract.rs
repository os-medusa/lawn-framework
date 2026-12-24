// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! Additional original scenario regressions. All files belong to private
//! tempfile fixtures; no mounting, device access, or real trash changes.
use lawn_files::{
    Url,
    applications_folder::ApplicationsFolder,
    listing::{FileEnumerator, FileItem, FileTime},
    operations::{ConflictPolicy as P, LocalFileSystem as Fs, OperationContext as C},
    task::{State, Task, TaskController},
    trash::TrashStore,
};
use lawn_toolkit::base::event_loop::EventLoop;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    time::{Duration, Instant},
};

fn u(p: impl AsRef<Path>) -> Url {
    Url::from_local_file(p)
}
fn names(p: &Path) -> Vec<std::ffi::OsString> {
    let mut names: Vec<_> = fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    names
}
fn chmod(p: &Path, mode: u32) {
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn empty_trash_forgets_restore_but_keeps_earlier_unrelated_undo() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let ev = EventLoop::new().unwrap();
    let table = p.join("mountinfo");
    fs::write(&table, b"").unwrap();
    let store = TrashStore::new(p.join("trash"), table);
    let helper = ApplicationsFolder::with_connection(p.join("unused-helper"), None);
    let controller = TaskController::with_store_and_helper(&ev, store.clone(), helper);
    let wait = |task: &Task| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !task.state().finished() {
            assert!(Instant::now() < deadline, "Task callback timed out");
            ev.dispatch().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(task.state(), State::Succeeded, "{}", task.error_string())
    };
    fs::write(p.join("file"), b"original").unwrap();
    fs::write(p.join("other"), b"other").unwrap();
    wait(&controller.trash(vec![u(p.join("file"))]));
    wait(&controller.rename(u(p.join("other")), u(p.join("renamed"))));
    wait(&controller.empty_trash());
    assert!(store.list(true, &C::default()).unwrap().is_empty());
    assert!(!p.join("file").exists());
    assert!(controller.is_undo_available());
    wait(&controller.undo().unwrap());
    assert_eq!(fs::read(p.join("other")).unwrap(), b"other");
    assert!(!p.join("renamed").exists());
    assert!(!controller.is_undo_available());
}

#[test]
fn enumeration_and_metadata_contract() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    fs::create_dir(p.join("sub")).unwrap();
    fs::write(p.join("five.txt"), b"hello").unwrap();
    fs::write(p.join(".hidden"), b"hidden").unwrap();
    symlink("missing", p.join("broken")).unwrap();
    let ctx = C::default();
    let all = FileEnumerator::list(&u(p), true, &ctx).unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(FileEnumerator::list(&u(p), false, &ctx).unwrap().len(), 3);
    let item = FileItem::new(u(p.join("five.txt"))).unwrap();
    assert_eq!(item.size(), 5);
    assert!(item.is_file());
    assert!(item.time(FileTime::Modification).is_some());
    assert_eq!(item.mime_type(), "text/plain");
    assert!(FileItem::new(u(p.join("broken"))).unwrap().is_link());
    assert_eq!(
        FileEnumerator::list(&u(p.join("missing")), false, &ctx)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ENOENT)
    );
}

#[test]
fn copy_recursive_tree_preserves_symlinks_and_permissions() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let source = p.join("source");
    let dest = p.join("dest");
    let outside = p.join("outside");
    fs::create_dir_all(source.join("a/b")).unwrap();
    fs::write(&outside, b"untouched").unwrap();
    fs::write(source.join("a/b/file"), b"payload").unwrap();
    chmod(&source.join("a/b/file"), 0o751);
    symlink("..", source.join("a/loop")).unwrap();
    symlink("absent", source.join("broken")).unwrap();
    symlink(&outside, source.join("external")).unwrap();
    Fs::copy(&source, &dest, P::Fail, &mut C::default()).unwrap();
    assert_eq!(fs::read(dest.join("a/b/file")).unwrap(), b"payload");
    assert_eq!(
        fs::metadata(dest.join("a/b/file"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o751
    );
    assert_eq!(fs::read_link(dest.join("a/loop")).unwrap(), Path::new(".."));
    assert_eq!(
        fs::read_link(dest.join("broken")).unwrap(),
        Path::new("absent")
    );
    assert_eq!(fs::read_link(dest.join("external")).unwrap(), outside);
    Fs::remove(&dest, &mut C::default()).unwrap();
    assert!(!dest.exists());
    assert_eq!(fs::read(outside).unwrap(), b"untouched");
    assert_eq!(fs::read(source.join("a/b/file")).unwrap(), b"payload");
}

#[test]
fn copy_and_move_conflict_numbering_keeps_old_destination() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let source = p.join("source");
    let moved = p.join("moved");
    let target = p.join("target.txt");
    fs::write(&source, b"new").unwrap();
    fs::write(&moved, b"moved").unwrap();
    fs::write(&target, b"old").unwrap();
    let mut c = C::default();
    assert_eq!(
        Fs::copy(&source, &target, P::Fail, &mut c)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::EEXIST)
    );
    assert!(
        Fs::copy(&source, &target, P::Skip, &mut c)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        Fs::copy(&source, &target, P::KeepBoth, &mut c).unwrap(),
        Some(p.join("target (1).txt"))
    );
    assert_eq!(fs::read(p.join("target (1).txt")).unwrap(), b"new");
    assert_eq!(
        Fs::move_file(&moved, &target, P::KeepBoth, &mut c).unwrap(),
        Some(p.join("target (2).txt"))
    );
    assert_eq!(fs::read(p.join("target (2).txt")).unwrap(), b"moved");
    assert!(!moved.exists());
    assert_eq!(fs::read(&target).unwrap(), b"old");
    Fs::copy(&source, &target, P::Replace, &mut c).unwrap();
    assert_eq!(fs::read(target).unwrap(), b"new");
    assert_eq!(names(p).len(), 4); // only source plus the three actual targets
}

#[test]
fn size_counts_symlink_itself_and_cancel_aborts_scan() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    fs::create_dir(p.join("sub")).unwrap();
    fs::write(p.join("one"), vec![b'x'; 20]).unwrap();
    fs::write(p.join("sub/two"), vec![b'y'; 30]).unwrap();
    symlink("..", p.join("sub/loop")).unwrap();
    let mut c = C::default();
    assert_eq!(FileEnumerator::size(p, &mut c).unwrap(), 52);
    assert_eq!(c.bytes, 52);
    c.cancel();
    assert_eq!(
        FileEnumerator::size(p, &mut c).unwrap_err().raw_os_error(),
        Some(libc::ECANCELED)
    );
}

#[test]
fn moving_hard_link_onto_twin_rejects_without_mutation() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a");
    let b = t.path().join("b");
    fs::write(&a, b"same").unwrap();
    fs::hard_link(&a, &b).unwrap();
    assert_eq!(
        Fs::move_file(&a, &b, P::Replace, &mut C::default())
            .unwrap_err()
            .raw_os_error(),
        Some(libc::EINVAL)
    );
    assert_eq!(fs::read(a).unwrap(), b"same");
    assert_eq!(fs::read(b).unwrap(), b"same");
}

// Synthetic mount table, with no mounted fixture directories. The volume's
// own trash and a duplicate alias must be listed once; autofs/nfs not visited.
#[test]
#[allow(clippy::unnecessary_cast)] // libc time_t may be narrower than i64 on Linux targets.
fn volume_trash_lists_restores_and_empties_contract() {
    use std::{collections::HashMap, os::unix::ffi::OsStrExt};
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let volume = p.join("disk one");
    let bound = p.join("bound");
    let auto = p.join("auto");
    let remote = p.join("share");
    let uid = unsafe { libc::getuid() };
    let bin = |v: &Path| v.join(format!(".Trash-{uid}"));
    for d in [&volume, &auto, &remote] {
        fs::create_dir_all(bin(d).join("files")).unwrap();
        fs::create_dir_all(bin(d).join("info")).unwrap();
    }
    fs::write(bin(&auto).join("files/unseen"), b"autofs").unwrap();
    fs::write(bin(&remote).join("files/remote"), b"nfs").unwrap();
    symlink(&volume, &bound).unwrap();
    let mt = p.join("mountinfo");
    let line = |i, v: &Path, typ| {
        format!(
            "{i} 1 0:8 / {} rw - {typ} fixture rw\n",
            v.display().to_string().replace(' ', "\\040")
        )
    };
    fs::write(
        &mt,
        format!(
            "{}{}{}{}",
            line(30, &volume, "ext4"),
            line(31, &bound, "ext4"),
            line(32, &auto, "autofs"),
            line(33, &remote, "nfs")
        ),
    )
    .unwrap();
    let store = TrashStore::new(p.join("Trash"), mt);
    fs::write(bin(&volume).join("files/old.txt"), b"old").unwrap();
    fs::write(
        bin(&volume).join("info/old.txt.trashinfo"),
        b"[Trash Info]\nPath=docs/old%20one.txt\nDeletionDate=2026-01-02T03:04:05\n",
    )
    .unwrap();
    fs::write(bin(&volume).join("files/orphan"), b"orphan").unwrap();
    let local = p.join("local");
    fs::write(&local, b"home").unwrap();
    let mut c = C::default();
    let home_url = store.trash(&u(&local), &mut c).unwrap();
    assert_eq!(home_url.path(), "/home/local");
    let items = store.list(true, &c).unwrap();
    assert_eq!(items.len(), 3);
    let by_name: HashMap<_, _> = items
        .iter()
        .map(|x| (x.name().to_string_lossy().into_owned(), x))
        .collect();
    let old = by_name["old.txt"];
    let id = format!(
        "u{}",
        volume
            .as_os_str()
            .as_bytes()
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>()
    );
    assert_eq!(
        old.url().path(),
        std::ffi::OsStr::new(&format!("/{id}/old.txt"))
    );
    let original = volume.join("docs/old one.txt");
    assert_eq!(old.original_path.as_ref(), Some(&original));
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = 126;
    tm.tm_mon = 0;
    tm.tm_mday = 2;
    tm.tm_hour = 3;
    tm.tm_min = 4;
    tm.tm_sec = 5;
    tm.tm_isdst = -1;
    let deletion = unsafe { libc::mktime(&mut tm) } as i64 * 1000;
    assert_eq!(old.deletion_time, Some(deletion));
    assert_eq!(fs::read(old.local_path()).unwrap(), b"old");
    let single = store.item(old.url().clone()).unwrap();
    assert_eq!(single.original_path, old.original_path);
    assert_eq!(single.deletion_time, old.deletion_time);
    let orphan = by_name["orphan"];
    assert!(orphan.original_path.is_none());
    assert!(orphan.deletion_time.is_none());
    let alone = store.list_url(&orphan.url().up(), true, &c).unwrap();
    assert_eq!(alone.len(), 2);
    for item in alone {
        assert_eq!(
            item.original_path,
            by_name[&item.name().to_string_lossy().into_owned()].original_path
        );
    }
    let home = by_name["local"];
    assert_eq!(home.url(), &home_url);
    assert_eq!(home.original_path.as_ref(), Some(&local));
    let now = unsafe { libc::time(std::ptr::null_mut()) } as i64;
    assert!((home.deletion_time.unwrap() / 1000 - now).abs() < 60);
    assert_eq!(
        store
            .restore(orphan.url(), P::Fail, &mut c)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ENOENT)
    );
    fs::create_dir_all(volume.join("docs")).unwrap();
    assert_eq!(
        store.restore(old.url(), P::Fail, &mut c).unwrap(),
        Some(u(&original))
    );
    assert_eq!(fs::read(&original).unwrap(), b"old");
    assert!(!bin(&volume).join("info/old.txt.trashinfo").exists());
    store.empty(&mut c).unwrap();
    assert!(store.list(true, &c).unwrap().is_empty());
    assert!(names(&bin(&volume).join("files")).is_empty());
    assert!(names(&p.join("Trash/info")).is_empty());
    assert_eq!(
        fs::read(bin(&auto).join("files/unseen")).unwrap(),
        b"autofs"
    );
    assert_eq!(fs::read(bin(&remote).join("files/remote")).unwrap(), b"nfs");
}
