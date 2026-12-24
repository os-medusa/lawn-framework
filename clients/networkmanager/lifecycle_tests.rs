// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! No host buses, interfaces or profiles. The manager records exact wire arguments.
use super::{
    actions::Login,
    ap_history::History,
    lifecycle::{Activation, Join, JoinOptions},
    *,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst},
};
use zbus::interface;
const D: &str = "/org/freedesktop/NetworkManager/Devices/1";
const P: &str = "/org/freedesktop/NetworkManager/Settings/1";
const A: &str = "/org/freedesktop/NetworkManager/ActiveConnection/1";
const OLD: &str = "/org/freedesktop/NetworkManager/AccessPoint/1";
const FOUND: &str = "/org/freedesktop/NetworkManager/AccessPoint/2";
fn path(s: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(s).unwrap()
}
#[derive(Default)]
struct Calls {
    adds: Vec<(Settings, OwnedObjectPath, OwnedObjectPath)>,
    activates: Vec<OwnedObjectPath>,
    deactivates: Vec<OwnedObjectPath>,
    updates: usize,
    deletes: usize,
    scans: usize,
    reapplies: usize,
}
type Log = Arc<Mutex<Calls>>;
struct Manager(Log);
#[interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    #[zbus(property)]
    fn devices(&self) -> Vec<OwnedObjectPath> {
        vec![path(D)]
    }
    #[zbus(property)]
    fn active_connections(&self) -> Vec<OwnedObjectPath> {
        vec![path(A)]
    }
    #[zbus(property)]
    fn wireless_enabled(&self) -> bool {
        true
    }
    fn get_permissions(&self) -> BTreeMap<String, String> {
        [(
            "org.freedesktop.NetworkManager.settings.modify.system".into(),
            "yes".into(),
        )]
        .into()
    }
    fn add_and_activate_connection(
        &self,
        s: Settings,
        d: OwnedObjectPath,
        a: OwnedObjectPath,
    ) -> (OwnedObjectPath, OwnedObjectPath) {
        self.0.lock().unwrap().adds.push((s, d, a));
        (path(P), path(A))
    }
    fn activate_connection(
        &self,
        p: OwnedObjectPath,
        d: OwnedObjectPath,
        a: OwnedObjectPath,
    ) -> OwnedObjectPath {
        assert_eq!((d, a), (path(D), path("/")));
        self.0.lock().unwrap().activates.push(p);
        path(A)
    }
    fn deactivate_connection(&self, p: OwnedObjectPath) {
        self.0.lock().unwrap().deactivates.push(p);
    }
}
struct Dev(u32, Log);
#[interface(name = "org.freedesktop.NetworkManager.Device")]
impl Dev {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        self.0
    }
    fn reapply(&self, s: Settings, version: u64, flags: u32) {
        assert!(s.is_empty());
        assert_eq!((version, flags), (0, 0));
        self.1.lock().unwrap().reapplies += 1;
    }
    #[zbus(property)]
    fn managed(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn state(&self) -> u32 {
        30
    }
    #[zbus(property)]
    fn active_connection(&self) -> OwnedObjectPath {
        path(A)
    }
}
struct Wifi {
    list: Arc<AtomicUsize>,
    calls: Log,
}
#[interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wifi {
    #[zbus(property)]
    fn mode(&self) -> u32 {
        2
    }
    #[zbus(property)]
    fn last_scan(&self) -> i64 {
        100_000
    }
    #[zbus(property)]
    fn wireless_capabilities(&self) -> u32 {
        0x60
    }
    #[zbus(property)]
    fn access_points(&self) -> Vec<OwnedObjectPath> {
        match self.list.load(SeqCst) {
            0 => vec![path(OLD)],
            1 => vec![],
            _ => vec![path(FOUND)],
        }
    }
    fn request_scan(&self, _options: VariantMap) {
        self.calls.lock().unwrap().scans += 1;
    }
}
struct Ap;
#[interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
impl Ap {
    #[zbus(property)]
    fn ssid(&self) -> Vec<u8> {
        b"Fixture AP".to_vec()
    }
    #[zbus(property)]
    fn mode(&self) -> u32 {
        2
    }
    #[zbus(property)]
    fn flags(&self) -> u32 {
        0
    }
    #[zbus(property)]
    fn last_seen(&self) -> i32 {
        100
    }
    #[zbus(property)]
    fn strength(&self) -> u8 {
        65
    }
}
struct Active(Arc<AtomicU32>);
#[interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl Active {
    #[zbus(property)]
    fn state(&self) -> u32 {
        self.0.load(SeqCst)
    }
    #[zbus(property)]
    fn connection(&self) -> OwnedObjectPath {
        path(P)
    }
    #[zbus(property)]
    fn devices(&self) -> Vec<OwnedObjectPath> {
        vec![path(D)]
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        "Existing Wi-Fi"
    }
}
struct Profile(Mutex<Settings>, Log);
#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Profile {
    fn get_settings(&self) -> Settings {
        self.0.lock().unwrap().clone()
    }
    fn update(&self, s: Settings) {
        *self.0.lock().unwrap() = s;
        self.1.lock().unwrap().updates += 1;
    }
    fn delete(&self) {
        self.1.lock().unwrap().deletes += 1;
    }
}
struct Fixture {
    _b: support::peer::ServiceBus,
    srv: Connection,
    c: Client,
    calls: Log,
    list: Arc<AtomicUsize>,
    state: Arc<AtomicU32>,
}
impl Fixture {
    fn new(ty: u32) -> Self {
        let b = support::peer::ServiceBus::new();
        let srv = b.serve(ROOT, SERVICE, zbus::fdo::ObjectManager);
        let calls = Log::default();
        let list = Arc::new(AtomicUsize::new(0));
        let state = Arc::new(AtomicU32::new(2));
        let client = b.connect();
        let c = async_io::block_on(async {
            let os = srv.native().object_server();
            os.at(MANAGER, Manager(calls.clone())).await.unwrap();
            os.at(D, Dev(ty, calls.clone())).await.unwrap();
            os.at(
                D,
                Wifi {
                    list: list.clone(),
                    calls: calls.clone(),
                },
            )
            .await
            .unwrap();
            os.at(OLD, Ap).await.unwrap();
            os.at(A, Active(state.clone())).await.unwrap();
            Client::new(client).await.unwrap()
        });
        Self {
            _b: b,
            srv,
            c,
            calls,
            list,
            state,
        }
    }
    async fn profile(&self, s: Settings) {
        self.srv
            .native()
            .object_server()
            .at(P, Profile(Mutex::new(s), self.calls.clone()))
            .await
            .unwrap();
    }
}
#[test]
fn hotspot_reuses_uuid_and_names_replaced_network() {
    let f = Fixture::new(2);
    async_io::block_on(async {
        let s = f.c.snapshot().await.unwrap();
        let h = s.hotspot();
        assert!(h.allowed && h.active.is_none());
        assert_eq!(h.replaces.as_deref(), Some("Existing Wi-Fi"));
        assert_eq!(
            f.c.start_hotspot("Desk", "fixture pass").await.unwrap(),
            (path(A), Activation::Up)
        );
        let form = {
            let c = f.calls.lock().unwrap();
            assert_eq!(c.adds.len(), 1);
            let (s, d, a) = &c.adds[0];
            assert_eq!((d, a), (&path(D), &path("/")));
            assert_eq!(
                get::<String>(s["802-11-wireless"].get("mode")).as_deref(),
                Some("ap")
            );
            assert_eq!(
                get::<Vec<u8>>(s["802-11-wireless"].get("ssid")).unwrap(),
                b"Desk"
            );
            assert_eq!(
                get::<String>(s["ipv4"].get("method")).as_deref(),
                Some("shared")
            );
            s.clone()
        };
        let uuid = get::<String>(form["connection"].get("uuid")).unwrap();
        f.profile(form).await;
        assert_eq!(
            f.c.start_hotspot("Desk 2", "fixture pass").await.unwrap(),
            (path(A), Activation::Up)
        );
        let updated = f.c.settings(&path(P)).await.unwrap();
        assert_eq!(
            get::<String>(updated["connection"].get("uuid")).unwrap(),
            uuid
        );
        assert_eq!(
            get::<Vec<u8>>(updated["802-11-wireless"].get("ssid")).unwrap(),
            b"Desk 2"
        );
        assert_eq!(
            f.c.snapshot().await.unwrap().hotspot().active,
            Some(path(A))
        );
        f.c.stop_hotspot().await.unwrap();
        let c = f.calls.lock().unwrap();
        assert_eq!(c.adds.len(), 1);
        assert_eq!(c.updates, 1);
        assert_eq!(c.activates, vec![path(P)]);
        assert_eq!(c.deactivates, vec![path(A)]);
    });
}
#[test]
fn absent_hotspot_and_failed_join_are_reported() {
    let f = Fixture::new(2);
    async_io::block_on(async {
        f.state.store(4, SeqCst);
        f.profile(Settings::new()).await;
        assert!(matches!(
            f.c.join(
                &path(D),
                &path(OLD),
                &History::default(),
                JoinOptions {
                    login: Login::Personal(""),
                    user: "fixture",
                    locale: "C",
                    session_agent: None
                }
            )
            .await
            .unwrap(),
            Join::Started {
                state: Activation::Failed,
                ..
            }
        ));
        assert_eq!(f.calls.lock().unwrap().deletes, 1);
        f.srv
            .native()
            .object_server()
            .remove::<Active, _>(A)
            .await
            .unwrap();
        assert_eq!(
            f.c.start_hotspot("Desk", "fixture pass").await.unwrap(),
            (path(A), Activation::Removed)
        );
        assert_eq!(f.calls.lock().unwrap().deletes, 1);
    });
}
#[test]
fn wired_disconnect_does_not_disable_the_device() {
    let f = Fixture::new(1);
    async_io::block_on(f.c.disconnect_profile(Some(&path(P)), Some(&path(D)))).unwrap();
    assert_eq!(f.calls.lock().unwrap().deactivates, vec![path(A)]);
}
#[test]
fn remembered_join_waits_for_new_ap_after_scan() {
    let f = Fixture::new(2);
    async_io::block_on(async {
        let mut h = History::default();
        h.update(&f.c.snapshot().await.unwrap(), 170_000);
        f.list.store(1, SeqCst);
        f.srv
            .native()
            .object_server()
            .remove::<Ap, _>(OLD)
            .await
            .unwrap();
        h.update(&f.c.snapshot().await.unwrap(), 170_000);
        assert_eq!(h.remembered(&path(D)).count(), 1);
        let update = async {
            for _ in 0..200 {
                if f.calls.lock().unwrap().scans == 1 {
                    break;
                }
                async_io::Timer::after(Duration::from_millis(5)).await;
            }
            {
                let log = f.calls.lock().unwrap();
                assert_eq!(log.scans, 1);
                assert!(log.adds.is_empty());
            }
            f.list.store(2, SeqCst);
            f.srv.native().object_server().at(FOUND, Ap).await.unwrap();
        };
        let d = path(D);
        let old = path(OLD);
        let (joined, _) = futures_lite::future::zip(
            f.c.join(
                &d,
                &old,
                &h,
                JoinOptions {
                    login: Login::Personal(""),
                    user: "fixture",
                    locale: "C",
                    session_agent: None,
                },
            ),
            update,
        )
        .await;
        assert!(matches!(
            joined.unwrap(),
            Join::Started {
                state: Activation::Up,
                ..
            }
        ));
        let log = f.calls.lock().unwrap();
        assert_eq!(log.adds.len(), 1);
        assert_eq!(log.adds[0].2, path(FOUND));
        assert_eq!(log.deletes, 0);
    });
}

#[test]
fn vpn_form_is_saved_once_and_invalid_form_never_overwrites() {
    use super::{ip::string, schema::FieldType, vpn::Plugins, vpn_editor::Edit};
    use std::collections::HashMap;
    let f = Fixture::new(2);
    async_io::block_on(async {
        let old: Settings = [
            (
                "connection".into(),
                [
                    ("type".into(), string("vpn")),
                    ("id".into(), string("Office VPN")),
                    ("uuid".into(), string("office vpn")),
                    ("timestamp".into(), 1234u64.into()),
                ]
                .into(),
            ),
            (
                "vpn".into(),
                [
                    (
                        "service-type".into(),
                        string("org.freedesktop.NetworkManager.openvpn"),
                    ),
                    (
                        "data".into(),
                        HashMap::<String, String>::from([
                            ("connection-type".into(), "password".into()),
                            ("unknown-test-key".into(), "unchanged".into()),
                        ])
                        .into(),
                    ),
                ]
                .into(),
            ),
        ]
        .into();
        f.profile(old).await;
        let p = path(P);
        let plugins = Plugins::default();
        let form = f.c.vpn_form(&plugins, "", Some(&p)).await.unwrap();
        assert_eq!(form.kind, "openvpn");
        assert!(form.shared && !form.own_network_only && form.exportable);
        let mut edit = Edit {
            name: "Office HQ".into(),
            own_network_only: true,
            values: form
                .fields
                .iter()
                .map(|f| {
                    (
                        f.field.key.into(),
                        if f.field.ty == FieldType::Bool {
                            f.checked.to_string()
                        } else {
                            f.value.clone()
                        },
                    )
                })
                .collect(),
            ..Default::default()
        };
        assert_eq!(edit.values["connection-type"], "password");
        edit.values.insert("remote".into(), "vpn.example".into());
        edit.values.insert("username".into(), "fixture".into());
        edit.storage.insert("password".into(), 0);
        edit.secrets
            .insert("password".into(), "fixture-only".into());
        f.c.save_vpn(&plugins, Some(&p), &edit, "tester")
            .await
            .unwrap();
        let saved = f.c.settings(&p).await.unwrap();
        let info = &saved["connection"];
        assert_eq!(get::<String>(info.get("id")).unwrap(), "Office HQ");
        assert_eq!(get::<String>(info.get("uuid")).unwrap(), "office vpn");
        assert_eq!(
            get::<Vec<String>>(info.get("permissions")).unwrap(),
            ["user:tester:"]
        );
        assert_eq!(get::<u64>(info.get("timestamp")), Some(1234));
        let data = get::<HashMap<String, String>>(saved["vpn"].get("data")).unwrap();
        assert_eq!(data["username"], "fixture");
        assert_eq!(data["password-flags"], "1");
        assert_eq!(data["unknown-test-key"], "unchanged");
        assert_eq!(
            get::<HashMap<String, String>>(saved["vpn"].get("secrets")).unwrap()["password"],
            "fixture-only"
        );
        assert_eq!(get::<bool>(saved["ipv4"].get("never-default")), Some(true));
        edit.values.insert("remote".into(), String::new());
        assert!(
            f.c.save_vpn(&plugins, Some(&p), &edit, "tester")
                .await
                .is_err()
        );
        assert_eq!(f.calls.lock().unwrap().updates, 1);
    });
}

#[test]
fn external_plugin_import_and_export_use_only_the_injected_helper() {
    use super::{
        ip::string,
        vpn_files::{Imported, Nmcli},
    };
    use std::{fs, os::unix::fs::PermissionsExt};
    let f = Fixture::new(2);
    let temp = tempfile::tempdir().unwrap();
    let program = temp.path().join("fixture-cli");
    fs::write(
        &program,
        r#"#!/bin/sh
[ "$DBUS_SYSTEM_BUS_ADDRESS" = "unix:path=/no-real-bus-nm-test" ] || exit 7
case "$2" in
  import) [ "$4" = "openvpn" ] && exit 4
          [ "$4" = "vpnc" ] && printf 'added (12345678-1234-4134-8a34-123456789abc)' ;;
  export) [ "$3" = "uuid" ] && [ "$4" = "fixture-uuid" ] && printf 'fixture export' > "$5" ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    let input = temp.path().join("name ; shell literal.ovpn");
    fs::write(&input, "synthetic, not wg").unwrap();
    let cli = Nmcli::fixture("unix:path=/no-real-bus-nm-test", &program);
    let plugins = vpn::Plugins(
        ["vpnc", "openvpn"]
            .iter()
            .map(|s| vpn::Plugin {
                name: s.to_string(),
                services: vec![],
            })
            .collect(),
    );
    async_io::block_on(async {
        let r =
            f.c.import_vpn_file(&input, "test", &plugins, &cli)
                .await
                .unwrap();
        assert!(
            matches!(r,Imported::Plugin{uuid:Some(v)} if v=="12345678-1234-4134-8a34-123456789abc")
        );
        f.profile(
            [(
                "connection".into(),
                [
                    ("type".into(), string("vpn")),
                    ("uuid".into(), string("fixture-uuid")),
                ]
                .into(),
            )]
            .into(),
        )
        .await;
        let to = temp.path().join("out file.conf");
        f.c.export_vpn_file(&path(P), &to, &cli).await.unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"fixture export");
        assert_eq!(
            fs::metadata(to).unwrap().permissions().mode() & 0o777,
            0o600
        );
    });
}
struct SettingsApi(Arc<Mutex<Option<Settings>>>);
#[interface(name = "org.freedesktop.NetworkManager.Settings")]
impl SettingsApi {
    fn add_connection(&self, s: Settings) -> OwnedObjectPath {
        *self.0.lock().unwrap() = Some(s);
        path(P)
    }
}
#[test]
fn manual_vpn_and_wireguard_import_are_private_non_autoconnect() {
    use super::{
        vpn_editor::Edit,
        vpn_files::{Imported, Nmcli},
    };
    let f = Fixture::new(2);
    let capture = Arc::new(Mutex::new(None));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.wg.conf");
    std::fs::write(&file,"[Interface]\nPrivateKey=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\nAddress=192.0.2.3/32\nPostUp=not-executed\n").unwrap();
    let check = |s: &Settings| {
        let g = &s["connection"];
        assert_eq!(
            get::<Vec<String>>(g.get("permissions")).unwrap(),
            ["user:test:"]
        );
        assert_eq!(get::<bool>(g.get("autoconnect")), Some(false));
    };
    async_io::block_on(async {
        f.srv
            .native()
            .object_server()
            .at(SETTINGS, SettingsApi(capture.clone()))
            .await
            .unwrap();
        let plugins = vpn::Plugins::default();
        let edit = Edit {
            kind: "openvpn".into(),
            values: [
                ("remote".into(), "vpn.example".into()),
                ("connection-type".into(), "password".into()),
            ]
            .into(),
            ..Default::default()
        };
        f.c.save_vpn(&plugins, None, &edit, "test").await.unwrap();
        check(capture.lock().unwrap().as_ref().unwrap());
        let r =
            f.c.import_vpn_file(&file, "test", &plugins, &Nmcli::new(""))
                .await
                .unwrap();
        assert!(matches!(r, Imported::WireGuard(_)));
        let p = capture.lock().unwrap().take().unwrap();
        check(&p);
        assert_eq!(get::<String>(p["connection"].get("id")).unwrap(), "test.wg");
        f.profile(p).await;
        let form = f.c.vpn_form(&plugins, "", Some(&path(P))).await.unwrap();
        let wg = form.wireguard.unwrap();
        assert_eq!(wg.addresses, "192.0.2.3/32");
        assert!(wg.private_key.is_empty());
        let out = dir.path().join("must-not-overwrite");
        std::fs::write(&out, "existing").unwrap();
        assert!(
            f.c.export_vpn_file(&path(P), &out, &Nmcli::new(""))
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&out).unwrap(), b"existing");
    });
}
#[test]
fn saved_ip_is_reapplied_once_and_unchanged_form_is_not_rewritten() {
    let f = Fixture::new(1);
    async_io::block_on(async {
        let s = Settings::from([
            (
                "connection".into(),
                [
                    ("id".into(), ip::string("desk")),
                    ("timestamp".into(), 42u64.into()),
                ]
                .into(),
            ),
            (
                "ipv4".into(),
                [("method".into(), ip::string("auto"))].into(),
            ),
        ]);
        f.profile(s.clone()).await;
        let mut form = ip::form(&s);
        form.ipv4.method = "manual".into();
        form.ipv4.address = "192.0.2.3".into();
        form.ipv4.mask_or_prefix = "24".into();
        assert!(matches!(
            f.c.save_ip(&path(P), &form).await.unwrap(),
            actions::SaveResult::Saved { reapply: Ok(()) }
        ));
        let updated = f.c.settings(&path(P)).await.unwrap();
        assert_eq!(get::<u64>(updated["connection"].get("timestamp")), Some(42));
        assert_eq!(ip::form(&updated).ipv4.address, "192.0.2.3");
        assert!(matches!(
            f.c.save_ip(&path(P), &ip::form(&updated)).await.unwrap(),
            actions::SaveResult::Unchanged
        ));
        let c = f.calls.lock().unwrap();
        assert_eq!((c.updates, c.reapplies), (1, 1));
    });
}
#[test]
fn pending_hotspot_failure_is_delivered_from_state_signal() {
    let f = Fixture::new(2);
    f.state.store(1, SeqCst);
    async_io::block_on(async {
        let signal = async {
            for _ in 0..200 {
                if !f.calls.lock().unwrap().adds.is_empty() {
                    break;
                }
                async_io::Timer::after(Duration::from_millis(5)).await;
            }
            // A pending activation is still present. Repeat only until the first signal is received;
            // zip/race cancels the artificial emitter as soon as the result is observed.
            for _ in 0..20 {
                async_io::Timer::after(Duration::from_millis(10)).await;
                f.srv
                    .emit_signal(A, ACTIVE, "StateChanged", &(4u32, 3u32))
                    .await
                    .unwrap();
            }
            panic!("did not receive the fixture activation failure");
        };
        let start = async {
            let (_, state) = f.c.start_hotspot("Desk", "fixture pass").await.unwrap();
            assert_eq!(state, Activation::Failed);
        };
        futures_lite::future::race(start, signal).await;
    });
}
#[test]
fn connection_view_holds_pending_value_until_confirmed() {
    use super::connections::{ConnectionSettings, Edit};
    let f = Fixture::new(1);
    async_io::block_on(async {
        f.profile(
            [(
                "connection".into(),
                [
                    ("id".into(), ip::string("Old")),
                    ("timestamp".into(), 42u64.into()),
                ]
                .into(),
            )]
            .into(),
        )
        .await;
        let s = f.c.snapshot().await.unwrap();
        let v = ConnectionSettings::new(path(P));
        v.refresh(&s);
        assert_eq!(v.fields().name, "Old");
        assert!(v.fields().auto_connect && v.fields().available_to_other_users);
        v.update(&f.c, &s, Edit::Name("New")).await.unwrap();
        v.refresh(&s);
        assert_eq!(v.fields().name, "New");
        v.update(
            &f.c,
            &s,
            Edit::Availability(actions::Scope::User("fixture")),
        )
        .await
        .unwrap();
        assert!(!v.fields().available_to_other_users);
        let s = f.c.snapshot().await.unwrap();
        v.refresh(&s);
        assert_eq!(v.fields().name, "New");
        assert_eq!(
            get::<u64>(s.profiles[&path(P)]["connection"].get("timestamp")),
            Some(42)
        );
    });
}
#[test]
fn bridge_removes_only_owned_ports_and_refuses_ambiguous_identity() {
    struct Tracked {
        fields: Settings,
        readable: bool,
        path: &'static str,
        deleted: Arc<Mutex<Vec<String>>>,
    }
    #[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
    impl Tracked {
        fn get_settings(&self) -> zbus::fdo::Result<Settings> {
            if self.readable {
                Ok(self.fields.clone())
            } else {
                Err(zbus::fdo::Error::AccessDenied(
                    "fixture private profile".into(),
                ))
            }
        }
        fn delete(&self) {
            assert!(self.readable);
            self.deleted.lock().unwrap().push(self.path.into());
        }
    }
    let f = Fixture::new(1);
    let deleted = Arc::new(Mutex::new(Vec::new()));
    async_io::block_on(async {
        let setup = |key: &'static str,
                     ty: &str,
                     uuid: &str,
                     controller: &str,
                     master: &str,
                     readable: bool| {
            let mut fields = VariantMap::from([
                ("type".into(), ip::string(ty)),
                ("uuid".into(), ip::string(uuid)),
            ]);
            if !controller.is_empty() {
                fields.insert("controller".into(), ip::string(controller));
            }
            if !master.is_empty() {
                fields.insert("master".into(), ip::string(master));
            }
            let obj = Tracked {
                fields: [("connection".into(), fields)].into(),
                readable,
                path: key,
                deleted: deleted.clone(),
            };
            let srv = f.srv.clone();
            async move { srv.native().object_server().at(key, obj).await.unwrap() }
        };
        const ROOT_P: &str = "/org/freedesktop/NetworkManager/Settings/10";
        const FIRST: &str = "/org/freedesktop/NetworkManager/Settings/11";
        const OLD: &str = "/org/freedesktop/NetworkManager/Settings/12";
        setup(ROOT_P, "bridge", "bridge-uuid", "", "", true).await;
        setup(FIRST, "802-3-ethernet", "port1", "bridge-uuid", "", true).await;
        setup(OLD, "802-3-ethernet", "port2", "", "bridge-uuid", true).await;
        setup(
            "/org/freedesktop/NetworkManager/Settings/13",
            "802-3-ethernet",
            "other",
            "other-uuid",
            "",
            true,
        )
        .await;
        setup(
            "/org/freedesktop/NetworkManager/Settings/14",
            "802-3-ethernet",
            "conflict",
            "other-uuid",
            "bridge-uuid",
            true,
        )
        .await;
        setup(
            "/org/freedesktop/NetworkManager/Settings/15",
            "802-3-ethernet",
            "hidden",
            "bridge-uuid",
            "",
            false,
        )
        .await;
        const DUPE: &str = "/org/freedesktop/NetworkManager/Settings/16";
        setup(DUPE, "bridge", "bridge-uuid", "", "", true).await;
        assert!(f.c.remove_profile(&path(ROOT_P)).await.is_err());
        assert!(deleted.lock().unwrap().is_empty());
        f.srv
            .native()
            .object_server()
            .remove::<Tracked, _>(DUPE)
            .await
            .unwrap();
        f.c.remove_profile(&path(ROOT_P)).await.unwrap();
        assert_eq!(*deleted.lock().unwrap(), [FIRST, OLD, ROOT_P]);
    });
}
