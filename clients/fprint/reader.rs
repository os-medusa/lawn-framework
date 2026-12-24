// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use super::{
    Enrollment, Failure, Finger, MANAGER_INTERFACE, MANAGER_PATH, SERVICE, device, failure,
    finger_from_name, finger_name, release,
};
use crate::delivery::{Registration, value};
use lawn_toolkit::base::{
    dbus::{Connection, Proxy, Reply, Slot},
    dbus_types::OwnedObjectPath,
    event_loop::EventLoop,
    signal::{Signal, Subscription},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanType {
    Press,
    Swipe,
}
type Completion = Box<dyn FnOnce(Failure, String)>;
pub struct Reader {
    ev: Rc<EventLoop>,
    bus: Option<Connection>,
    dispatch: Registration<Self>,
    dev: RefCell<Proxy>,
    find: RefCell<Slot>,
    props: RefCell<Slot>,
    list: RefCell<Slot>,
    remove: RefCell<Slot>,
    done: RefCell<Option<Completion>>,
    enrollment: RefCell<Subscription>,
    ready: Cell<bool>,
    available: Cell<bool>,
    listed: Cell<bool>,
    name: RefCell<String>,
    scan: Cell<ScanType>,
    stages: Cell<i32>,
    fingers: RefCell<Vec<Finger>>,
    error: RefCell<String>,
    pub ready_changed: Signal<()>,
    pub enrolled_changed: Signal<()>,
}
impl Reader {
    pub fn system(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::new(ev, Connection::system().ok())
    }
    pub fn new(ev: &Rc<EventLoop>, bus: Option<Connection>) -> Rc<Self> {
        let mgr = Proxy::new(bus.clone(), SERVICE, MANAGER_PATH, MANAGER_INTERFACE);
        let absent = bus.is_none();
        let m = Rc::new_cyclic(|w| Self {
            ev: ev.clone(),
            bus,
            dev: Default::default(),
            dispatch: Registration::new(ev, w.clone()),
            find: Default::default(),
            props: Default::default(),
            list: Default::default(),
            remove: Default::default(),
            done: Default::default(),
            enrollment: Default::default(),
            ready: Cell::new(absent),
            available: Default::default(),
            listed: Default::default(),
            name: Default::default(),
            scan: Cell::new(ScanType::Press),
            stages: Cell::new(5),
            fingers: Default::default(),
            error: Default::default(),
            ready_changed: Default::default(),
            enrolled_changed: Default::default(),
        });
        if absent {
            return m;
        }
        let to = m.dispatch.address();
        *m.find.borrow_mut() =
            mgr.call_async("GetDefaultDevice", (), move |r: Reply<OwnedObjectPath>| {
                to.post(move |m| {
                    let Ok(p) = r else {
                        m.mark_ready();
                        return;
                    };
                    m.dev.replace(device(m.bus.clone(), p.as_str()));
                    let to = m.dispatch.address();
                    *m.props.borrow_mut() = m.dev.borrow().get_all_async(move |r| {
                        to.post(move |m| {
                            if let Ok(p) = r {
                                m.name.replace(value(&p, "name").unwrap_or_default());
                                m.scan.set(
                                    if value::<String>(&p, "scan-type").as_deref() == Some("swipe")
                                    {
                                        ScanType::Swipe
                                    } else {
                                        ScanType::Press
                                    },
                                );
                                m.stages.set(
                                    value::<i32>(&p, "num-enroll-stages")
                                        .filter(|n| *n > 0)
                                        .unwrap_or(5),
                                );
                                m.available.set(true);
                                m.refresh();
                            }
                            m.mark_ready()
                        })
                    });
                })
            });
        m
    }
    fn mark_ready(&self) {
        self.ready.set(true);
        self.ready_changed.emit(())
    }
    pub fn is_ready(&self) -> bool {
        self.ready.get()
    }
    pub fn is_available(&self) -> bool {
        self.available.get()
    }
    pub fn name(&self) -> String {
        self.name.borrow().clone()
    }
    pub fn scan_type(&self) -> ScanType {
        self.scan.get()
    }
    pub fn enroll_stages(&self) -> i32 {
        self.stages.get()
    }
    pub fn enrolled(&self) -> Vec<Finger> {
        self.fingers.borrow().clone()
    }
    pub fn is_listed(&self) -> bool {
        self.listed.get()
    }
    pub fn list_error(&self) -> String {
        self.error.borrow().clone()
    }
    pub fn refresh(&self) {
        if !self.is_available() {
            return;
        }
        let to = self.dispatch.address();
        *self.list.borrow_mut() = self.dev.borrow().call_async(
            "ListEnrolledFingers",
            (String::new(),),
            move |r: Reply<Vec<String>>| {
                to.post(move |m| {
                    let (mut fingers, error) = match r {
                        Ok(names) => (
                            names
                                .iter()
                                .filter_map(|s| finger_from_name(s))
                                .collect::<Vec<_>>(),
                            String::new(),
                        ),
                        Err(e) => (
                            vec![],
                            if e.name.ends_with(".NoEnrolledPrints") {
                                String::new()
                            } else {
                                e.message
                            },
                        ),
                    };
                    fingers.sort_unstable();
                    if m.listed.replace(true)
                        && *m.fingers.borrow() == fingers
                        && *m.error.borrow() == error
                    {
                        return;
                    }
                    m.fingers.replace(fingers);
                    m.error.replace(error);
                    m.enrolled_changed.emit(());
                })
            },
        );
    }
    pub fn remove(&self, finger: Finger, done: Option<Completion>) {
        if !self.is_available() {
            if let Some(cb) = done {
                cb(Failure::Failed, "No fingerprint reader".into())
            }
            return;
        }
        self.done.replace(done);
        let p = self.dev.borrow().clone();
        let to = self.dispatch.address();
        *self.remove.borrow_mut() = p.call_async("Claim", (String::new(),), move |r: Reply<()>| {
            to.post(move |m| {
                if let Err(e) = r {
                    let cb = m.done.take();
                    if let Some(cb) = cb {
                        cb(failure(&e), e.message)
                    }
                    return;
                }
                let to = m.dispatch.address();
                *m.remove.borrow_mut() = m.dev.borrow().call_async(
                    "DeleteEnrolledFinger",
                    (finger_name(finger),),
                    move |r: Reply<()>| {
                        to.post(move |m| {
                            if let Some(b) = &m.bus {
                                release(b, m.dev.borrow().clone(), false)
                            }
                            m.refresh();
                            let cb = m.done.take();
                            if let Some(cb) = cb {
                                match r {
                                    Ok(()) => cb(Failure::None, String::new()),
                                    Err(e) => cb(failure(&e), e.message),
                                }
                            }
                        })
                    },
                );
            })
        });
    }
    pub fn enroll(self: &Rc<Self>, finger: Finger) -> Option<Rc<Enrollment>> {
        if !self.is_available() {
            return None;
        }
        let e = Enrollment::new(
            &self.ev,
            self.bus.clone(),
            self.dev.borrow().path(),
            finger,
            self.enroll_stages(),
        );
        let weak = Rc::downgrade(&e);
        let reader = Rc::downgrade(self);
        let _ = self.enrollment.replace(e.changed.connect(move |()| {
            if weak.upgrade().is_some_and(|e| e.is_finished())
                && let Some(m) = reader.upgrade()
            {
                m.refresh()
            }
        }));
        Some(e)
    }
}
