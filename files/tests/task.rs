// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use lawn_files::{
    Url,
    applications_folder::ApplicationsFolder,
    operations::ConflictPolicy as P,
    task::{
        DropAction, Operation as O, State, Task, TaskController, TaskProgress, TaskRequest,
        TaskResult,
    },
    trash::TrashStore,
};
use lawn_toolkit::base::{event_loop::EventLoop, signal::Signal};
use std::{
    cell::RefCell,
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};
struct Fixture {
    _tmp: tempfile::TempDir,
    p: PathBuf,
    ev: Rc<EventLoop>,
    store: TrashStore,
    helper: ApplicationsFolder,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().to_owned();
        fs::write(p.join("mountinfo"), "").unwrap();
        let helper = ApplicationsFolder::with_connection(p.join("unconfigured-helper"), None);
        Self {
            _tmp: tmp,
            p: p.clone(),
            ev: EventLoop::new().unwrap(),
            store: TrashStore::new(p.join("trash"), p.join("mountinfo")),
            helper,
        }
    }
    fn path(&self, p: &str) -> PathBuf {
        self.p.join(p)
    }
    fn url(&self, p: &str) -> Url {
        Url::from_local_file(self.path(p))
    }
    fn write(&self, p: &str, value: &str) {
        fs::write(self.path(p), value).unwrap()
    }
    fn read(&self, p: &str) -> String {
        fs::read_to_string(self.path(p)).unwrap()
    }
    fn dir(&self, p: &str) {
        fs::create_dir_all(self.path(p)).unwrap()
    }
    fn exists(&self, p: &str) -> bool {
        self.path(p).exists()
    }
    fn until(&self, mut test: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(4);
        while !test() {
            assert!(Instant::now() < deadline, "task callback timed out");
            self.ev.dispatch().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn task(&self, req: TaskRequest) -> Rc<Task> {
        Task::with_store_and_helper(&self.ev, req, self.store.clone(), self.helper.clone())
    }
    fn controller(&self) -> Rc<TaskController> {
        TaskController::with_store_and_helper(&self.ev, self.store.clone(), self.helper.clone())
    }
    fn done(&self, t: &Task) -> TaskResult {
        self.until(|| t.state().finished());
        t.outcome()
    }
    fn ok(&self, t: &Task) {
        let done = self.done(t);
        assert_eq!(done.error, None, "{}", t.error_string());
        assert_eq!(t.state(), State::Succeeded)
    }
    fn run(&self, c: &TaskController, r: TaskRequest) -> Rc<Task> {
        let t = c.submit(r);
        self.ok(&t);
        t
    }
    fn req(&self, op: O, sources: &[&str], destination: &str, p: P) -> TaskRequest {
        TaskRequest {
            operation: op,
            sources: sources.iter().map(|s| self.url(s)).collect(),
            destination: self.url(destination),
            conflict: p,
            ..Default::default()
        }
    }
}
fn collect<T: Clone + 'static>(
    signal: &Signal<T>,
) -> (
    Rc<RefCell<Vec<T>>>,
    lawn_toolkit::base::signal::Subscription,
) {
    let items: Rc<RefCell<Vec<T>>> = Default::default();
    let sink = items.clone();
    let sub = signal.connect(move |v| sink.borrow_mut().push(v));
    (items, sub)
}
#[test]
fn asynchronous_tasks_and_paste() {
    let f = Fixture::new();
    f.dir("target");
    f.write("source", "payload");
    let c = f.controller();
    let copy = c.paste(vec![f.url("source")], false, f.url("target"));
    f.ok(&copy);
    assert_eq!(f.read("target/source"), "payload");
    assert!(f.exists("source"));
    let mv = c.paste(vec![f.url("source")], true, f.url("target"));
    let (asked, _s) = collect(&mv.conflict_requested);
    f.until(|| asked.borrow().len() == 1);
    let (id, s, d) = asked.borrow()[0].clone();
    assert_eq!((s, d), (f.path("source"), f.path("target/source")));
    assert!(mv.resolve_conflict(id, P::KeepBoth, false));
    f.ok(&mv);
    assert!(!f.exists("source"));
    assert_eq!(f.read("target/source (1)"), "payload");
    let rename = f.task(f.req(O::Rename, &["target/source (1)"], "renamed", P::Fail));
    let (done, _s) = collect(&rename.finished);
    rename.start();
    rename.start();
    f.ok(&rename);
    assert_eq!(done.borrow().len(), 1);
    assert_eq!(f.read("renamed"), "payload");
    let del = f.task(f.req(O::Delete, &["target"], "", P::Fail));
    del.start();
    f.ok(&del);
    assert!(!f.exists("target"));
}
#[test]
fn conflict_resolution_applies_to_all_and_duplicate_answers_are_refused() {
    let f = Fixture::new();
    f.dir("target");
    for n in ["a", "b"] {
        f.write(n, &format!("new {n}"));
        f.write(&format!("target/{n}"), &format!("old {n}"));
    }
    let r = f.req(O::Copy, &["a", "b"], "target", P::Ask);
    let t = f.task(r.clone());
    let (asked, _s) = collect(&t.conflict_requested);
    t.start();
    f.until(|| asked.borrow().len() == 1);
    let first = asked.borrow()[0].0;
    assert!(!t.resolve_conflict(first + 1, P::Replace, false));
    assert!(t.resolve_conflict(first, P::Replace, true));
    assert!(!t.resolve_conflict(first, P::Skip, true));
    f.ok(&t);
    assert_eq!(asked.borrow().len(), 1);
    assert_eq!(f.read("target/b"), "new b");
    f.write("target/a", "old a");
    f.write("target/b", "old b");
    let t = f.task(r);
    let (asked, _s) = collect(&t.conflict_requested);
    t.start();
    f.until(|| asked.borrow().len() == 1);
    let id = asked.borrow()[0].0;
    assert!(t.resolve_conflict(id, P::Replace, false));
    std::thread::sleep(Duration::from_millis(50));
    assert!(!t.resolve_conflict(id, P::Replace, false));
    assert!(
        !t.resolve_conflict(id + 1, P::Replace, false),
        "unannounced conflict must not accept an answer"
    );
    f.until(|| asked.borrow().len() == 2);
    let (next, source, _) = asked.borrow()[1].clone();
    assert_ne!(next, id);
    assert_eq!(source, f.path("b"));
    assert!(t.resolve_conflict(next, P::Skip, false));
    assert!(!t.resolve_conflict(next, P::Replace, false));
    f.ok(&t);
    assert_eq!(f.read("target/a"), "new a");
    assert_eq!(f.read("target/b"), "old b");
}
#[test]
fn paste_into_own_folder_duplicates_without_asking() {
    let f = Fixture::new();
    f.write("source", "payload");
    let t = f.task(f.req(O::Copy, &["source"], "", P::Ask));
    let (asked, _s) = collect(&t.conflict_requested);
    t.start();
    f.ok(&t);
    assert!(asked.borrow().is_empty());
    assert_eq!(f.read("source (1)"), "payload")
}
#[test]
fn asynchronous_conflict_and_cancel() {
    let f = Fixture::new();
    f.dir("target");
    f.write("source", "new");
    f.write("target/source", "old");
    let r = f.req(O::Copy, &["source"], "target", P::Ask);
    let t = f.task(r.clone());
    let (asked, _s) = collect(&t.conflict_requested);
    t.start();
    f.until(|| !asked.borrow().is_empty());
    assert!(t.resolve_conflict(asked.borrow()[0].0, P::KeepBoth, false));
    f.ok(&t);
    assert_eq!(f.read("target/source (1)"), "new");
    let t = f.task(r);
    let (ask, _s) = collect(&t.conflict_requested);
    t.start();
    f.until(|| !ask.borrow().is_empty());
    t.cancel();
    f.done(&t);
    assert_eq!(t.state(), State::Canceled);
    assert_eq!(f.read("target/source"), "old");
}
#[test]
fn administrator_folder_asks_before_any_helper_call() {
    let f = Fixture::new();
    f.dir("Shared");
    f.write("source", "new");
    let shared = f.path("Shared").canonicalize().unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o555)).unwrap();
    let helper = ApplicationsFolder::with_connection(shared.clone(), None);
    if !helper.needs_helper(&shared) {
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("skip: test requires nonroot effective access");
        return;
    }
    let task = Task::with_store_and_helper(
        &f.ev,
        f.req(O::Copy, &["source"], "Shared", P::Ask),
        f.store.clone(),
        helper,
    );
    let (asked, _s) = collect(&task.authorization_requested);
    task.start();
    f.until(|| asked.borrow().len() == 1);
    let (id, path) = asked.borrow()[0].clone();
    assert_eq!(path, shared);
    assert!(!task.answer_authorization(id + 1, true));
    assert!(!task.resolve_conflict(id, P::Replace, false));
    assert!(task.answer_authorization(id, false));
    assert!(!task.answer_authorization(id, true));
    f.done(&task);
    assert_eq!(task.state(), State::Canceled);
    assert!(!f.exists("Shared/source"));
    fs::set_permissions(shared, fs::Permissions::from_mode(0o755)).unwrap();
}
#[test]
fn controller_trash_undo_and_redo() {
    let f = Fixture::new();
    f.write("file", "original");
    let c = f.controller();
    let (finished, _sub) = collect(&c.task_finished);
    f.run(&c, f.req(O::Trash, &["file"], "", P::Fail));
    assert!(!f.exists("file"));
    assert!(c.is_undo_available());
    assert!(!c.is_redo_available());
    let u = c.undo().unwrap();
    f.ok(&u);
    assert_eq!(f.read("file"), "original");
    assert!(c.is_redo_available());
    assert!(!c.is_undo_available());
    let r = c.redo().unwrap();
    f.ok(&r);
    assert!(!f.exists("file"));
    assert!(c.is_undo_available());
    let u = c.undo().unwrap();
    f.ok(&u);
    assert!(c.is_redo_available());
    assert!(f.exists("file"));
    f.run(&c, f.req(O::Mkdir, &[], "another", P::Fail));
    assert!(!c.is_redo_available());
    assert_eq!(finished.borrow().len(), 5)
}
#[test]
fn controller_copy_undo() {
    let f = Fixture::new();
    f.write("file", "data");
    f.dir("target");
    let c = f.controller();
    f.run(&c, f.req(O::Copy, &["file"], "target", P::Fail));
    assert_eq!(f.read("target/file"), "data");
    let u = c.undo().unwrap();
    f.ok(&u);
    assert!(f.exists("file"));
    assert!(!f.exists("target/file"));
    assert_eq!(f.store.list(true, &Default::default()).unwrap().len(), 1);
    let r = c.redo().unwrap();
    f.ok(&r);
    assert_eq!(f.read("target/file"), "data");
    assert!(c.is_undo_available());
    assert!(!c.is_redo_available());
}
#[test]
fn controller_merge_has_no_undo() {
    let f = Fixture::new();
    f.dir("source/folder");
    f.dir("target/folder");
    f.write("source/folder/new", "new");
    f.write("target/folder/old", "old");
    let c = f.controller();
    let t = f.run(&c, f.req(O::Copy, &["source/folder"], "target", P::Replace));
    assert!(t.outcome().merged);
    assert!(!c.is_undo_available());
    assert_eq!(f.read("target/folder/new"), "new");
    assert_eq!(f.read("target/folder/old"), "old");
}
#[test]
fn controller_move_undo_uses_actual_kept_name_and_per_file_targets() {
    let f = Fixture::new();
    f.dir("a");
    f.dir("b");
    f.dir("target");
    f.write("a/one", "one");
    f.write("b/two", "two");
    f.write("target/two", "old");
    let c = f.controller();
    f.run(
        &c,
        f.req(O::Move, &["a/one", "b/two"], "target", P::KeepBoth),
    );
    assert_eq!(f.read("target/two (1)"), "two");
    let u = c.undo().unwrap();
    f.ok(&u);
    assert_eq!(f.read("a/one"), "one");
    assert_eq!(f.read("b/two"), "two");
    assert_eq!(f.read("target/two"), "old");
    assert!(!f.exists("target/two (1)"));
    let r = c.redo().unwrap();
    f.ok(&r);
    assert_eq!(f.read("target/one"), "one");
    assert_eq!(f.read("target/two (1)"), "two");
}
#[test]
fn controller_rename_mkdir_undo_redo() {
    let f = Fixture::new();
    let c = f.controller();
    f.run(&c, f.req(O::Mkdir, &[], "New Folder", P::Fail));
    let r = c.rename(f.url("New Folder"), f.url("Photos"));
    f.ok(&r);
    assert!(f.path("Photos").is_dir());
    f.ok(&c.undo().unwrap());
    assert!(f.path("New Folder").is_dir());
    assert!(!f.exists("Photos"));
    f.ok(&c.undo().unwrap());
    assert!(!f.exists("New Folder"));
    assert!(!c.is_undo_available());
    f.ok(&c.redo().unwrap());
    assert!(f.path("New Folder").is_dir());
    f.ok(&c.redo().unwrap());
    assert!(f.path("Photos").is_dir());
}
#[test]
fn controller_failed_undo_dropped_and_empty_trash_forgets_restores() {
    let f = Fixture::new();
    let c = f.controller();
    f.write("file", "file");
    f.ok(&c.rename(f.url("file"), f.url("renamed")));
    fs::remove_file(f.path("renamed")).unwrap();
    let u = c.undo().unwrap();
    f.done(&u);
    assert_eq!(u.error(), libc::ENOENT);
    assert!(!c.is_undo_available());
    assert!(!c.is_redo_available());
    f.write("gone", "gone");
    f.write("other", "other");
    f.run(&c, f.req(O::Trash, &["gone"], "", P::Fail));
    f.run(&c, f.req(O::EmptyTrash, &[], "", P::Fail));
    assert!(!c.is_undo_available());
    f.run(&c, f.req(O::Rename, &["other"], "different", P::Fail));
    f.ok(&c.undo().unwrap());
    assert!(f.exists("other"));
    assert!(!c.is_undo_available());
}
#[test]
fn progress_includes_totals_current_path_and_origin_loop() {
    let f = Fixture::new();
    f.dir("source/nested");
    f.dir("target");
    fs::write(f.path("source/a"), vec![7; 2 * 1024 * 1024]).unwrap();
    fs::write(f.path("source/nested/b"), vec![8; 4 * 1024 * 1024]).unwrap();
    let t = f.task(f.req(O::Copy, &["source"], "target", P::Fail));
    let snapshots: Rc<RefCell<Vec<TaskProgress>>> = Default::default();
    let vals = snapshots.clone();
    let w = Rc::downgrade(&t);
    let thread = std::thread::current().id();
    let _s = t.progress_info_changed.connect(move |()| {
        assert_eq!(std::thread::current().id(), thread);
        vals.borrow_mut().push(w.upgrade().unwrap().progress_info())
    });
    t.start();
    f.ok(&t);
    let data = snapshots.borrow();
    let first = &data[0];
    let last = data.last().unwrap();
    assert!(first.preparing);
    assert!(!first.current_path.as_os_str().is_empty());
    assert!(!last.preparing);
    assert!(last.totals_known);
    assert_eq!(last.total_bytes, 6 * 1024 * 1024);
    assert_eq!(last.processed_bytes, last.total_bytes);
    assert_eq!(last.total_items, 4);
    assert_eq!(last.processed_items, last.total_items);
    assert!(
        data.windows(2)
            .all(|w| w[0].processed_bytes <= w[1].processed_bytes)
    );
    assert!(data.iter().all(|p| p.processed_bytes <= p.total_bytes));
    assert_eq!(t.operation_name(), "copy");
    assert_eq!(t.destination_name(), "target");
}
#[test]
fn task_destruction_waiting_and_cancel_before_mutation() {
    let f = Fixture::new();
    f.write("source", "s");
    f.write("target", "t");
    let t = f.task(f.req(O::Rename, &["source"], "target", P::Ask));
    let (asked, _s) = collect(&t.conflict_requested);
    t.start();
    f.until(|| !asked.borrow().is_empty());
    drop(t);
    assert_eq!(f.read("source"), "s");
    assert_eq!(f.read("target"), "t");
    let canceled = f.task(f.req(O::Mkdir, &[], "canceled", P::Fail));
    canceled.cancel();
    canceled.start();
    f.done(&canceled);
    assert_eq!(canceled.state(), State::Canceled);
    assert!(!f.exists("canceled"));
}
#[test]
fn asynchronous_errors_mkdir_and_link_drop() {
    let f = Fixture::new();
    let c = f.controller();
    let task = f.run(&c, f.req(O::Mkdir, &[], "folder", P::Fail));
    assert_eq!(task.state(), State::Succeeded);
    let t = f.task(TaskRequest {
        operation: O::Copy,
        sources: vec![Url::parse("https://invalid.example/file")],
        destination: f.url("folder"),
        ..Default::default()
    });
    t.start();
    f.done(&t);
    assert_eq!(t.error(), libc::ENOTSUP);
    f.write("file", "data");
    let link = c.drop_files(vec![f.url("file")], f.url("folder"), DropAction::Link);
    f.ok(&link);
    assert_eq!(
        fs::read_link(f.path("folder/file")).unwrap(),
        f.path("file")
    );
    assert_eq!(f.read("file"), "data")
}

#[test]
fn preparation_shares_cancellation() {
    use lawn_files::{listing::FileEnumerator, operations::OperationContext as C};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let f = Fixture::new();
    f.dir("nested");
    f.write("nested/file", "safe");
    let cancel = Arc::new(AtomicBool::new(false));
    let notify = |_: &std::path::Path| cancel.store(true, Ordering::Release);
    let mut scan = C {
        canceled: cancel.clone(),
        current_item: Some(&notify),
        ..Default::default()
    };
    assert_eq!(
        FileEnumerator::size(&f.p, &mut scan)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ECANCELED)
    );
    assert!(f.exists("nested/file"));
}
#[test]
fn skipping_existing_file_transfers_no_bytes() {
    use lawn_files::operations::{LocalFileSystem as Fs, OperationContext as C};
    let f = Fixture::new();
    f.write("source", "new");
    f.write("destination", "original");
    let src = f.path("source");
    let dst = f.path("destination");
    let asked = std::cell::Cell::new(0);
    let prompt = |a: &std::path::Path, b: &std::path::Path| {
        assert_eq!((a, b), (src.as_path(), dst.as_path()));
        asked.set(asked.get() + 1);
        P::Skip
    };
    let mut ctx = C {
        conflict: Some(&prompt),
        ..Default::default()
    };
    assert!(Fs::copy(&src, &dst, P::Ask, &mut ctx).unwrap().is_none());
    assert_eq!(asked.get(), 1);
    assert_eq!(ctx.bytes, 0);
    assert_eq!(f.read("destination"), "original");
}
#[test]
fn file_appearing_during_copy_requires_confirmation() {
    use lawn_files::operations::{LocalFileSystem as Fs, OperationContext as C};
    let f = Fixture::new();
    f.write("source", "new");
    let dst = f.path("destination");
    let asked = std::cell::Cell::new(0);
    let prompt = |_: &std::path::Path, b: &std::path::Path| {
        assert_eq!(b, dst.as_path());
        asked.set(asked.get() + 1);
        P::KeepBoth
    };
    let progress = |_: u64, _: u64| {
        if !dst.exists() {
            fs::write(&dst, b"concurrent").unwrap()
        }
    };
    let mut ctx = C {
        conflict: Some(&prompt),
        progress: Some(&progress),
        ..Default::default()
    };
    assert_eq!(
        Fs::copy(&f.path("source"), &dst, P::Ask, &mut ctx)
            .unwrap()
            .unwrap(),
        f.path("destination (1)")
    );
    assert_eq!(asked.get(), 1);
    assert_eq!(f.read("destination"), "concurrent");
    assert_eq!(f.read("destination (1)"), "new");
}
#[test]
fn link_does_not_replace_what_it_points_to() {
    use lawn_files::operations::{LocalFileSystem as Fs, OperationContext as C};
    let f = Fixture::new();
    f.dir("real");
    f.write("real/file", "data");
    std::os::unix::fs::symlink("real", f.path("alias")).unwrap();
    assert_eq!(
        Fs::link(
            &f.path("real/file"),
            &f.path("alias/file"),
            P::Replace,
            &mut C::default()
        )
        .unwrap_err()
        .raw_os_error(),
        Some(libc::EINVAL)
    );
    assert_eq!(f.read("real/file"), "data");
    assert!(
        !fs::symlink_metadata(f.path("real/file"))
            .unwrap()
            .is_symlink()
    );
    assert_eq!(fs::read_dir(f.path("real")).unwrap().count(), 1);
}
#[test]
fn cross_device_move_without_mounting_anything() {
    use lawn_files::operations::{LocalFileSystem as Fs, OperationContext as C};
    use std::os::unix::fs::MetadataExt;
    let f = Fixture::new();
    let Ok(target_dir) = tempfile::tempdir_in("/dev/shm") else {
        eprintln!("skip: no writable preexisting temporary filesystem");
        return;
    };
    if fs::metadata(&f.p).unwrap().dev() == fs::metadata(target_dir.path()).unwrap().dev() {
        eprintln!("skip: temporary filesystems are not distinct");
        return;
    }
    f.dir("tree/sub");
    f.write("tree/sub/file", "data");
    std::os::unix::fs::symlink("sub/file", f.path("tree/link")).unwrap();
    let target = target_dir.path().join("tree"); // The TempDir guard below is retained through the test.
    let moved = Fs::move_file(&f.path("tree"), &target, P::Fail, &mut C::default()).unwrap();
    assert_eq!(moved, Some(target.clone()));
    assert!(!f.exists("tree"));
    assert_eq!(fs::read(target.join("sub/file")).unwrap(), b"data");
    assert_eq!(
        fs::read_link(target.join("link")).unwrap(),
        std::path::Path::new("sub/file")
    );
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let flag = Arc::new(AtomicBool::new(false));
    let progress = |bytes: u64, _: u64| {
        if bytes > 0 {
            flag.store(true, Ordering::Release)
        }
    };
    let mut cancel = C {
        canceled: flag.clone(),
        progress: Some(&progress),
        ..Default::default()
    };
    assert_eq!(
        Fs::move_file(&target, &f.path("tree"), P::Fail, &mut cancel)
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ECANCELED)
    );
    assert_eq!(fs::read(target.join("sub/file")).unwrap(), b"data");
    assert!(!f.exists("tree"));
    eprintln!(
        "exercised EXDEV and cancelled reverse transfer between two isolated temporary directories"
    );
}

#[test]
fn forged_bin_and_symlinked_trash_ancestor_cannot_read_outside() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    f.dir("outside");
    f.dir("target");
    f.write("outside/secret", "sentinel");
    f.write("seed", "seed");
    f.store
        .trash(&f.url("seed"), &mut Default::default())
        .unwrap();
    symlink(f.path("outside"), f.path("trash/files/link")).unwrap();
    let real = Url::parse("trash:/home/link/secret");
    let fake_top = f.path("forged");
    let id = format!(
        "u{}",
        fake_top
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let bogus = Url::parse(&format!("trash:/{id}/secret"));
    f.dir(&format!("forged/.Trash-{}/files", unsafe {
        libc::getuid()
    }));
    let fake = fake_top.join(format!(".Trash-{}/files/secret", unsafe { libc::getuid() }));
    fs::write(&fake, "should not be copied").unwrap();
    for uri in [real, bogus] {
        assert!(f.store.local_path(&uri).is_err());
        for op in [O::Copy, O::Size] {
            let mut req = f.req(op, &[], "target", P::Fail);
            req.sources.push(uri.clone());
            let task = f.task(req);
            task.start();
            let r = f.done(&task);
            assert!(r.error.is_some());
            assert_eq!(r.bytes, 0);
            assert!(!f.exists("target/secret"));
        }
    }
    assert_eq!(f.read("outside/secret"), "sentinel");
    let safe = Url::parse("trash:/home/link");
    let mut req = f.req(O::Copy, &[], "target", P::Fail);
    req.sources.push(safe);
    let task = f.task(req);
    task.start();
    f.ok(&task);
    assert_eq!(
        fs::read_link(f.path("target/link")).unwrap(),
        f.path("outside")
    );
}
