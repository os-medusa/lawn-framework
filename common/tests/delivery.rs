// SPDX-License-Identifier: BSD-3-Clause
//! Framework's thin worker-to-owner-loop adapter must not resurrect a model or
//! execute user callbacks on a worker. Linux event dispatch remains Toolkit's.
use lawn_framework_common::delivery::Registration;
use lawn_toolkit::base::event_loop::EventLoop;
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[test]
fn worker_delivery_runs_only_when_the_owner_pumps() {
    let ev = EventLoop::new().unwrap();
    let value = Rc::new(Cell::new(0));
    let registration = Registration::new(&ev, Rc::downgrade(&value));
    let address = registration.address();
    let owner = thread::current().id();
    thread::spawn(move || {
        address.post(move |v| {
            assert_eq!(thread::current().id(), owner);
            v.set(7);
        });
    })
    .join()
    .unwrap();
    assert_eq!(value.get(), 0);
    let deadline = Instant::now() + Duration::from_secs(2);
    while value.get() != 7 {
        assert!(Instant::now() < deadline);
        ev.dispatch().unwrap();
    }
}

#[test]
fn queued_delivery_after_unregistration_or_drop_is_suppressed() {
    let ev = EventLoop::new().unwrap();
    let value = Rc::new(Cell::new(0));
    let registration = Registration::new(&ev, Rc::downgrade(&value));
    let observed = Arc::new(AtomicUsize::new(0));
    let called = observed.clone();
    registration.address().post(move |_| {
        called.fetch_add(1, Ordering::SeqCst);
    });
    drop(registration);
    let other = Registration::new(&ev, Rc::downgrade(&value));
    let called = observed.clone();
    other.address().post(move |_| {
        called.fetch_add(1, Ordering::SeqCst);
    });
    drop(value);
    ev.dispatch().unwrap();
    assert_eq!(observed.load(Ordering::SeqCst), 0);
}
