// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use super::{Device, integer_value};
use crate::delivery::{Registration, value};
use lawn_toolkit::base::{
    dbus::{Connection, Proxy, Slot},
    dbus_types::{OwnedObjectPath, VariantMap},
    event_loop::EventLoop,
    signal::{Signal, Subscription},
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
thread_local! {static SHARED:RefCell<(Weak<EventLoop>,Weak<BatteryStatus>)>=const{RefCell::new((Weak::new(),Weak::new()))};}
pub struct BatteryStatus {
    service: Proxy,
    upower: Proxy,
    dispatch: Registration<Self>,
    display: Option<Rc<Device>>,
    subscriptions: RefCell<Vec<Subscription>>,
    matches: RefCell<Vec<Slot>>,
    state_call: RefCell<Slot>,
    power_call: RefCell<Slot>,
    ready: Cell<bool>,
    available: Cell<bool>,
    on_battery: Cell<bool>,
    state: Cell<i32>,
    percent: Cell<i32>,
    status: RefCell<String>,
    last_percent: Cell<i32>,
    last_secs: Cell<i64>,
    batteries: RefCell<Vec<String>>,
    pub ready_changed: Signal<()>,
    pub available_changed: Signal<()>,
    pub on_battery_changed: Signal<()>,
    pub charge_state_changed: Signal<()>,
    pub charge_percent_changed: Signal<()>,
    pub status_string_changed: Signal<()>,
    pub last_charged_changed: Signal<()>,
    pub batteries_changed: Signal<()>,
}
impl BatteryStatus {
    pub fn shared(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::shared_with(ev, || {
            (Connection::session().ok(), Connection::system().ok())
        })
    }
    pub fn shared_with(
        ev: &Rc<EventLoop>,
        buses: impl FnOnce() -> (Option<Connection>, Option<Connection>),
    ) -> Rc<Self> {
        if let Some(v) = SHARED.with(|s| {
            let (l, s) = &*s.borrow();
            if Weak::ptr_eq(l, &Rc::downgrade(ev)) {
                s.upgrade()
            } else {
                None
            }
        }) {
            return v;
        }
        let (session, system) = buses();
        let s = Self::new(ev, session, system);
        SHARED.with(|v| *v.borrow_mut() = (Rc::downgrade(ev), Rc::downgrade(&s)));
        s
    }
    pub fn new(
        ev: &EventLoop,
        session: Option<Connection>,
        system: Option<Connection>,
    ) -> Rc<Self> {
        let display = if session.is_none() && system.is_some() {
            Some(Device::new(ev, super::DISPLAY_DEVICE, system.clone()))
        } else {
            None
        };
        let m = Rc::new_cyclic(|w| Self {
            service: Proxy::new(
                session,
                "org.cutefish.Services",
                "/org/cutefish/Services/Battery",
                "org.cutefish.Services.Battery",
            ),
            upower: Proxy::new(system, super::SERVICE, super::PATH, super::SERVICE),
            dispatch: Registration::new(ev, w.clone()),
            display,
            subscriptions: Default::default(),
            matches: Default::default(),
            state_call: Default::default(),
            power_call: Default::default(),
            ready: Default::default(),
            available: Default::default(),
            on_battery: Default::default(),
            state: Default::default(),
            percent: Default::default(),
            status: Default::default(),
            last_percent: Default::default(),
            last_secs: Default::default(),
            batteries: Default::default(),
            ready_changed: Default::default(),
            available_changed: Default::default(),
            on_battery_changed: Default::default(),
            charge_state_changed: Default::default(),
            charge_percent_changed: Default::default(),
            status_string_changed: Default::default(),
            last_charged_changed: Default::default(),
            batteries_changed: Default::default(),
        });
        if let Some(display) = &m.display {
            let w = Rc::downgrade(&m);
            m.subscriptions
                .borrow_mut()
                .push(display.properties_changed.connect(move |_| {
                    if let Some(m) = w.upgrade() {
                        m.apply_display()
                    }
                }));
            let w = Rc::downgrade(&m);
            m.subscriptions
                .borrow_mut()
                .push(display.ready_changed.connect(move |_| {
                    if let Some(m) = w.upgrade() {
                        m.mark_ready()
                    }
                }));
        }
        for member in [
            "chargeStateChanged",
            "chargePercentChanged",
            "remainingTimeChanged",
            "lastChargedPercentChanged",
            "lastChargedSecsChanged",
            "batteriesChanged",
        ] {
            let to = m.dispatch.address();
            if let Ok(slot) = async_io::block_on(
                m.service
                    .on_signal(member, move |_| to.post(|m| m.fetch_state())),
            ) {
                m.matches.borrow_mut().push(slot)
            }
        }
        let to = m.dispatch.address();
        if let Ok(slot) = async_io::block_on(m.upower.on_properties_changed(move |props, inv| {
            to.post(move |m| {
                if props.contains_key("OnBattery") {
                    m.set_on_battery(value(&props, "OnBattery").unwrap_or(false))
                } else if inv.iter().any(|s| s == "OnBattery") {
                    m.fetch_power()
                }
            })
        })) {
            m.matches.borrow_mut().push(slot)
        }
        if m.display.is_none() {
            m.fetch_state()
        }
        m.fetch_power();
        m
    }
    fn mark_ready(&self) {
        if !self.ready.replace(true) {
            self.ready_changed.emit(())
        }
    }
    fn fetch_state(&self) {
        let to = self.dispatch.address();
        *self.state_call.borrow_mut() = self.service.get_all_async(move |r| {
            to.post(move |m| {
                if let Ok(props) = r {
                    m.apply_state(&props);
                    if !m.available.replace(true) {
                        m.available_changed.emit(())
                    }
                }
                m.mark_ready();
            })
        })
    }
    fn apply_state(&self, p: &VariantMap) {
        let integer = |key: &str, old: i64| p.get(key).map_or(old, |v| integer_value(v, old));
        for (key, field, signal) in [
            ("chargeState", &self.state, &self.charge_state_changed),
            ("chargePercent", &self.percent, &self.charge_percent_changed),
        ] {
            let v = integer(key, field.get() as i64) as i32;
            if field.replace(v) != v {
                signal.emit(())
            }
        }
        if let Some(v) = value::<String>(p, "statusString")
            && *self.status.borrow() != v
        {
            self.status.replace(v);
            self.status_string_changed.emit(())
        }
        let pct = integer("lastChargedPercent", self.last_percent.get() as i64) as i32;
        let sec = integer("lastChargedSecs", self.last_secs.get());
        let a = self.last_percent.replace(pct);
        let b = self.last_secs.replace(sec);
        if a != pct || b != sec {
            self.last_charged_changed.emit(())
        }
        if p.contains_key("batteries") {
            let paths: Vec<String> = value::<Vec<OwnedObjectPath>>(p, "batteries")
                .unwrap_or_default()
                .into_iter()
                .map(|p| p.to_string())
                .collect();
            if paths != *self.batteries.borrow() {
                self.batteries.replace(paths);
                self.batteries_changed.emit(())
            }
        }
    }
    fn apply_display(&self) {
        let p = self.display.as_ref().unwrap().properties();
        let available = value::<bool>(&p, "IsPresent") == Some(true)
            && p.get("Type").is_some_and(|v| integer_value(v, 0) == 2);
        let pct = value::<f64>(&p, "Percentage").unwrap_or_default().round() as i32;
        drop(p);
        if self.percent.replace(pct) != pct {
            self.charge_percent_changed.emit(())
        }
        if self.available.replace(available) != available {
            self.available_changed.emit(())
        }
    }
    fn set_on_battery(&self, v: bool) {
        if self.on_battery.replace(v) != v {
            self.refresh();
            self.on_battery_changed.emit(())
        }
    }
    fn fetch_power(&self) {
        let to = self.dispatch.address();
        *self.power_call.borrow_mut() = self.upower.get_property_async("OnBattery", move |r| {
            to.post(move |m| {
                if let Ok(v) = r {
                    m.set_on_battery(bool::try_from(v).unwrap_or(false))
                }
            })
        });
    }
    pub fn refresh(&self) {
        if self.service.is_valid() {
            let _ = async_io::block_on(self.service.send("refresh", &()));
        }
    }
    pub fn is_ready(&self) -> bool {
        self.ready.get()
    }
    pub fn is_available(&self) -> bool {
        self.available.get()
    }
    pub fn on_battery(&self) -> bool {
        self.on_battery.get()
    }
    pub fn charge_state(&self) -> i32 {
        self.state.get()
    }
    pub fn charge_percent(&self) -> i32 {
        self.percent.get()
    }
    pub fn status_string(&self) -> String {
        self.status.borrow().clone()
    }
    pub fn last_charged_percent(&self) -> i32 {
        self.last_percent.get()
    }
    pub fn last_charged_secs(&self) -> i64 {
        self.last_secs.get()
    }
    pub fn batteries(&self) -> Vec<String> {
        self.batteries.borrow().clone()
    }
}
