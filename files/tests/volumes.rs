// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

#[path = "volume_support/mod.rs"]
mod support;
use lawn_files::volume::{Interfaces, Objects, VolumeManager};
use lawn_toolkit::base::{
    dbus::{
        Connection,
        zvariant::{Str, Value},
    },
    dbus_types::{OwnedObjectPath, Variant, VariantMap},
    event_loop::EventLoop,
    signal::Subscription,
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
};
use support::{peer::ServiceBus as Bus, pump};
use zbus::{
    interface,
    message::{Flags, Header},
};
const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const DISK: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";
const DRIVE: &str = "/org/freedesktop/UDisks2/drives/usb";
const CRYPT: &str = "/org/freedesktop/UDisks2/block_devices/sdc1";
const CLEAR: &str = "/org/freedesktop/UDisks2/block_devices/dm_2d0";
const CRYPT_DRIVE: &str = "/org/freedesktop/UDisks2/drives/usb_encrypted";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const DR: &str = "org.freedesktop.UDisks2.Drive";
const OM: &str = "org.freedesktop.DBus.ObjectManager";
fn path(p: &str) -> OwnedObjectPath {
    p.try_into().unwrap()
}
fn vv(v: Value<'_>) -> Variant {
    v.try_to_owned().unwrap()
}
fn sv(s: &str) -> Variant {
    Str::from(s).into()
}
fn ov(p: &str) -> Variant {
    vv(Value::from(path(p)))
}
fn bytes(p: &str) -> Variant {
    vv(Value::from([p.as_bytes(), &[0]].concat()))
}
fn mp(points: &[&str]) -> VariantMap {
    VariantMap::from([(
        "MountPoints".into(),
        vv(Value::from(
            points
                .iter()
                .map(|s| [s.as_bytes(), &[0]].concat())
                .collect::<Vec<Vec<u8>>>(),
        )),
    )])
}
fn copy_props(m: &VariantMap) -> VariantMap {
    m.iter()
        .map(|(k, v)| (k.clone(), v.try_clone().unwrap()))
        .collect()
}
fn copy_interfaces(m: &Interfaces) -> Interfaces {
    m.iter().map(|(k, v)| (k.clone(), copy_props(v))).collect()
}
#[derive(Default)]
struct State {
    objects: Objects,
    calls: Vec<String>,
    interactive: bool,
    fail: bool,
    delay_unmount: bool,
}
impl State {
    fn calls(&mut self, name: &str, header: Header<'_>) -> zbus::fdo::Result<()> {
        self.calls.push(name.into());
        self.interactive &= header
            .primary()
            .flags()
            .contains(Flags::AllowInteractiveAuth);
        if self.fail {
            Err(zbus::fdo::Error::Failed("fixture refusal".into()))
        } else {
            Ok(())
        }
    }
    fn add(&mut self, block: &str, drive: &str, device: &str, label: &str, optical: bool) {
        self.objects.insert(
            path(drive),
            Interfaces::from([(
                DR.into(),
                VariantMap::from([
                    ("Removable".into(), true.into()),
                    ("Ejectable".into(), true.into()),
                    ("Optical".into(), optical.into()),
                ]),
            )]),
        );
        self.objects.insert(
            path(block),
            Interfaces::from([
                (
                    BLOCK.into(),
                    VariantMap::from([
                        ("Drive".into(), ov(drive)),
                        ("PreferredDevice".into(), bytes(device)),
                        ("IdLabel".into(), sv(label)),
                        ("Size".into(), 4096u64.into()),
                    ]),
                ),
                (FILESYSTEM.into(), mp(&[])),
            ]),
        );
    }
    fn crypt(&mut self) {
        self.add(CRYPT, CRYPT_DRIVE, "/dev/sdc1", "", false);
        let o = self.objects.get_mut(&path(CRYPT)).unwrap();
        o.remove(FILESYSTEM);
        o.insert(
            ENCRYPTED.into(),
            VariantMap::from([("CleartextDevice".into(), ov("/"))]),
        );
    }
}
#[derive(Clone)]
struct Manager(Arc<Mutex<State>>);
#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl Manager {
    fn get_managed_objects(&self) -> Objects {
        self.0
            .lock()
            .unwrap()
            .objects
            .iter()
            .map(|(p, i)| (p.clone(), copy_interfaces(i)))
            .collect()
    }
}
struct Fs(Arc<Mutex<State>>, bool);
#[interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl Fs {
    fn mount(
        &self,
        options: VariantMap,
        #[zbus(header)] hdr: Header<'_>,
    ) -> zbus::fdo::Result<String> {
        assert!(options.is_empty());
        let mut s = self.0.lock().unwrap();
        s.calls("Mount", hdr)?;
        let mount = if self.1 {
            "/media/Secret"
        } else {
            "/media/USB Café"
        };
        if self.1 {
            s.objects
                .get_mut(&path(CLEAR))
                .unwrap()
                .insert(FILESYSTEM.into(), mp(&[mount]));
        }
        Ok(mount.into())
    }
    async fn unmount(
        &self,
        options: VariantMap,
        #[zbus(header)] hdr: Header<'_>,
    ) -> zbus::fdo::Result<()> {
        assert!(options.is_empty());
        {
            let mut s = self.0.lock().unwrap();
            s.calls("Unmount", hdr)?;
        }
        while self.0.lock().unwrap().delay_unmount {
            async_io::Timer::after(std::time::Duration::from_millis(2)).await;
        }
        let mut s = self.0.lock().unwrap();
        if self.1 {
            s.objects
                .get_mut(&path(CLEAR))
                .unwrap()
                .insert(FILESYSTEM.into(), mp(&[]));
        }
        Ok(())
    }
}
struct Drive(Arc<Mutex<State>>);
#[interface(name = "org.freedesktop.UDisks2.Drive")]
impl Drive {
    fn eject(&self, o: VariantMap, #[zbus(header)] h: Header<'_>) -> zbus::fdo::Result<()> {
        assert!(o.is_empty());
        self.0.lock().unwrap().calls("Eject", h)
    }
    fn power_off(&self, o: VariantMap, #[zbus(header)] h: Header<'_>) -> zbus::fdo::Result<()> {
        assert!(o.is_empty());
        self.0.lock().unwrap().calls("PowerOff", h)
    }
}
struct Encrypted(Arc<Mutex<State>>);
#[interface(name = "org.freedesktop.UDisks2.Encrypted")]
impl Encrypted {
    fn unlock(
        &self,
        phrase: &str,
        o: VariantMap,
        #[zbus(header)] h: Header<'_>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        assert!(o.is_empty());
        let mut s = self.0.lock().unwrap();
        s.calls("Unlock", h)?;
        if phrase != "secret" {
            return Err(zbus::fdo::Error::Failed(
                if phrase == "wrong" {
                    "Operation not permitted"
                } else {
                    "Incorrect passphrase"
                }
                .into(),
            ));
        }
        s.objects.insert(
            path(CLEAR),
            Interfaces::from([
                (
                    BLOCK.into(),
                    VariantMap::from([
                        ("CryptoBackingDevice".into(), ov(CRYPT)),
                        ("PreferredDevice".into(), bytes("/dev/dm-0")),
                        ("IdLabel".into(), sv("Secret")),
                    ]),
                ),
                (FILESYSTEM.into(), mp(&[])),
            ]),
        );
        s.objects
            .get_mut(&path(CRYPT))
            .unwrap()
            .get_mut(ENCRYPTED)
            .unwrap()
            .insert("CleartextDevice".into(), ov(CLEAR));
        Ok(path(CLEAR))
    }
    fn lock(&self, o: VariantMap, #[zbus(header)] h: Header<'_>) -> zbus::fdo::Result<()> {
        assert!(o.is_empty());
        let mut s = self.0.lock().unwrap();
        s.calls("Lock", h)?;
        s.objects.remove(&path(CLEAR));
        s.objects
            .get_mut(&path(CRYPT))
            .unwrap()
            .get_mut(ENCRYPTED)
            .unwrap()
            .insert("CleartextDevice".into(), ov("/"));
        Ok(())
    }
}
type Outcome = (String, String, String);
#[derive(Default)]
struct Events {
    added: Vec<String>,
    changed: Vec<String>,
    removed: Vec<String>,
    done: Vec<Outcome>,
    failed: Vec<Outcome>,
    rejected: Vec<String>,
}
struct Fixture {
    bus: Bus,
    server: Connection,
    state: Arc<Mutex<State>>,
    ev: Rc<EventLoop>,
    manager: Rc<VolumeManager>,
    events: Rc<RefCell<Events>>,
    _subscriptions: Vec<Subscription>,
}
impl Fixture {
    fn new(setup: impl FnOnce(&mut State)) -> Self {
        let bus = Bus::new();
        let ev = EventLoop::new().unwrap();
        let mut state = State {
            interactive: true,
            ..Default::default()
        };
        state.add(DISK, DRIVE, "/dev/sdb1", "USB", true);
        setup(&mut state);
        let state = Arc::new(Mutex::new(state));
        let server = bus.serve(ROOT, SERVICE, Manager(state.clone()));
        async_io::block_on(async {
            let os = server.native().object_server();
            os.at(DISK, Fs(state.clone(), false)).await.unwrap();
            os.at(CLEAR, Fs(state.clone(), true)).await.unwrap();
            os.at(DRIVE, Drive(state.clone())).await.unwrap();
            os.at(CRYPT_DRIVE, Drive(state.clone())).await.unwrap();
            os.at(CRYPT, Encrypted(state.clone())).await.unwrap();
        });
        let manager = VolumeManager::new(&ev, Some(bus.connect()));
        let events: Rc<RefCell<Events>> = Default::default();
        let mut sub = Vec::new();
        macro_rules! connect {
            ($sig:ident,$field:ident) => {{
                let e = events.clone();
                sub.push(manager.$sig.connect(move |v| e.borrow_mut().$field.push(v)));
            }};
        }
        connect!(volume_added, added);
        connect!(volume_removed, removed);
        connect!(volume_changed, changed);
        connect!(operation_finished, done);
        connect!(operation_failed, failed);
        connect!(passphrase_rejected, rejected);
        Self {
            bus,
            server,
            state,
            ev,
            manager,
            events,
            _subscriptions: sub,
        }
    }
    fn wait(&self, f: impl Fn() -> bool) {
        pump(&self.ev, f)
    }
    fn props(&self, p: &str, iface: &str) {
        let delta = copy_props(&self.state.lock().unwrap().objects[&path(p)][iface]);
        async_io::block_on(self.server.emit_signal(
            p,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(iface, delta, Vec::<String>::new()),
        ))
        .unwrap()
    }
    fn clear_calls(&self) {
        self.state.lock().unwrap().calls.clear()
    }
    fn assert_calls(&self, calls: &[&str]) {
        assert_eq!(self.state.lock().unwrap().calls, calls)
    }
    fn remove_disk(&self) {
        self.state.lock().unwrap().objects.remove(&path(DISK));
        async_io::block_on(self.server.emit_signal(
            ROOT,
            OM,
            "InterfacesRemoved",
            &(path(DISK), vec![BLOCK, FILESYSTEM]),
        ))
        .unwrap()
    }
    fn owner(&self, up: bool) {
        async_io::block_on(async {
            if let Bus::Peer { .. } = &self.bus {
                let (old, new) = if up {
                    ("", "org.freedesktop.DBus")
                } else {
                    ("org.freedesktop.DBus", "")
                };
                self.server
                    .emit_signal(
                        "/org/freedesktop/DBus",
                        "org.freedesktop.DBus",
                        "NameOwnerChanged",
                        &(SERVICE, old, new),
                    )
                    .await
                    .unwrap();
            } else if up {
                assert!(self.server.request_name(SERVICE).await.unwrap())
            } else {
                assert!(self.server.release_name(SERVICE).await.unwrap())
            }
        })
    }
}
#[test]
fn lifecycle_and_operations() {
    let f = Fixture::new(|_| {});
    let m = &f.manager;
    f.wait(|| f.events.borrow().added.len() == 1);
    let v = m.volume(DISK);
    assert_eq!(v.device, Path::new("/dev/sdb1"));
    assert_eq!(v.name, "USB");
    assert!(v.optical);
    m.mount(DISK);
    f.wait(|| f.events.borrow().done.len() == 1);
    assert_eq!(f.events.borrow().done[0].2, "/media/USB Café");
    f.state.lock().unwrap().fail = true;
    m.unmount(DISK);
    f.wait(|| f.events.borrow().failed.len() == 1);
    assert_eq!(f.events.borrow().done.len(), 1);
    {
        let mut s = f.state.lock().unwrap();
        s.fail = false;
        s.objects
            .get_mut(&path(DISK))
            .unwrap()
            .insert(FILESYSTEM.into(), mp(&["/media/USB Café"]));
    }
    f.props(DISK, FILESYSTEM);
    f.wait(|| !f.events.borrow().changed.is_empty());
    assert_eq!(
        m.volume(DISK).mount_points,
        [PathBuf::from("/media/USB Café")]
    );
    f.clear_calls();
    m.eject(DISK);
    f.wait(|| f.events.borrow().done.len() == 2);
    f.assert_calls(&["Unmount", "Eject"]);
    {
        let mut s = f.state.lock().unwrap();
        s.fail = true;
        s.calls.clear()
    }
    m.eject(DISK);
    f.wait(|| f.events.borrow().failed.len() == 2);
    f.assert_calls(&["Unmount"]);
    m.mount("/missing");
    assert_eq!(f.events.borrow().failed.len(), 3);
    {
        let mut s = f.state.lock().unwrap();
        s.fail = false;
        let d = s
            .objects
            .get_mut(&path(DRIVE))
            .unwrap()
            .get_mut(DR)
            .unwrap();
        d.insert("Ejectable".into(), false.into());
        d.insert("CanPowerOff".into(), true.into());
    }
    f.props(DRIVE, DR);
    f.wait(|| m.volume(DISK).can_power_off);
    f.clear_calls();
    m.eject(DISK);
    m.mount(DISK);
    assert_eq!(f.events.borrow().failed.len(), 4);
    f.wait(|| f.events.borrow().done.len() == 3);
    f.assert_calls(&["Unmount", "PowerOff"]);
    f.owner(false);
    f.wait(|| f.events.borrow().removed.len() == 1);
    assert!(m.volumes().is_empty());
    f.owner(true);
    f.wait(|| f.events.borrow().added.len() == 2);
    f.remove_disk();
    f.wait(|| f.events.borrow().removed.len() == 2);
    assert!(m.volumes().is_empty());
    assert!(f.state.lock().unwrap().interactive);
}
#[test]
fn encrypted_volume_unlocks_mounts_and_locks() {
    let f = Fixture::new(State::crypt);
    let m = &f.manager;
    f.wait(|| !m.volume(CRYPT).id.is_empty());
    let v = m.volume(CRYPT);
    assert!(v.locked());
    assert!(!v.filesystem);
    assert!(v.name.ends_with(" Encrypted Volume"), "{}", v.name);
    m.mount(CRYPT);
    assert_eq!(f.events.borrow().failed.len(), 1);
    m.unlock(CRYPT, "wrong");
    f.wait(|| f.events.borrow().rejected.len() == 1);
    m.unlock(CRYPT, "mistyped");
    f.wait(|| f.events.borrow().rejected.len() == 2);
    assert_eq!(f.events.borrow().failed.len(), 1);
    f.clear_calls();
    m.unlock(CRYPT, "secret");
    f.wait(|| f.events.borrow().done.len() == 1);
    assert_eq!(
        f.events.borrow().done[0],
        (CRYPT.into(), "unlock".into(), "/media/Secret".into())
    );
    f.assert_calls(&["Unlock", "Mount"]);
    f.wait(|| !m.volume(CRYPT).mount_points.is_empty());
    let v = m.volume(CRYPT);
    assert_eq!(v.cleartext, CLEAR);
    assert!(v.filesystem);
    assert_eq!(v.name, "Secret");
    assert_eq!(v.mount_points, [PathBuf::from("/media/Secret")]);
    assert!(m.volume(CLEAR).id.is_empty());
    assert_eq!(m.volumes().len(), 2);
    f.clear_calls();
    m.unmount(CRYPT);
    f.wait(|| f.events.borrow().done.len() == 2 && m.volume(CRYPT).locked());
    f.assert_calls(&["Unmount", "Lock"]);
    m.unlock(CRYPT, "secret");
    f.wait(|| f.events.borrow().done.len() == 3 && !m.volume(CRYPT).mount_points.is_empty());
    f.clear_calls();
    m.eject(CRYPT);
    f.wait(|| f.events.borrow().done.len() == 4);
    f.assert_calls(&["Unmount", "Lock", "Eject"]);
    assert_eq!(f.events.borrow().failed.len(), 1);
    assert!(f.state.lock().unwrap().interactive);
}
#[test]
fn system_mount_points_are_left_out() {
    let f = Fixture::new(|s| {
        for (name, system, point) in [
            ("root", true, "/"),
            ("efi", true, "/boot/efi"),
            ("home", true, "/home"),
            ("var", true, "/var"),
            ("windows", true, ""),
            ("data", true, "/mnt/data"),
            ("stick", false, "/run/media/user/Stick"),
        ] {
            s.objects.insert(
                path(&format!("{ROOT}/block_devices/{name}")),
                Interfaces::from([
                    (
                        BLOCK.into(),
                        VariantMap::from([
                            ("PreferredDevice".into(), bytes(&format!("/dev/{name}"))),
                            ("IdLabel".into(), sv(name)),
                            ("HintSystem".into(), system.into()),
                            ("Size".into(), 4096u64.into()),
                        ]),
                    ),
                    (
                        FILESYSTEM.into(),
                        if point.is_empty() {
                            mp(&[])
                        } else {
                            mp(&[point])
                        },
                    ),
                ]),
            );
        }
    });
    let m = &f.manager;
    f.wait(|| m.volumes().len() == 5);
    let names = m.volumes().into_iter().map(|v| v.name).collect::<Vec<_>>();
    assert_eq!(names, ["data", "root", "USB", "stick", "windows"]);
    let windows = format!("{ROOT}/block_devices/windows");
    let stick = format!("{ROOT}/block_devices/stick");
    assert!(m.volume(&windows).system);
    assert!(!m.volume(&stick).system);
    f.state
        .lock()
        .unwrap()
        .objects
        .get_mut(&path(&stick))
        .unwrap()
        .insert(FILESYSTEM.into(), mp(&["/usr"]));
    f.props(&stick, FILESYSTEM);
    f.wait(|| f.events.borrow().removed.len() == 1);
    assert_eq!(f.events.borrow().removed[0], stick)
}

#[test]
fn stale_unmount_does_not_continue_after_owner_transition() {
    let f = Fixture::new(|s| {
        s.objects
            .get_mut(&path(DISK))
            .unwrap()
            .insert(FILESYSTEM.into(), mp(&["/media/USB Café"]));
        s.delay_unmount = true;
    });
    let m = &f.manager;
    f.wait(|| m.volume(DISK).filesystem);
    m.eject(DISK);
    f.wait(|| f.state.lock().unwrap().calls == ["Unmount"]);
    f.owner(false);
    f.wait(|| m.volumes().is_empty());
    f.owner(true);
    f.wait(|| m.volume(DISK).filesystem);
    f.state.lock().unwrap().delay_unmount = false;
    f.wait(|| !f.events.borrow().failed.is_empty());
    f.assert_calls(&["Unmount"]);
    assert_eq!(f.events.borrow().failed[0].1, "eject");
    assert!(f.events.borrow().done.is_empty());
}
