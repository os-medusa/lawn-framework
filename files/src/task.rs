// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! Task requests, cancelable workers and per-controller undo history.
use crate::{
    FileSystemUrl, Url,
    applications_folder::ApplicationsFolder,
    listing::{FileEnumerator, can_move_standard_folder_to, standard_folder_icon_name},
    operations::{ConflictPolicy, LocalFileSystem, OperationContext},
    trash::TrashStore,
    url::errno,
};
use lawn_toolkit::base::{
    event_loop::EventLoop,
    signal::{Signal, Subscription},
    timer::Timer,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    ffi::OsString,
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Operation {
    #[default]
    Copy,
    Move,
    Link,
    Delete,
    Mkdir,
    Rename,
    Trash,
    Restore,
    EmptyTrash,
    Size,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskRequest {
    pub operation: Operation,
    pub sources: Vec<Url>,
    pub destination: Url,
    pub conflict: ConflictPolicy,
    pub targets: Vec<Url>,
}
impl Default for TaskRequest {
    fn default() -> Self {
        Self {
            operation: Operation::Copy,
            sources: vec![],
            destination: Url::default(),
            conflict: ConflictPolicy::Fail,
            targets: vec![],
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskError {
    pub code: i32,
    pub path: PathBuf,
    pub message: String,
}
impl TaskError {
    fn io(e: io::Error, path: PathBuf) -> Self {
        Self {
            code: e.raw_os_error().unwrap_or(libc::EIO),
            path,
            message: e.to_string(),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskResult {
    pub error: Option<TaskError>,
    pub outputs: Vec<Url>,
    pub output_sources: Vec<Url>,
    pub completed_sources: Vec<Url>,
    pub merged: bool,
    pub bytes: u64,
    pub files: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskProgress {
    pub preparing: bool,
    pub totals_known: bool,
    pub processed_bytes: u64,
    pub total_bytes: u64,
    pub processed_items: u64,
    pub total_items: u64,
    pub elapsed_ms: u64,
    pub current_path: PathBuf,
}
impl Default for TaskProgress {
    fn default() -> Self {
        Self {
            preparing: true,
            totals_known: false,
            processed_bytes: 0,
            total_bytes: 0,
            processed_items: 0,
            total_items: 0,
            elapsed_ms: 0,
            current_path: PathBuf::new(),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Queued,
    Running,
    Succeeded,
    Failed,
    Canceled,
}
impl State {
    pub fn finished(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Canceled)
    }
}
enum WaitKind {
    Conflict,
    Authorization,
}
enum Answer {
    Conflict(ConflictPolicy),
    Authorization(bool),
}
#[derive(Default)]
struct Waiting {
    serial: u64,
    pending: Option<(u64, WaitKind)>,
    dispatched: bool,
    answer: Option<Answer>,
    all: Option<ConflictPolicy>,
}
enum Event {
    Progress(TaskProgress),
    LegacyProgress(u64, u64),
    Conflict(u64, PathBuf, PathBuf),
    Authorization(u64, PathBuf),
    Done(TaskResult),
}
#[derive(Default)]
struct WorkerShared {
    cancel: Arc<AtomicBool>,
    wait: Mutex<Waiting>,
    wake: Condvar,
    events: Mutex<VecDeque<Event>>,
}
impl WorkerShared {
    fn publish(&self, ev: Event) {
        let mut queue = self.events.lock().unwrap();
        queue.push_back(ev);
    }
    fn canceled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
        let mut wait = self.wait.lock().unwrap();
        wait.pending.take();
        self.wake.notify_all()
    }
    fn conflict(&self, source: &Path, destination: &Path) -> ConflictPolicy {
        let mut w = self.wait.lock().unwrap();
        if self.canceled() {
            return ConflictPolicy::Fail;
        }
        if let Some(policy) = w.all {
            return policy;
        }
        w.serial = w.serial.checked_add(1).expect("task conflict id exhausted");
        let id = w.serial;
        w.pending = Some((id, WaitKind::Conflict));
        w.answer = None;
        w.dispatched = false;
        self.publish(Event::Conflict(id, source.into(), destination.into()));
        w = self
            .wake
            .wait_while(w, |w| w.answer.is_none() && !self.canceled())
            .unwrap();
        w.pending.take();
        match w.answer.take() {
            Some(Answer::Conflict(policy)) => policy,
            _ => ConflictPolicy::Fail,
        }
    }
    fn authorize(&self, path: &Path) -> bool {
        let mut w = self.wait.lock().unwrap();
        if self.canceled() {
            return false;
        }
        w.serial = w.serial.checked_add(1).expect("task request id exhausted");
        let id = w.serial;
        w.pending = Some((id, WaitKind::Authorization));
        w.answer = None;
        w.dispatched = false;
        self.publish(Event::Authorization(id, path.into()));
        w = self
            .wake
            .wait_while(w, |w| w.answer.is_none() && !self.canceled())
            .unwrap();
        w.pending.take();
        matches!(w.answer.take(), Some(Answer::Authorization(true))) && !self.canceled()
    }
}
/// One filesystem operation runs on its own thread. Signals and callbacks run
/// on the creating toolkit event loop; Drop cancels and joins even when waiting
/// for a conflict answer.
pub struct Task {
    request: TaskRequest,
    store: TrashStore,
    helper: ApplicationsFolder,
    weak: Weak<Self>,
    timer: Rc<Timer>,
    shared: Arc<WorkerShared>,
    worker: RefCell<Option<JoinHandle<()>>>,
    state: Cell<State>,
    outcome: RefCell<TaskResult>,
    info: RefCell<TaskProgress>,
    callbacks: RefCell<Vec<Subscription>>,
    pub progress: Signal<(u64, u64)>,
    pub progress_info_changed: Signal<()>,
    pub conflict_requested: Signal<(u64, PathBuf, PathBuf)>,
    pub authorization_requested: Signal<(u64, PathBuf)>,
    pub state_changed: Signal<State>,
    pub finished: Signal<TaskResult>,
}
impl Task {
    pub fn new(ev: &Rc<EventLoop>, request: TaskRequest) -> Rc<Self> {
        Self::with_store(ev, request, TrashStore::system())
    }
    pub fn with_store(ev: &Rc<EventLoop>, request: TaskRequest, store: TrashStore) -> Rc<Self> {
        Self::with_store_and_helper(ev, request, store, ApplicationsFolder::default())
    }
    pub fn with_store_and_helper(
        ev: &Rc<EventLoop>,
        request: TaskRequest,
        store: TrashStore,
        helper: ApplicationsFolder,
    ) -> Rc<Self> {
        let t = Rc::new_cyclic(|w| Self {
            request,
            store,
            helper,
            weak: w.clone(),
            timer: Timer::new(ev),
            shared: Default::default(),
            worker: Default::default(),
            state: Default::default(),
            outcome: Default::default(),
            info: Default::default(),
            callbacks: Default::default(),
            progress: Default::default(),
            progress_info_changed: Default::default(),
            conflict_requested: Default::default(),
            authorization_requested: Default::default(),
            state_changed: Default::default(),
            finished: Default::default(),
        });
        let weak = t.weak.clone();
        t.timer.on_timeout(move |_| {
            if let Some(t) = weak.upgrade() {
                t.dispatch()
            }
        });
        t
    }
    pub fn request(&self) -> &TaskRequest {
        &self.request
    }
    pub fn outcome(&self) -> TaskResult {
        self.outcome.borrow().clone()
    }
    pub fn state(&self) -> State {
        self.state.get()
    }
    pub fn progress_info(&self) -> TaskProgress {
        self.info.borrow().clone()
    }
    pub fn error(&self) -> i32 {
        self.outcome.borrow().error.as_ref().map_or(0, |e| e.code)
    }
    pub fn error_string(&self) -> String {
        self.outcome
            .borrow()
            .error
            .as_ref()
            .map_or(String::new(), |e| {
                if e.path.as_os_str().is_empty() {
                    e.message.clone()
                } else {
                    lawn_toolkit::base::i18n::format(
                        &lawn_framework_common::tr("{path}: {error}"),
                        &[("path", &e.path.to_string_lossy()), ("error", &e.message)],
                    )
                }
            })
    }
    pub fn was_canceled(&self) -> bool {
        self.state() == State::Canceled
    }
    pub fn formatted_size(&self, bytes: u64) -> String {
        use lawn_toolkit::base::locale::{DataSizeFormat, Locale};
        Locale::system().formatted_data_size(
            i64::try_from(bytes).unwrap_or(i64::MAX),
            1,
            DataSizeFormat::Si,
        )
    }
    pub fn source_count(&self) -> usize {
        self.request.sources.len()
    }
    pub fn source_name(&self) -> OsString {
        self.request
            .sources
            .first()
            .map(|u| u.file_name().into())
            .unwrap_or_default()
    }
    pub fn destination_name(&self) -> OsString {
        let u = self.request.destination.stripped_trailing_slash();
        if u.file_name().is_empty() {
            u.path().into()
        } else {
            u.file_name().into()
        }
    }
    pub fn operation_name(&self) -> &'static str {
        match self.request.operation {
            Operation::Copy => "copy",
            Operation::Move => "move",
            Operation::Link => "link",
            Operation::Delete => "delete",
            Operation::Mkdir => "mkdir",
            Operation::Rename => "rename",
            Operation::Trash => "trash",
            Operation::Restore => "restore",
            Operation::EmptyTrash => "emptyTrash",
            Operation::Size => "size",
        }
    }
    pub fn cancel(&self) {
        self.shared.cancel()
    }
    pub fn resolve_conflict(&self, id: u64, policy: ConflictPolicy, apply_to_all: bool) -> bool {
        if id == 0 || policy == ConflictPolicy::Ask || self.shared.canceled() {
            return false;
        }
        let mut wait = self.shared.wait.lock().unwrap();
        if !wait.dispatched {
            return false;
        }
        if !matches!(wait.pending,Some((pending,WaitKind::Conflict)) if pending==id) {
            return false;
        }
        wait.pending.take();
        wait.answer = Some(Answer::Conflict(policy));
        if apply_to_all {
            wait.all = Some(policy)
        }
        self.shared.wake.notify_all();
        true
    }
    pub fn answer_authorization(&self, id: u64, allowed: bool) -> bool {
        if id == 0 || self.shared.canceled() {
            return false;
        }
        let mut wait = self.shared.wait.lock().unwrap();
        if !wait.dispatched {
            return false;
        }
        if !matches!(wait.pending,Some((pending,WaitKind::Authorization)) if pending==id) {
            return false;
        }
        wait.pending.take();
        wait.answer = Some(Answer::Authorization(allowed));
        self.shared.wake.notify_all();
        true
    }
    pub fn when_finished(&self, callback: impl Fn(TaskResult) + 'static) {
        if self.state().finished() {
            callback(self.outcome())
        } else {
            self.callbacks
                .borrow_mut()
                .push(self.finished.connect(callback));
        }
    }
    pub fn start(&self) {
        if self.state() != State::Queued {
            return;
        }
        self.state.set(State::Running);
        // Install delivery before starting the worker; no operation starts when
        // its creating event loop has already been destroyed.
        if let Err(e) = self.timer.start_with(Duration::from_millis(10)) {
            self.finish(TaskResult {
                error: Some(TaskError::io(e, PathBuf::new())),
                ..Default::default()
            });
            return;
        }
        let request = self.request.clone();
        let store = self.store.clone();
        let helper = self.helper.clone();
        let shared = self.shared.clone();
        self.state_changed.emit(State::Running);
        match thread::Builder::new()
            .name("lawn-file-task".into())
            .spawn(move || {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    execute(&request, &store, &helper, &shared)
                }))
                .unwrap_or_else(|_| TaskResult {
                    error: Some(TaskError::io(
                        io::Error::other("filesystem worker panicked"),
                        PathBuf::new(),
                    )),
                    ..Default::default()
                });
                shared.publish(Event::Done(outcome));
            }) {
            Ok(join) => {
                self.worker.replace(Some(join));
            }
            Err(e) => self.finish(TaskResult {
                error: Some(TaskError::io(e, PathBuf::new())),
                ..Default::default()
            }),
        }
    }
    fn dispatch(&self) {
        let mut events = std::mem::take(&mut *self.shared.events.lock().unwrap());
        while let Some(event) = events.pop_front() {
            match event {
                Event::Progress(info) => {
                    self.info.replace(info);
                    self.progress_info_changed.emit(());
                }
                Event::LegacyProgress(b, n) => self.progress.emit((b, n)),
                Event::Conflict(id, s, d) => {
                    if self.shared.canceled() {
                        continue;
                    }
                    self.shared.wait.lock().unwrap().dispatched = true;
                    if self.conflict_requested.is_empty() {
                        self.resolve_conflict(id, ConflictPolicy::Fail, false);
                    } else {
                        self.conflict_requested.emit((id, s, d));
                    }
                }
                Event::Authorization(id, p) => {
                    if self.shared.canceled() {
                        continue;
                    }
                    self.shared.wait.lock().unwrap().dispatched = true;
                    if self.authorization_requested.is_empty() {
                        self.answer_authorization(id, false);
                    } else {
                        self.authorization_requested.emit((id, p));
                    }
                }
                Event::Done(done) => {
                    self.finish(done);
                    break;
                }
            }
        }
    }
    fn finish(&self, outcome: TaskResult) {
        self.timer.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let state = match outcome.error.as_ref().map(|e| e.code) {
            Some(libc::ECANCELED) => State::Canceled,
            Some(_) => State::Failed,
            None => State::Succeeded,
        };
        let counts = (outcome.bytes, outcome.files);
        self.outcome.replace(outcome.clone());
        self.state.set(state);
        self.progress.emit(counts);
        self.state_changed.emit(state);
        self.finished.emit(outcome);
        self.callbacks.borrow_mut().clear();
    }
}
impl Drop for Task {
    fn drop(&mut self) {
        self.shared.cancel();
        if let Some(worker) = self.worker.get_mut().take() {
            let _ = worker.join();
        }
    }
}

struct Tracker<'a> {
    shared: &'a WorkerShared,
    info: RefCell<TaskProgress>,
    started: Cell<Option<Instant>>,
    paused: Cell<Duration>,
    reported: Cell<Option<Instant>>,
    legacy_reported: Cell<Option<Instant>>,
    last_path: RefCell<PathBuf>,
    anchor: Cell<(u64, u64, u64, u64)>,
}
impl Tracker<'_> {
    fn report(&self, force: bool) {
        let now = Instant::now();
        if !force
            && self
                .reported
                .get()
                .is_some_and(|last| now.duration_since(last) < Duration::from_millis(40))
        {
            return;
        }
        self.reported.set(Some(now));
        let mut p = self.info.borrow_mut();
        p.elapsed_ms = self.started.get().map_or(0, |s| {
            now.duration_since(s)
                .saturating_sub(self.paused.get())
                .as_millis() as u64
        });
        self.shared.publish(Event::Progress(p.clone()));
    }
    fn item(&self, path: &Path) {
        self.last_path.replace(path.into());
        self.info.borrow_mut().current_path = path.into();
        self.report(self.started.get().is_none() && self.reported.get().is_none());
    }
    fn progress(&self, bytes: u64, items: u64) {
        let mut p = self.info.borrow_mut();
        let (cb, ci, sb, si) = self.anchor.get();
        let (b, n) = if p.totals_known {
            (
                cb.saturating_add(bytes.saturating_sub(sb))
                    .min(p.total_bytes),
                ci.saturating_add(items.saturating_sub(si))
                    .min(p.total_items),
            )
        } else {
            (bytes, items)
        };
        p.processed_bytes = p.processed_bytes.max(b);
        p.processed_items = p.processed_items.max(n);
        drop(p);
        self.report(false);
        let now = Instant::now();
        if self
            .legacy_reported
            .get()
            .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(40))
        {
            self.legacy_reported.set(Some(now));
            self.shared.publish(Event::LegacyProgress(bytes, items));
        }
    }
    fn waiting<T>(&self, fun: impl FnOnce() -> T) -> T {
        let before = Instant::now();
        let out = fun();
        if self.started.get().is_some() {
            self.paused.set(self.paused.get() + before.elapsed())
        }
        out
    }
}
fn local(url: &Url) -> io::Result<PathBuf> {
    if !url.is_local_file() {
        return Err(errno(libc::ENOTSUP));
    }
    FileSystemUrl::new(url.clone())?.local_path()
}
fn check_space(required: u64, available: u64) -> io::Result<()> {
    if required > available {
        Err(errno(libc::ENOSPC))
    } else {
        Ok(())
    }
}
fn available(path: &Path) -> Option<u64> {
    let p = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    if unsafe { libc::statvfs(p.as_ptr(), st.as_mut_ptr()) } != 0 {
        return None;
    }
    let s = unsafe { st.assume_init() };
    s.f_bavail.checked_mul(s.f_frsize)
}
fn takes_space(source: &Path, destination: &Path, is_move: bool) -> bool {
    let (Ok(a), Ok(b)) = (fs::symlink_metadata(source), fs::metadata(destination)) else {
        return false;
    };
    if is_move && a.dev() == b.dev() {
        return false;
    }
    let fs_type = |p: &Path| -> Option<libc::c_long> {
        let s = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
        let mut st = std::mem::MaybeUninit::<libc::statfs>::uninit();
        if unsafe { libc::statfs(s.as_ptr(), st.as_mut_ptr()) } == 0 {
            Some(unsafe { st.assume_init() }.f_type)
        } else {
            None
        }
    };
    match (fs_type(source), fs_type(destination)) {
        (Some(a), Some(b)) => a != b || !matches!(b as u64, 0x9123683e | 0x58465342 | 0xca451a4e),
        _ => false,
    }
}
fn execute(
    request: &TaskRequest,
    store: &TrashStore,
    helper: &ApplicationsFolder,
    shared: &WorkerShared,
) -> TaskResult {
    execute_with_space(request, store, helper, shared, takes_space, available)
}
fn execute_with_space(
    request: &TaskRequest,
    store: &TrashStore,
    helper: &ApplicationsFolder,
    shared: &WorkerShared,
    space_needed: impl Fn(&Path, &Path, bool) -> bool,
    free_space: impl Fn(&Path) -> Option<u64>,
) -> TaskResult {
    let t = Tracker {
        shared,
        info: Default::default(),
        started: Default::default(),
        paused: Cell::new(Duration::ZERO),
        reported: Default::default(),
        legacy_reported: Default::default(),
        last_path: Default::default(),
        anchor: Cell::new((0, 0, 0, 0)),
    };
    let item = |p: &Path| t.item(p);
    let progress = |b, n| t.progress(b, n);
    let conflict = |a: &Path, b: &Path| t.waiting(|| shared.conflict(a, b));
    let authorize = |path: &Path| t.waiting(|| shared.authorize(path));
    let mut ctx = OperationContext {
        canceled: shared.cancel.clone(),
        current_item: Some(&item),
        progress: Some(&progress),
        conflict: Some(&conflict),
        authorize: Some(&authorize),
        applications_folder: Some(helper),
        ..Default::default()
    };
    let mut result = TaskResult::default();
    let mut run = || -> io::Result<()> {
        ctx.checkpoint(None)?;
        let op = request.operation;
        if !request.targets.is_empty() && request.targets.len() != request.sources.len() {
            return Err(errno(libc::EINVAL));
        }
        let destination_of = |i: usize| {
            if request.targets.is_empty() {
                request.destination.clone()
            } else {
                request.targets[i].folder()
            }
        };
        if matches!(
            op,
            Operation::Move | Operation::Rename | Operation::Trash | Operation::Delete
        ) {
            for (i, u) in request.sources.iter().enumerate() {
                if u.to_local_file()
                    .is_some_and(|p| standard_folder_icon_name(&p).is_some())
                    && !(op == Operation::Move
                        && can_move_standard_folder_to(u, &destination_of(i)))
                {
                    t.last_path.replace(store.local_path(u)?);
                    return Err(errno(libc::EPERM));
                }
            }
        }
        let sources = if op == Operation::EmptyTrash {
            store
                .list(true, &ctx)?
                .iter()
                .map(|i| i.url().clone())
                .collect::<Vec<_>>()
        } else {
            request.sources.clone()
        };
        t.info.borrow_mut().totals_known = op != Operation::Size;
        let mut weights = Vec::new();
        let mut required = 0u64;
        if op != Operation::Size {
            for u in &sources {
                t.last_path.replace(u.path().into());
                let held = store.pinned_path(u)?;
                let p = held.as_path();
                let mut scan = OperationContext {
                    canceled: shared.cancel.clone(),
                    current_item: Some(&item),
                    ..Default::default()
                };
                if matches!(op, Operation::Rename | Operation::Link) {
                    scan.files = 1
                } else {
                    match FileEnumerator::size(p, &mut scan) {
                        Ok(_) => {}
                        Err(e) if e.raw_os_error() == Some(libc::ECANCELED) => return Err(e),
                        Err(_) => t.info.borrow_mut().totals_known = false,
                    }
                    if matches!(op, Operation::Copy | Operation::Move) && request.targets.is_empty()
                    {
                        let d = local(&request.destination)?;
                        if space_needed(p, &d, op == Operation::Move) {
                            required = required.saturating_add(scan.allocated)
                        }
                    }
                }
                weights.push((scan.bytes, scan.files));
                let mut info = t.info.borrow_mut();
                info.total_bytes = info.total_bytes.saturating_add(scan.bytes);
                info.total_items = info.total_items.saturating_add(scan.files);
            }
        }
        if t.info.borrow().totals_known && required > 0 {
            let d = local(&request.destination)?;
            if let Some(free) = free_space(&d) {
                t.last_path.replace(d);
                check_space(required, free)?
            }
        }
        if op == Operation::Mkdir {
            t.info.borrow_mut().total_items = 1
        }
        t.info.borrow_mut().preparing = false;
        t.started.set(Some(Instant::now()));
        t.report(true);
        if op == Operation::Mkdir {
            let d = local(&request.destination)?;
            t.item(&d);
            ctx.checkpoint(Some(&d))?;
            LocalFileSystem::mkdir(&d)?;
            result.outputs.push(request.destination.clone());
            ctx.files += 1;
        } else if op == Operation::EmptyTrash {
            store.empty(&mut ctx)?;
        } else {
            let (mut credit_b, mut credit_i) = (0u64, 0u64);
            for (i, url) in request.sources.iter().enumerate() {
                t.anchor.set((credit_b, credit_i, ctx.bytes, ctx.files));
                let held = store.pinned_path(url)?;
                let source = held.as_path();
                ctx.checkpoint(Some(held.display_path()))?;
                let output = match op {
                    Operation::Copy | Operation::Move | Operation::Link | Operation::Rename => {
                        let target = if !request.targets.is_empty() {
                            local(&request.targets[i])?
                        } else if op == Operation::Rename {
                            local(&request.destination)?
                        } else {
                            local(&request.destination)?.join(url.file_name())
                        };
                        if !url.is_local_file() && op != Operation::Copy {
                            return Err(errno(libc::ENOTSUP));
                        }
                        t.item(&target);
                        match op {
                            Operation::Copy => {
                                LocalFileSystem::copy(source, &target, request.conflict, &mut ctx)
                            }
                            Operation::Link => {
                                LocalFileSystem::link(source, &target, request.conflict, &mut ctx)
                            }
                            _ => LocalFileSystem::move_file(
                                source,
                                &target,
                                request.conflict,
                                &mut ctx,
                            ),
                        }?
                        .map(Url::from_local_file)
                    }
                    Operation::Delete => {
                        if url.scheme() == "trash" {
                            store.remove(url, &mut ctx)?
                        } else {
                            LocalFileSystem::remove(source, &mut ctx)?
                        }
                        None
                    }
                    Operation::Trash => Some(store.trash(url, &mut ctx)?),
                    Operation::Restore => store.restore(url, request.conflict, &mut ctx)?,
                    Operation::Size => {
                        FileEnumerator::size(source, &mut ctx)?;
                        None
                    }
                    _ => None,
                };
                result.completed_sources.push(url.clone());
                if let Some(output) = output {
                    result.outputs.push(output);
                    result.output_sources.push(url.clone());
                }
                if let Some(&(b, n)) = weights.get(i) {
                    credit_b = credit_b.saturating_add(b);
                    credit_i = credit_i.saturating_add(n);
                    if t.info.borrow().totals_known {
                        let mut p = t.info.borrow_mut();
                        p.processed_bytes = credit_b;
                        p.processed_items = credit_i;
                    }
                }
                t.report(true);
            }
        }
        Ok(())
    };
    let failed = run().err();
    result.error = failed.map(|e| TaskError::io(e, t.last_path.borrow().clone()));
    result.bytes = ctx.bytes;
    result.files = ctx.files;
    result.merged = ctx.merged;
    if result.error.is_none() {
        let mut p = t.info.borrow_mut();
        if p.totals_known {
            p.processed_bytes = p.total_bytes;
            p.processed_items = p.total_items
        }
    }
    t.report(true);
    result
}

#[derive(Clone, Copy)]
enum History {
    Fresh,
    Undo,
    Redo,
}
const MAX_HISTORY: usize = 50;
fn inverse(request: &TaskRequest, outcome: &TaskResult) -> Option<TaskRequest> {
    if outcome.outputs.is_empty() || outcome.merged {
        return None;
    }
    let (operation, conflict, targets) = match request.operation {
        Operation::Copy | Operation::Link | Operation::Mkdir | Operation::Restore => {
            (Operation::Trash, ConflictPolicy::Fail, vec![])
        }
        Operation::Trash => (Operation::Restore, ConflictPolicy::Ask, vec![]),
        Operation::Move | Operation::Rename
            if outcome.output_sources.len() == outcome.outputs.len()
                && outcome.output_sources.iter().all(Url::is_local_file) =>
        {
            (
                Operation::Move,
                ConflictPolicy::Ask,
                outcome.output_sources.clone(),
            )
        }
        _ => return None,
    };
    Some(TaskRequest {
        operation,
        sources: outcome.outputs.clone(),
        conflict,
        targets,
        ..Default::default()
    })
}
#[derive(Default)]
struct HistoryState {
    undo: Vec<TaskRequest>,
    redo: Vec<TaskRequest>,
}
impl HistoryState {
    fn push(stack: &mut Vec<TaskRequest>, r: TaskRequest) {
        stack.push(r);
        if stack.len() > MAX_HISTORY {
            stack.remove(0);
        }
    }
    fn record(&mut self, kind: History, request: &TaskRequest, outcome: &TaskResult) -> bool {
        let mut changed = false;
        if let Some(back) = inverse(request, outcome) {
            Self::push(
                if matches!(kind, History::Undo) {
                    &mut self.redo
                } else {
                    &mut self.undo
                },
                back,
            );
            changed = true
        }
        if !matches!(kind, History::Fresh)
            && outcome
                .error
                .as_ref()
                .is_some_and(|e| e.code == libc::ECANCELED)
        {
            let mut remaining = request.clone();
            for src in &outcome.completed_sources {
                if let Some(i) = remaining.sources.iter().position(|s| s == src) {
                    remaining.sources.remove(i);
                    if i < remaining.targets.len() {
                        remaining.targets.remove(i);
                    }
                }
            }
            if !remaining.sources.is_empty() {
                Self::push(
                    if matches!(kind, History::Undo) {
                        &mut self.undo
                    } else {
                        &mut self.redo
                    },
                    remaining,
                );
                changed = true
            }
        }
        if request.operation == Operation::EmptyTrash && outcome.error.is_none() {
            let prev = self.undo.len() + self.redo.len();
            self.undo.retain(|r| r.operation != Operation::Restore);
            self.redo.retain(|r| r.operation != Operation::Restore);
            changed |= prev != self.undo.len() + self.redo.len();
        }
        changed
    }
}
pub struct TaskController {
    ev: Rc<EventLoop>,
    store: TrashStore,
    helper: ApplicationsFolder,
    weak: Weak<Self>,
    serial: Cell<u64>,
    history: RefCell<HistoryState>,
    active: RefCell<BTreeMap<u64, (Rc<Task>, Subscription)>>,
    pub task_added: Signal<Rc<Task>>,
    pub task_finished: Signal<Rc<Task>>,
    pub history_changed: Signal<()>,
}
thread_local! {static CONTROLLER:RefCell<Option<Rc<TaskController>>>=const{RefCell::new(None)};}
impl TaskController {
    pub fn new(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::with_store(ev, TrashStore::system())
    }
    pub fn with_store(ev: &Rc<EventLoop>, store: TrashStore) -> Rc<Self> {
        Self::with_store_and_helper(ev, store, ApplicationsFolder::default())
    }
    pub fn with_store_and_helper(
        ev: &Rc<EventLoop>,
        store: TrashStore,
        helper: ApplicationsFolder,
    ) -> Rc<Self> {
        Rc::new_cyclic(|w| Self {
            ev: ev.clone(),
            store,
            helper,
            weak: w.clone(),
            serial: Cell::new(0),
            history: Default::default(),
            active: Default::default(),
            task_added: Default::default(),
            task_finished: Default::default(),
            history_changed: Default::default(),
        })
    }
    pub fn instance(ev: &Rc<EventLoop>) -> Rc<Self> {
        CONTROLLER.with(|v| {
            if let Some(c) = v
                .borrow()
                .as_ref()
                .filter(|c| Rc::ptr_eq(&c.ev, ev))
                .cloned()
            {
                return c;
            }
            let c = Self::new(ev);
            v.replace(Some(c.clone()));
            c
        })
    }
    pub fn is_undo_available(&self) -> bool {
        !self.history.borrow().undo.is_empty()
    }
    pub fn is_redo_available(&self) -> bool {
        !self.history.borrow().redo.is_empty()
    }
    pub fn submit(&self, request: TaskRequest) -> Rc<Task> {
        self.queue(request, History::Fresh)
    }
    pub fn undo(&self) -> Option<Rc<Task>> {
        let req = self.history.borrow_mut().undo.pop()?;
        self.history_changed.emit(());
        Some(self.queue(req, History::Undo))
    }
    pub fn redo(&self) -> Option<Rc<Task>> {
        let req = self.history.borrow_mut().redo.pop()?;
        self.history_changed.emit(());
        Some(self.queue(req, History::Redo))
    }
    fn queue(&self, request: TaskRequest, history: History) -> Rc<Task> {
        if matches!(history, History::Fresh) && self.is_redo_available() {
            self.history.borrow_mut().redo.clear();
            self.history_changed.emit(())
        }
        let task = Task::with_store_and_helper(
            &self.ev,
            request.clone(),
            self.store.clone(),
            self.helper.clone(),
        );
        let id = self
            .serial
            .get()
            .checked_add(1)
            .expect("task serial exhausted");
        self.serial.set(id);
        let weak = self.weak.clone();
        let w = Rc::downgrade(&task);
        let sub = task.finished.connect(move |outcome| {
            if let (Some(ctrl), Some(done)) = (weak.upgrade(), w.upgrade()) {
                let changed = ctrl
                    .history
                    .borrow_mut()
                    .record(history, &request, &outcome);
                if changed {
                    ctrl.history_changed.emit(())
                }
                ctrl.task_finished.emit(done);
                let w = ctrl.weak.clone();
                ctrl.ev.post(move |_| {
                    if let Some(c) = w.upgrade() {
                        c.active.borrow_mut().remove(&id);
                    }
                });
            }
        });
        self.active.borrow_mut().insert(id, (task.clone(), sub));
        self.task_added.emit(task.clone());
        let w = Rc::downgrade(&task);
        self.ev.post(move |_| {
            if let Some(t) = w.upgrade() {
                t.start()
            }
        });
        task
    }
    pub fn rename(&self, source: Url, destination: Url) -> Rc<Task> {
        self.submit(TaskRequest {
            operation: Operation::Rename,
            sources: vec![source],
            destination,
            conflict: ConflictPolicy::Ask,
            ..Default::default()
        })
    }
    pub fn copy(&self, sources: Vec<Url>, destination: Url) -> Rc<Task> {
        self.drop_files(sources, destination, DropAction::Copy)
    }
    pub fn move_files(&self, sources: Vec<Url>, destination: Url) -> Rc<Task> {
        self.drop_files(sources, destination, DropAction::Move)
    }
    pub fn mkdir(&self, destination: Url) -> Rc<Task> {
        self.submit(TaskRequest {
            operation: Operation::Mkdir,
            destination,
            ..Default::default()
        })
    }
    pub fn delete(&self, sources: Vec<Url>) -> Rc<Task> {
        self.submit(TaskRequest {
            operation: Operation::Delete,
            sources,
            ..Default::default()
        })
    }
    pub fn trash(&self, sources: Vec<Url>) -> Rc<Task> {
        self.submit(TaskRequest {
            operation: Operation::Trash,
            sources,
            ..Default::default()
        })
    }
    pub fn restore(&self, sources: Vec<Url>) -> Rc<Task> {
        self.submit(TaskRequest {
            operation: Operation::Restore,
            sources,
            conflict: ConflictPolicy::Ask,
            ..Default::default()
        })
    }
    pub fn empty_trash(&self) -> Rc<Task> {
        self.submit(TaskRequest {
            operation: Operation::EmptyTrash,
            ..Default::default()
        })
    }
    pub fn paste(&self, sources: Vec<Url>, cut: bool, destination: Url) -> Rc<Task> {
        self.drop_files(
            sources,
            destination,
            if cut {
                DropAction::Move
            } else {
                DropAction::Copy
            },
        )
    }
    pub fn drop_files(&self, sources: Vec<Url>, destination: Url, action: DropAction) -> Rc<Task> {
        self.submit(TaskRequest {
            operation: match action {
                DropAction::Copy => Operation::Copy,
                DropAction::Move => Operation::Move,
                DropAction::Link => Operation::Link,
            },
            sources,
            destination,
            conflict: ConflictPolicy::Ask,
            ..Default::default()
        })
    }
}
impl Drop for TaskController {
    fn drop(&mut self) {
        for (task, _) in self.active.get_mut().values() {
            task.cancel()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAction {
    Copy,
    Move,
    Link,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lower_bound_space_checks_without_allocating_disk() {
        assert_eq!(
            check_space(101, 100).unwrap_err().raw_os_error(),
            Some(libc::ENOSPC)
        );
        assert!(check_space(100, 100).is_ok());
    }
}

#[cfg(test)]
mod parity_tests {
    use super::*;
    #[test]
    fn copy_that_cannot_fit_fails_before_writing_but_sparse_fits() {
        use std::os::unix::fs::FileExt;
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        fs::write(p.join("mountinfo"), []).unwrap();
        fs::create_dir(p.join("target")).unwrap();
        let store = TrashStore::new(p.join("trash"), p.join("mountinfo"));
        let helper = ApplicationsFolder::with_connection(p.join("no-helper"), None);
        fs::write(p.join("full"), vec![1; 8192]).unwrap();
        let request = |n: &str| TaskRequest {
            operation: Operation::Copy,
            sources: vec![Url::from_local_file(p.join(n))],
            destination: Url::from_local_file(p.join("target")),
            ..Default::default()
        };
        let r = execute_with_space(
            &request("full"),
            &store,
            &helper,
            &WorkerShared::default(),
            |_, _, _| true,
            |_| Some(0),
        );
        assert_eq!(r.error.unwrap().code, libc::ENOSPC);
        assert_eq!(fs::read_dir(p.join("target")).unwrap().count(), 0);
        let path = p.join("sparse");
        let sparse = fs::File::create(&path).unwrap();
        let len = 8 * 1024 * 1024;
        sparse.set_len(len).unwrap();
        sparse.write_at(b"tail", len - 4).unwrap();
        let allocated = fs::metadata(&path).unwrap().blocks() * 512;
        assert!(
            allocated < len,
            "fixture filesystem must support sparse files"
        );
        let r = execute_with_space(
            &request("sparse"),
            &store,
            &helper,
            &WorkerShared::default(),
            |_, _, _| true,
            |_| Some(allocated),
        );
        assert!(r.error.is_none(), "{:?}", r.error);
        assert_eq!(fs::metadata(p.join("target/sparse")).unwrap().len(), len);
    }
    #[test]
    fn canceled_undo_keeps_only_remaining_sources_and_actual_redo_paths() {
        let u = |name: &str| Url::from_local_file(format!("/fixture/{name}"));
        let mut hist = HistoryState::default();
        let request = TaskRequest {
            operation: Operation::Move,
            sources: vec![u("a"), u("b")],
            targets: vec![u("1"), u("2")],
            ..Default::default()
        };
        let out = TaskResult {
            error: Some(TaskError {
                code: libc::ECANCELED,
                ..Default::default()
            }),
            completed_sources: vec![u("a")],
            output_sources: vec![u("a")],
            outputs: vec![u("1")],
            ..Default::default()
        };
        assert!(hist.record(History::Undo, &request, &out));
        assert_eq!(hist.undo[0].sources, [u("b")]);
        assert_eq!(hist.undo[0].targets, [u("2")]);
        assert_eq!(hist.redo[0].sources, [u("1")]);
        assert_eq!(hist.redo[0].targets, [u("a")]);
    }
}
