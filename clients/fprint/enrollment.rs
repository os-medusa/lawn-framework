// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use super::{Failure, Finger, device, failure, finger_name, release};
use crate::delivery::Registration;
use lawn_toolkit::base::{
    dbus::{Connection, Proxy, Reply, Slot},
    event_loop::EventLoop,
    signal::Signal,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Starting,
    Scanning,
    Completed,
    Failed,
    Cancelled,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    None,
    RetryScan,
    SwipeTooShort,
    TooFast,
    NotCentered,
    RemoveAndRetry,
}
pub struct Enrollment {
    bus: Option<Connection>,
    proxy: Proxy,
    dispatch: Registration<Self>,
    watch: RefCell<Slot>,
    claim: RefCell<Slot>,
    start: RefCell<Slot>,
    claimed: Cell<bool>,
    enrolling: Cell<bool>,
    finger: Finger,
    stages: i32,
    passed: Cell<i32>,
    state: Cell<State>,
    hint: Cell<Hint>,
    failure: Cell<Failure>,
    error: RefCell<String>,
    pub changed: Signal<()>,
}
impl Enrollment {
    pub fn new(
        ev: &EventLoop,
        bus: Option<Connection>,
        path: &str,
        finger: Finger,
        stages: i32,
    ) -> Rc<Self> {
        let proxy = device(bus.clone(), path);
        let present = bus.is_some();
        let m = Rc::new_cyclic(|w| Self {
            bus,
            proxy,
            dispatch: Registration::new(ev, w.clone()),
            watch: Default::default(),
            claim: Default::default(),
            start: Default::default(),
            claimed: Cell::new(present),
            enrolling: Default::default(),
            finger,
            stages,
            passed: Default::default(),
            state: Cell::new(if present {
                State::Starting
            } else {
                State::Failed
            }),
            hint: Cell::new(Hint::None),
            failure: Cell::new(if present {
                Failure::None
            } else {
                Failure::Failed
            }),
            error: Default::default(),
            changed: Default::default(),
        });
        if !present {
            return m;
        }
        let to = m.dispatch.address();
        *m.watch.borrow_mut() = async_io::block_on(m.proxy.on_signal("EnrollStatus", move |msg| {
            if let Ok((r, done)) = msg.body().deserialize::<(String, bool)>() {
                to.post(move |m| m.status(r, done))
            }
        }))
        .unwrap_or_default();
        let to = m.dispatch.address();
        *m.claim.borrow_mut() =
            m.proxy
                .call_async("Claim", (String::new(),), move |r: Reply<()>| {
                    to.post(move |m| {
                        if m.is_finished() {
                            return;
                        }
                        if let Err(e) = r {
                            m.claimed.set(false);
                            m.fail(failure(&e), e.message);
                            return;
                        }
                        let to = m.dispatch.address();
                        *m.start.borrow_mut() = m.proxy.call_async(
                            "EnrollStart",
                            (finger_name(m.finger),),
                            move |r: Reply<()>| {
                                to.post(move |m| {
                                    if m.is_finished() {
                                        return;
                                    }
                                    match r {
                                        Err(e) => m.fail(failure(&e), e.message),
                                        Ok(()) => {
                                            m.enrolling.set(true);
                                            m.state.set(State::Scanning);
                                            m.changed.emit(())
                                        }
                                    }
                                })
                            },
                        );
                    })
                });
        m
    }
    fn status(&self, r: String, done: bool) {
        if !self.enrolling.get() || self.is_finished() {
            return;
        }
        match r.as_str() {
            "enroll-stage-passed" => {
                self.passed.set((self.passed.get() + 1).min(self.stages));
                self.hint.set(Hint::None)
            }
            "enroll-completed" => {
                self.passed.set(self.stages);
                self.hint.set(Hint::None);
                self.finish(State::Completed);
                return;
            }
            "enroll-retry-scan" => self.hint.set(Hint::RetryScan),
            "enroll-swipe-too-short" => self.hint.set(Hint::SwipeTooShort),
            "enroll-too-fast" => self.hint.set(Hint::TooFast),
            "enroll-finger-not-centered" => self.hint.set(Hint::NotCentered),
            "enroll-remove-and-retry" => self.hint.set(Hint::RemoveAndRetry),
            "enroll-duplicate" => return self.fail(Failure::Duplicate, r),
            "enroll-data-full" => return self.fail(Failure::Full, r),
            "enroll-disconnected" => return self.fail(Failure::Disconnected, r),
            _ if done => return self.fail(Failure::Failed, r),
            _ => (),
        }
        self.changed.emit(())
    }
    fn fail(&self, f: Failure, s: String) {
        self.failure.set(f);
        self.error.replace(s);
        self.finish(State::Failed)
    }
    fn give_back(&self) {
        if self.claimed.replace(false)
            && let Some(bus) = &self.bus
        {
            release(bus, self.proxy.clone(), self.enrolling.replace(false))
        }
    }
    fn finish(&self, s: State) {
        self.state.set(s);
        self.give_back();
        self.changed.emit(())
    }
    pub fn cancel(&self) {
        if !self.is_finished() {
            self.claim.borrow_mut().reset();
            self.start.borrow_mut().reset();
            self.finish(State::Cancelled)
        }
    }
    pub fn state(&self) -> State {
        self.state.get()
    }
    pub fn is_finished(&self) -> bool {
        matches!(
            self.state(),
            State::Completed | State::Cancelled | State::Failed
        )
    }
    pub fn finger(&self) -> Finger {
        self.finger
    }
    pub fn stages(&self) -> i32 {
        self.stages
    }
    pub fn stages_passed(&self) -> i32 {
        self.passed.get()
    }
    pub fn hint(&self) -> Hint {
        self.hint.get()
    }
    pub fn failure(&self) -> Failure {
        self.failure.get()
    }
    pub fn error(&self) -> String {
        self.error.borrow().clone()
    }
}
impl Drop for Enrollment {
    fn drop(&mut self) {
        self.give_back()
    }
}
