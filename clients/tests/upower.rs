// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

mod support;
use lawn_clients::upower::{BatteryStatus, DISPLAY_DEVICE, Device, HistoryType, PATH, SERVICE};
use lawn_toolkit::base::{dbus::Connection, dbus_types::OwnedObjectPath, event_loop::EventLoop};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, Ordering::SeqCst},
    },
};
use support::{peer::ServiceBus as Bus, pump};
use zbus::{interface, message::Header, object_server::SignalEmitter};
const BAT: &str = "/org/freedesktop/UPower/devices/battery_BAT0";
const CUT_PATH: &str = "/org/cutefish/Services/Battery";
struct Battery {
    present: bool,
    pct: f64,
    enabled: bool,
    flags: Arc<AtomicBool>,
    history: Arc<Mutex<(String, u32, u32)>>,
}
#[interface(name = "org.freedesktop.UPower.Device")]
impl Battery {
    #[zbus(property)]
    fn native_path(&self) -> &str {
        "BAT0"
    }
    #[zbus(property)]
    fn charge_threshold_supported(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn charge_threshold_enabled(&self) -> bool {
        self.enabled
    }
    #[zbus(property)]
    fn charge_start_threshold(&self) -> u32 {
        70
    }
    #[zbus(property)]
    fn charge_end_threshold(&self) -> u32 {
        90
    }
    #[zbus(property)]
    fn is_present(&self) -> bool {
        self.present
    }
    #[zbus(property, name = "Type")]
    fn device_type(&self) -> u32 {
        if self.present { 2 } else { 0 }
    }
    #[zbus(property)]
    fn percentage(&self) -> f64 {
        self.pct
    }
    async fn enable_charge_threshold(
        &mut self,
        v: bool,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(signal_emitter)] em: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.flags.store(
            hdr.primary()
                .flags()
                .contains(zbus::message::Flags::AllowInteractiveAuth),
            SeqCst,
        );
        if v == self.enabled {
            return Err(zbus::fdo::Error::Failed("Unchanged".into()));
        }
        self.enabled = v;
        self.charge_threshold_enabled_changed(&em).await?;
        Ok(())
    }
    fn get_history(&self, k: &str, span: u32, res: u32) -> Vec<(u32, f64, u32)> {
        *self.history.lock().unwrap() = (k.into(), span, res);
        vec![(300, 80.5, 1), (200, 70., 2), (100, 75., 2)]
    }
}
struct Power(bool);
#[interface(name = "org.freedesktop.UPower")]
impl Power {
    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.0
    }
}
struct Cut {
    pct: i32,
    bats: Vec<OwnedObjectPath>,
    refreshes: Arc<AtomicI32>,
}
#[interface(name = "org.cutefish.Services.Battery")]
impl Cut {
    #[zbus(property, name = "chargeState")]
    fn state(&self) -> i32 {
        2
    }
    #[zbus(property, name = "chargePercent")]
    fn percent(&self) -> i32 {
        self.pct
    }
    #[zbus(property, name = "statusString")]
    fn status(&self) -> &str {
        "Discharging"
    }
    #[zbus(property, name = "lastChargedPercent")]
    fn last(&self) -> i32 {
        100
    }
    #[zbus(property, name = "lastChargedSecs")]
    fn time(&self) -> i64 {
        1700000000
    }
    #[zbus(property, name = "batteries")]
    fn batteries(&self) -> Vec<OwnedObjectPath> {
        self.bats.clone()
    }
    #[zbus(name = "refresh")]
    fn refresh(&self) {
        self.refreshes.fetch_add(1, SeqCst);
    }
}
struct Fixture {
    bus: Bus,
    server: Connection,
    flags: Arc<AtomicBool>,
    history: Arc<Mutex<(String, u32, u32)>>,
    refreshes: Arc<AtomicI32>,
}
impl Fixture {
    fn new(battery: bool) -> Self {
        let bus = Bus::new();
        let server = bus.serve(PATH, SERVICE, Power(false));
        let flags = Arc::new(AtomicBool::new(false));
        let history = Arc::new(Mutex::new(Default::default()));
        let refreshes = Arc::new(AtomicI32::new(0));
        async_io::block_on(async {
            for p in [BAT, DISPLAY_DEVICE] {
                server
                    .native()
                    .object_server()
                    .at(
                        p,
                        Battery {
                            present: battery,
                            pct: 41.6,
                            enabled: false,
                            flags: flags.clone(),
                            history: history.clone(),
                        },
                    )
                    .await
                    .unwrap();
            }
            if matches!(bus, Bus::Daemon(_)) {
                assert!(server.request_name("org.cutefish.Services").await.unwrap());
            }
            if battery {
                server
                    .native()
                    .object_server()
                    .at(
                        CUT_PATH,
                        Cut {
                            pct: 64,
                            bats: vec![BAT.try_into().unwrap()],
                            refreshes: refreshes.clone(),
                        },
                    )
                    .await
                    .unwrap();
            }
        });
        Self {
            bus,
            server,
            flags,
            history,
            refreshes,
        }
    }
}
#[test]
fn device_threshold_and_history() {
    let f = Fixture::new(true);
    let ev = EventLoop::new().unwrap();
    let d = Device::new(&ev, BAT, Some(f.bus.connect()));
    let count = Rc::new(Cell::new(0));
    let c = count.clone();
    let _sub = d.properties_changed.connect(move |_| c.set(c.get() + 1));
    pump(&ev, || d.is_ready());
    assert_eq!(count.get(), 1);
    assert_eq!(d.native_path(), "BAT0");
    assert!(d.charge_threshold_supported());
    assert!(!d.charge_threshold_enabled());
    assert_eq!(
        (d.charge_start_threshold(), d.charge_end_threshold()),
        (70, 90)
    );
    async_io::block_on(d.enable_charge_threshold(true)).unwrap();
    assert!(f.flags.load(SeqCst));
    pump(&ev, || d.charge_threshold_enabled());
    assert_eq!(
        async_io::block_on(d.enable_charge_threshold(true))
            .unwrap_err()
            .message,
        "Unchanged"
    );
    let hist = async_io::block_on(d.history(HistoryType::Charge, 86400, 100)).unwrap();
    assert_eq!(hist.len(), 3);
    assert_eq!(
        (hist[0].time, hist[0].value, hist[0].state, hist[2].time),
        (300, 80.5, 1, 100)
    );
    assert_eq!(*f.history.lock().unwrap(), ("charge".into(), 86400, 100));
    assert!(async_io::block_on(d.history(HistoryType::Rate, 600, 10)).is_some());
    assert_eq!(f.history.lock().unwrap().0, "rate");
    let missing = Device::new(
        &ev,
        "/org/freedesktop/UPower/devices/battery_BAT9",
        Some(f.bus.connect()),
    );
    assert!(async_io::block_on(missing.history(HistoryType::Charge, 5, 3)).is_none());
}
#[test]
fn powered_session_follows_services() {
    let f = Fixture::new(true);
    let ev = EventLoop::new().unwrap();
    let c = f.bus.connect();
    let m = BatteryStatus::new(&ev, Some(c.clone()), Some(c));
    pump(&ev, || m.is_ready());
    assert!(m.is_available());
    assert_eq!(
        (
            m.charge_state(),
            m.charge_percent(),
            m.last_charged_percent(),
            m.last_charged_secs()
        ),
        (2, 64, 100, 1700000000)
    );
    assert_eq!(m.status_string(), "Discharging");
    assert_eq!(m.batteries(), [BAT]);
    assert!(!m.on_battery());
    async_io::block_on(async {
        let s = f
            .server
            .native()
            .object_server()
            .interface::<_, Cut>(CUT_PATH)
            .await
            .unwrap();
        let mut c = s.get_mut().await;
        c.pct = 65;
        c.bats.push(
            "/org/freedesktop/UPower/devices/battery_BAT1"
                .try_into()
                .unwrap(),
        );
        f.server
            .emit_signal(
                CUT_PATH,
                "org.cutefish.Services.Battery",
                "chargePercentChanged",
                &(0i32,),
            )
            .await
            .unwrap();
    });
    pump(&ev, || m.charge_percent() == 65 && m.batteries().len() == 2);
    async_io::block_on(async {
        let s = f
            .server
            .native()
            .object_server()
            .interface::<_, Power>(PATH)
            .await
            .unwrap();
        let mut p = s.get_mut().await;
        p.0 = true;
        p.on_battery_changed(s.signal_emitter()).await.unwrap()
    });
    pump(&ev, || m.on_battery() && f.refreshes.load(SeqCst) == 1);
    m.refresh();
    pump(&ev, || f.refreshes.load(SeqCst) == 2);
}
#[test]
fn login_and_absent_and_shared() {
    for present in [false, true] {
        let f = Fixture::new(present);
        let ev = EventLoop::new().unwrap();
        let m = BatteryStatus::new(&ev, None, Some(f.bus.connect()));
        pump(&ev, || m.is_ready());
        assert_eq!(m.is_available(), present);
        assert_eq!(m.charge_percent(), 42);
        assert_eq!(m.status_string(), "");
        m.refresh();
        assert_eq!(f.refreshes.load(SeqCst), 0);
        async_io::block_on(async {
            let s = f
                .server
                .native()
                .object_server()
                .interface::<_, Battery>(DISPLAY_DEVICE)
                .await
                .unwrap();
            let mut p = s.get_mut().await;
            p.pct = 80.2;
            p.percentage_changed(s.signal_emitter()).await.unwrap()
        });
        pump(&ev, || m.charge_percent() == 80);
        if !present {
            let c = f.bus.connect();
            let n = BatteryStatus::new(&ev, Some(c.clone()), Some(c));
            pump(&ev, || n.is_ready());
            assert!(!n.is_available());
            assert_eq!(n.charge_percent(), 0);
        }
        let first = BatteryStatus::shared_with(&ev, || (None, Some(f.bus.connect())));
        let second = BatteryStatus::shared_with(&ev, || panic!("existing shared instance"));
        assert!(Rc::ptr_eq(&first, &second));
        let weak = Rc::downgrade(&first);
        drop(first);
        drop(second);
        assert!(weak.upgrade().is_none());
    }
}
