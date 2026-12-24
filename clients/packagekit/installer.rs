// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::*;
use lawn_toolkit::base::signal::Signal;
use std::cell::Cell;
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum InstallerState {
    #[default]
    Idle,
    Looking,
    Downloading,
    Installing,
    Installed,
    Unavailable,
    Error,
}
pub struct Installer {
    ev: Rc<EventLoop>,
    bus: Option<Connection>,
    state: Cell<InstallerState>,
    progress: Cell<i32>,
    error: RefCell<String>,
    installing: Cell<bool>,
    name: RefCell<String>,
    active: Current,
    pub changed: Signal<()>,
}
impl Installer {
    pub fn system(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::new(ev, Connection::system().ok())
    }
    pub fn new(ev: &Rc<EventLoop>, bus: Option<Connection>) -> Rc<Self> {
        Rc::new(Self {
            ev: ev.clone(),
            bus,
            state: Default::default(),
            progress: Cell::new(-1),
            error: Default::default(),
            installing: Default::default(),
            name: Default::default(),
            active: Default::default(),
            changed: Default::default(),
        })
    }
    pub fn state(&self) -> InstallerState {
        self.state.get()
    }
    pub fn is_busy(&self) -> bool {
        matches!(
            self.state(),
            InstallerState::Looking | InstallerState::Downloading | InstallerState::Installing
        )
    }
    pub fn progress(&self) -> i32 {
        self.progress.get()
    }
    pub fn error(&self) -> String {
        self.error.borrow().clone()
    }
    pub fn can_cancel(&self) -> bool {
        if self.installing.get() {
            current(&self.active).is_some_and(|t| t.can_cancel())
        } else {
            self.state() == InstallerState::Looking
        }
    }
    pub fn cancel(&self) {
        if !self.installing.get() {
            self.active.take();
            self.set(InstallerState::Idle)
        } else if let Some(t) = current(&self.active) {
            t.cancel()
        }
    }
    pub fn install(self: &Rc<Self>, name: &str) {
        if self.is_busy() {
            return;
        }
        if self.bus.is_none() {
            self.fail(String::new());
            return;
        }
        self.name.replace(name.into());
        self.error.take();
        self.progress.set(-1);
        self.installing.set(false);
        self.set(InstallerState::Looking);
        if self.state() == InstallerState::Looking {
            self.resolve(false);
        }
    }
    fn set(&self, s: InstallerState) {
        self.state.set(s);
        self.changed.emit(());
    }
    fn fail(&self, e: String) {
        self.error.replace(e);
        self.set(InstallerState::Error);
    }
    fn resolve(self: &Rc<Self>, refreshed: bool) {
        let tx = new_tx(&self.ev, &self.bus, true);
        let found = Rc::new(RefCell::new(Vec::new()));
        let list = found.clone();
        let packages = tx.packages.connect(move |v| list.borrow_mut().extend(v));
        let m = Rc::downgrade(self);
        let done = tx.completed.connect(move |r| {
            let Some(m) = m.upgrade() else { return };
            m.active.take();
            if !r.success {
                m.fail(r.error);
                return;
            }
            let native = found
                .take()
                .into_iter()
                .filter(|p| native_id(&p.id))
                .collect::<Vec<_>>();
            if native.iter().any(|p| p.info & 0xffff == 1) {
                m.set(InstallerState::Installed)
            } else if let Some(p) = native.first() {
                m.install_package(&p.id)
            } else if refreshed {
                m.set(InstallerState::Unavailable)
            } else {
                m.refresh()
            }
        });
        self.active.replace(Some(Active {
            tx: tx.clone(),
            _subs: vec![packages, done],
        }));
        tx.run("Resolve", (2u64, vec![self.name.borrow().clone()]));
    }
    fn refresh(self: &Rc<Self>) {
        let tx = new_tx(&self.ev, &self.bus, true);
        let m = Rc::downgrade(self);
        let done = tx.completed.connect(move |r| {
            let Some(m) = m.upgrade() else { return };
            m.active.take();
            if r.success {
                m.resolve(true)
            } else if r.error_code == ERROR_NOT_AUTHORIZED {
                m.set(InstallerState::Idle)
            } else {
                m.fail(r.error)
            }
        });
        self.active.replace(Some(Active {
            tx: tx.clone(),
            _subs: vec![done],
        }));
        tx.run("RefreshCache", (false,));
    }
    fn install_package(self: &Rc<Self>, id: &str) {
        let tx = new_tx(&self.ev, &self.bus, true);
        let m = Rc::downgrade(self);
        let changed = tx.changed.connect(move |()| {
            let Some(m) = m.upgrade() else { return };
            let Some(t) = current(&m.active) else { return };
            let down = t.status() == 8;
            if t.changes_the_system() {
                m.state.set(InstallerState::Installing)
            } else if down && m.state() == InstallerState::Looking {
                m.state.set(InstallerState::Downloading)
            }
            let pct = t.percentage();
            if pct >= 0 {
                if m.state() == InstallerState::Installing {
                    m.progress.set(m.progress().max(50 + pct / 2));
                } else if down && m.state() == InstallerState::Downloading {
                    m.progress.set(m.progress().max(pct / 2));
                }
            }
            m.changed.emit(());
        });
        let m = Rc::downgrade(self);
        let done = tx.completed.connect(move |r| {
            let Some(m) = m.upgrade() else { return };
            m.active.take();
            m.installing.set(false);
            if r.success {
                m.set(InstallerState::Installed)
            } else if r.cancelled || r.error_code == ERROR_NOT_AUTHORIZED {
                m.set(InstallerState::Idle)
            } else {
                m.fail(r.error)
            }
        });
        self.active.replace(Some(Active {
            tx: tx.clone(),
            _subs: vec![changed, done],
        }));
        self.installing.set(true);
        self.changed.emit(());
        tx.run("InstallPackages", (2u64, vec![id.to_owned()]));
    }
}
fn native_id(id: &str) -> bool {
    let Some(arch) = id.split(';').nth(2) else {
        return true;
    };
    match std::env::consts::ARCH {
        "x86_64" => matches!(arch, "amd64" | "x86_64" | "all" | "any"),
        "aarch64" => matches!(arch, "arm64" | "aarch64" | "all" | "any"),
        _ => true,
    }
}
