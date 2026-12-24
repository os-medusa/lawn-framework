// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

mod support;
use lawn_clients::{powerprofiles as pp, timedate as td};
use lawn_toolkit::base::{dbus::zvariant::Str, dbus_types::Variant, event_loop::EventLoop};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use support::{peer::ServiceBus as Bus, pump};
use zbus::{interface, message::Header, object_server::SignalEmitter};
#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.freedesktop.timedate1")]
enum ClockError {
    InvalidTimezone(String),
    #[zbus(error)]
    ZBus(zbus::Error),
}
struct Clock {
    tz: String,
    ntp: bool,
    interactive: Arc<AtomicBool>,
}
#[interface(name = "org.freedesktop.timedate1")]
impl Clock {
    #[zbus(property)]
    fn timezone(&self) -> &str {
        &self.tz
    }
    #[zbus(property, name = "NTP")]
    fn ntp(&self) -> bool {
        self.ntp
    }
    #[zbus(property, name = "CanNTP")]
    fn can_ntp(&self) -> bool {
        true
    }
    #[zbus(name = "SetNTP")]
    async fn change_ntp(
        &mut self,
        v: bool,
        interactive: bool,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.interactive.store(
            interactive
                && hdr
                    .primary()
                    .flags()
                    .contains(zbus::message::Flags::AllowInteractiveAuth),
            Ordering::SeqCst,
        );
        // An arbitrary fixture condition, not a real system policy.
        if !v && self.tz == "Europe/Refuse" {
            return Err(zbus::fdo::Error::AccessDenied("NTP denied".into()));
        }
        self.ntp = v;
        self.n_t_p_changed(&emitter).await?;
        Ok(())
    }
    #[zbus(name = "SetTimezone")]
    async fn change_timezone(
        &mut self,
        v: String,
        interactive: bool,
        #[zbus(header)] hdr: Header<'_>,
    ) -> Result<(), ClockError> {
        self.interactive.store(
            interactive
                && hdr
                    .primary()
                    .flags()
                    .contains(zbus::message::Flags::AllowInteractiveAuth),
            Ordering::SeqCst,
        );
        if v == "Nowhere/Land" {
            return Err(ClockError::InvalidTimezone(
                "Invalid or not installed time zone".into(),
            ));
        }
        self.tz = v;
        Ok(())
    }
}
fn clock() -> (
    Bus,
    lawn_toolkit::base::dbus::Connection,
    Rc<EventLoop>,
    Rc<td::TimeDate>,
    Arc<AtomicBool>,
) {
    let b = Bus::new();
    let flag = Arc::new(AtomicBool::new(false));
    let _fake = b.serve(
        "/org/freedesktop/timedate1",
        "org.freedesktop.timedate1",
        Clock {
            tz: "Asia/Singapore".into(),
            ntp: true,
            interactive: flag.clone(),
        },
    );
    let ev = EventLoop::new().unwrap();
    let m = td::TimeDate::new(&ev, Some(b.connect()));
    (b, _fake, ev, m, flag)
}
fn reply(r: &Rc<RefCell<Option<String>>>) -> Option<Box<dyn FnOnce(String)>> {
    let r = r.clone();
    Some(Box::new(move |s| {
        r.replace(Some(s));
    }))
}
#[test]
fn reads_at_once_and_follows_changes() {
    let (_b, _fake, ev, m, flag) = clock();
    assert!(m.is_available() && m.ntp() && m.can_ntp());
    assert_eq!(m.timezone(), "Asia/Singapore");
    let changes = Rc::new(Cell::new(0));
    let counter = changes.clone();
    let _sub = m.changed.connect(move |()| counter.set(counter.get() + 1));
    let result = Rc::new(RefCell::new(None));
    m.set_ntp(false, reply(&result));
    pump(&ev, || result.borrow().is_some() && !m.ntp());
    assert_eq!(result.take().as_deref(), Some(""));
    assert!(changes.get() > 0 && flag.load(Ordering::SeqCst));
}
#[test]
fn sets_the_timezone() {
    let (_b, _fake, ev, m, flag) = clock();
    let result = Rc::new(RefCell::new(None));
    m.set_timezone("Europe/Berlin", reply(&result));
    pump(&ev, || result.borrow().is_some());
    assert_eq!(result.take().as_deref(), Some(""));
    assert_eq!(m.timezone(), "Europe/Berlin");
    m.set_timezone("Nowhere/Land", reply(&result));
    pump(&ev, || result.borrow().is_some());
    assert_eq!(
        result.take().as_deref(),
        Some("Invalid or not installed time zone")
    );
    assert_eq!(m.timezone(), "Europe/Berlin");
    assert!(flag.load(Ordering::SeqCst));
}
struct Profiles {
    active: String,
    profiles: Vec<String>,
    degraded: String,
    refuse: Arc<AtomicBool>,
}
#[interface(name = "org.freedesktop.UPower.PowerProfiles")]
impl Profiles {
    #[zbus(property)]
    fn profiles(&self) -> Vec<std::collections::HashMap<String, Variant>> {
        self.profiles
            .iter()
            .map(|p| {
                std::collections::HashMap::from([
                    ("Profile".into(), Str::from(p.to_string()).into()),
                    ("Driver".into(), Str::from("fake").into()),
                ])
            })
            .collect()
    }
    #[zbus(property)]
    fn active_profile(&self) -> String {
        self.active.clone()
    }
    #[zbus(property)]
    fn set_active_profile(&mut self, p: String) -> zbus::fdo::Result<()> {
        if self.refuse.load(Ordering::SeqCst) {
            return Err(zbus::fdo::Error::AccessDenied("refused".into()));
        }
        self.active = p;
        Ok(())
    }
    #[zbus(property)]
    fn performance_degraded(&self) -> String {
        self.degraded.clone()
    }
}
fn profiles() -> (
    Bus,
    lawn_toolkit::base::dbus::Connection,
    Rc<EventLoop>,
    Rc<pp::PowerProfiles>,
    Arc<AtomicBool>,
) {
    let bus = Bus::new();
    let ev = EventLoop::new().unwrap();
    let refuse = Arc::new(AtomicBool::new(false));
    let service = bus.serve(
        "/org/freedesktop/UPower/PowerProfiles",
        "org.freedesktop.UPower.PowerProfiles",
        Profiles {
            active: "balanced".into(),
            degraded: "".into(),
            profiles: vec![
                "power-saver".into(),
                "balanced".into(),
                "performance".into(),
            ],
            refuse: refuse.clone(),
        },
    );
    let m = pp::PowerProfiles::new(&ev, Some(bus.connect()));
    pump(&ev, || m.is_ready());
    (bus, service, ev, m, refuse)
}
#[test]
fn reads_the_profiles() {
    let (_b, _svc, _ev, m, _flag) = profiles();
    assert_eq!(m.profiles(), ["power-saver", "balanced", "performance"]);
    assert_eq!(m.active_profile(), "balanced");
    assert_eq!(m.performance_degraded(), "");
}
#[test]
fn a_chosen_profile_shows_at_once() {
    let (_b, service, ev, m, _flag) = profiles();
    let changes = Rc::new(Cell::new(0));
    let c = changes.clone();
    let _s = m
        .active_profile_changed
        .connect(move |_| c.set(c.get() + 1));
    m.set_active_profile("power-saver");
    assert_eq!(m.active_profile(), "power-saver");
    assert_eq!(changes.get(), 1);
    let svc = async_io::block_on(
        service
            .native()
            .object_server()
            .interface::<_, Profiles>("/org/freedesktop/UPower/PowerProfiles"),
    )
    .unwrap();
    pump(&ev, || {
        async_io::block_on(svc.get()).active == "power-saver"
    });
    // The marker follows the property echo on its ordered stream. Reading the
    // service value alone only proves the setter ran, not that the echo was dispatched.
    async_io::block_on(async {
        let mut f = svc.get_mut().await;
        f.degraded = "echo-barrier".into();
        f.performance_degraded_changed(svc.signal_emitter())
            .await
            .unwrap();
    });
    pump(&ev, || m.performance_degraded() == "echo-barrier");
    m.set_active_profile("turbo");
    assert_eq!(changes.get(), 1);
    assert_eq!(m.active_profile(), "power-saver");
}
#[test]
fn a_refused_profile_goes_back() {
    let (_b, _service, ev, m, refuse) = profiles();
    refuse.store(true, Ordering::SeqCst);
    m.set_active_profile("performance");
    assert_eq!(m.active_profile(), "performance");
    pump(&ev, || m.active_profile() == "balanced");
}
#[test]
fn follows_the_daemon() {
    let (_b, service, ev, m, _flag) = profiles();
    let svc = async_io::block_on(
        service
            .native()
            .object_server()
            .interface::<_, Profiles>("/org/freedesktop/UPower/PowerProfiles"),
    )
    .unwrap();
    let degraded = Rc::new(Cell::new(0));
    let d = degraded.clone();
    let _s = m
        .performance_degraded_changed
        .connect(move |()| d.set(d.get() + 1));
    let lists = Rc::new(Cell::new(0));
    let l = lists.clone();
    let _t = m.profiles_changed.connect(move |()| l.set(l.get() + 1));
    async_io::block_on(async {
        let mut f = svc.get_mut().await;
        f.degraded = "lap-detected".into();
        f.profiles.pop();
        f.performance_degraded_changed(svc.signal_emitter())
            .await
            .unwrap();
        f.profiles_changed(svc.signal_emitter()).await.unwrap()
    });
    pump(&ev, || {
        m.performance_degraded() == "lap-detected" && m.profiles() == ["power-saver", "balanced"]
    });
    assert_eq!(degraded.get(), 1);
    assert_eq!(lists.get(), 1);
}

#[test]
fn no_bus_does_not_retain_callbacks() {
    let ev = EventLoop::new().unwrap();
    let m = td::TimeDate::new(&ev, None);
    let retained = Rc::new(());
    let a = retained.clone();
    m.set_ntp(
        true,
        Some(Box::new(move |_| {
            drop(a);
            panic!("unexpected null-bus completion")
        })),
    );
    let b = retained.clone();
    m.set_timezone(
        "UTC",
        Some(Box::new(move |_| {
            drop(b);
            panic!("unexpected null-bus completion")
        })),
    );
    assert_eq!(Rc::strong_count(&retained), 1);
    assert!(!m.is_available());
    assert!(m.timezone().is_empty());
    assert!(!m.ntp());
    ev.dispatch().unwrap();
}

#[test]
fn setter_reports_errors_even_without_completion() {
    use lawn_toolkit::base::logging::{LogLevel, set_handler};
    use std::sync::Mutex;
    // The handler captures the relevant fixture messages without filtering other
    // tests' ordinary logger output.
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            set_handler(None)
        }
    }
    let _restore = Restore;
    set_handler(Some(Arc::new(move |category, level, text| {
        if category.name() == "lawn.framework.timedate" && level == LogLevel::Warning {
            sink.lock().unwrap().push(text.to_owned());
        }
    })));
    let (_bus, _fake, ev, m, _auth) = clock();
    let result = Rc::new(RefCell::new(None));
    m.set_timezone("Europe/Refuse", reply(&result));
    pump(&ev, || result.borrow().is_some());
    m.set_ntp(false, None);
    m.set_timezone("Nowhere/Land", None);
    pump(&ev, || {
        let lines = lines.lock().unwrap();
        lines
            .iter()
            .any(|s| s == "Failed to change automatic time sync: NTP denied")
            && lines
                .iter()
                .any(|s| s == "Failed to set timezone: Invalid or not installed time zone")
    });
    assert!(m.ntp());
    assert_eq!(m.timezone(), "Europe/Refuse");
}
