// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use super::*;
use std::sync::{Arc, Mutex};
use zbus::{interface, zvariant::Str};
fn path(s: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(s).unwrap()
}
const DEV: &str = "/org/freedesktop/NetworkManager/Devices/1";
const HOT: &str = "/org/freedesktop/NetworkManager/Devices/2";
const PROFILE: &str = "/org/freedesktop/NetworkManager/Settings/1";
struct Manager {
    enabled: bool,
}
#[interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    #[zbus(property)]
    fn devices(&self) -> Vec<OwnedObjectPath> {
        vec![path(DEV), path(HOT)]
    }
    #[zbus(property)]
    fn wireless_enabled(&self) -> bool {
        self.enabled
    }
    #[zbus(property)]
    fn set_wireless_enabled(&mut self, v: bool) {
        self.enabled = v;
    }
    fn get_permissions(&self) -> BTreeMap<String, String> {
        [(
            "org.freedesktop.NetworkManager.settings.modify.system".into(),
            "yes".into(),
        )]
        .into()
    }
}
struct Device;
#[interface(name = "org.freedesktop.NetworkManager.Device")]
impl Device {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        2
    }
    #[zbus(property)]
    fn state_reason(&self) -> (u32, u32) {
        (30, 0)
    }
    #[zbus(property)]
    fn interface(&self) -> &str {
        "wlan0"
    }
}
struct Wifi {
    mode: u32,
    scanned: Arc<Mutex<usize>>,
}
#[interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wifi {
    #[zbus(property)]
    fn mode(&self) -> u32 {
        self.mode
    }
    fn request_scan(&self, options: VariantMap) {
        assert!(options.is_empty());
        *self.scanned.lock().unwrap() += 1;
    }
}
struct Profile {
    data: Mutex<Settings>,
}
#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Profile {
    fn get_settings(&self) -> Settings {
        self.data.lock().unwrap().clone()
    }
    fn update(&self, s: Settings) {
        *self.data.lock().unwrap() = s;
    }
}
#[test]
fn private_bus_reads_scans_updates_and_switches() {
    let b = support::peer::ServiceBus::new();
    let conn = b.serve(ROOT, SERVICE, zbus::fdo::ObjectManager);
    let client = b.connect();
    async_io::block_on(async {
        let srv = conn.native().object_server();
        srv.at(MANAGER, Manager { enabled: true }).await.unwrap();
        let count = Arc::new(Mutex::new(0));
        for (d, mode) in [(DEV, 2), (HOT, 3)] {
            srv.at(d, Device).await.unwrap();
            srv.at(
                d,
                Wifi {
                    mode,
                    scanned: count.clone(),
                },
            )
            .await
            .unwrap();
        }
        srv.at(
            PROFILE,
            Profile {
                data: Mutex::new(
                    [(
                        "connection".into(),
                        [
                            ("id".into(), Str::from("old").into()),
                            ("timestamp".into(), 42u64.into()),
                        ]
                        .into(),
                    )]
                    .into(),
                ),
            },
        )
        .await
        .unwrap();
        let c = Client::new(client).await.unwrap();
        let snap = c.snapshot().await.unwrap();
        assert!(snap.shares_new_connections());
        assert!(snap.enabled_connections().wireless);
        assert_eq!(snap.device_state(&path(DEV)), 30);
        assert_eq!(snap.scan_devices(Some("wlan0")), vec![path(DEV)]);
        assert!(c.request_scan(Some("other0")).await.unwrap().is_empty());
        let scans = c.request_scan(None).await.unwrap();
        assert_eq!(scans.len(), 1);
        assert!(scans[0].1.is_ok());
        assert_eq!(*count.lock().unwrap(), 1);
        let mut s = c.settings(&path(PROFILE)).await.unwrap();
        s.get_mut("connection")
            .unwrap()
            .insert("id".into(), Str::from("new").into());
        c.update(&path(PROFILE), &s).await.unwrap();
        let read = c.settings(&path(PROFILE)).await.unwrap();
        assert_eq!(
            get::<String>(read["connection"].get("id")).as_deref(),
            Some("new")
        );
        assert_eq!(get::<u64>(read["connection"].get("timestamp")), Some(42));
        c.set_wireless_enabled(false).await.unwrap();
        assert!(!c.snapshot().await.unwrap().enabled_connections().wireless);
        assert!(c.request_scan(None).await.unwrap().is_empty());
    });
}
struct EmptyDirectory;
#[interface(name = "org.freedesktop.DBus")]
impl EmptyDirectory {
    fn get_name_owner(&self, name: &str) -> zbus::fdo::Result<String> {
        Err(zbus::fdo::Error::NameHasNoOwner(format!(
            "No test owner for {name}"
        )))
    }
}
#[test]
fn no_owner_is_an_error() {
    if std::env::var("LAWN_TEST_PEER").as_deref() == Ok("1") {
        // Return the same named error a private daemon has for an absent service.
        use zbus::connection::{Builder, socket::Channel};
        async_io::block_on(async {
            let (a, b) = Channel::pair();
            let guid = zbus::Guid::generate();
            let _s = Builder::authenticated_socket(a, guid.clone())
                .unwrap()
                .p2p()
                .serve_at("/org/freedesktop/DBus", EmptyDirectory)
                .unwrap()
                .build()
                .await
                .unwrap();
            let c = Builder::authenticated_socket(b, guid)
                .unwrap()
                .p2p()
                .build()
                .await
                .unwrap();
            assert_eq!(
                Client::new(Connection::from_native(c))
                    .await
                    .err()
                    .unwrap()
                    .name,
                "org.freedesktop.DBus.Error.NameHasNoOwner"
            );
        });
    } else {
        let bus = support::Bus::new();
        assert!(async_io::block_on(Client::new(bus.connect())).is_err());
    }
}

/// No daemon, sockets, activation, or global environment: exercise the same zbus
/// methods against an explicitly constructed peer, including type signatures.
#[test]
fn in_process_wire_profile_roundtrip() {
    use zbus::connection::{Builder, socket::Channel};
    async_io::block_on(async {
        let (a, b) = Channel::pair();
        let guid = zbus::Guid::generate();
        let server = Builder::authenticated_socket(a, guid.clone())
            .unwrap()
            .p2p()
            .name(SERVICE)
            .unwrap()
            .serve_at(ROOT, zbus::fdo::ObjectManager)
            .unwrap()
            .serve_at(MANAGER, Manager { enabled: true })
            .unwrap()
            .serve_at(DEV, Device)
            .unwrap()
            .serve_at(
                DEV,
                Wifi {
                    mode: 2,
                    scanned: Default::default(),
                },
            )
            .unwrap()
            .serve_at(
                PROFILE,
                Profile {
                    data: Mutex::new(
                        [(
                            "connection".into(),
                            [("timestamp".into(), 42u64.into())].into(),
                        )]
                        .into(),
                    ),
                },
            )
            .unwrap()
            .build()
            .await
            .unwrap();
        let conn = Builder::authenticated_socket(b, guid)
            .unwrap()
            .p2p()
            .build()
            .await
            .unwrap();
        let c = Client {
            bus: Connection::from_native(conn),
            owner: SERVICE.to_owned(),
        };
        let s = c.snapshot().await.unwrap();
        assert_eq!(s.scan_devices(None), vec![path(DEV)]);
        assert!(s.shares_new_connections());
        let result = c.request_scan(None).await.unwrap();
        assert!(result[0].1.is_ok());
        let mut s = c.settings(&path(PROFILE)).await.unwrap();
        s.get_mut("connection")
            .unwrap()
            .insert("id".into(), Str::from("changed").into());
        c.update(&path(PROFILE), &s).await.unwrap();
        let s = c.settings(&path(PROFILE)).await.unwrap();
        assert_eq!(get::<u64>(s["connection"].get("timestamp")), Some(42));
        assert_eq!(
            get::<String>(s["connection"].get("id")).as_deref(),
            Some("changed")
        );
        c.set_wireless_enabled(false).await.unwrap();
        assert!(!c.snapshot().await.unwrap().enabled_connections().wireless);
        drop(server);
    });
}

#[test]
fn monitor_observes_wireless_change() {
    use lawn_toolkit::base::event_loop::EventLoop;
    let bus = support::peer::ServiceBus::new();
    let server = bus.serve(ROOT, SERVICE, zbus::fdo::ObjectManager);
    async_io::block_on(
        server
            .native()
            .object_server()
            .at(MANAGER, Manager { enabled: true }),
    )
    .unwrap();
    let ev = EventLoop::new().unwrap();
    let m = async_io::block_on(monitor::Monitor::new(&ev, bus.connect())).unwrap();
    support::pump(&ev, || {
        m.snapshot()
            .is_some_and(|s| s.enabled_connections().wireless)
    });
    let c = m.client().unwrap();
    async_io::block_on(c.set_wireless_enabled(false)).unwrap();
    support::pump(&ev, || {
        m.snapshot()
            .is_some_and(|s| !s.enabled_connections().wireless)
    });
}

#[test]
fn monitor_clears_and_reloads_after_owner_restart() {
    use lawn_toolkit::base::event_loop::EventLoop;
    let b = support::peer::ServiceBus::new();
    let first = b.serve(ROOT, SERVICE, zbus::fdo::ObjectManager);
    async_io::block_on(
        first
            .native()
            .object_server()
            .at(MANAGER, Manager { enabled: true }),
    )
    .unwrap();
    let ev = EventLoop::new().unwrap();
    let m = async_io::block_on(monitor::Monitor::new(&ev, b.connect())).unwrap();
    support::pump(&ev, || {
        m.snapshot()
            .is_some_and(|s| s.enabled_connections().wireless)
    });
    let old = m.client().unwrap();
    let send = |old: &str, new: &str| {
        async_io::block_on(first.emit_signal(
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "NameOwnerChanged",
            &(SERVICE, old, new),
        ))
        .unwrap()
    };
    let daemon = matches!(&b, support::peer::ServiceBus::Daemon(_));
    if daemon {
        assert!(async_io::block_on(first.release_name(SERVICE)).unwrap());
    } else {
        send(old.owner(), "");
    }
    support::pump(&ev, || m.client().is_none() && m.snapshot().is_none());
    // An update from the previous owner cannot repopulate the cleared model.
    async_io::block_on(old.set_wireless_enabled(false)).unwrap();
    let _second = if daemon {
        let n = b.connect();
        async_io::block_on(async {
            n.native()
                .object_server()
                .at(ROOT, zbus::fdo::ObjectManager)
                .await
                .unwrap();
            n.native()
                .object_server()
                .at(MANAGER, Manager { enabled: false })
                .await
                .unwrap();
            assert!(n.request_name(SERVICE).await.unwrap());
        });
        Some(n)
    } else {
        send("", old.owner());
        None
    };
    support::pump(&ev, || {
        m.snapshot()
            .is_some_and(|s| !s.enabled_connections().wireless)
    });
    if daemon {
        assert_ne!(m.client().unwrap().owner(), old.owner());
    }
}

#[test]
fn monitor_retries_an_initial_snapshot_error_without_a_signal() {
    use lawn_toolkit::base::event_loop::EventLoop;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    struct Flaky(Arc<AtomicUsize>);
    #[interface(name = "org.freedesktop.DBus.ObjectManager")]
    impl Flaky {
        fn get_managed_objects(&self) -> zbus::fdo::Result<ManagedObjects> {
            if self.0.fetch_add(1, SeqCst) == 0 {
                return Err(zbus::fdo::Error::Failed("Temporary fixture failure".into()));
            }
            Ok([(
                path(MANAGER),
                [(
                    SERVICE.into(),
                    [("WirelessEnabled".into(), true.into())].into(),
                )]
                .into(),
            )]
            .into())
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let b = support::peer::ServiceBus::new();
    let server = b.serve(ROOT, SERVICE, Flaky(calls.clone()));
    async_io::block_on(
        server
            .native()
            .object_server()
            .at(MANAGER, Manager { enabled: true }),
    )
    .unwrap();
    let ev = EventLoop::new().unwrap();
    let m = async_io::block_on(monitor::Monitor::new(&ev, b.connect())).unwrap();
    support::pump(&ev, || {
        m.snapshot()
            .is_some_and(|s| s.enabled_connections().wireless)
    });
    assert_eq!(calls.load(SeqCst), 2);
}
#[test]
fn rejected_vpn_activation_refreshes_without_a_profile_mutation() {
    use lawn_toolkit::base::event_loop::EventLoop;
    use std::{cell::Cell, rc::Rc};
    let bus = support::peer::ServiceBus::new();
    let server = bus.serve(ROOT, SERVICE, zbus::fdo::ObjectManager);
    async_io::block_on(async {
        let os = server.native().object_server();
        os.at(MANAGER, Manager { enabled: true }).await.unwrap();
        os.at(
            PROFILE,
            Profile {
                data: Mutex::new(
                    [
                        (
                            "connection".into(),
                            [
                                ("type".into(), ip::string("vpn")),
                                ("uuid".into(), ip::string("test")),
                            ]
                            .into(),
                        ),
                        (
                            "vpn".into(),
                            [(
                                "service-type".into(),
                                ip::string("org.freedesktop.NetworkManager.openvpn"),
                            )]
                            .into(),
                        ),
                    ]
                    .into(),
                ),
            },
        )
        .await
        .unwrap();
    });
    let ev = EventLoop::new().unwrap();
    let m = async_io::block_on(monitor::Monitor::new(&ev, bus.connect())).unwrap();
    support::pump(&ev, || {
        m.snapshot()
            .is_some_and(|s| s.profiles.contains_key(&path(PROFILE)))
    });
    let count = Rc::new(Cell::new(0));
    let cc = count.clone();
    let _slot = m.changed.connect(move |_| cc.set(cc.get() + 1));
    assert!(
        async_io::block_on(m.activate_profile(&path(PROFILE), &path("/"), &path("/"))).is_err()
    );
    support::pump(&ev, || count.get() > 0);
    let snap = m.snapshot().unwrap();
    let mut model = model::Model::default();
    model.rebuild(&snap, "C", &vpn::Plugins::default());
    let r = model.list(model::Type::Vpn, str::cmp)[0];
    assert!(!r.can_activate);
    assert!(r.status_message.contains("network-manager-openvpn"));
}
#[test]
fn shared_monitors_are_weak_and_queue_only_the_last_pre_ready_scan() {
    use lawn_toolkit::base::event_loop::EventLoop;
    use std::rc::Rc;
    let b = support::peer::ServiceBus::new();
    let srv = b.serve(ROOT, SERVICE, zbus::fdo::ObjectManager);
    let count = Arc::new(Mutex::new(0));
    async_io::block_on(async {
        let os = srv.native().object_server();
        os.at(MANAGER, Manager { enabled: true }).await.unwrap();
        os.at(DEV, Device).await.unwrap();
        os.at(
            DEV,
            Wifi {
                mode: 2,
                scanned: count.clone(),
            },
        )
        .await
        .unwrap();
    });
    let ev = EventLoop::new().unwrap();
    let c = b.connect();
    let first = async_io::block_on(monitor::Monitor::shared(&ev, c.clone())).unwrap();
    let second = async_io::block_on(monitor::Monitor::shared(&ev, c.clone())).unwrap();
    assert!(Rc::ptr_eq(&first, &second));
    assert!(first.snapshot().is_none());
    first.request_scan(Some("not-a-device"));
    second.request_scan(Some("wlan0"));
    // The queue must not run before the UI loop has delivered readiness; exactly one scan.
    assert_eq!(*count.lock().unwrap(), 0);
    support::pump(&ev, || {
        *count.lock().unwrap() == 1 && first.snapshot().is_some()
    });
    first.request_scan(Some("wlan0"));
    first.request_scan(Some("wlan0"));
    support::pump(&ev, || *count.lock().unwrap() == 3);
    let other_loop = EventLoop::new().unwrap();
    let isolated = async_io::block_on(monitor::Monitor::shared(&other_loop, c.clone())).unwrap();
    assert!(!Rc::ptr_eq(&first, &isolated));
    let weak = Rc::downgrade(&first);
    drop(first);
    drop(second);
    assert!(weak.upgrade().is_none());
    let recreated = async_io::block_on(monitor::Monitor::shared(&ev, c)).unwrap();
    assert!(recreated.snapshot().is_none());
}
