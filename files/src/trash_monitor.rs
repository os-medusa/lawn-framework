// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Asynchronously observes all eligible trash directories, including ones
//! created after startup. Only the named child of a mount/parent is watched.
use crate::{model::FileWatcher, trash::TrashStore};
use lawn_toolkit::base::{
    event_loop::EventLoop,
    signal::{Signal, Subscription},
    thread_pool::{Job, ThreadPool},
    timer::Timer,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};
pub struct TrashMonitor {
    ev: Rc<EventLoop>,
    weak: Weak<Self>,
    store: TrashStore,
    watch: Rc<FileWatcher>,
    sub: RefCell<Option<Subscription>>,
    debounce: Rc<Timer>,
    retry: Rc<Timer>,
    job: RefCell<Option<Job>>,
    running: Cell<bool>,
    again: Cell<bool>,
    delay: Cell<u64>,
    empty: Cell<bool>,
    pub empty_changed: Signal<()>,
}
impl TrashMonitor {
    pub fn new(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::with_store(ev, TrashStore::system())
    }
    pub fn with_store(ev: &Rc<EventLoop>, store: TrashStore) -> Rc<Self> {
        let m = Rc::new_cyclic(|weak| Self {
            ev: ev.clone(),
            weak: weak.clone(),
            store,
            watch: FileWatcher::new(ev),
            sub: Default::default(),
            debounce: Timer::new(ev),
            retry: Timer::new(ev),
            job: Default::default(),
            running: Default::default(),
            again: Default::default(),
            delay: Cell::new(2),
            empty: true.into(),
            empty_changed: Default::default(),
        });
        m.debounce.set_single_shot(true);
        m.retry.set_single_shot(true);
        for timer in [&m.debounce, &m.retry] {
            let w = m.weak.clone();
            timer.on_timeout(move |_| {
                if let Some(m) = w.upgrade() {
                    m.refresh()
                }
            })
        }
        let w = m.weak.clone();
        m.sub.replace(Some(m.watch.changed.connect(move |()| {
            if let Some(m) = w.upgrade() {
                let _ = m.debounce.start_with(Duration::from_millis(40));
            }
        })));
        m.refresh();
        m
    }
    pub fn is_empty(&self) -> bool {
        self.empty.get()
    }
    pub fn refresh(&self) {
        if self.running.replace(true) {
            self.again.set(true);
            return;
        }
        let s = self.store.clone();
        let w = self.weak.clone();
        let job = ThreadPool::global().run(
            &self.ev,
            move || {
                let (p, e) = s.watch_plan()?;
                let mut empty = true;
                for path in &p {
                    if std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_some()) {
                        empty = false;
                        break;
                    }
                }
                Ok::<_, std::io::Error>((p, e, empty))
            },
            move |result| {
                let Some(m) = w.upgrade() else { return };
                m.running.set(false);
                let mut watched = false;
                if let Ok((p, e, empty)) = result {
                    watched = m.watch.watch(&p, &e);
                    if m.store.is_system_mounts() {
                        m.watch.watch_mount_table()
                    }
                    if m.empty.replace(empty) != empty {
                        m.empty_changed.emit(())
                    }
                }
                if watched {
                    m.retry.stop();
                    m.delay.set(2)
                } else {
                    let d = m.delay.get();
                    let _ = m.retry.start_with(Duration::from_secs(d));
                    m.delay.set((d * 2).min(60));
                }
                if m.again.replace(false) {
                    m.refresh()
                }
            },
        );
        self.job.replace(Some(job));
    }
}
