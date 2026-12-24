// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Stateful private-wire fixtures from client_test.cpp. Mutations on the fake manager do not
//! replace a model directly: every assertion waits for D-Bus delivery and the Lawn event loop.
use super::{
    ip::{Dict, array, string},
    model::{Model, Row},
    wifi::Security,
    *,
};
use lawn_toolkit::base::{event_loop::EventLoop, signal::Subscription};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};
use zbus::interface;
macro_rules! nm {
    ($tail:literal) => {
        concat!("/org/freedesktop/NetworkManager/", $tail)
    };
}
const ETH: &str = nm!("Devices/1");
const WIFI: &str = nm!("Devices/2");
const WIRED_P: &str = nm!("Settings/1");
const HOME_P: &str = nm!("Settings/2");
const WIRED_A: &str = nm!("ActiveConnection/1");
const ACTIVE_A: &str = nm!("ActiveConnection/2");
const NEW_P: &str = nm!("Settings/3");
const IP4: &str = nm!("IP4Config/1");
const STRONG: &str = nm!("AccessPoint/1");
const WEAK: &str = nm!("AccessPoint/2");
const CAFE: &str = nm!("AccessPoint/3");
const HIDDEN: &str = nm!("AccessPoint/4");
const LIBRARY: &str = nm!("AccessPoint/5");
const OFFICE: &str = nm!("AccessPoint/6");
fn p(s: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(s).unwrap()
}
fn path(s: &str) -> Variant {
    Variant::from(zbus::zvariant::ObjectPath::try_from(s.to_owned()).unwrap())
}
fn list(v: &[&str]) -> Variant {
    array(v.iter().map(|s| p(s)).collect())
}
fn inf(v: &[(&str, Variant)]) -> VariantMap {
    v.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}
fn group(v: &[(&str, VariantMap)]) -> BTreeMap<String, VariantMap> {
    v.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}
fn profile(name: &str, ty: &str, uuid: &str) -> Settings {
    group(&[(
        "connection",
        inf(&[
            ("id", string(name)),
            ("type", string(ty)),
            ("uuid", string(uuid)),
        ]),
    )])
}
#[derive(Default)]
struct Data {
    reads: usize,
    objects: ManagedObjects,
    profiles: BTreeMap<String, Settings>,
    calls: Vec<(Settings, OwnedObjectPath, OwnedObjectPath, String)>,
    scans: Vec<(VariantMap, String)>,
    disconnects: Vec<String>,
}
impl Data {
    fn populate() -> Self {
        let mut d = Self::default();
        let mut home = profile("Home", "802-11-wireless", "u-home");
        home.insert(
            "802-11-wireless".into(),
            inf(&[
                ("ssid", array(b"Home".to_vec())),
                ("mode", string("infrastructure")),
            ]),
        );
        home.insert(
            "802-11-wireless-security".into(),
            inf(&[("key-mgmt", string("wpa-psk"))]),
        );
        for (s, pr) in [
            (
                WIRED_P,
                profile("Wired connection 1", "802-3-ethernet", "u-wired"),
            ),
            (HOME_P, home),
        ] {
            d.profiles.insert(s.into(), pr);
            d.objects
                .insert(p(s), group(&[(CONNECTION, VariantMap::new())]));
        }
        d.objects.insert(
            p(MANAGER),
            group(&[(
                SERVICE,
                inf(&[
                    ("Devices", list(&[ETH, WIFI])),
                    ("ActiveConnections", list(&[WIRED_A])),
                    ("WirelessEnabled", true.into()),
                    ("WirelessHardwareEnabled", true.into()),
                    ("NetworkingEnabled", true.into()),
                ]),
            )]),
        );
        d.objects.insert(
            p(WIRED_A),
            group(&[(
                ACTIVE,
                inf(&[
                    ("Connection", path(WIRED_P)),
                    ("Devices", list(&[ETH])),
                    ("State", 2u32.into()),
                    ("Vpn", false.into()),
                    ("Id", string("Wired connection 1")),
                ]),
            )]),
        );
        let addr = |s: &str| {
            array(vec![Dict::from([
                ("address".into(), string(s)),
                ("prefix".into(), 24u32.into()),
            ])])
        };
        d.objects.insert(
            p(IP4),
            group(&[(
                "org.freedesktop.NetworkManager.IP4Config",
                inf(&[
                    ("AddressData", addr("192.168.1.5")),
                    ("Gateway", string("192.168.1.1")),
                    ("NameserverData", addr("192.168.1.1")),
                ]),
            )]),
        );
        for (s, ty, name, mac, st, act, pr) in [
            (
                ETH,
                1u32,
                "eth0",
                "02:00:00:00:00:01",
                100u32,
                WIRED_A,
                WIRED_P,
            ),
            (WIFI, 2, "wlan0", "02:00:00:00:00:02", 30, "/", HOME_P),
        ] {
            d.objects.insert(
                p(s),
                group(&[(
                    DEVICE,
                    inf(&[
                        ("DeviceType", ty.into()),
                        ("Managed", true.into()),
                        ("Interface", string(name)),
                        ("HwAddress", string(mac)),
                        ("State", st.into()),
                        ("Autoconnect", true.into()),
                        ("ActiveConnection", path(act)),
                        ("AvailableConnections", list(&[pr])),
                        ("Ip4Config", path(if s == ETH { IP4 } else { "/" })),
                    ]),
                )]),
            );
        }
        let aps = [STRONG, WEAK, CAFE, HIDDEN, LIBRARY, OFFICE];
        d.objects.get_mut(&p(WIFI)).unwrap().insert(
            WIRELESS.into(),
            inf(&[
                ("AccessPoints", list(&aps)),
                ("WirelessCapabilities", 127u32.into()),
                ("ActiveAccessPoint", path("/")),
                ("Mode", 2u32.into()),
                ("LastScan", 100_000i64.into()),
            ]),
        );
        for (i, (s, name, strength, rsn)) in [
            (STRONG, "Home", 70u8, 0x188u32),
            (WEAK, "Home", 40, 0x188),
            (CAFE, "Cafe", 50, 0),
            (HIDDEN, "", 60, 0x188),
            (LIBRARY, "Library", 30, 0x288),
            (OFFICE, "Office", 20, 0x188),
        ]
        .into_iter()
        .enumerate()
        {
            d.objects.insert(
                p(s),
                group(&[(
                    ACCESS_POINT,
                    inf(&[
                        ("Ssid", array(name.as_bytes().to_vec())),
                        ("Mode", 2u32.into()),
                        ("Flags", u32::from(rsn != 0).into()),
                        ("WpaFlags", 0u32.into()),
                        ("RsnFlags", rsn.into()),
                        ("Strength", strength.into()),
                        ("HwAddress", string(&format!("10:00:00:00:00:{i:02}"))),
                        ("LastSeen", 100i32.into()),
                    ]),
                )]),
            );
        }
        d
    }
}
type Shared = Arc<Mutex<Data>>;
struct OM(Shared);
#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl OM {
    fn get_managed_objects(&self) -> ManagedObjects {
        {
            let mut st = self.0.lock().unwrap();
            st.reads += 1;
            st.objects.clone()
        }
    }
}
struct Profile(Shared, String);
#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Profile {
    fn get_settings(&self) -> zbus::fdo::Result<Settings> {
        self.0
            .lock()
            .unwrap()
            .profiles
            .get(&self.1)
            .cloned()
            .ok_or_else(|| {
                zbus::fdo::Error::AccessDenied(
                    "This profile is private to another fixture user.".into(),
                )
            })
    }
}
struct Manager(Shared);
#[interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    fn get_permissions(&self) -> BTreeMap<String, String> {
        [(
            "org.freedesktop.NetworkManager.settings.modify.system".into(),
            "no".into(),
        )]
        .into()
    }
    #[zbus(property)]
    fn wireless_enabled(&self) -> bool {
        get(self.0.lock().unwrap().objects[&p(MANAGER)][SERVICE].get("WirelessEnabled")).unwrap()
    }
    #[zbus(property)]
    fn set_wireless_enabled(&mut self, v: bool) {
        self.0
            .lock()
            .unwrap()
            .objects
            .get_mut(&p(MANAGER))
            .unwrap()
            .get_mut(SERVICE)
            .unwrap()
            .insert("WirelessEnabled".into(), v.into());
    }
    fn add_and_activate_connection(
        &self,
        s: Settings,
        d: OwnedObjectPath,
        ap: OwnedObjectPath,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> (OwnedObjectPath, OwnedObjectPath) {
        let mut store = self.0.lock().unwrap();
        store.calls.push((
            s.clone(),
            d.clone(),
            ap.clone(),
            h.signature().to_string_no_parens(),
        ));
        let mut saved = s;
        if let Some(aps) = store.objects.get(&ap).and_then(|x| x.get(ACCESS_POINT)) {
            let id = aps["Ssid"].clone();
            saved
                .entry("802-11-wireless".into())
                .or_default()
                .insert("ssid".into(), id);
            if saved.contains_key("802-1x") {
                saved
                    .entry("802-11-wireless-security".into())
                    .or_default()
                    .insert("key-mgmt".into(), string("wpa-eap"));
            }
        }
        store.profiles.insert(NEW_P.into(), saved);
        store
            .objects
            .insert(p(NEW_P), group(&[(CONNECTION, VariantMap::new())]));
        store.objects.insert(
            p(ACTIVE_A),
            group(&[(
                ACTIVE,
                inf(&[
                    ("State", 2u32.into()),
                    ("Connection", path(NEW_P)),
                    ("Devices", array(vec![d])),
                ]),
            )]),
        );
        store
            .objects
            .get_mut(&p(MANAGER))
            .unwrap()
            .get_mut(SERVICE)
            .unwrap()
            .insert("ActiveConnections".into(), list(&[WIRED_A, ACTIVE_A]));
        (p(NEW_P), p(ACTIVE_A))
    }
}
struct Wifi(Shared);
#[interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wifi {
    fn request_scan(&self, o: VariantMap, #[zbus(header)] h: zbus::message::Header<'_>) {
        self.0
            .lock()
            .unwrap()
            .scans
            .push((o, h.signature().to_string_no_parens()));
    }
}
struct Ethernet(Shared);
#[interface(name = "org.freedesktop.NetworkManager.Device")]
impl Ethernet {
    fn disconnect(&self, #[zbus(header)] h: zbus::message::Header<'_>) {
        self.0
            .lock()
            .unwrap()
            .disconnects
            .push(h.path().unwrap().to_string());
    }
}
struct BusFixture {
    _bus: support::peer::ServiceBus,
    srv: Connection,
    store: Shared,
    ev: Rc<EventLoop>,
    mon: Rc<monitor::Monitor>,
    model: Rc<RefCell<Model>>,
    _subs: Vec<Subscription>,
}
impl BusFixture {
    fn new() -> Self {
        let b = support::peer::ServiceBus::new();
        let st = Arc::new(Mutex::new(Data::populate()));
        let srv = b.serve(ROOT, SERVICE, OM(st.clone()));
        async_io::block_on(async {
            let os = srv.native().object_server();
            os.at(MANAGER, Manager(st.clone())).await.unwrap();
            os.at(WIFI, Wifi(st.clone())).await.unwrap();
            os.at(ETH, Ethernet(st.clone())).await.unwrap();
            for s in [WIRED_P, HOME_P, NEW_P] {
                os.at(s, Profile(st.clone(), s.into())).await.unwrap();
            }
        });
        let ev = EventLoop::new().unwrap();
        let mon = async_io::block_on(monitor::Monitor::new(&ev, b.connect())).unwrap();
        let model = Rc::new(RefCell::new(Model::default()));
        let w = Rc::downgrade(&mon);
        let mm = model.clone();
        let plug = vpn::Plugins(vec![vpn::Plugin {
            name: "openvpn".into(),
            services: vec!["org.freedesktop.NetworkManager.openvpn".into()],
        }]);
        let sub = mon.changed.connect(move |_| {
            if let Some(s) = w.upgrade().and_then(|m| m.snapshot()) {
                mm.borrow_mut().rebuild_at(&s, "C", &plug, 170_000);
            } else {
                mm.borrow_mut().clear();
            }
        });
        let ww = Rc::downgrade(&mon);
        let mm = model.clone();
        let state = mon.active_state_changed.connect(move |(a, s, r)| {
            if let Some(snapshot) = ww.upgrade().and_then(|m| m.snapshot()) {
                mm.borrow_mut().record_active_state(&snapshot, &a, s, r);
            }
        });
        let out = Self {
            _bus: b,
            srv,
            store: st,
            ev,
            mon,
            model,
            _subs: vec![sub, state],
        };
        out.until(|| out.model.borrow().rows().len() == 5);
        out
    }
    fn until(&self, check: impl FnMut() -> bool) {
        support::pump(&self.ev, check)
    }
    fn row(&self, name: &str) -> Option<Row> {
        self.model
            .borrow()
            .rows()
            .iter()
            .find(|r| r.name == name)
            .cloned()
    }
    fn signal(&self, object: &str, iface: &str) {
        async_io::block_on(self.srv.emit_signal(
            object,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(iface, VariantMap::new(), Vec::<String>::new()),
        ))
        .unwrap();
    }
    fn set(&self, o: &str, i: &str, k: &str, v: Variant) {
        self.store
            .lock()
            .unwrap()
            .objects
            .get_mut(&p(o))
            .unwrap()
            .get_mut(i)
            .unwrap()
            .insert(k.into(), v);
        self.signal(o, i);
    }
    fn add_profile(&self, o: &str, data: Option<Settings>) {
        async_io::block_on(
            self.srv
                .native()
                .object_server()
                .at(o, Profile(self.store.clone(), o.into())),
        )
        .unwrap();
        let mut st = self.store.lock().unwrap();
        if let Some(v) = data {
            st.profiles.insert(o.into(), v);
        }
        st.objects
            .insert(p(o), group(&[(CONNECTION, VariantMap::new())]));
        drop(st);
        self.signal(MANAGER, SERVICE);
    }
    fn remove(&self, o: &str, i: &str) {
        self.store.lock().unwrap().objects.remove(&p(o));
        async_io::block_on(self.srv.emit_signal(
            ROOT,
            OBJECT_MANAGER,
            "InterfacesRemoved",
            &(p(o), vec![i.to_owned()]),
        ))
        .unwrap();
    }
}
#[test]
fn original_network_rows_hidden_and_changing_access_points_on_wire() {
    let f = BusFixture::new();
    let home = f.row("Home").unwrap();
    assert_eq!(
        (
            home.connection.as_str(),
            home.access_point.as_str(),
            home.signal,
            home.security
        ),
        (HOME_P, STRONG, 70, Security::Wpa2Psk)
    );
    let cafe = f.row("Cafe").unwrap();
    assert!(cafe.connection.is_empty());
    assert_eq!(cafe.security, Security::None);
    assert_eq!(f.row("Library").unwrap().security, Security::Wpa2Eap);
    let wired = f.row("Wired connection 1").unwrap();
    assert_eq!(wired.kind, model::Type::Wired);
    assert_eq!(wired.active_state, 2);
    assert_eq!(
        (
            wired.details.ipv4_address.as_str(),
            wired.details.gateway.as_str(),
            wired.details.name_server.as_str(),
            wired.details.mac_address.as_str()
        ),
        (
            "192.168.1.5",
            "192.168.1.1",
            "192.168.1.1",
            "02:00:00:00:00:01"
        )
    );
    f.set(HIDDEN, ACCESS_POINT, "Ssid", array(b"Garden".to_vec()));
    f.until(|| f.row("Garden").is_some());
    assert_eq!(f.model.borrow().rows().len(), 6);
    // Removing by age would retain a row, but should never beat a live AP of this SSID.
    f.set(
        WIFI,
        WIRELESS,
        "AccessPoints",
        list(&[WEAK, CAFE, HIDDEN, LIBRARY, OFFICE]),
    );
    f.until(|| f.row("Home").is_some_and(|r| r.access_point == WEAK));
    let weak = f.row("Home").unwrap();
    assert_eq!(weak.key, home.key);
    assert_eq!(weak.signal, 40);
}
#[test]
fn original_aged_hotspot_and_private_profile_wire_lifecycle() {
    let f = BusFixture::new();
    f.set(
        WIFI,
        WIRELESS,
        "AccessPoints",
        list(&[STRONG, WEAK, HIDDEN, LIBRARY, OFFICE]),
    );
    f.remove(CAFE, ACCESS_POINT);
    f.until(|| {
        f.model
            .borrow()
            .history()
            .remembered(&p(WIFI))
            .any(|(a, _)| a == CAFE)
    });
    let row = f.row("Cafe").unwrap();
    assert_eq!((row.access_point.as_str(), row.signal), (CAFE, 50));
    f.set(WIFI, WIRELESS, "LastScan", 170000i64.into());
    f.until(|| {
        f.mon
            .snapshot()
            .is_some_and(|s| get::<i64>(s.property(WIFI, WIRELESS, "LastScan")) == Some(170000))
    });
    assert!(f.row("Cafe").is_some());
    f.set(WIFI, WIRELESS, "LastScan", 170001i64.into());
    f.until(|| f.row("Cafe").is_none());
    assert!(
        !f.model
            .borrow()
            .history()
            .remembered(&p(WIFI))
            .any(|(a, _)| a == CAFE)
    );
    let g = BusFixture::new();
    let theirs = nm!("Settings/50");
    g.add_profile(theirs, None);
    g.store.lock().unwrap().objects.insert(
        p(ACTIVE_A),
        group(&[(
            ACTIVE,
            inf(&[
                ("State", 2u32.into()),
                ("Connection", path(theirs)),
                ("SpecificObject", path(CAFE)),
                ("Devices", list(&[WIFI])),
                ("Vpn", false.into()),
            ]),
        )]),
    );
    g.set(WIFI, WIRELESS, "ActiveAccessPoint", path(CAFE));
    g.set(WIFI, DEVICE, "ActiveConnection", path(ACTIVE_A));
    g.until(|| g.row("Cafe").is_some_and(|r| r.active_state == 2));
    assert!(g.row("Cafe").unwrap().connection.is_empty());
    assert!(
        g.mon
            .snapshot()
            .unwrap()
            .profile_errors
            .contains_key(&p(theirs))
    );
}
#[test]
fn original_typed_personal_enterprise_and_hidden_joins_on_wire() {
    use super::{
        actions::{HiddenSecurity, Login, Scope},
        ap_history::History,
        lifecycle::{Join, JoinOptions},
    };
    let f = BusFixture::new();
    let c = f.mon.client().unwrap();
    let h = History::default();
    let opt = |login| JoinOptions {
        login,
        user: "alice",
        locale: "C",
        session_agent: None,
    };
    async_io::block_on(async {
        assert!(matches!(
            c.join(
                &p(WIFI),
                &p(OFFICE),
                &h,
                opt(Login::Personal("fixture pass"))
            )
            .await
            .unwrap(),
            Join::Started { .. }
        ));
        {
            let a = f.store.lock().unwrap();
            let (s, d, ap, sig) = &a.calls[0];
            assert_eq!((d, ap, sig.as_str()), (&p(WIFI), &p(OFFICE), "a{sa{sv}}oo"));
            assert!(!s.contains_key("802-11-wireless"));
            let sec = &s["802-11-wireless-security"];
            assert!(!sec.contains_key("key-mgmt"));
            assert_eq!(get::<u32>(sec.get("psk-flags")), Some(1));
            assert_eq!(get::<String>(sec.get("psk")).unwrap(), "fixture pass");
            assert_eq!(get::<String>(s["connection"].get("id")).unwrap(), "Office");
            assert_eq!(
                get::<Vec<String>>(s["connection"].get("permissions")).unwrap(),
                ["user:alice:"]
            );
        }
        let snap = c.snapshot().await.unwrap();
        let net = snap.wireless_network(&p(LIBRARY), "C").unwrap();
        assert_eq!(
            (net.device, net.name, net.security),
            (p(WIFI), "Library".into(), Security::Wpa2Eap)
        );
        assert!(
            snap.wireless_network(&p(nm!("AccessPoint/99")), "C")
                .is_none()
        );
        c.join(
            &p(WIFI),
            &p(LIBRARY),
            &h,
            opt(Login::Enterprise {
                username: "alice",
                password: "test only",
            }),
        )
        .await
        .unwrap();
        {
            let a = f.store.lock().unwrap();
            let (s, _, ap, _) = &a.calls[1];
            assert_eq!(ap, &p(LIBRARY));
            assert!(
                !s.contains_key("802-11-wireless") && !s.contains_key("802-11-wireless-security")
            );
            let e = &s["802-1x"];
            assert_eq!(get::<Vec<String>>(e.get("eap")).unwrap(), ["peap", "ttls"]);
            assert_eq!(get::<String>(e.get("phase2-auth")).unwrap(), "mschapv2");
            assert_eq!(get::<String>(e.get("identity")).unwrap(), "alice");
            assert_eq!(get::<String>(e.get("password")).unwrap(), "test only");
            assert_eq!(get::<u32>(e.get("password-flags")), Some(1));
        }
        let saved = c.settings(&p(NEW_P)).await.unwrap();
        assert_eq!(
            get::<Vec<u8>>(saved["802-11-wireless"].get("ssid")).unwrap(),
            b"Library"
        );
        assert_eq!(
            get::<String>(saved["802-11-wireless-security"].get("key-mgmt")).unwrap(),
            "wpa-eap"
        );
        assert_eq!(c.snapshot().await.unwrap().active_connections().len(), 2);
        assert!(
            c.join(
                &p(WIFI),
                &p(OFFICE),
                &h,
                opt(Login::Enterprise {
                    username: "alice",
                    password: "test"
                })
            )
            .await
            .is_err()
        );
        assert!(
            c.join(&p(WIFI), &p(LIBRARY), &h, opt(Login::Personal("")))
                .await
                .is_err()
        );
        assert!(
            c.join(
                &p(WIFI),
                &p(LIBRARY),
                &h,
                opt(Login::Enterprise {
                    username: "",
                    password: "test"
                })
            )
            .await
            .is_err()
        );
        assert_eq!(f.store.lock().unwrap().calls.len(), 2);
        c.join_hidden(
            "Garden",
            HiddenSecurity::Wpa2Wpa3,
            "",
            "garden test",
            Scope::User("alice"),
        )
        .await
        .unwrap();
        assert!(
            c.join_hidden(
                &"x".repeat(33),
                HiddenSecurity::Open,
                "",
                "",
                Scope::User("alice")
            )
            .await
            .is_err()
        );
        let a = f.store.lock().unwrap();
        assert_eq!(a.scans.len(), 1);
        assert_eq!(a.scans[0].1, "a{sv}");
        assert_eq!(
            get::<Vec<Vec<u8>>>(a.scans[0].0.get("ssids")).unwrap(),
            vec![b"Garden".to_vec()]
        );
        let (s, _, _, _) = &a.calls[2];
        assert_eq!(
            get::<Vec<u8>>(s["802-11-wireless"].get("ssid")).unwrap(),
            b"Garden"
        );
        assert_eq!(get::<bool>(s["802-11-wireless"].get("hidden")), Some(true));
        let sec = &s["802-11-wireless-security"];
        assert_eq!(get::<String>(sec.get("key-mgmt")).unwrap(), "wpa-psk");
        assert_eq!(get::<Vec<String>>(sec.get("proto")).unwrap(), ["rsn"]);
    });
}
#[test]
fn original_switches_change_wireless_and_disconnect_only_ethernet() {
    let f = BusFixture::new();
    let c = f.mon.client().unwrap();
    let s = f.mon.snapshot().unwrap().enabled_connections();
    assert!(s.wireless && s.wired_available && s.wired_enabled);
    async_io::block_on(c.set_wireless_enabled(false)).unwrap();
    f.until(|| {
        f.mon
            .snapshot()
            .is_some_and(|s| !s.enabled_connections().wireless)
    });
    let r = async_io::block_on(c.set_wired_enabled(false)).unwrap();
    assert_eq!(r.len(), 1);
    assert!(r[0].1.is_ok());
    assert_eq!(f.store.lock().unwrap().disconnects, [ETH]);
}
#[test]
fn original_vpn_rows_and_failure_notifications_follow_wire_signals() {
    let f = BusFixture::new();
    let office = nm!("Settings/30");
    let branch = nm!("Settings/31");
    let wg = nm!("Settings/32");
    for (pr, n, k, t) in [
        (office, "Office VPN", "openvpn", 3000u64),
        (branch, "Branch", "l2tp", 2000),
        (wg, "Home WG", "wireguard", 1000),
    ] {
        let mut s = profile(
            n,
            if k == "wireguard" { "wireguard" } else { "vpn" },
            &n.to_lowercase(),
        );
        s.get_mut("connection")
            .unwrap()
            .insert("timestamp".into(), t.into());
        if k != "wireguard" {
            s.insert(
                "vpn".into(),
                inf(&[
                    (
                        "service-type",
                        string(&format!("org.freedesktop.NetworkManager.{k}")),
                    ),
                    (
                        "data",
                        std::collections::HashMap::<String, String>::from([(
                            "connection-type".into(),
                            "password".into(),
                        )])
                        .into(),
                    ),
                ]),
            );
        }
        f.add_profile(pr, Some(s));
    }
    f.until(|| f.model.borrow().rows().len() == 8);
    let r = f.row("Office VPN").unwrap();
    assert_eq!(
        (r.kind, r.vpn_kind.as_str(), r.can_activate, r.active_state),
        (model::Type::Vpn, "OpenVPN", true, 4)
    );
    let r = f.row("Branch").unwrap();
    assert!(!r.can_activate && r.status_message.contains("network-manager-l2tp"));
    assert_eq!(f.row("Home WG").unwrap().vpn_kind, "WireGuard");
    let failures = Rc::new(RefCell::new(Vec::new()));
    let copy = failures.clone();
    let _sub = f
        .mon
        .vpn_failed
        .connect(move |value| copy.borrow_mut().push(value));
    let a = nm!("ActiveConnection/60");
    f.store.lock().unwrap().objects.insert(
        p(a),
        group(&[
            (
                ACTIVE,
                inf(&[
                    ("Connection", path(office)),
                    ("Devices", list(&[])),
                    ("State", 2u32.into()),
                    ("Type", string("vpn")),
                    ("Id", string("Office VPN")),
                    ("Vpn", true.into()),
                ]),
            ),
            (VPN_ACTIVE, inf(&[("VpnState", 3u32.into())])),
        ]),
    );
    f.set(MANAGER, SERVICE, "ActiveConnections", list(&[WIRED_A, a]));
    f.until(|| f.row("Office VPN").is_some_and(|r| r.active_state == 1));
    f.set(a, VPN_ACTIVE, "VpnState", 5u32.into());
    f.until(|| f.row("Office VPN").is_some_and(|r| r.active_state == 2));
    for reason in [9u32, 2, 10] {
        async_io::block_on(
            f.srv
                .emit_signal(a, ACTIVE, "StateChanged", &(4u32, reason)),
        )
        .unwrap();
    }
    f.until(|| !failures.borrow().is_empty());
    assert_eq!(
        *failures.borrow(),
        [("Office VPN".to_owned(), vpn::failure_message(10).unwrap())]
    );
    f.remove(a, ACTIVE);
    f.set(MANAGER, SERVICE, "ActiveConnections", list(&[WIRED_A]));
    f.until(|| {
        f.row("Office VPN")
            .is_some_and(|r| r.active_state == 4 && !r.status_message.is_empty())
    });
}
#[test]
fn original_five_rows_disappear_and_reload_once_on_restart() {
    let f = BusFixture::new();
    let old = f.mon.client().unwrap();
    let peer = matches!(&f._bus, support::peer::ServiceBus::Peer { .. });
    let change = |from: &str, to: &str| {
        async_io::block_on(f.srv.emit_signal(
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "NameOwnerChanged",
            &(SERVICE, from, to),
        ))
        .unwrap()
    };
    assert_eq!(f.store.lock().unwrap().reads, 1);
    if peer {
        change(old.owner(), "")
    } else {
        assert!(async_io::block_on(f.srv.release_name(SERVICE)).unwrap());
    }
    f.until(|| f.mon.snapshot().is_none() && f.model.borrow().rows().is_empty());
    if peer {
        change("", old.owner())
    } else {
        assert!(async_io::block_on(f.srv.request_name(SERVICE)).unwrap());
    }
    f.until(|| f.mon.snapshot().is_some() && f.model.borrow().rows().len() == 5);
    assert_eq!(f.store.lock().unwrap().reads, 2);
}
