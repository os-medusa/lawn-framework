// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::*;
pub type Interfaces = BTreeMap<String, VariantMap>;
pub struct BluetoothObject {
    pub path: String,
    pub(super) id: u64,
    manager: Weak<Manager>,
    interfaces: RefCell<Interfaces>,
    revisions: RefCell<BTreeMap<(String, String), u64>>,
    serial: Cell<u64>,
    pub(super) busy: Cell<bool>,
    pub(super) model: RefCell<String>,
    pub(super) firmware: RefCell<String>,
    pub changed: Signal<()>,
}
impl BluetoothObject {
    pub(super) fn new(m: &Manager, path: String, id: u64) -> Self {
        Self {
            path,
            id,
            manager: m.weak.clone(),
            interfaces: Default::default(),
            revisions: Default::default(),
            serial: 0.into(),
            busy: false.into(),
            model: Default::default(),
            firmware: Default::default(),
            changed: Default::default(),
        }
    }
    pub fn has_interface(&self, iface: &str) -> bool {
        self.interfaces.borrow().contains_key(iface)
    }
    pub fn is_adapter(&self) -> bool {
        self.has_interface(ADAPTER)
    }
    pub fn is_device(&self) -> bool {
        self.has_interface(DEVICE)
    }
    pub fn has_bluez_interface(&self) -> bool {
        self.interfaces
            .borrow()
            .keys()
            .any(|k| k.starts_with("org.bluez."))
    }
    pub fn value<T: TryFrom<Variant>>(&self, iface: &str, k: &str) -> Option<T> {
        crate::delivery::value(self.interfaces.borrow().get(iface)?, k)
    }
    pub fn property<T: TryFrom<Variant> + Default>(&self, k: &str) -> T {
        self.value(if self.is_adapter() { ADAPTER } else { DEVICE }, k)
            .unwrap_or_default()
    }
    pub fn name(&self) -> String {
        ["Alias", "Name", "Address"]
            .iter()
            .map(|k| self.property::<String>(k))
            .find(|v| !v.is_empty())
            .unwrap_or_default()
    }
    pub fn address(&self) -> String {
        self.property("Address")
    }
    pub fn icon(&self) -> String {
        self.property("Icon")
    }
    pub fn powered(&self) -> bool {
        self.property("Powered")
    }
    pub fn discovering(&self) -> bool {
        self.property("Discovering")
    }
    pub fn discoverable(&self) -> bool {
        self.property("Discoverable")
    }
    pub fn pairable(&self) -> bool {
        self.property("Pairable")
    }
    pub fn paired(&self) -> bool {
        self.property("Paired")
    }
    pub fn connected(&self) -> bool {
        self.property("Connected")
    }
    pub fn trusted(&self) -> bool {
        self.property("Trusted")
    }
    pub fn blocked(&self) -> bool {
        self.property("Blocked")
    }
    pub fn services_resolved(&self) -> bool {
        self.property("ServicesResolved")
    }
    pub fn rssi(&self) -> i16 {
        self.value(DEVICE, "RSSI").unwrap_or(i16::MIN)
    }
    pub fn battery_percentage(&self) -> i32 {
        self.value::<u8>("org.bluez.Battery1", "Percentage")
            .map_or(-1, Into::into)
    }
    pub fn uuids(&self) -> Vec<String> {
        self.property("UUIDs")
    }
    pub fn adapter_path(&self) -> String {
        self.value::<OwnedObjectPath>(DEVICE, "Adapter")
            .map(|p| p.to_string())
            .unwrap_or_default()
    }
    pub fn model_number(&self) -> String {
        self.model.borrow().clone()
    }
    pub fn firmware_revision(&self) -> String {
        self.firmware.borrow().clone()
    }
    pub fn busy(&self) -> bool {
        self.busy.get()
    }
    pub fn revision(&self, i: &str, k: &str) -> u64 {
        *self
            .revisions
            .borrow()
            .get(&(i.into(), k.into()))
            .unwrap_or(&0)
    }
    pub(super) fn update(&self, i: String, props: VariantMap, invalid: &[String]) {
        let mut all = self.interfaces.borrow_mut();
        let map = all.entry(i.clone()).or_default();
        let mut rev = self.revisions.borrow_mut();
        for k in invalid.iter().chain(props.keys()) {
            self.serial.set(self.serial.get() + 1);
            rev.insert((i.clone(), k.clone()), self.serial.get());
        }
        for k in invalid {
            map.remove(k);
        }
        map.extend(props);
        drop(rev);
        drop(all);
        self.changed.emit(())
    }
    pub(super) fn remove(&self, i: &str) {
        self.interfaces.borrow_mut().remove(i);
        self.revisions
            .borrow_mut()
            .retain(|(iface, _), _| iface != i);
        self.changed.emit(())
    }
    fn with(&self, f: impl FnOnce(&Manager)) {
        if let Some(m) = self.manager.upgrade()
            && m.current(&self.path, self.id)
        {
            f(&m)
        }
    }
    pub fn set_name(&self, name: &str) {
        self.with(|m| m.set_property(self, "Alias", crate::delivery::string_variant(name)))
    }
    pub fn set_powered(&self, v: bool) {
        self.with(|m| m.set_property(self, "Powered", v.into()))
    }
    pub fn set_discoverable(&self, v: bool) {
        self.with(|m| m.set_property(self, "Discoverable", v.into()))
    }
    pub fn set_pairable(&self, v: bool) {
        self.with(|m| m.set_property(self, "Pairable", v.into()))
    }
    pub fn set_trusted(&self, v: bool) {
        self.with(|m| m.set_property(self, "Trusted", v.into()))
    }
    pub fn set_blocked(&self, v: bool) {
        self.with(|m| m.set_property(self, "Blocked", v.into()))
    }
    pub fn pair(&self) {
        self.with(|m| m.operate(self, "Pair", None))
    }
    pub fn cancel_pairing(&self) {
        self.with(|m| m.operate(self, "CancelPairing", None))
    }
    pub fn connect_to_device(&self) {
        self.with(|m| m.operate(self, "Connect", None))
    }
    pub fn disconnect_from_device(&self) {
        self.with(|m| m.operate(self, "Disconnect", None))
    }
    pub fn forget(&self) {
        self.with(|m| m.operate(self, "RemoveDevice", None))
    }
    pub fn connect_profile(&self, u: &str) {
        self.with(|m| m.operate(self, "ConnectProfile", Some(u.to_owned())))
    }
    pub fn disconnect_profile(&self, u: &str) {
        self.with(|m| m.operate(self, "DisconnectProfile", Some(u.to_owned())))
    }
    pub fn read_device_information(&self) {
        self.with(|m| m.read_information(self))
    }
    pub fn media_command(&self, cmd: &str) {
        self.with(|m| m.media(self, cmd))
    }
    pub fn start_discovery(&self) {
        self.with(|m| m.discover(self, true))
    }
    pub fn stop_discovery(&self) {
        self.with(|m| m.discover(self, false))
    }
}
#[derive(Copy, Clone, Default, Eq, PartialEq)]
pub enum Filter {
    #[default]
    AllDevices,
    PairedDevices,
    UnpairedDevices,
}
#[derive(Default)]
pub struct DevicesModel {
    manager: RefCell<Option<Rc<Manager>>>,
    sub: RefCell<Option<lawn_toolkit::base::signal::Subscription>>,
    filter: Cell<Filter>,
    named: Cell<bool>,
    rows: RefCell<Vec<Rc<BluetoothObject>>>,
    pub rows_changed: Signal<()>,
    pub data_changed: Signal<()>,
}
impl DevicesModel {
    pub fn new(manager: Option<Rc<Manager>>) -> Rc<Self> {
        let m = Rc::new(Self::default());
        m.set_manager(manager);
        m
    }
    pub fn set_manager(self: &Rc<Self>, manager: Option<Rc<Manager>>) {
        let w = Rc::downgrade(self);
        self.sub.replace(manager.as_ref().map(|m| {
            m.devices_changed.connect(move |()| {
                if let Some(m) = w.upgrade() {
                    m.rebuild()
                }
            })
        }));
        self.manager.replace(manager);
        self.rebuild()
    }
    pub fn set_filter(&self, f: Filter) {
        if self.filter.replace(f) != f {
            self.rebuild()
        }
    }
    pub fn set_named_only(&self, n: bool) {
        if self.named.replace(n) != n {
            self.rebuild()
        }
    }
    pub fn devices(&self) -> Vec<Rc<BluetoothObject>> {
        self.rows.borrow().clone()
    }
    pub fn count(&self) -> usize {
        self.rows.borrow().len()
    }
    fn rebuild(&self) {
        let locale = lawn_toolkit::base::locale::Locale::system();
        let mut d = self
            .manager
            .borrow()
            .as_ref()
            .map(|m| m.devices())
            .unwrap_or_default();
        d.retain(|o| {
            (!self.named.get() || o.name() != o.address().replace(':', "-"))
                && match self.filter.get() {
                    Filter::PairedDevices => o.paired(),
                    Filter::UnpairedDevices => !o.paired(),
                    _ => true,
                }
        });
        d.sort_by(|a, b| {
            b.connected()
                .cmp(&a.connected())
                .then_with(|| b.paired().cmp(&a.paired()))
                .then_with(|| locale.compare(&a.name(), &b.name()))
                .then_with(|| a.path.cmp(&b.path))
        });
        let same = d
            .iter()
            .map(|o| o.id)
            .eq(self.rows.borrow().iter().map(|o| o.id));
        self.rows.replace(d);
        if same {
            self.data_changed.emit(())
        } else {
            self.rows_changed.emit(())
        }
    }
}
