// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use crate::delivery::{Registration, string_variant, value};
use lawn_toolkit::base::{
    dbus::{Connection, Match, PendingCall, Proxy, Reply},
    dbus_types::VariantMap,
    event_loop::EventLoop,
    logging::{LogCategory, LogLevel},
    signal::Signal,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, OnceLock},
    time::Duration,
};

pub const SERVICE: &str = "org.freedesktop.timedate1";
pub const PATH: &str = "/org/freedesktop/timedate1";
pub const INTERFACE: &str = SERVICE;
type Completion = Box<dyn FnOnce(String)>;
fn report(what: &str, error: &str) {
    static LOG: OnceLock<Arc<LogCategory>> = OnceLock::new();
    LOG.get_or_init(|| LogCategory::new("lawn.framework.timedate", LogLevel::Warning))
        .log(LogLevel::Warning, |line| {
            line.append(format_args!("{what}: {error}"));
        });
}

#[derive(Default)]
struct Request {
    call: PendingCall,
    serial: u64,
    done: Option<Completion>,
}
impl Request {
    fn next(&mut self, done: Option<Completion>) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.done = done;
        self.serial
    }
}
pub struct TimeDate {
    service: Proxy,
    dispatch: Registration<Self>,
    available: Cell<bool>,
    values: RefCell<VariantMap>,
    properties: RefCell<Match>,
    ntp_call: RefCell<Request>,
    timezone_call: RefCell<Request>,
    pub changed: Signal<()>,
}
impl TimeDate {
    pub fn system(ev: &EventLoop) -> Rc<Self> {
        Self::new(ev, Connection::system().ok())
    }
    pub fn new(ev: &EventLoop, bus: Option<Connection>) -> Rc<Self> {
        let mut service = Proxy::new(bus, SERVICE, PATH, INTERFACE);
        service.set_interactive_authorization_allowed(true);
        service.set_timeout(Duration::from_secs(120));
        let model = Rc::new_cyclic(|weak| Self {
            service,
            dispatch: Registration::new(ev, weak.clone()),
            available: Cell::new(false),
            values: Default::default(),
            properties: Default::default(),
            ntp_call: Default::default(),
            timezone_call: Default::default(),
            changed: Default::default(),
        });
        let to = model.dispatch.address();
        if model.service.is_valid() {
            *model.properties.borrow_mut() =
                async_io::block_on(model.service.on_properties_changed(move |delta, _| {
                    to.post(move |m| {
                        m.values.borrow_mut().extend(delta);
                        m.changed.emit(());
                    })
                }))
                .unwrap_or_default();
            if let Ok(values) = async_io::block_on(model.service.get_all()) {
                model.values.replace(values);
                model.available.set(true);
            }
        }
        model
    }
    pub fn is_available(&self) -> bool {
        self.available.get()
    }
    pub fn timezone(&self) -> String {
        value(&self.values.borrow(), "Timezone").unwrap_or_default()
    }
    pub fn ntp(&self) -> bool {
        value(&self.values.borrow(), "NTP").unwrap_or(false)
    }
    pub fn can_ntp(&self) -> bool {
        value(&self.values.borrow(), "CanNTP").unwrap_or(false)
    }
    pub fn ntp_synchronized(&self) -> bool {
        value(&self.values.borrow(), "NTPSynchronized").unwrap_or(false)
    }
    pub fn local_rtc(&self) -> bool {
        value(&self.values.borrow(), "LocalRTC").unwrap_or(false)
    }
    pub fn set_ntp(&self, enabled: bool, done: Option<Box<dyn FnOnce(String)>>) {
        // Toolkit's null proxy performs no asynchronous call. As in the
        // original, do not invoke the completion or retain it indefinitely.
        if !self.service.is_valid() {
            return;
        }
        let to = self.dispatch.address();
        let serial = self.ntp_call.borrow_mut().next(done);
        self.ntp_call.borrow_mut().call =
            self.service
                .call_async("SetNTP", (enabled, true), move |r: Reply<()>| {
                    to.post(move |m| {
                        let cb = {
                            let mut req = m.ntp_call.borrow_mut();
                            if req.serial != serial {
                                return;
                            }
                            req.done.take()
                        };
                        if let Err(e) = &r {
                            report("Failed to change automatic time sync", &e.message);
                        }
                        if let Some(cb) = cb {
                            cb(r.err().map(|e| e.message).unwrap_or_default())
                        }
                    })
                });
    }
    pub fn set_timezone(&self, timezone: &str, done: Option<Box<dyn FnOnce(String)>>) {
        if timezone.is_empty() || !self.service.is_valid() {
            return;
        }
        let to = self.dispatch.address();
        let serial = self.timezone_call.borrow_mut().next(done);
        let timezone = timezone.to_owned();
        self.timezone_call.borrow_mut().call = self.service.call_async(
            "SetTimezone",
            (timezone.clone(), true),
            move |r: Reply<()>| {
                to.post(move |m| {
                    let cb = {
                        let mut req = m.timezone_call.borrow_mut();
                        if req.serial != serial {
                            return;
                        }
                        req.done.take()
                    };
                    if let Err(e) = &r {
                        report("Failed to set timezone", &e.message);
                    } else if m.timezone() != timezone {
                        m.values
                            .borrow_mut()
                            .insert("Timezone".into(), string_variant(&timezone));
                        m.changed.emit(());
                    }
                    if let Some(cb) = cb {
                        cb(r.err().map(|e| e.message).unwrap_or_default())
                    }
                })
            },
        );
    }
}
