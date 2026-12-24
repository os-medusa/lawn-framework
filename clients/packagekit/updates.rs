// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::*;
use crate::delivery::{Registration, value};
use lawn_toolkit::base::{dbus::Slot, dbus_types::OwnedObjectPath, signal::Signal};
use std::cell::Cell;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UpdatesState {
    #[default]
    Unknown,
    Checking,
    UpToDate,
    Available,
    Updating,
    Error,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Downloading,
    Installing,
}

type Once = Box<dyn FnOnce(bool)>;
pub struct Availability {
    _reg: Registration<Self>,
    _slot: RefCell<Slot>,
    done: RefCell<Option<Once>>,
}
impl Availability {
    pub fn new(
        ev: &Rc<EventLoop>,
        bus: Option<Connection>,
        done: impl FnOnce(bool) + 'static,
    ) -> Rc<Self> {
        let m = Rc::new_cyclic(|w| Self {
            _reg: Registration::new(ev, w.clone()),
            _slot: Default::default(),
            done: RefCell::new(Some(Box::new(done))),
        });
        if let Some(b) = bus {
            let p = b.proxy(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
            );
            let to = m._reg.address();
            let _ = m._slot.replace(b.spawn(async move {
                let owner = p
                    .call::<_, bool>("NameHasOwner", &(SERVICE,))
                    .await
                    .unwrap_or(false);
                let answer = owner
                    || p.call::<_, Vec<String>>("ListActivatableNames", &())
                        .await
                        .unwrap_or_default()
                        .iter()
                        .any(|s| s == SERVICE);
                to.post(move |m| {
                    if let Some(f) = m.done.take() {
                        f(answer)
                    }
                });
            }));
        } else if let Some(f) = m.done.take() {
            f(false)
        }
        m
    }
}
pub struct Updates {
    ev: Rc<EventLoop>,
    bus: Option<Connection>,
    reg: Registration<Self>,
    me: std::rc::Weak<Self>,
    lookup: RefCell<Slot>,
    active: Current,
    state: Cell<UpdatesState>,
    background: Cell<bool>,
    packages: RefCell<Vec<Package>>,
    phase: Cell<Phase>,
    progress: Cell<i32>,
    allow: Cell<bool>,
    error: RefCell<String>,
    pub changed: Signal<()>,
    pub check_finished: Signal<bool>,
    pub installed: Signal<()>,
}
impl Updates {
    pub fn new(ev: &Rc<EventLoop>, bus: Option<Connection>) -> Rc<Self> {
        Rc::new_cyclic(|w| Self {
            ev: ev.clone(),
            bus,
            reg: Registration::new(ev, w.clone()),
            me: w.clone(),
            lookup: Default::default(),
            active: Default::default(),
            state: Default::default(),
            background: Default::default(),
            packages: Default::default(),
            phase: Default::default(),
            progress: Cell::new(-1),
            allow: Default::default(),
            error: Default::default(),
            changed: Default::default(),
            check_finished: Default::default(),
            installed: Default::default(),
        })
    }
    pub fn system(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::new(ev, Connection::system().ok())
    }
    pub fn state(&self) -> UpdatesState {
        self.state.get()
    }
    pub fn is_busy(&self) -> bool {
        matches!(
            self.state(),
            UpdatesState::Checking | UpdatesState::Updating
        )
    }
    pub fn is_checking_in_background(&self) -> bool {
        self.background.get()
    }
    pub fn packages(&self) -> Vec<Package> {
        self.packages.borrow().clone()
    }
    pub fn phase(&self) -> Phase {
        self.phase.get()
    }
    pub fn progress(&self) -> i32 {
        self.progress.get()
    }
    pub fn can_cancel(&self) -> bool {
        self.allow.get() && current(&self.active).is_some_and(|t| t.can_cancel())
    }
    pub fn error(&self) -> String {
        self.error.borrow().clone()
    }
    fn set(&self, s: UpdatesState) {
        self.state.set(s);
        self.changed.emit(());
    }
    fn stop_background(&self) {
        if self.background.replace(false) {
            self.active.take();
        }
    }
    pub fn load(&self) {
        if self.is_busy() || self.bus.is_none() {
            return;
        }
        self.stop_background();
        self.set(UpdatesState::Checking);
        let b = self.bus.clone().unwrap();
        let c = b.clone();
        let to = self.reg.address();
        let _ = self.lookup.replace(b.spawn(async move {
            let (owner, paths) = owned_reply::<Vec<OwnedObjectPath>>(&c, "GetTransactionList")
                .await
                .unwrap_or_default();
            for path in paths {
                let t = c.proxy(&owner, path.as_str(), INTERFACE);
                if let Ok(props) = t.get_all().await
                    && value::<u32>(&props, "Role") == Some(22)
                    && value::<u64>(&props, "TransactionFlags").unwrap_or(0) & 8 == 0
                {
                    to.post(move |m| m.follow(false, Some((owner, path.to_string()))));
                    return;
                }
            }
            to.post(|m| m.fetch(false, false));
        }));
    }
    pub fn check(&self, interactive: bool) {
        self.list(false, interactive)
    }
    pub fn check_in_background(&self) {
        self.list(true, false)
    }
    fn list(&self, background: bool, interactive: bool) {
        if self.is_busy() || self.bus.is_none() || (background && self.background.get()) {
            return;
        }
        if background {
            self.background.set(true);
        } else {
            self.stop_background();
            self.set(UpdatesState::Checking);
        }
        self.fetch(true, interactive);
    }
    fn fetch(&self, refresh: bool, interactive: bool) {
        if !self.background.get() && self.state() != UpdatesState::Checking {
            self.set(UpdatesState::Checking);
        }
        if !refresh {
            self.get(false, interactive);
            return;
        }
        let t = new_tx(&self.ev, &self.bus, interactive);
        let w = self.me.clone();
        let done = t.completed.connect(move |r| {
            let Some(m) = w.upgrade() else { return };
            m.active.take();
            if r.success {
                m.get(true, interactive)
            } else {
                m.fail(r.error, true)
            }
        });
        self.active.replace(Some(Active {
            tx: t.clone(),
            _subs: vec![done],
        }));
        t.run("RefreshCache", (false,));
    }
    fn get(&self, checked: bool, interactive: bool) {
        let t = new_tx(&self.ev, &self.bus, interactive);
        let found = Rc::new(RefCell::new(vec![]));
        let buff = found.clone();
        let pk = t.packages.connect(move |v| {
            buff.borrow_mut()
                .extend(v.into_iter().filter(|p| p.info & 0xffff != 9))
        });
        let w = self.me.clone();
        let done = t.completed.connect(move |r| {
            let Some(m) = w.upgrade() else { return };
            m.active.take();
            if r.success {
                let mut list = found.take();
                list.sort_by(|a, b| a.name().cmp(b.name()));
                let empty = list.is_empty();
                m.packages.replace(list);
                m.background.set(false);
                m.error.take();
                m.set(if empty {
                    UpdatesState::UpToDate
                } else {
                    UpdatesState::Available
                });
                if checked {
                    m.check_finished.emit(true);
                }
            } else {
                m.fail(r.error, checked)
            }
        });
        self.active.replace(Some(Active {
            tx: t.clone(),
            _subs: vec![pk, done],
        }));
        t.run("GetUpdates", (2u64,));
    }
    fn fail(&self, e: String, checked: bool) {
        if !self.background.replace(false) {
            self.error.replace(e);
            self.set(UpdatesState::Error);
        }
        if checked {
            self.check_finished.emit(false);
        }
    }
    pub fn update(&self, interactive: bool) {
        if self.state() != UpdatesState::Available {
            return;
        }
        self.stop_background();
        self.follow(interactive, None);
    }
    fn follow(&self, interactive: bool, path: Option<(String, String)>) {
        let t = new_tx(&self.ev, &self.bus, interactive);
        self.phase.set(Phase::Downloading);
        self.progress.set(-1);
        self.allow.set(t.can_cancel());
        let w = self.me.clone();
        let changed = t.changed.connect(move |()| {
            let Some(m) = w.upgrade() else { return };
            let Some(t) = current(&m.active) else { return };
            m.progress.set(t.percentage());
            m.allow.set(t.can_cancel());
            if t.changes_the_system() {
                m.phase.set(Phase::Installing);
            }
            m.changed.emit(());
        });
        let w = self.me.clone();
        let done = t.completed.connect(move |r| {
            let Some(m) = w.upgrade() else { return };
            m.active.take();
            m.allow.set(false);
            if r.success {
                m.installed.emit(());
                m.fetch(false, false);
            } else if r.cancelled || r.error_code == ERROR_NOT_AUTHORIZED {
                if m.packages.borrow().is_empty() {
                    m.fetch(false, false);
                } else {
                    m.set(UpdatesState::Available)
                }
            } else {
                m.fail(r.error, false)
            }
        });
        self.active.replace(Some(Active {
            tx: t.clone(),
            _subs: vec![changed, done],
        }));
        self.set(UpdatesState::Updating);
        if let Some((owner, p)) = path {
            t.attach_pinned(&p, Some(owner))
        } else {
            let ids = self
                .packages
                .borrow()
                .iter()
                .map(|p| p.id.clone())
                .collect::<Vec<_>>();
            t.run("UpdatePackages", (2u64, ids));
        }
    }
    pub fn cancel(&self) {
        if self.state() == UpdatesState::Updating
            && let Some(t) = current(&self.active)
        {
            t.cancel();
        }
    }
}
