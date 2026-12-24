// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Optimistic, caller-owned profile settings view. Attach refresh to Monitor.changed.
use super::{
    ip::{array, string},
    *,
};
use lawn_toolkit::base::{dbus::Error, signal::Signal};
use std::cell::{Cell, RefCell};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields {
    pub name: String,
    pub auto_connect: bool,
    pub available_to_other_users: bool,
}
impl Default for Fields {
    fn default() -> Self {
        Self {
            name: String::new(),
            auto_connect: true,
            available_to_other_users: true,
        }
    }
}
pub enum Edit<'a> {
    Name(&'a str),
    AutoConnect(bool),
    Availability(actions::Scope<'a>),
}
pub struct ConnectionSettings {
    path: RefCell<OwnedObjectPath>,
    owner: RefCell<String>,
    pending: RefCell<VariantMap>,
    generation: Cell<u64>,
    fields: RefCell<Fields>,
    pub changed: Signal<()>,
}
impl ConnectionSettings {
    pub fn new(path: OwnedObjectPath) -> Self {
        Self {
            path: RefCell::new(path),
            owner: Default::default(),
            pending: Default::default(),
            generation: Default::default(),
            fields: Default::default(),
            changed: Default::default(),
        }
    }
    pub fn fields(&self) -> Fields {
        self.fields.borrow().clone()
    }
    fn clear(&self) {
        self.pending.borrow_mut().clear();
        self.generation.set(self.generation.get().wrapping_add(1));
    }
    pub fn select(&self, path: OwnedObjectPath, s: &Snapshot) {
        if *self.path.borrow() != path {
            self.path.replace(path);
            self.clear();
        }
        self.refresh(s);
    }
    pub fn refresh(&self, s: &Snapshot) {
        if *self.owner.borrow() != s.owner {
            self.owner.replace(s.owner.clone());
            self.clear();
        }
        let Some(g) = s
            .profiles
            .get(&*self.path.borrow())
            .and_then(|s| s.get("connection"))
        else {
            return;
        };
        let mut next = Fields::default();
        let mut pending = self.pending.borrow_mut();
        for (k, default) in [
            ("id", string("")),
            ("autoconnect", true.into()),
            ("permissions", array(Vec::<String>::new())),
        ] {
            let actual = g.get(k).unwrap_or(&default);
            if pending.get(k) == Some(actual) {
                pending.remove(k);
            }
            let value = pending.get(k).unwrap_or(actual);
            match k {
                "id" => next.name = get(Some(value)).unwrap_or_default(),
                "autoconnect" => next.auto_connect = get(Some(value)).unwrap_or(true),
                _ => {
                    next.available_to_other_users = get::<Vec<String>>(Some(value))
                        .unwrap_or_default()
                        .is_empty()
                }
            }
        }
        drop(pending);
        let changed = *self.fields.borrow() != next;
        if changed {
            self.fields.replace(next);
            self.changed.emit(());
        }
    }
    pub async fn update(&self, c: &Client, s: &Snapshot, edit: Edit<'_>) -> Reply<()> {
        let err = |msg: &str| Error {
            name: "org.freedesktop.DBus.Error.InvalidArgs".into(),
            message: msg.into(),
        };
        if c.owner() != s.owner {
            return Err(err("The profile belongs to another NetworkManager owner."));
        }
        self.refresh(s);
        let p = self.path.borrow().clone();
        let Some(mut profile) = s.profiles.get(&p).cloned() else {
            return Err(err("The profile cannot be read."));
        };
        let (k, v) = match edit {
            Edit::Name(n) => ("id", string(n)),
            Edit::AutoConnect(b) => ("autoconnect", b.into()),
            Edit::Availability(scope) => {
                let mut m = VariantMap::new();
                scope.apply(&mut m).map_err(|e| err(&e))?;
                (
                    "permissions",
                    m.remove("permissions")
                        .unwrap_or_else(|| array(Vec::<String>::new())),
                )
            }
        };
        let current = self.fields();
        if match k {
            "id" => get::<String>(Some(&v)).is_some_and(|n| n == current.name),
            "autoconnect" => get(Some(&v)) == Some(current.auto_connect),
            _ => get::<Vec<String>>(Some(&v))
                .is_some_and(|values| values.is_empty() == current.available_to_other_users),
        } {
            return Ok(());
        }
        let generation = self.generation.get();
        self.pending.borrow_mut().insert(k.into(), v.clone());
        profile
            .entry("connection".into())
            .or_default()
            .extend(self.pending.borrow().clone());
        self.refresh(s);
        let result = c.update(&p, &profile).await;
        if result.is_err()
            && self.generation.get() == generation
            && self.pending.borrow().get(k) == Some(&v)
        {
            self.pending.borrow_mut().remove(k);
            self.refresh(s);
        }
        result
    }
}
