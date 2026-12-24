// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use lawn_files::{
    Url,
    model::{DirectoryLister, DirectoryModel},
    trash::TrashStore,
    trash_monitor::TrashMonitor,
};
use lawn_toolkit::base::event_loop::EventLoop;
use std::{
    cell::Cell,
    ffi::{OsStr, OsString},
    fs,
    os::unix::ffi::OsStringExt,
    path::Path,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};
fn pump(ev: &EventLoop, until: impl Fn() -> bool) {
    let start = Instant::now();
    while !until() {
        ev.dispatch().unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "owner loop timed out"
        );
        thread::sleep(Duration::from_millis(2));
    }
}
fn spin(ev: &EventLoop, ms: u64) {
    let s = Instant::now();
    pump(ev, || s.elapsed() >= Duration::from_millis(ms));
}
fn u(p: impl AsRef<Path>) -> Url {
    Url::from_local_file(p.as_ref())
}
#[test]
fn stable_rows_and_invalid_names() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    for i in 0..60 {
        fs::write(p.join(i.to_string()), b"a").unwrap()
    }
    for b in [0xfe, 0xff] {
        fs::write(p.join(OsString::from_vec(vec![b'a', b])), b"b").unwrap()
    }
    let ev = EventLoop::new().unwrap();
    let l = DirectoryLister::new(&ev);
    let m = Rc::new(DirectoryModel::default());
    m.set_dir_lister(Some(l.clone()));
    let completions = Rc::new(Cell::new(0usize));
    let count = completions.clone();
    let _completed = l.completed.connect(move |_| count.set(count.get() + 1));
    l.open_url(u(p));
    pump(&ev, || m.row_count() == 62);
    let a = u(p.join("30"));
    let first = m.row_for_url(&a).unwrap();
    fs::write(p.join("added"), b"abc").unwrap();
    pump(&ev, || m.row_count() == 63);
    assert_eq!(m.row_for_url(&a), Some(first));
    fs::write(p.join("30"), b"changed contents!!").unwrap();
    pump(&ev, || m.item_for_row(first).unwrap().size() == 18);
    fs::rename(p.join("10"), p.join("renamed")).unwrap();
    pump(&ev, || {
        m.row_for_url(&u(p.join("renamed"))).is_some() && m.row_for_url(&u(p.join("10"))).is_none()
    });
    assert_eq!(
        m.item_for_row(m.row_for_url(&a).unwrap()).unwrap().name(),
        OsStr::new("30")
    );
    fs::remove_file(p.join("renamed")).unwrap();
    pump(&ev, || m.row_count() == 62);
    assert!(m.row_for_url(&a).is_some());
    for b in [0xfe, 0xff] {
        assert!(
            m.row_for_url(&u(p.join(OsString::from_vec(vec![b'a', b]))))
                .is_some()
        )
    }
    fs::write(p.join(".hide"), b"private").unwrap();
    l.set_show_hidden_files(true);
    l.refresh();
    pump(&ev, || m.row_count() == 63);
    assert!(m.row_for_url(&u(p.join("10"))).is_none());
    assert!(completions.get() >= 4);
}
#[test]
fn watcher_ignores_siblings_recreates_and_missing_once() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("watched");
    fs::create_dir(&p).unwrap();
    fs::write(p.join("a"), b"a").unwrap();
    let ev = EventLoop::new().unwrap();
    let l = DirectoryLister::new(&ev);
    let count = Rc::new(Cell::new(0));
    let c = count.clone();
    let _done = l.completed.connect(move |()| c.set(c.get() + 1));
    let errs = Rc::new(Cell::new(0));
    let e = errs.clone();
    let _err = l.error.connect(move |_| e.set(e.get() + 1));
    l.open_url(u(&p));
    pump(&ev, || count.get() > 0);
    fs::write(t.path().join("sibling"), b"ignore").unwrap();
    spin(&ev, 150);
    assert_eq!(count.get(), 1);
    fs::remove_file(p.join("a")).unwrap();
    fs::remove_dir(&p).unwrap();
    pump(&ev, || l.url() == u(t.path()));
    assert_eq!(errs.get(), 0);
    assert_eq!(l.items().len(), 1);
    l.open_url(u(&p));
    pump(&ev, || errs.get() == 1);
    l.refresh();
    pump(&ev, || !l.is_listing());
    assert_eq!(errs.get(), 1);
    fs::create_dir(&p).unwrap();
    fs::write(p.join("back"), b"3").unwrap();
    pump(&ev, || {
        l.items().first().is_some_and(|i| i.name() == "back")
    });
    assert_eq!(l.url(), u(p));
}
#[test]
fn search_stream_stale_list_and_drop() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let deep = p.join("a/b");
    fs::create_dir_all(&deep).unwrap();
    for i in 0..140 {
        fs::write(deep.join(format!("draft {i}.txt")), b"notes").unwrap()
    }
    fs::create_dir(p.join("end")).unwrap();
    fs::write(p.join("end/only"), b"final").unwrap();
    let ev = EventLoop::new().unwrap();
    let l = DirectoryLister::new(&ev);
    l.open_url(u(&deep));
    l.search(u(p), "  DRAFT  TXT ");
    pump(&ev, || !l.is_listing());
    assert_eq!(l.items().len(), 140);
    let names = l
        .items()
        .iter()
        .map(|i| i.url().clone())
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(names.len(), 140);
    l.search(u(p), "draft");
    l.open_url(u(p.join("end")));
    pump(&ev, || !l.is_listing());
    assert!(!l.is_searching());
    assert_eq!(l.items()[0].name(), OsStr::new("only"));
    l.open_url(u(deep));
    drop(l);
    spin(&ev, 90);
}
#[test]
fn new_volume_trash_updates_monitor_and_listing() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let mount = p.join("disk");
    fs::create_dir(&mount).unwrap();
    let mt = p.join("mountinfo");
    fs::write(
        &mt,
        format!("31 1 0:15 / {} rw - ext4 /dev/fixture rw", mount.display()),
    )
    .unwrap();
    let store = TrashStore::new(p.join("Trash"), mt);
    let ev = EventLoop::new().unwrap();
    let monitor = TrashMonitor::with_store(&ev, store.clone());
    let l = DirectoryLister::with_store(&ev, store.clone());
    let m = Rc::new(DirectoryModel::default());
    m.set_dir_lister(Some(l.clone()));
    let completed = Rc::new(Cell::new(0usize));
    let n = completed.clone();
    let _sub = l.completed.connect(move |_| n.set(n.get() + 1));
    l.open_url(Url::parse("trash:/"));
    pump(&ev, || completed.get() == 1);
    assert_eq!(m.row_count(), 0);
    spin(&ev, 100);
    assert!(monitor.is_empty());
    let files = mount.join(format!(".Trash-{}/files", unsafe { libc::getuid() }));
    fs::create_dir_all(&files).unwrap();
    fs::write(files.join("first"), b"x").unwrap();
    pump(&ev, || !monitor.is_empty() && m.row_count() == 1);
    let listed = m.item_for_row(0).unwrap();
    assert!(listed.original_path().is_none());
    // A readable payload is still a FileItem when the bin has no info/ yet.
    let direct = store.item(listed.url().clone()).unwrap();
    assert!(direct.exists() && direct.is_file());
    assert_eq!(direct.name(), OsStr::new("first"));
    assert!(direct.original_path().is_none() && direct.deletion_time().is_none());
    fs::write(files.join("second"), b"y").unwrap();
    pump(&ev, || m.row_count() == 2);
    let local = p.join("local");
    fs::write(&local, b"home").unwrap();
    let mut ctx = Default::default();
    let trashed = store.trash(&u(&local), &mut ctx).unwrap();
    assert_eq!(trashed, Url::parse("trash:/home/local"));
    pump(&ev, || m.row_count() == 3);
    let home = m.item_for_row(m.row_for_url(&trashed).unwrap()).unwrap();
    assert_eq!(home.original_path(), Some(local.as_path()));
    assert!(home.deletion_time().is_some());
    store
        .restore(
            &trashed,
            lawn_files::operations::ConflictPolicy::Fail,
            &mut ctx,
        )
        .unwrap();
    fs::remove_file(files.join("first")).unwrap();
    fs::remove_file(files.join("second")).unwrap();
    pump(&ev, || monitor.is_empty() && l.items().is_empty());
}

#[test]
fn parallel_listing_detects_all_types_and_round_trips_names() {
    use std::os::unix::ffi::OsStrExt;
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    for i in 0..400 {
        fs::write(
            p.join(i.to_string()),
            if i % 2 == 1 {
                b"%PDF-1.4" as &[u8]
            } else {
                b"#!/bin/sh\n"
            },
        )
        .unwrap()
    }
    for n in [
        b"a%20b".as_slice(),
        b"100%",
        b"c#d",
        b"e?f",
        b"g h",
        b"[x]",
        b"semi;colon",
        b"back\\slash",
        "ü".as_bytes(),
        b"x\xff",
        b"plus+sign",
    ] {
        fs::write(p.join(OsStr::from_bytes(n)), b"a").unwrap()
    }
    let ev = EventLoop::new().unwrap();
    let l = DirectoryLister::new(&ev);
    l.open_url(u(p));
    pump(&ev, || !l.is_listing());
    assert_eq!(l.items().len(), 411);
    for i in l.items().iter() {
        assert_eq!(i.url().file_name(), i.name());
        assert_eq!(i.local_path().file_name().unwrap(), i.name());
        assert_eq!(Url::parse(&i.url().to_string()), *i.url());
        if let Some(num) = i.name().to_str().and_then(|s| s.parse::<i32>().ok()) {
            assert_eq!(
                i.mime_type(),
                if num % 2 == 1 {
                    "application/pdf"
                } else {
                    "application/x-shellscript"
                }
            );
        }
    }
}
#[test]
fn large_listing_has_every_file_once() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    const COUNT: usize = 20500;
    for i in 0..COUNT {
        fs::File::create(p.join(i.to_string())).unwrap();
    }
    let ev = EventLoop::new().unwrap();
    let l = DirectoryLister::new(&ev);
    l.set_auto_update(false);
    l.open_url(u(p));
    let start = Instant::now();
    while l.is_listing() {
        assert!(start.elapsed() < Duration::from_secs(90));
        ev.dispatch().unwrap();
        thread::sleep(Duration::from_millis(2))
    }
    let mut seen = vec![false; COUNT];
    for x in l.items().iter() {
        let n = x.name().to_str().unwrap().parse::<usize>().unwrap();
        assert!(!seen[n]);
        seen[n] = true;
        assert_eq!(x.url(), &u(p.join(n.to_string())));
    }
    assert!(seen.iter().all(|b| *b));
}

#[test]
fn model_reports_rename_failure_once() {
    use lawn_files::task::TaskController;
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let source = p.join("source");
    fs::write(&source, b"x").unwrap();
    let ev = EventLoop::new().unwrap();
    let l = DirectoryLister::new(&ev);
    l.set_auto_update(false);
    let m = Rc::new(DirectoryModel::default());
    m.set_dir_lister(Some(l.clone()));
    l.open_url(u(&source));
    pump(&ev, || m.row_count() == 1);
    assert_eq!(l.url(), u(p));
    let rc = Rc::new(Cell::new(0));
    let count = rc.clone();
    let _sub = m.error.connect(move |e| {
        assert!(!e.is_empty());
        count.set(count.get() + 1)
    });
    fs::remove_file(&source).unwrap();
    let controller = TaskController::new(&ev);
    let _task = m.rename(&controller, 0, "new".as_ref()).unwrap().unwrap();
    pump(&ev, || rc.get() == 1);
    spin(&ev, 80);
    assert_eq!(rc.get(), 1);
}

#[test]
fn refresh_detects_changed_contents() {
    let t = tempfile::tempdir().unwrap();
    for n in ["changed", "kept"] {
        fs::write(t.path().join(n), b"%PDF-1.4\n").unwrap()
    }
    let ev = EventLoop::new().unwrap();
    let l = DirectoryLister::new(&ev);
    l.open_url(u(t.path()));
    pump(&ev, || !l.is_listing());
    let kind = |n: &str| {
        l.items()
            .iter()
            .find(|i| i.name() == n)
            .unwrap()
            .mime_type()
            .to_string()
    };
    assert_eq!(kind("kept"), "application/pdf");
    assert_eq!(kind("changed"), "application/pdf");
    fs::write(t.path().join("changed"), b"#!/bin/sh\necho\n").unwrap();
    pump(&ev, || kind("changed") == "application/x-shellscript");
    assert_eq!(kind("kept"), "application/pdf");
}
#[test]
fn trash_monitor_backs_off_failing_watch() {
    use std::os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{ffi::OsStrExt, fs::PermissionsExt},
    };
    if unsafe { libc::getuid() } == 0 {
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let mt = p.join("mountinfo");
    fs::write(&mt, b"").unwrap();
    let store = TrashStore::new(p.join("Trash"), mt.clone());
    fs::write(p.join("local"), b"x").unwrap();
    store
        .trash(&u(p.join("local")), &mut Default::default())
        .unwrap();
    let files = p.join("Trash/files");
    fs::set_permissions(&files, fs::Permissions::from_mode(0o000)).unwrap();
    let raw = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    assert!(raw >= 0);
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let s = std::ffi::CString::new(mt.as_os_str().as_bytes()).unwrap();
    assert!(unsafe { libc::inotify_add_watch(fd.as_raw_fd(), s.as_ptr(), libc::IN_OPEN) } >= 0);
    let ev = EventLoop::new().unwrap();
    let _mon = TrashMonitor::with_store(&ev, store);
    let mut looks = 0;
    let mut buf = [0u8; 4096];
    for _ in 0..95 {
        spin(&ev, 100);
        if unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) } > 0 {
            looks += 1
        }
    }
    fs::set_permissions(files, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        (2..=3).contains(&looks),
        "expected initial/2s/6s reads; got {looks}"
    );
}

#[test]
fn search_requeries_hidden_folder_and_returns_to_original_url() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    let start = p.join("Projects");
    fs::create_dir_all(start.join("Report Drafts/old")).unwrap();
    fs::create_dir_all(p.join(".cache/report")).unwrap();
    for n in [
        "annual report.txt",
        "Projects/REPORT final.pdf",
        "Projects/Report Drafts/old/report-1.txt",
        "Projects/notes.txt",
        ".cache/report/report.bin",
    ] {
        fs::write(p.join(n), b"fixture").unwrap()
    }
    symlink(&start, start.join("loop")).unwrap();
    let ev = EventLoop::new().unwrap();
    let l = DirectoryLister::new(&ev);
    let m = Rc::new(DirectoryModel::default());
    m.set_dir_lister(Some(l.clone()));
    l.open_url(u(&start));
    pump(&ev, || !l.is_listing());
    let names = || {
        let mut names = l
            .items()
            .iter()
            .map(|i| {
                i.local_path()
                    .strip_prefix(p)
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            })
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    l.search(u(p), " report ");
    pump(&ev, || !l.is_listing());
    assert_eq!(l.url(), u(&start));
    assert_eq!(m.row_count(), 4);
    assert_eq!(
        names(),
        [
            "Projects/REPORT final.pdf",
            "Projects/Report Drafts",
            "Projects/Report Drafts/old/report-1.txt",
            "annual report.txt"
        ]
    );
    l.search(u(p), "report TXT");
    pump(&ev, || !l.is_listing());
    assert_eq!(
        names(),
        [
            "Projects/Report Drafts/old/report-1.txt",
            "annual report.txt"
        ]
    );
    l.set_show_hidden_files(true);
    l.refresh();
    pump(&ev, || !l.is_listing());
    assert_eq!(m.row_count(), 2);
    l.search(u(p), "report");
    pump(&ev, || !l.is_listing());
    assert!(names().contains(&".cache/report/report.bin".to_string()));
    l.search(Url::default(), " ");
    pump(&ev, || !l.is_listing());
    assert!(!l.is_searching());
    assert_eq!(
        names(),
        [
            "Projects/REPORT final.pdf",
            "Projects/Report Drafts",
            "Projects/loop",
            "Projects/notes.txt"
        ]
    );
}
