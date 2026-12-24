// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use super::{AccountType, PATH, PREFIX, SERVICE, UserAccount};
use crate::delivery::Registration;
use lawn_framework_common::tr;
use lawn_toolkit::base::{
    dbus::{Connection, Proxy, Reply, Slot},
    dbus_types::{OwnedObjectPath, argument},
    event_loop::EventLoop,
    signal::Signal,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};
type Account = Rc<UserAccount>;
pub type Created = Box<dyn FnOnce(Option<Rc<UserAccount>>, String)>;
pub type Deleted = Box<dyn FnOnce(String)>;
pub struct AccountsManager {
    ev: Rc<EventLoop>,
    bus: Option<Connection>,
    proxy: Proxy,
    dispatch: Registration<Self>,
    matches: RefCell<Vec<Slot>>,
    calls: RefCell<HashMap<u64, Slot>>,
    creates: RefCell<HashMap<u64, Created>>,
    deletes: RefCell<HashMap<u64, Deleted>>,
    next: Cell<u64>,
    serial: Cell<u64>,
    deleted: RefCell<HashMap<String, u64>>,
    by_path: RefCell<HashMap<String, Account>>,
    accounts: RefCell<Vec<Account>>,
    loaded: Cell<bool>,
    pub accounts_changed: Signal<()>,
    pub user_added: Signal<Account>,
    pub user_deleted: Signal<i64>,
}
impl AccountsManager {
    pub fn system(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::new(ev, Connection::system().ok())
    }
    pub fn new(ev: &Rc<EventLoop>, bus: Option<Connection>) -> Rc<Self> {
        let mut proxy = Proxy::new(bus.clone(), SERVICE, PATH, SERVICE);
        proxy.set_timeout(Duration::from_secs(120));
        let m = Rc::new_cyclic(|w| Self {
            ev: ev.clone(),
            bus,
            proxy,
            dispatch: Registration::new(ev, w.clone()),
            matches: Default::default(),
            calls: Default::default(),
            creates: Default::default(),
            deletes: Default::default(),
            next: Default::default(),
            serial: Default::default(),
            deleted: Default::default(),
            by_path: Default::default(),
            accounts: Default::default(),
            loaded: Default::default(),
            accounts_changed: Default::default(),
            user_added: Default::default(),
            user_deleted: Default::default(),
        });
        if m.bus.is_none() {
            return m;
        }
        for member in ["UserAdded", "UserDeleted"] {
            let to = m.dispatch.address();
            if let Ok(slot) = async_io::block_on(m.proxy.on_signal(member, move |msg| {
                if let Ok(Some(p)) = argument::<OwnedObjectPath>(&msg, 0) {
                    to.post(move |m| {
                        if member == "UserAdded" {
                            m.added(p.as_str())
                        } else {
                            m.removed(p.as_str())
                        }
                    })
                }
            })) {
                m.matches.borrow_mut().push(slot)
            }
        }
        let id = m.id();
        let started = m.serial.get();
        let to = m.dispatch.address();
        let call = m.proxy.call_async(
            "ListCachedUsers",
            (),
            move |r: Reply<Vec<OwnedObjectPath>>| {
                to.post(move |m| {
                    if let Ok(paths) = r {
                        for path in paths {
                            if let Some(u) = m.account(path.as_str(), started) {
                                m.list(u);
                            }
                        }
                    }
                    m.loaded.set(true);
                    m.accounts_changed.emit(());
                    m.calls.borrow_mut().remove(&id);
                })
            },
        );
        m.calls.borrow_mut().insert(id, call);
        m
    }
    fn id(&self) -> u64 {
        let id = self.next.get().wrapping_add(1);
        self.next.set(id);
        id
    }
    fn bump(&self) -> u64 {
        let n = self.serial.get().wrapping_add(1);
        self.serial.set(n);
        n
    }
    fn account(&self, p: &str, start: u64) -> Option<Account> {
        if p.is_empty() || self.deleted.borrow().get(p).is_some_and(|n| *n > start) {
            return None;
        }
        if let Some(u) = self.by_path.borrow().get(p) {
            return Some(u.clone());
        }
        let u = UserAccount::new(&self.ev, p, self.bus.clone());
        self.by_path.borrow_mut().insert(p.into(), u.clone());
        Some(u)
    }
    fn list(&self, u: Account) -> bool {
        let mut us = self.accounts.borrow_mut();
        if us.iter().any(|v| Rc::ptr_eq(&u, v)) {
            false
        } else {
            us.push(u);
            true
        }
    }
    fn added(&self, p: &str) {
        if let Some(u) = self.account(p, self.bump()) {
            let added = self.list(u.clone());
            self.user_added.emit(u);
            if added {
                self.accounts_changed.emit(())
            }
        }
    }
    fn removed(&self, p: &str) {
        {
            let mut d = self.deleted.borrow_mut();
            d.insert(p.into(), self.bump());
            if d.len() > 64
                && let Some(k) = d.iter().min_by_key(|(_, n)| *n).map(|(k, _)| k.clone())
            {
                d.remove(&k);
            }
        }
        let u = self.by_path.borrow_mut().remove(p);
        let uid = p
            .strip_prefix(PREFIX)
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|id| *id >= 0)
            .or_else(|| u.as_ref().map(|u| u.user_id()));
        let changed = {
            let mut users = self.accounts.borrow_mut();
            let old = users.len();
            users.retain(|a| {
                !u.as_ref().is_some_and(|u| Rc::ptr_eq(u, a)) && Some(a.user_id()) != uid
            });
            old != users.len()
        };
        if let Some(id) = uid {
            self.user_deleted.emit(id)
        }
        if changed {
            self.accounts_changed.emit(())
        }
    }
    pub fn accounts(&self) -> Vec<Account> {
        self.accounts.borrow().clone()
    }
    pub fn is_loaded(&self) -> bool {
        self.loaded.get()
    }
    pub fn find_user_by_id(&self, uid: i64) -> Option<Account> {
        let n = self.serial.get();
        let p: OwnedObjectPath = self.proxy.call_blocking("FindUserById", &(uid,)).ok()?;
        self.account(p.as_str(), n)
    }
    pub fn find_user_by_name(&self, name: &str) -> Option<Account> {
        let n = self.serial.get();
        let p: OwnedObjectPath = self.proxy.call_blocking("FindUserByName", &(name,)).ok()?;
        self.account(p.as_str(), n)
    }
    pub fn create_user(&self, name: &str, full: &str, kind: AccountType, done: Option<Created>) {
        if self.bus.is_none() {
            if let Some(cb) = done {
                cb(None, tr("The accounts service cannot be reached"))
            }
            return;
        }
        let mut proxy = self.proxy.clone();
        proxy.set_interactive_authorization_allowed(true);
        let started = self.serial.get();
        let id = self.id();
        let to = self.dispatch.address();
        if let Some(cb) = done {
            self.creates.borrow_mut().insert(id, cb);
        }
        let call = proxy.call_async(
            "CreateUser",
            (name.to_owned(), full.to_owned(), kind as i32),
            move |r: Reply<OwnedObjectPath>| {
                to.post(move |m| {
                    let cb = m.creates.borrow_mut().remove(&id);
                    let (u, err) = match r {
                        Ok(p) => match m.account(p.as_str(), started) {
                            Some(u) => (Some(u), String::new()),
                            None => (None, tr("Created user was removed")),
                        },
                        Err(e) => (None, e.message),
                    };
                    if let Some(cb) = cb {
                        cb(u, err)
                    }
                    m.calls.borrow_mut().remove(&id);
                })
            },
        );
        self.calls.borrow_mut().insert(id, call);
    }
    pub fn delete_user(&self, uid: i64, remove_files: bool, done: Option<Deleted>) {
        if self.bus.is_none() {
            return;
        }
        let mut proxy = self.proxy.clone();
        proxy.set_interactive_authorization_allowed(true);
        let id = self.id();
        let to = self.dispatch.address();
        if let Some(cb) = done {
            self.deletes.borrow_mut().insert(id, cb);
        }
        let call = proxy.call_async("DeleteUser", (uid, remove_files), move |r: Reply<()>| {
            to.post(move |m| {
                let cb = m.deletes.borrow_mut().remove(&id);
                if let Some(cb) = cb {
                    cb(r.err().map(|e| e.message).unwrap_or_default())
                }
                m.calls.borrow_mut().remove(&id);
            })
        });
        self.calls.borrow_mut().insert(id, call);
    }
}
