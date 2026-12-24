// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! UDisks2 block aggregation and serialized asynchronous device operations.
use lawn_framework_common::{delivery::Registration, tr};
use lawn_toolkit::base::{
    dbus::{Connection, MatchRule, Reply, Slot},
    dbus_types::{OwnedObjectPath, Variant, VariantMap},
    event_loop::EventLoop,
    i18n,
    locale::{DataSizeFormat, Locale},
    signal::Signal,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, VecDeque},
    rc::Rc,
    time::Duration,
};
const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const PROPS: &str = "org.freedesktop.DBus.Properties";
pub type Interfaces = BTreeMap<String, VariantMap>;
pub type Objects = HashMap<OwnedObjectPath, Interfaces>;
type ReplyEvent = (String, String, String);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Volume {
    pub id: String,
    pub drive: String,
    pub device: std::path::PathBuf,
    pub name: String,
    pub icon: String,
    pub mount_points: Vec<std::path::PathBuf>,
    pub size: u64,
    pub filesystem: bool,
    pub system: bool,
    pub encrypted: bool,
    pub cleartext: String,
    pub optical: bool,
    pub removable: bool,
    pub ejectable: bool,
    pub can_power_off: bool,
}
impl Volume {
    pub fn locked(&self) -> bool {
        self.encrypted && self.cleartext.is_empty()
    }
}
fn value<T: TryFrom<Variant> + Default>(v: &VariantMap, k: &str) -> T {
    v.get(k)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| T::try_from(v).ok())
        .unwrap_or_default()
}
fn path(v: &VariantMap, k: &str) -> String {
    v.get(k)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| OwnedObjectPath::try_from(v).ok())
        .map(|p| p.to_string())
        .unwrap_or_default()
}
fn is_set(p: &str) -> bool {
    !p.is_empty() && p != "/"
}
fn filesystem_path(v: &Volume) -> String {
    if v.encrypted {
        v.cleartext.clone()
    } else {
        v.id.clone()
    }
}
fn decode_path(mut bytes: Vec<u8>) -> std::path::PathBuf {
    use std::os::unix::ffi::OsStringExt;
    if bytes.last() == Some(&0) {
        bytes.pop();
    }
    std::ffi::OsString::from_vec(bytes).into()
}
fn hidden_mount(p: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let p = p.as_os_str().as_bytes();
    !(p == b"/"
        || p == b"/mnt"
        || [
            b"/media/".as_slice(),
            b"/run/media/".as_slice(),
            b"/mnt/".as_slice(),
        ]
        .iter()
        .any(|x| p.starts_with(x)))
}
fn extract(objects: &Objects) -> BTreeMap<String, Volume> {
    let by_path: HashMap<&str, &Interfaces> =
        objects.iter().map(|(p, o)| (p.as_str(), o)).collect();
    let mut next = BTreeMap::new();
    let empty = VariantMap::new();
    for (p, ifaces) in objects {
        let Some(b) = ifaces.get(BLOCK) else { continue };
        if value::<bool>(b, "HintIgnore") || is_set(&path(b, "CryptoBackingDevice")) {
            continue;
        }
        let mut v = Volume {
            id: p.to_string(),
            drive: path(b, "Drive"),
            ..Default::default()
        };
        let d = by_path
            .get(v.drive.as_str())
            .and_then(|o| o.get(DRIVE))
            .unwrap_or(&empty);
        let mut contents = ifaces;
        let mut cleartext_block = None;
        if let Some(e) = ifaces.get(ENCRYPTED) {
            v.encrypted = true;
            let clear = path(e, "CleartextDevice");
            if is_set(&clear)
                && let Some(other) = by_path.get(clear.as_str())
            {
                v.cleartext = clear;
                contents = other;
                cleartext_block = contents.get(BLOCK);
            }
        }
        v.device = decode_path(value(b, "PreferredDevice"));
        v.size = value(b, "Size");
        v.filesystem = contents.contains_key(FILESYSTEM);
        v.system = value(b, "HintSystem");
        v.optical = value(d, "Optical");
        v.removable = value::<bool>(d, "Removable") || value::<String>(d, "ConnectionBus") == "usb";
        v.ejectable = value(d, "Ejectable");
        v.can_power_off = value(d, "CanPowerOff");
        v.name = value(b, "HintName");
        if v.name.is_empty()
            && let Some(clear) = cleartext_block
        {
            v.name = value(clear, "IdLabel")
        }
        if v.name.is_empty() {
            v.name = value(b, "IdLabel")
        }
        if v.name.is_empty() {
            v.name = if v.size != 0 {
                let size =
                    Locale::system().formatted_data_size(v.size as i64, 2, DataSizeFormat::Iec);
                i18n::format(
                    &tr(if v.encrypted {
                        "{size} Encrypted Volume"
                    } else {
                        "{size} Volume"
                    }),
                    &[("size", &size)],
                )
            } else {
                v.device
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }
        }
        v.icon = value(b, "HintIconName");
        if v.icon.is_empty() {
            v.icon = if v.optical {
                "drive-optical"
            } else if v.removable {
                "drive-removable-media"
            } else {
                "drive-harddisk"
            }
            .into()
        }
        if let Some(fs) = contents.get(FILESYSTEM) {
            v.mount_points = value::<Vec<Vec<u8>>>(fs, "MountPoints")
                .into_iter()
                .map(decode_path)
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        }
        if v.mount_points.iter().any(|p| hidden_mount(p)) {
            continue;
        }
        next.insert(v.id.clone(), v);
    }
    next
}
#[derive(Clone)]
struct Step {
    path: String,
    interface: &'static str,
    method: &'static str,
    phrase: Option<String>,
}
impl Step {
    fn new(path: String, interface: &'static str, method: &'static str) -> Self {
        Self {
            path,
            interface,
            method,
            phrase: None,
        }
    }
}
enum StepResult {
    Unit,
    Mounted(String),
    Unlocked(OwnedObjectPath),
}
pub struct VolumeManager {
    bus: Option<Connection>,
    delivery: Registration<Self>,
    objects: RefCell<Objects>,
    volumes: RefCell<BTreeMap<String, Volume>>,
    pending: RefCell<BTreeMap<String, String>>,
    refreshing: Cell<bool>,
    again: Cell<bool>,
    owner: RefCell<Option<String>>,
    generation: Cell<u64>,
    next: Cell<u64>,
    calls: RefCell<BTreeMap<u64, Slot>>,
    matches: RefCell<Vec<Slot>>,
    pub volume_added: Signal<String>,
    pub volume_removed: Signal<String>,
    pub volume_changed: Signal<String>,
    pub operation_finished: Signal<ReplyEvent>,
    pub operation_failed: Signal<ReplyEvent>,
    pub passphrase_rejected: Signal<String>,
    pub error_occurred: Signal<String>,
}
impl VolumeManager {
    pub fn system(ev: &EventLoop) -> Rc<Self> {
        Self::new(ev, Connection::system().ok())
    }
    pub fn new(ev: &EventLoop, bus: Option<Connection>) -> Rc<Self> {
        let m = Rc::new_cyclic(|w| Self {
            bus: bus.clone(),
            delivery: Registration::new(ev, w.clone()),
            objects: Default::default(),
            volumes: Default::default(),
            pending: Default::default(),
            refreshing: Default::default(),
            again: Default::default(),
            owner: Default::default(),
            generation: Default::default(),
            next: Default::default(),
            calls: Default::default(),
            matches: Default::default(),
            volume_added: Default::default(),
            volume_removed: Default::default(),
            volume_changed: Default::default(),
            operation_finished: Default::default(),
            operation_failed: Default::default(),
            passphrase_rejected: Default::default(),
            error_occurred: Default::default(),
        });
        if let Some(bus) = bus {
            // A refresh is coalesced whenever an object or property signal arrives.
            // Raw MatchRule sender matching on paired tests is not daemon owner routing;
            // actual bus AddMatch enforces the service's current sender.
            for (path, interface, member) in [
                (ROOT, MANAGER, "InterfacesAdded"),
                (ROOT, MANAGER, "InterfacesRemoved"),
                ("", PROPS, "PropertiesChanged"),
            ] {
                let to = m.delivery.address();
                let rule = MatchRule {
                    sender: SERVICE.into(),
                    path: path.into(),
                    path_namespace: if path.is_empty() {
                        ROOT.into()
                    } else {
                        String::new()
                    },
                    interface: interface.into(),
                    member: member.into(),
                    ..Default::default()
                };
                if let Ok(slot) =
                    async_io::block_on(bus.on_signal(&rule, move |_| to.post(|m| m.refresh())))
                {
                    m.matches.borrow_mut().push(slot)
                }
            }
            let to = m.delivery.address();
            match async_io::block_on(bus.watch_name(SERVICE, move |owner| {
                let owner = owner.to_owned();
                to.post(move |m| {
                    let up = !owner.is_empty();
                    if m.owner.borrow().as_deref() == Some(&owner) {
                        return;
                    }
                    let first = m.owner.replace(Some(owner)).is_none();
                    if !first {
                        m.generation.set(m.generation.get().wrapping_add(1));
                        m.objects.borrow_mut().clear();
                        m.rebuild();
                    }
                    // The first GetManagedObjects can activate UDisks if its
                    // name isn't owned yet. Only subsequent owner-bound
                    // snapshots may publish volumes.
                    if first || up {
                        m.refresh()
                    }
                });
            })) {
                Ok(slot) => m.matches.borrow_mut().push(slot),
                Err(e) => m.error_occurred.emit(e.message),
            }
        }
        m
    }
    pub fn volumes(&self) -> Vec<Volume> {
        self.volumes.borrow().values().cloned().collect()
    }
    pub fn volume(&self, id: &str) -> Volume {
        self.volumes.borrow().get(id).cloned().unwrap_or_default()
    }
    fn call_id(&self) -> u64 {
        let n = self.next.get().checked_add(1).expect("volume call id");
        self.next.set(n);
        n
    }
    fn refresh(&self) {
        let Some(bus) = &self.bus else { return };
        let Some(owner) = self.owner.borrow().clone() else {
            return;
        };
        if self.refreshing.replace(true) {
            self.again.set(true);
            return;
        }
        let id = self.call_id();
        let g = self.generation.get();
        let to = self.delivery.address();
        let slot = bus
            .proxy(
                if owner.is_empty() { SERVICE } else { &owner },
                ROOT,
                MANAGER,
            )
            .call_async("GetManagedObjects", (), move |r: Reply<Objects>| {
                to.post(move |m| {
                    m.calls.borrow_mut().remove(&id);
                    m.refreshing.set(false);
                    if m.generation.get() == g {
                        match r {
                            Ok(objects) if !owner.is_empty() => {
                                m.objects.replace(objects);
                                m.rebuild()
                            }
                            Ok(_) => (), // Activation is not an owner-bound snapshot.
                            Err(e) => m.error_occurred.emit(e.message),
                        }
                    }
                    if m.again.replace(false) {
                        m.refresh()
                    }
                })
            });
        self.calls.borrow_mut().insert(id, slot);
    }
    fn rebuild(&self) {
        let next = extract(&self.objects.borrow());
        let before = self.volumes.replace(next.clone());
        for k in before.keys() {
            if !next.contains_key(k) {
                self.volume_removed.emit(k.clone())
            }
        }
        for (k, v) in &next {
            match before.get(k) {
                None => self.volume_added.emit(k.clone()),
                Some(old) if old != v => self.volume_changed.emit(k.clone()),
                _ => (),
            }
        }
    }
    pub fn mount(&self, id: &str) {
        let v = self.volume(id);
        if v.locked() {
            self.failed(id, "mount", tr("The device is locked."));
            return;
        }
        self.start(
            id,
            "mount",
            vec![Step::new(filesystem_path(&v), FILESYSTEM, "Mount")],
        )
    }
    pub fn unmount(&self, id: &str) {
        let v = self.volume(id);
        let mut steps = vec![];
        if !v.encrypted || !v.mount_points.is_empty() {
            steps.push(Step::new(filesystem_path(&v), FILESYSTEM, "Unmount"))
        }
        if v.encrypted && !v.locked() {
            steps.push(Step::new(id.into(), ENCRYPTED, "Lock"))
        }
        self.start(id, "unmount", steps);
    }
    pub fn unlock(&self, id: &str, passphrase: &str) {
        if !self.volume(id).locked() {
            self.mount(id);
            return;
        }
        self.start(
            id,
            "unlock",
            vec![
                Step {
                    path: id.into(),
                    interface: ENCRYPTED,
                    method: "Unlock",
                    phrase: Some(passphrase.into()),
                },
                Step::new(String::new(), FILESYSTEM, "Mount"),
            ],
        )
    }
    pub fn eject(&self, id: &str) {
        let v = self.volume(id);
        let mut steps = Vec::new();
        for other in self.volumes() {
            if other.drive != v.drive {
                continue;
            }
            if !other.mount_points.is_empty() {
                steps.push(Step::new(filesystem_path(&other), FILESYSTEM, "Unmount"))
            }
            if other.encrypted && !other.locked() {
                steps.push(Step::new(other.id, ENCRYPTED, "Lock"))
            }
        }
        if v.ejectable || v.can_power_off {
            steps.push(Step::new(
                v.drive,
                DRIVE,
                if v.ejectable { "Eject" } else { "PowerOff" },
            ))
        }
        self.start(id, "eject", steps)
    }
    fn failed(&self, id: &str, op: &str, message: String) {
        self.operation_failed.emit((id.into(), op.into(), message))
    }
    fn start(&self, id: &str, op: &'static str, steps: Vec<Step>) {
        let v = self.volume(id);
        let supported = !v.id.is_empty()
            && !steps.is_empty()
            && match op {
                "eject" => v.ejectable || v.can_power_off,
                "mount" => v.filesystem,
                "unmount" => v.filesystem || v.encrypted,
                _ => v.encrypted,
            };
        if !supported {
            self.failed(id, op, tr("The device does not support this operation."));
            return;
        }
        if self.pending.borrow().contains_key(id)
            || (is_set(&v.drive) && self.pending.borrow().values().any(|d| d == &v.drive))
        {
            self.failed(id, op, tr("A device operation is already in progress."));
            return;
        }
        self.pending.borrow_mut().insert(id.into(), v.drive);
        self.perform(id.into(), op, steps.into(), self.generation.get())
    }
    fn perform(&self, id: String, op: &'static str, mut steps: VecDeque<Step>, g: u64) {
        let Some(bus) = &self.bus else { return };
        let Some(step) = steps.pop_front() else {
            return;
        };
        // Never deliver the next step to a replacement daemon that reused
        // a block object path while our previous operation was in flight.
        let owner = self.owner.borrow().clone().unwrap_or_default();
        if owner.is_empty() {
            self.pending.borrow_mut().remove(&id);
            self.failed(&id, op, tr("The device is no longer available."));
            return;
        }
        let mut proxy = bus.proxy(&owner, &step.path, step.interface);
        proxy.set_timeout(Duration::from_secs(120));
        proxy.set_interactive_authorization_allowed(true);
        let call = self.call_id();
        let to = self.delivery.address();
        let slot = bus.spawn(async move {
            let result: Reply<StepResult> = match step.method {
                "Unlock" => proxy
                    .call::<_, OwnedObjectPath>(
                        "Unlock",
                        &(step.phrase.as_deref().unwrap_or(""), VariantMap::new()),
                    )
                    .await
                    .map(StepResult::Unlocked),
                "Mount" => proxy
                    .call::<_, String>("Mount", &(VariantMap::new(),))
                    .await
                    .map(StepResult::Mounted),
                _ => proxy
                    .call::<_, ()>(step.method, &(VariantMap::new(),))
                    .await
                    .map(|_| StepResult::Unit),
            };
            to.post(move |m| {
                m.calls.borrow_mut().remove(&call);
                if g != m.generation.get() || op != "eject" && m.volume(&id).id.is_empty() {
                    m.pending.borrow_mut().remove(&id);
                    m.failed(&id, op, tr("The device is no longer available."));
                    return;
                }
                match result {
                    Err(e) => {
                        m.pending.borrow_mut().remove(&id);
                        if step.method == "Unlock"
                            && [
                                "Incorrect passphrase",
                                "Operation not permitted",
                                "No key available",
                            ]
                            .iter()
                            .any(|v| e.message.contains(v))
                        {
                            m.passphrase_rejected.emit(id)
                        } else {
                            m.failed(&id, op, e.message)
                        }
                    }
                    Ok(r) => {
                        if let Some(next) = steps.front_mut() {
                            if let StepResult::Unlocked(p) = r
                                && next.path.is_empty()
                            {
                                next.path = p.to_string()
                            }
                            m.perform(id, op, steps, g);
                            return;
                        }
                        m.pending.borrow_mut().remove(&id);
                        m.operation_finished.emit((
                            id,
                            op.into(),
                            if let StepResult::Mounted(p) = r {
                                p
                            } else {
                                String::new()
                            },
                        ));
                    }
                }
                m.refresh();
            });
        });
        self.calls.borrow_mut().insert(call, slot);
    }
}
