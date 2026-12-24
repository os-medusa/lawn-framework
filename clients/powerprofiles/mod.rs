// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use crate::delivery::{Registration, string_variant, value};
use lawn_toolkit::base::{
    dbus::{Connection, Proxy, Slot},
    dbus_types::{Value, Variant, VariantMap},
    event_loop::EventLoop,
    signal::Signal,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
pub const SERVICE: &str = "org.freedesktop.UPower.PowerProfiles";
pub const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

pub struct PowerProfiles {
    service: Proxy,
    dispatch: Registration<Self>,
    properties: RefCell<Slot>,
    load_call: RefCell<Slot>,
    set_call: RefCell<Slot>,
    ready: Cell<bool>,
    profiles: RefCell<Vec<String>>,
    active: RefCell<String>,
    degraded: RefCell<String>,
    pub ready_changed: Signal<()>,
    pub profiles_changed: Signal<()>,
    pub active_profile_changed: Signal<()>,
    pub performance_degraded_changed: Signal<()>,
}
fn names(profiles: &Variant) -> Vec<String> {
    let Value::Array(rows) = &**profiles else {
        return vec![];
    };
    rows.iter()
        .filter_map(|row| {
            let Value::Dict(props) = row else { return None };
            props.iter().find_map(|(key, val)| {
                if !matches!(key,Value::Str(s) if s.as_str()=="Profile") {
                    return None;
                }
                let Value::Value(inner) = val else {
                    return Some(String::new());
                };
                Some(if let Value::Str(s) = inner.as_ref() {
                    s.to_string()
                } else {
                    String::new()
                })
            })
        })
        .collect()
}
impl PowerProfiles {
    pub fn system(ev: &EventLoop) -> Rc<Self> {
        Self::new(ev, Connection::system().ok())
    }
    pub fn new(ev: &EventLoop, bus: Option<Connection>) -> Rc<Self> {
        let m = Rc::new_cyclic(|w| Self {
            service: Proxy::new(bus, SERVICE, PATH, SERVICE),
            dispatch: Registration::new(ev, w.clone()),
            properties: Default::default(),
            load_call: Default::default(),
            set_call: Default::default(),
            ready: Default::default(),
            profiles: Default::default(),
            active: Default::default(),
            degraded: Default::default(),
            ready_changed: Default::default(),
            profiles_changed: Default::default(),
            active_profile_changed: Default::default(),
            performance_degraded_changed: Default::default(),
        });
        let to = m.dispatch.address();
        *m.properties.borrow_mut() = async_io::block_on(
            m.service
                .on_properties_changed(move |delta, _| to.post(move |m| m.update(&delta))),
        )
        .unwrap_or_default();
        m.load();
        m
    }
    fn load(&self) {
        let to = self.dispatch.address();
        *self.load_call.borrow_mut() = self.service.get_all_async(move |r| {
            to.post(move |m| {
                if let Ok(props) = r {
                    m.update(&props)
                }
                if !m.ready.replace(true) {
                    m.ready_changed.emit(())
                }
            })
        });
    }
    fn update(&self, props: &VariantMap) {
        if let Some(v) = props.get("Profiles") {
            let next = names(v);
            if next != *self.profiles.borrow() {
                self.profiles.replace(next);
                self.profiles_changed.emit(())
            }
        }
        for (key, field, signal) in [
            ("ActiveProfile", &self.active, &self.active_profile_changed),
            (
                "PerformanceDegraded",
                &self.degraded,
                &self.performance_degraded_changed,
            ),
        ] {
            if props.contains_key(key) {
                let next = value::<String>(props, key).unwrap_or_default();
                if next != *field.borrow() {
                    field.replace(next);
                    signal.emit(())
                }
            }
        }
    }
    pub fn is_ready(&self) -> bool {
        self.ready.get()
    }
    pub fn profiles(&self) -> Vec<String> {
        self.profiles.borrow().clone()
    }
    pub fn active_profile(&self) -> String {
        self.active.borrow().clone()
    }
    pub fn performance_degraded(&self) -> String {
        self.degraded.borrow().clone()
    }
    pub fn set_active_profile(&self, profile: &str) {
        if profile == *self.active.borrow() || !self.profiles.borrow().iter().any(|p| p == profile)
        {
            return;
        }
        let to = self.dispatch.address();
        *self.set_call.borrow_mut() =
            self.service
                .set_property_async("ActiveProfile", string_variant(profile), move |r| {
                    if r.is_err() {
                        to.post(|m| m.load())
                    }
                });
        self.active.replace(profile.to_owned());
        self.active_profile_changed.emit(());
    }
}
