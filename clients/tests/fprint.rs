// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

mod support;
use lawn_clients::fprint::*;
use lawn_toolkit::base::{dbus::Connection, dbus_types::OwnedObjectPath, event_loop::EventLoop};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};
use support::{peer::ServiceBus as Bus, pump};
use zbus::interface;
const PATH: &str = "/net/reactivated/Fprint/Device/0";
#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "net.reactivated.Fprint.Error")]
enum Error {
    NoSuchDevice(String),
    NoEnrolledPrints(String),
    AlreadyInUse(String),
    PermissionDenied(String),
    #[zbus(error)]
    Zbus(zbus::Error),
}
struct Manager(bool);
#[interface(name = "net.reactivated.Fprint.Manager")]
impl Manager {
    fn get_default_device(&self) -> Result<OwnedObjectPath, Error> {
        if self.0 {
            Ok(PATH.try_into().unwrap())
        } else {
            Err(Error::NoSuchDevice("missing".into()))
        }
    }
}
#[derive(Default)]
struct ServiceState {
    logs: Vec<String>,
    busy: bool,
    refuse: bool,
    enrolling: bool,
    fingers: Vec<String>,
}
struct Device(Arc<Mutex<ServiceState>>);
#[interface(name = "net.reactivated.Fprint.Device")]
impl Device {
    #[zbus(property, name = "name")]
    fn name(&self) -> &str {
        "Test reader"
    }
    #[zbus(property, name = "scan-type")]
    fn scan_type(&self) -> &str {
        "swipe"
    }
    #[zbus(property, name = "num-enroll-stages")]
    fn num_enroll_stages(&self) -> i32 {
        3
    }
    fn claim(
        &self,
        user: &str,
        #[zbus(header)] hdr: zbus::message::Header<'_>,
    ) -> Result<(), Error> {
        assert!(
            hdr.primary()
                .flags()
                .contains(zbus::message::Flags::AllowInteractiveAuth)
        );
        assert_eq!(user, "");
        let mut s = self.0.lock().unwrap();
        s.logs.push("Claim".into());
        if s.busy {
            Err(Error::AlreadyInUse("already in use".into()))
        } else {
            s.busy = true;
            Ok(())
        }
    }
    fn release(&self) -> Result<(), Error> {
        let mut s = self.0.lock().unwrap();
        s.logs.push("Release".into());
        if s.enrolling {
            return Err(Error::AlreadyInUse("stop first".into()));
        }
        s.busy = false;
        Ok(())
    }
    fn enroll_start(
        &self,
        finger: &str,
        #[zbus(header)] hdr: zbus::message::Header<'_>,
    ) -> Result<(), Error> {
        assert!(
            hdr.primary()
                .flags()
                .contains(zbus::message::Flags::AllowInteractiveAuth)
        );
        let mut s = self.0.lock().unwrap();
        s.logs.push(format!("EnrollStart:{finger}"));
        if s.refuse {
            return Err(Error::PermissionDenied("refused".into()));
        }
        assert!(s.busy);
        s.enrolling = true;
        Ok(())
    }
    fn enroll_stop(&self) {
        let mut s = self.0.lock().unwrap();
        s.logs.push("EnrollStop".into());
        s.enrolling = false
    }
    fn list_enrolled_fingers(&self, user: &str) -> Result<Vec<String>, Error> {
        assert_eq!(user, "");
        let s = self.0.lock().unwrap();
        if s.fingers.is_empty() {
            Err(Error::NoEnrolledPrints("empty".into()))
        } else {
            Ok(s.fingers.clone())
        }
    }
    fn delete_enrolled_finger(&self, finger: &str) {
        let mut s = self.0.lock().unwrap();
        assert!(s.busy);
        s.logs.push(format!("Delete:{finger}"));
        s.fingers.retain(|x| x != finger)
    }
}
struct Fixture {
    _bus: Bus,
    svc: Connection,
    ev: Rc<EventLoop>,
    reader: Rc<Reader>,
    state: Arc<Mutex<ServiceState>>,
}
impl Fixture {
    fn new() -> Self {
        let bus = Bus::new();
        let ev = EventLoop::new().unwrap();
        let svc = bus.serve(MANAGER_PATH, SERVICE, Manager(true));
        let state = Arc::new(Mutex::new(ServiceState {
            fingers: vec!["right-thumb".into(), "unknown".into(), "left-thumb".into()],
            ..Default::default()
        }));
        async_io::block_on(svc.native().object_server().at(PATH, Device(state.clone()))).unwrap();
        let reader = Reader::new(&ev, Some(bus.connect()));
        pump(&ev, || reader.is_listed());
        Self {
            _bus: bus,
            svc,
            ev,
            reader,
            state,
        }
    }
    fn enroll(&self) -> Rc<Enrollment> {
        self.reader.enroll(Finger::LeftIndex).unwrap()
    }
    fn emit(&self, code: &str, done: bool) {
        if code == "enroll-completed" {
            self.state.lock().unwrap().fingers = vec!["left-index-finger".into()]
        }
        async_io::block_on(self.svc.emit_signal(
            PATH,
            DEVICE_INTERFACE,
            "EnrollStatus",
            &(code, done),
        ))
        .unwrap()
    }
    fn wait_release(&self) {
        pump(&self.ev, || !self.state.lock().unwrap().busy);
    }
}
#[test]
fn reader_list_remove_errors_and_empty() {
    let f = Fixture::new();
    let m = &f.reader;
    assert!(m.is_ready() && m.is_available());
    assert_eq!(m.name(), "Test reader");
    assert_eq!(m.scan_type(), ScanType::Swipe);
    assert_eq!(m.enroll_stages(), 3);
    assert_eq!(m.enrolled(), [Finger::LeftThumb, Finger::RightThumb]);
    let result = Rc::new(RefCell::new(None));
    let callback = || {
        let result = result.clone();
        Some(Box::new(move |f, s| {
            result.replace(Some((f, s)));
        }) as Box<dyn FnOnce(Failure, String)>)
    };
    f.state.lock().unwrap().busy = true;
    m.remove(Finger::RightThumb, callback());
    pump(&f.ev, || result.borrow().is_some());
    assert_eq!(result.take().unwrap().0, Failure::InUse);
    f.state.lock().unwrap().busy = false;
    m.remove(Finger::RightThumb, callback());
    pump(&f.ev, || {
        result.borrow().is_some() && m.enrolled() == [Finger::LeftThumb]
    });
    assert_eq!(result.take().unwrap(), (Failure::None, String::new()));
    f.wait_release();
    f.state.lock().unwrap().fingers.clear();
    m.refresh();
    pump(&f.ev, || m.enrolled().is_empty());
    assert_eq!(m.list_error(), "");
}
#[test]
fn no_device_or_service() {
    let bus = Bus::new();
    let ev = EventLoop::new().unwrap();
    let r = Reader::new(&ev, Some(bus.connect()));
    pump(&ev, || r.is_ready());
    assert!(!r.is_available());
    let _s = bus.serve(MANAGER_PATH, SERVICE, Manager(false));
    let r = Reader::new(&ev, Some(bus.connect()));
    pump(&ev, || r.is_ready());
    assert!(r.enroll(Finger::RightIndex).is_none());
    assert!(!r.is_available());
}
#[test]
fn enrollment_progress_and_release() {
    let f = Fixture::new();
    let e = f.enroll();
    pump(&f.ev, || e.state() == State::Scanning);
    assert_eq!(e.finger(), Finger::LeftIndex);
    f.emit("enroll-too-fast", false);
    pump(&f.ev, || e.hint() == Hint::TooFast);
    f.emit("enroll-stage-passed", false);
    pump(&f.ev, || e.stages_passed() == 1);
    assert_eq!(e.hint(), Hint::None);
    f.emit("enroll-completed", true);
    pump(&f.ev, || e.is_finished());
    assert_eq!(e.state(), State::Completed);
    assert_eq!(e.stages_passed(), 3);
    pump(&f.ev, || f.reader.enrolled() == [Finger::LeftIndex]);
    f.wait_release();
    assert!(
        f.state
            .lock()
            .unwrap()
            .logs
            .ends_with(&["EnrollStop".into(), "Release".into()])
    );
}
#[test]
fn enrollment_errors_cancel_drop() {
    let f = Fixture::new();
    f.state.lock().unwrap().refuse = true;
    let e = f.enroll();
    pump(&f.ev, || e.is_finished());
    assert_eq!(e.failure(), Failure::NotAuthorized);
    f.wait_release();
    f.state.lock().unwrap().refuse = false;
    f.state.lock().unwrap().busy = true;
    let e = f.enroll();
    pump(&f.ev, || e.is_finished());
    assert_eq!(e.failure(), Failure::InUse);
    assert!(f.state.lock().unwrap().busy);
    f.state.lock().unwrap().busy = false;
    for (r, expected) in [
        ("enroll-duplicate", Failure::Duplicate),
        ("enroll-data-full", Failure::Full),
        ("enroll-disconnected", Failure::Disconnected),
        ("unknown", Failure::Failed),
    ] {
        let e = f.enroll();
        pump(&f.ev, || e.state() == State::Scanning);
        f.emit(r, true);
        pump(&f.ev, || e.is_finished());
        assert_eq!(e.failure(), expected);
        assert_eq!(e.error(), r);
        f.wait_release();
    }
    let e = f.enroll();
    pump(&f.ev, || e.state() == State::Scanning);
    e.cancel();
    assert_eq!(e.state(), State::Cancelled);
    f.wait_release();
    let e = f.enroll();
    pump(&f.ev, || e.state() == State::Scanning);
    drop(e);
    f.wait_release();
}
