// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Main-loop-owned directory lister and stable-row view model.
use crate::{
    Url,
    listing::{FileEnumerator, FileItem},
    operations::OperationContext,
    trash::TrashStore,
    url::valid_name,
};
use lawn_toolkit::base::{
    event_loop::EventLoop,
    file_watcher::FileWatch,
    signal::{Signal, Subscription},
    thread_pool::{Job, ThreadPool},
    timer::Timer,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    ffi::{OsStr, OsString},
    fs::File,
    io,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
pub type Entries = BTreeMap<PathBuf, Vec<OsString>>;
pub struct FileWatcher {
    ev: Rc<EventLoop>,
    watches: RefCell<Vec<FileWatch>>,
    mount_watch: Cell<Option<u64>>,
    pub changed: Signal<()>,
    pub error: Signal<String>,
}
impl FileWatcher {
    pub fn new(ev: &Rc<EventLoop>) -> Rc<Self> {
        Rc::new(Self {
            ev: ev.clone(),
            watches: Default::default(),
            mount_watch: Default::default(),
            changed: Default::default(),
            error: Default::default(),
        })
    }
    pub fn clear(&self) {
        self.watches.borrow_mut().clear();
        if let Some(id) = self.mount_watch.take() {
            self.ev.unwatch(id)
        }
    }
    pub fn watch_mount_table(self: &Rc<Self>) {
        if let Some(prior) = self.mount_watch.take() {
            self.ev.unwatch(prior)
        }
        if let Ok(f) = File::open("/proc/self/mountinfo") {
            let w = Rc::downgrade(self);
            self.mount_watch.set(
                self.ev
                    .watch(&f, libc::EPOLLPRI as u32, move |_, _| {
                        if let Some(w) = w.upgrade() {
                            w.changed.emit(())
                        }
                    })
                    .ok(),
            );
        }
    }
    pub fn watch(self: &Rc<Self>, paths: &[PathBuf], extra: &Entries) -> bool {
        self.clear();
        let mut filters: BTreeMap<PathBuf, Option<HashSet<OsString>>> = BTreeMap::new();
        let mut add = |p: PathBuf, n: OsString| {
            if let Some(set) = filters.entry(p).or_insert_with(|| Some(HashSet::new())) {
                set.insert(n);
            }
        };
        for p in paths {
            if let (Some(par), Some(n)) = (p.parent(), p.file_name()) {
                add(par.into(), n.into())
            }
        }
        for (p, ns) in extra {
            for n in ns {
                add(p.clone(), n.clone())
            }
        }
        for p in paths {
            filters.insert(p.clone(), None);
        }
        let mut ok = true;
        for (p, names) in filters {
            let weak = Rc::downgrade(self);
            let overflow = weak.clone();
            let watch = FileWatch::directory(
                &self.ev,
                &p,
                move |n| {
                    if (n.is_empty() || names.as_ref().is_none_or(|set| set.contains(n)))
                        && let Some(w) = weak.upgrade()
                    {
                        w.changed.emit(())
                    }
                },
                Some(Rc::new(move || {
                    if let Some(w) = overflow.upgrade() {
                        w.changed.emit(())
                    }
                })),
            );
            match watch {
                Ok(w) => self.watches.borrow_mut().push(w),
                Err(e) => {
                    if paths.contains(&p) {
                        ok = false
                    }
                    if e.kind() != io::ErrorKind::NotFound {
                        self.error.emit(format!("{}: {}", e, p.display()))
                    }
                }
            }
        }
        ok
    }
}
impl Drop for FileWatcher {
    fn drop(&mut self) {
        self.clear()
    }
}
type WatchPlan = (Vec<PathBuf>, Entries);
type ListingResult = (Vec<FileItem>, Option<FileItem>, Option<WatchPlan>, Url);
pub type Preparer = dyn Fn(&mut FileItem) + Send + Sync;
pub struct DirectoryLister {
    store: TrashStore,
    ev: Rc<EventLoop>,
    weak: Weak<Self>,
    watch: Rc<FileWatcher>,
    watch_sub: RefCell<Vec<Subscription>>,
    debounce: Rc<Timer>,
    retry: Rc<Timer>,
    found_timer: Rc<Timer>,
    url: RefCell<Url>,
    query: RefCell<Option<(Url, Vec<String>)>>,
    items: RefCell<Arc<Vec<FileItem>>>,
    root: RefCell<Option<FileItem>>,
    show_hidden: Cell<bool>,
    auto: Cell<bool>,
    running: Cell<bool>,
    again: Cell<bool>,
    generation: Cell<u64>,
    cancel: RefCell<Arc<AtomicBool>>,
    job: RefCell<Option<Job>>,
    preparer: RefCell<Option<Arc<Preparer>>>,
    found: RefCell<Option<Arc<Mutex<Vec<FileItem>>>>>,
    last_error: RefCell<String>,
    pub started: Signal<()>,
    pub completed: Signal<()>,
    pub canceled: Signal<()>,
    pub error: Signal<String>,
    pub items_changed: Signal<()>,
    pub directory_changed: Signal<()>,
}
impl DirectoryLister {
    pub fn new(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::with_store(ev, TrashStore::system())
    }
    pub fn with_store(ev: &Rc<EventLoop>, store: TrashStore) -> Rc<Self> {
        let l = Rc::new_cyclic(|w| Self {
            ev: ev.clone(),
            store,
            weak: w.clone(),
            watch: FileWatcher::new(ev),
            watch_sub: Default::default(),
            debounce: Timer::new(ev),
            retry: Timer::new(ev),
            found_timer: Timer::new(ev),
            url: Default::default(),
            query: Default::default(),
            items: Default::default(),
            root: Default::default(),
            show_hidden: Default::default(),
            auto: true.into(),
            running: Default::default(),
            again: Default::default(),
            generation: Default::default(),
            cancel: Default::default(),
            job: Default::default(),
            preparer: Default::default(),
            found: Default::default(),
            last_error: Default::default(),
            started: Default::default(),
            completed: Default::default(),
            canceled: Default::default(),
            error: Default::default(),
            items_changed: Default::default(),
            directory_changed: Default::default(),
        });
        l.debounce.set_single_shot(true);
        let w = l.weak.clone();
        l.debounce.on_timeout(move |_| {
            if let Some(l) = w.upgrade() {
                l.refresh()
            }
        });
        let w = l.weak.clone();
        l.retry.on_timeout(move |_| {
            if let Some(l) = w.upgrade()
                && l.auto.get()
            {
                l.refresh()
            }
        });
        let w = l.weak.clone();
        l.found_timer.on_timeout(move |_| {
            if let Some(l) = w.upgrade() {
                l.take_found()
            }
        });
        let w = l.weak.clone();
        l.watch_sub
            .borrow_mut()
            .push(l.watch.changed.connect(move |_| {
                if let Some(l) = w.upgrade()
                    && l.auto.get()
                {
                    let _ = l.debounce.start_with(Duration::from_millis(40));
                }
            }));
        let w = l.weak.clone();
        l.watch_sub
            .borrow_mut()
            .push(l.watch.error.connect(move |e| {
                if let Some(l) = w.upgrade() {
                    l.report(e)
                }
            }));
        l
    }
    pub fn url(&self) -> Url {
        self.url.borrow().clone()
    }
    pub fn root_item(&self) -> Option<FileItem> {
        self.root.borrow().clone()
    }
    pub fn items(&self) -> Arc<Vec<FileItem>> {
        self.items.borrow().clone()
    }
    pub fn is_listing(&self) -> bool {
        self.running.get()
    }
    pub fn is_searching(&self) -> bool {
        self.query.borrow().is_some()
    }
    pub fn set_show_hidden_files(&self, v: bool) {
        self.show_hidden.set(v)
    }
    pub fn set_auto_update(&self, v: bool) {
        self.auto.set(v);
        self.watch_directory();
        if v && self.url().scheme() == "trash" {
            self.refresh()
        }
    }
    pub fn set_item_preparer(&self, f: Option<Arc<Preparer>>) {
        self.preparer.replace(f);
    }
    fn stop_work(&self) {
        self.generation.set(self.generation.get() + 1);
        self.cancel.borrow().store(true, Ordering::Release);
        self.job.take();
        self.again.set(false);
        self.running.set(false);
        self.found.take();
        self.found_timer.stop()
    }
    pub fn stop(&self) {
        self.stop_work();
        self.watch.clear();
        self.retry.stop();
        self.debounce.stop();
        self.canceled.emit(())
    }
    fn reset(&self) {
        self.stop_work();
        self.watch.clear();
        self.debounce.stop();
        self.retry.stop();
        self.items.replace(Arc::default());
        self.root.take();
        self.last_error.take();
        self.directory_changed.emit(());
    }
    pub fn open_url(&self, u: Url) {
        self.url.replace(u);
        self.query.take();
        self.reset();
        self.refresh()
    }
    pub fn search(&self, root: Url, text: &str) {
        let words: Vec<_> = text.split_whitespace().map(str::to_owned).collect();
        let next = (!words.is_empty()).then_some((root, words));
        if *self.query.borrow() == next {
            return;
        }
        self.query.replace(next);
        self.reset();
        self.refresh()
    }
    pub fn update_directory(&self, url: &Url) {
        if self.url() == *url {
            self.refresh()
        }
    }
    fn report(&self, e: String) {
        if *self.last_error.borrow() != e {
            self.last_error.replace(e.clone());
            self.error.emit(e)
        }
    }
    fn watch_directory(&self) {
        self.watch.clear();
        self.retry.stop();
        if !self.auto.get() || self.is_searching() {
            return;
        }
        if self.url().scheme() == "trash" && self.url().path() == "/" {
            // discovery and metadata run off the owner loop; subscription is applied on completion.
            return;
        }
        let Ok(path) = self.store.local_path(&self.url()) else {
            return;
        };
        if !self.watch.watch(&[path], &Entries::new()) || self.url().scheme() == "trash" {
            let _ = self.retry.start_with(Duration::from_secs(2));
        }
    }
    fn take_found(&self) {
        let Some(window) = self.found.borrow().clone() else {
            return;
        };
        let v = std::mem::take(&mut *window.lock().unwrap());
        if !v.is_empty() {
            Arc::make_mut(&mut self.items.borrow_mut()).extend(v);
            self.items_changed.emit(())
        }
    }
    pub fn refresh(&self) {
        if self.running.replace(true) {
            self.again.set(true);
            return;
        }
        let u = self.url();
        let search = self.query.borrow().clone();
        let mut path = search
            .as_ref()
            .map(|(r, _)| r.clone())
            .unwrap_or_else(|| u.clone());
        let listed = self.root.borrow().is_some();
        let existed = self.items();
        let hidden = self.show_hidden.get();
        let prep = self.preparer.borrow().clone();
        let canceled = Arc::new(AtomicBool::new(false));
        self.cancel.replace(canceled.clone());
        let epoch = self.generation.get();
        let weak = self.weak.clone();
        let store = self.store.clone();
        let found = (search.is_some() && existed.is_empty()).then(|| Arc::new(Mutex::new(vec![])));
        self.found.replace(found.clone());
        if found.is_some() {
            let _ = self.found_timer.start_with(Duration::from_millis(100));
        }
        self.watch_directory();
        let work = move || -> io::Result<ListingResult> {
            let c = OperationContext {
                canceled,
                ..Default::default()
            };
            let mut effective_url = u.clone();
            let result = if let Some((r, words)) = search {
                let words: Vec<_> = words
                    .iter()
                    .map(|s| icu_casemap::CaseMapper::new().fold_string(s).into_owned())
                    .collect();
                FileEnumerator::search_in(&store, &r, &words, hidden, &c, |i| {
                    if let Some(f) = &prep {
                        f(i)
                    }
                    if let Some(q) = &found {
                        q.lock().unwrap().push(i.clone())
                    }
                })?
            } else {
                if let Some(local) = path.to_local_file() {
                    let info = std::fs::metadata(&local);
                    if info.as_ref().is_ok_and(|s| s.is_file())
                        && let Some(parent) = local.parent()
                    {
                        path = Url::from_local_file(parent);
                    } else if listed
                        && info.is_err()
                        && let Some(parent) = local.ancestors().skip(1).find(|p| p.is_dir())
                    {
                        path = Url::from_local_file(parent);
                    }
                    effective_url = path.clone();
                }
                let old: HashMap<_, _> = existed.iter().map(|i| (i.url(), i)).collect();
                let mut items = if path.scheme() == "trash" {
                    store.list_url(&path, hidden, &c)?
                } else {
                    FileEnumerator::list(&path, hidden, &c)?
                };
                // Extent of parallelism is bounded. Metadata and user preparers
                // never run on the originating event loop.
                let cancel = c.canceled.clone();
                let prepare = |chunk: &mut [FileItem]| -> io::Result<()> {
                    for i in chunk {
                        if cancel.load(Ordering::Acquire) {
                            return Err(io::Error::from_raw_os_error(libc::ECANCELED));
                        }
                        let prev = old.get(i.url()).copied();
                        if !i.prepare_metadata(prev)
                            && let Some(f) = &prep
                        {
                            f(i)
                        }
                    }
                    Ok(())
                };
                let threads = if items.len() < 64 {
                    1
                } else {
                    std::thread::available_parallelism()
                        .map_or(1, usize::from)
                        .min(4)
                };
                if threads == 1 {
                    prepare(&mut items)?
                } else {
                    let n = items.len().div_ceil(threads);
                    std::thread::scope(|scope| {
                        let mut jobs = vec![];
                        for chunk in items.chunks_mut(n) {
                            jobs.push(scope.spawn(|| prepare(chunk)))
                        }
                        for j in jobs {
                            j.join()
                                .map_err(|_| io::Error::other("metadata worker panicked"))??
                        }
                        Ok::<_, io::Error>(())
                    })?
                }
                items
            };
            let plan = if path.scheme() == "trash" && path.path() == "/" {
                Some(store.watch_plan()?)
            } else {
                None
            };
            Ok((result, store.item(path).ok(), plan, effective_url))
        };
        let job = ThreadPool::global().run(&self.ev, work, move |r| {
            let Some(l) = weak.upgrade() else { return };
            if l.generation.get() != epoch {
                return;
            }
            l.running.set(false);
            l.found_timer.stop();
            l.found.take();
            match r {
                Ok((v, root, plan, effective_url)) => {
                    if effective_url != l.url() {
                        l.url.replace(effective_url);
                        l.watch_directory();
                        l.directory_changed.emit(());
                        if l.generation.get() != epoch {
                            return;
                        }
                    }
                    if l.auto.get()
                        && let Some((paths, entries)) = plan
                    {
                        if !l.watch.watch(&paths, &entries) {
                            let _ = l.retry.start_with(Duration::from_secs(2));
                        }
                        if l.store.is_system_mounts() {
                            l.watch.watch_mount_table();
                        }
                    }
                    l.last_error.take();
                    l.root.replace(root);
                    let old = l.items.replace(Arc::new(v));
                    release_in_background(old);
                    l.items_changed.emit(());
                    if l.generation.get() == epoch {
                        l.completed.emit(())
                    }
                }
                Err(e) => {
                    let old = l.items.replace(Arc::default());
                    release_in_background(old);
                    l.items_changed.emit(());
                    if l.generation.get() == epoch {
                        l.report(format!("{}: {}", e, l.url()));
                        l.canceled.emit(())
                    }
                }
            }
            if l.generation.get() == epoch && l.again.replace(false) {
                l.refresh()
            }
        });
        self.job.replace(Some(job));
        self.started.emit(())
    }
}
impl Drop for DirectoryLister {
    fn drop(&mut self) {
        self.cancel.borrow().store(true, Ordering::Release)
    }
}
pub fn release_in_background<T: Send + 'static>(item: T) {
    ThreadPool::global().post(move || drop(item))
}
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Column {
    Name,
    Size,
    ModifiedTime,
    Type,
    Permissions,
    Owner,
    Group,
    OriginalPath,
    DeletionTime,
}
#[derive(Default)]
pub struct DirectoryModel {
    revision: Cell<u64>,
    pub error: Signal<String>,
    index: RefCell<Option<HashMap<Url, usize>>>,
    lister: RefCell<Option<Rc<DirectoryLister>>>,
    subs: RefCell<Vec<Subscription>>,
    rows: RefCell<Vec<FileItem>>,
    pub reset: Signal<()>,
    pub rows_inserted: Signal<(usize, usize)>,
    pub rows_removed: Signal<(usize, usize)>,
    pub data_changed: Signal<(usize, usize)>,
}
impl DirectoryModel {
    pub fn set_dir_lister(self: &Rc<Self>, l: Option<Rc<DirectoryLister>>) {
        self.revision.set(self.revision.get().wrapping_add(1));
        self.subs.borrow_mut().clear();
        self.index.take();
        self.lister.replace(l.clone());
        self.rows
            .replace(l.as_ref().map_or_else(Vec::new, |v| (*v.items()).clone()));
        self.reset.emit(());
        if let Some(l) = l {
            let w = Rc::downgrade(self);
            self.subs
                .borrow_mut()
                .push(l.items_changed.connect(move |()| {
                    if let Some(m) = w.upgrade() {
                        m.sync()
                    }
                }));
            let w = Rc::downgrade(self);
            self.subs
                .borrow_mut()
                .push(l.directory_changed.connect(move |()| {
                    if let Some(m) = w.upgrade() {
                        m.revision.set(m.revision.get().wrapping_add(1));
                        m.index.take();
                        release_in_background(m.rows.take());
                        m.reset.emit(())
                    }
                }));
        }
    }
    pub fn items(&self) -> Vec<FileItem> {
        self.rows.borrow().clone()
    }
    pub fn dir_lister(&self) -> Option<Rc<DirectoryLister>> {
        self.lister.borrow().clone()
    }
    pub fn row_count(&self) -> usize {
        self.rows.borrow().len()
    }
    pub fn item_for_row(&self, row: usize) -> Option<FileItem> {
        self.rows.borrow().get(row).cloned()
    }
    pub fn row_for_url(&self, url: &Url) -> Option<usize> {
        if self.index.borrow().is_none() {
            self.index.replace(Some(
                self.rows
                    .borrow()
                    .iter()
                    .enumerate()
                    .map(|(i, x)| (x.url().clone(), i))
                    .collect(),
            ));
        }
        self.index
            .borrow()
            .as_ref()
            .and_then(|idx| idx.get(url).copied())
    }
    pub fn rename(
        self: &Rc<Self>,
        controller: &crate::task::TaskController,
        row: usize,
        n: &OsStr,
    ) -> io::Result<Option<Rc<crate::task::Task>>> {
        let Some((s, d)) = self.rename_destination(row, n)? else {
            return Ok(None);
        };
        let task = controller.rename(s, d);
        let weak = Rc::downgrade(self);
        let t = Rc::downgrade(&task);
        task.when_finished(move |r| {
            if r.error.is_some()
                && let (Some(model), Some(t)) = (weak.upgrade(), t.upgrade())
            {
                model.error.emit(t.error_string())
            }
        });
        Ok(Some(task))
    }
    pub fn rename_destination(&self, row: usize, n: &OsStr) -> io::Result<Option<(Url, Url)>> {
        valid_name(n)?;
        let Some(i) = self.item_for_row(row) else {
            return Ok(None);
        };
        if !i.url().is_local_file() {
            return Ok(None);
        }
        let d = i.url().folder().child(n)?;
        Ok(Some((i.url().clone(), d)))
    }
    fn sync(&self) {
        let token = self.revision.get().wrapping_add(1);
        self.revision.set(token);
        let Some(l) = self.lister.borrow().clone() else {
            return;
        };
        let incoming = l.items();
        let positions: HashMap<_, _> = incoming
            .iter()
            .enumerate()
            .map(|(i, x)| (x.url(), i))
            .collect();
        let n = self.row_count();
        let mut end = n;
        while end > 0 {
            let mut first = end;
            {
                let rows = self.rows.borrow();
                while first > 0 && !positions.contains_key(rows[first - 1].url()) {
                    first -= 1;
                }
            }
            if first < end {
                self.rows.borrow_mut().drain(first..end);
                self.index.take();
                self.rows_removed.emit((first, end - first));
                if self.revision.get() != token {
                    return;
                }
            }
            end = first.saturating_sub(1);
        }
        let mut used = HashSet::new();
        let mut changed = Vec::new();
        {
            let mut rows = self.rows.borrow_mut();
            for (row, x) in rows.iter_mut().enumerate() {
                let pos = positions[x.url()];
                let next = &incoming[pos];
                if !x.same_stat(next)
                    || x.display_name != next.display_name
                    || x.target_url != next.target_url
                    || x.icon != next.icon
                    || x.original_path != next.original_path
                    || x.deletion_time != next.deletion_time
                    || x.mime_type() != next.mime_type()
                {
                    changed.push(row)
                }
                *x = next.clone();
                used.insert(pos);
            }
        }
        let n = self.row_count();
        let mut rows = changed.into_iter().peekable();
        while let Some(first) = rows.next() {
            let mut last = first;
            while rows.peek() == Some(&(last + 1)) {
                last = rows.next().unwrap()
            }
            self.data_changed.emit((first, last));
            if self.revision.get() != token {
                return;
            }
        }
        let mut extra: Vec<_> = incoming
            .iter()
            .enumerate()
            .filter(|(i, _)| !used.contains(i))
            .map(|(_, x)| x.clone())
            .collect();
        let count = extra.len();
        if count > 0 {
            self.rows.borrow_mut().append(&mut extra);
            self.index.take();
            self.rows_inserted.emit((n, count))
        }
    }
}
