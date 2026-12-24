// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::*;
use crate::test_support as support;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use support::{Bus, pump};
const A: &str = "/org/bluez/hci0";
const D: &str = "/org/bluez/hci0/dev_11_22_33_44_55_66";
type Trace = Arc<Mutex<Vec<String>>>;
#[derive(Clone)]
struct Adapter {
    calls: Trace,
    power: bool,
    fail: Arc<AtomicBool>,
}
#[zbus::interface(name = "org.bluez.Adapter1")]
impl Adapter {
    #[zbus(property)]
    fn powered(&self) -> bool {
        self.power
    }
    #[zbus(property)]
    fn set_powered(&mut self, v: bool) {
        self.power = v
    }
    #[zbus(property)]
    fn discovering(&self) -> bool {
        false
    }
    fn start_discovery(&self) -> zbus::fdo::Result<()> {
        self.calls.lock().unwrap().push("start".into());
        if self.fail.load(Ordering::Relaxed) {
            Err(zbus::fdo::Error::Failed("discovery failed".into()))
        } else {
            Ok(())
        }
    }
    fn stop_discovery(&self) {
        self.calls.lock().unwrap().push("stop".into())
    }
    fn remove_device(&self, p: OwnedObjectPath) {
        self.calls.lock().unwrap().push(format!("remove:{p}"))
    }
}
type GateSignals = (async_channel::Sender<()>, async_channel::Receiver<()>);
#[derive(Clone, Default)]
struct Gate(Arc<Mutex<Option<GateSignals>>>);
impl Gate {
    fn arm(&self) -> (async_channel::Receiver<()>, async_channel::Sender<()>) {
        let (tx, rx) = async_channel::bounded(1);
        let (go, wait) = async_channel::bounded(1);
        self.0.lock().unwrap().replace((tx, wait));
        (rx, go)
    }
    async fn wait(&self) {
        let barrier = self.0.lock().unwrap().take();
        if let Some((entered, wait)) = barrier {
            let _ = entered.send(()).await;
            let _ = wait.recv().await;
        }
    }
}
#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.bluez.Error")]
enum FakeError {
    AuthenticationCanceled(String),
    Failed(String),
    #[zbus(error)]
    ZBus(zbus::Error),
}
struct Device {
    alias_gate: Gate,
    pair_gate: Gate,
    cancelled: Arc<AtomicBool>,
    calls: Trace,
    fails: Arc<AtomicBool>,
    trust: bool,
    alias: String,
    paired: bool,
    connected: bool,
}
#[zbus::interface(name = "org.bluez.Device1")]
impl Device {
    #[zbus(property)]
    async fn alias(&self) -> String {
        let old = self.alias.clone();
        self.alias_gate.wait().await;
        old
    }
    #[zbus(property)]
    fn set_alias(&mut self, s: String) {
        self.alias = s
    }
    #[zbus(property)]
    fn adapter(&self) -> OwnedObjectPath {
        A.try_into().unwrap()
    }
    #[zbus(property)]
    fn connected(&self) -> bool {
        self.connected
    }
    #[zbus(property)]
    fn paired(&self) -> bool {
        self.paired
    }
    #[zbus(property)]
    fn address(&self) -> &str {
        "11:22:33:44:55:66"
    }
    #[zbus(property)]
    fn trusted(&self) -> bool {
        self.trust
    }
    #[zbus(property)]
    fn set_trusted(&mut self, v: bool) {
        self.trust = v;
        self.calls.lock().unwrap().push(format!("trust:{v}"))
    }
    async fn pair(&self) -> Result<(), FakeError> {
        self.calls.lock().unwrap().push("pair".into());
        self.pair_gate.wait().await;
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(FakeError::AuthenticationCanceled("dismissed".into()));
        }
        if self.fails.load(Ordering::Relaxed) {
            Err(FakeError::Failed("br-connection-key-missing".into()))
        } else {
            Ok(())
        }
    }
    fn connect(&self) -> Result<(), FakeError> {
        self.calls.lock().unwrap().push("connect".into());
        if self.fails.load(Ordering::Relaxed) {
            Err(FakeError::Failed("br-connection-page-timeout".into()))
        } else {
            Ok(())
        }
    }
    fn disconnect(&self) {
        self.calls.lock().unwrap().push("disconnect".into())
    }
    fn cancel_pairing(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.calls.lock().unwrap().push("cancel".into())
    }
}
struct Battery;
#[zbus::interface(name = "org.bluez.Battery1")]
impl Battery {
    #[zbus(property)]
    fn percentage(&self) -> u8 {
        72
    }
}
struct Agents(Trace);
#[zbus::interface(name = "org.bluez.AgentManager1")]
impl Agents {
    fn register_agent(&self, p: OwnedObjectPath, cap: &str) {
        self.0.lock().unwrap().push(format!("register:{p}:{cap}"))
    }
    fn unregister_agent(&self, _p: OwnedObjectPath) {}
    fn request_default_agent(&self, _p: OwnedObjectPath) {
        self.0.lock().unwrap().push("default".into())
    }
}
struct Gatt;
#[zbus::interface(name = "org.bluez.GattCharacteristic1")]
impl Gatt {
    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> &str {
        "00002A24-0000-1000-8000-00805F9B34FB"
    }
    fn read_value(&self, _opts: VariantMap) -> Vec<u8> {
        b" Model X\0\0".to_vec()
    }
}
static FIXTURE_SERIAL: Mutex<()> = Mutex::new(());
struct Fx {
    alias_gate: Gate,
    pair_gate: Gate,
    cancelled: Arc<AtomicBool>,
    _bus: Option<Bus>,
    owner: Arc<AtomicBool>,
    server: Connection,
    client: Connection,
    ev: Rc<EventLoop>,
    m: Rc<Manager>,
    _serial: std::sync::MutexGuard<'static, ()>,
    trace: Trace,
    fail: Arc<AtomicBool>,
}
// On restricted runners use zbus' in-memory peer transport, not a service on the
// host. NameOwnerChanged/GetNameOwner are supplied by the fixture. Normal CI
// still runs the same client/Agent1 assertions via a private dbus-daemon.
struct Names(Arc<AtomicBool>);
#[zbus::interface(name = "org.freedesktop.DBus")]
impl Names {
    fn get_name_owner(&self, name: &str) -> zbus::fdo::Result<&str> {
        if name != SERVICE || self.0.load(Ordering::Relaxed) {
            Ok("org.freedesktop.DBus")
        } else {
            Err(zbus::fdo::Error::NameHasNoOwner(name.into()))
        }
    }
}
// serve_at makes zbus await its ObjectServer dispatch match before build()
// returns. Lazy object_server().at() does not wait for that match, allowing
// the initial GetNameOwner/GetManagedObjects or Agent1 request to go missing.
struct DispatchBarrier;
#[zbus::interface(name = "org.example.FixtureReady")]
impl DispatchBarrier {
    fn ready(&self) -> bool {
        true
    }
}
fn peers(server: &str, client: &str) -> (Connection, Connection) {
    async_io::block_on(async {
        let (a, b) = zbus::connection::socket::Channel::pair();
        let g = zbus::Guid::generate();
        let s = zbus::connection::Builder::authenticated_socket(a, g.clone())
            .unwrap()
            .p2p()
            .unique_name(server)
            .unwrap()
            .serve_at("/org/lawn_fixture/barrier", DispatchBarrier)
            .unwrap()
            .build()
            .await
            .unwrap();
        let c = zbus::connection::Builder::authenticated_socket(b, g)
            .unwrap()
            .p2p()
            .unique_name(client)
            .unwrap()
            .serve_at("/org/lawn_fixture/barrier", DispatchBarrier)
            .unwrap()
            .build()
            .await
            .unwrap();
        (Connection::from_native(s), Connection::from_native(c))
    })
}
impl Fx {
    fn new() -> Self {
        // Each peer owns an executor. Bound fixture concurrency on small desktop/CI workers.
        let serial = FIXTURE_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let bus = (std::env::var("LAWN_TEST_PEER").as_deref() != Ok("1")).then(Bus::new);
        let owner = Arc::new(AtomicBool::new(true));
        let ev = EventLoop::new().unwrap();
        let (server, client) = bus
            .as_ref()
            .map(|b| (b.connect(), b.connect()))
            .unwrap_or_else(|| peers("org.freedesktop.DBus", ":1.11"));
        let trace = Trace::default();
        let fail = Arc::new(AtomicBool::new(false));
        let alias_gate = Gate::default();
        let pair_gate = Gate::default();
        let cancelled = Arc::new(AtomicBool::new(false));
        async_io::block_on(async {
            let obj = server.native().object_server();
            obj.at("/", zbus::fdo::ObjectManager).await.unwrap();
            obj.at(
                A,
                Adapter {
                    power: true,
                    calls: trace.clone(),
                    fail: fail.clone(),
                },
            )
            .await
            .unwrap();
            obj.at(
                D,
                Device {
                    alias_gate: alias_gate.clone(),
                    pair_gate: pair_gate.clone(),
                    cancelled: cancelled.clone(),
                    alias: "Headphones".into(),
                    paired: false,
                    connected: false,
                    trust: false,
                    calls: trace.clone(),
                    fails: fail.clone(),
                },
            )
            .await
            .unwrap();
            obj.at("/org/bluez", Agents(trace.clone())).await.unwrap();
            if bus.is_some() {
                assert!(server.request_name(SERVICE).await.unwrap())
            } else {
                obj.at("/org/freedesktop/DBus", Names(owner.clone()))
                    .await
                    .unwrap();
            }
        });
        let m = Manager::new(&ev, Some(client.clone()));
        // Fixture is already owned: GetNameOwner supplies the initial value.
        // Send NameOwnerChanged only when set_owner actually changes it.
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !(m.ready() && m.operational()) {
            ev.dispatch().unwrap();
            std::thread::sleep(Duration::from_millis(1));
            assert!(
                std::time::Instant::now() < until,
                "initial snapshot: ready={} owner={:?} loading={} pending={} error={}",
                m.ready(),
                m.owner.borrow(),
                m.loading.get(),
                m.calls.borrow().len(),
                m.error_text()
            );
        }
        Self {
            alias_gate,
            pair_gate,
            cancelled,
            _serial: serial,
            _bus: bus,
            owner,
            server,
            client,
            ev,
            m,
            trace,
            fail,
        }
    }
    fn set_owner(&self, v: bool) {
        async_io::block_on(async {
            if self._bus.is_some() {
                if v {
                    self.server.request_name(SERVICE).await.unwrap();
                } else {
                    self.server.release_name(SERVICE).await.unwrap();
                }
            } else {
                self.owner.store(v, Ordering::Relaxed);
                let s = self.server.unique_name();
                let (old, new) = if v { ("", s) } else { (s, "") };
                self.server
                    .emit_signal(
                        "/org/freedesktop/DBus",
                        "org.freedesktop.DBus",
                        "NameOwnerChanged",
                        &(SERVICE, old, new),
                    )
                    .await
                    .unwrap();
            }
        })
    }
    fn object(&self) -> Rc<BluetoothObject> {
        self.m.object(D).unwrap()
    }
    fn prop(&self, iface: &str, path: &str, k: &str, v: Variant) {
        async_io::block_on(self.server.emit_signal(
            path,
            PROPS,
            "PropertiesChanged",
            &(
                iface,
                VariantMap::from([(k.into(), v)]),
                Vec::<String>::new(),
            ),
        ))
        .unwrap()
    }
    fn has(&self, s: &str) -> bool {
        self.trace.lock().unwrap().iter().any(|v| v == s)
    }
    fn agent(&self) {
        self.m.set_agent_enabled(true);
        pump(&self.ev, || self.m.agent_ready() && self.has("default"))
    }
    fn agent_call<
        R: for<'a> lawn_toolkit::base::dbus_types::DynamicDeserialize<'a> + Send + 'static,
    >(
        &self,
        foreign: bool,
        method: &'static str,
        body: impl serde::Serialize
        + lawn_toolkit::base::dbus_types::DynamicType
        + Send
        + Sync
        + 'static,
    ) -> std::sync::mpsc::Receiver<Reply<R>> {
        let (tx, rx) = std::sync::mpsc::channel();
        if foreign && self._bus.is_none() {
            let (target, other) = peers(":1.21", ":1.22");
            async_io::block_on(target.native().object_server().at(
                "/org/freedesktop/DBus",
                Names(Arc::new(AtomicBool::new(true))),
            ))
            .unwrap();
            self.m.export_test_peer(&target);
            let p = other.proxy(target.unique_name(), AGENT_PATH, "org.bluez.Agent1");
            std::thread::spawn(move || {
                let _target = target;
                let _ = tx.send(async_io::block_on(p.call(method, &body)));
            });
            return rx;
        }
        let p = (if foreign { &self.client } else { &self.server }).proxy(
            self.client.unique_name(),
            AGENT_PATH,
            "org.bluez.Agent1",
        );
        std::thread::spawn(move || {
            let _ = tx.send(async_io::block_on(p.call(method, &body)));
        });
        rx
    }
}
fn response<T>(e: &EventLoop, r: std::sync::mpsc::Receiver<T>) -> T {
    let mut out = None;
    pump(e, || {
        out = r.try_recv().ok();
        out.is_some()
    });
    out.unwrap()
}
#[test]
fn availability_power_restart() {
    let f = Fx::new();
    assert!(f.m.available());
    f.m.set_enabled(false);
    pump(&f.ev, || !f.m.enabled());
    assert!(f.m.available());
    f.set_owner(false);
    pump(&f.ev, || !f.m.operational());
    assert!(!f.m.available());
    let old = f.m.object(D);
    assert!(old.is_none());
    f.set_owner(true);
    pump(&f.ev, || f.m.operational());
    assert_eq!(f.m.devices().len(), 1)
}
#[test]
fn properties_and_hotplug() {
    let f = Fx::new();
    let o = f.object();
    assert_eq!(o.battery_percentage(), -1);
    async_io::block_on(f.server.native().object_server().at(D, Battery)).unwrap();
    pump(&f.ev, || o.battery_percentage() == 72);
    async_io::block_on(f.server.native().object_server().remove::<Battery, _>(D)).unwrap();
    pump(&f.ev, || o.battery_percentage() == -1);
    o.set_name("Renamed");
    pump(&f.ev, || o.name() == "Renamed");
    async_io::block_on(f.server.native().object_server().remove::<Adapter, _>(A)).unwrap();
    pump(&f.ev, || f.m.devices().is_empty());
    assert!(!f.m.available())
}
#[test]
fn model_filters_order_multiple_adapters() {
    let f = Fx::new();
    let model = DevicesModel::new(Some(f.m.clone()));
    let other = format!("{A}/other");
    let second = "/org/bluez/hci1";
    async_io::block_on(async {
        let s = f.server.native().object_server();
        s.at(
            other.as_str(),
            Device {
                alias_gate: Default::default(),
                pair_gate: Default::default(),
                cancelled: Default::default(),
                alias: "11-22-33-44-55-66".into(),
                trust: false,
                paired: true,
                connected: true,
                calls: f.trace.clone(),
                fails: f.fail.clone(),
            },
        )
        .await
        .unwrap();
        s.at(
            second,
            Adapter {
                power: false,
                calls: f.trace.clone(),
                fail: f.fail.clone(),
            },
        )
        .await
        .unwrap()
    });
    pump(&f.ev, || model.count() == 2 && f.m.adapters().len() == 2);
    assert_eq!(model.devices()[0].path, other);
    model.set_filter(Filter::PairedDevices);
    assert_eq!(model.count(), 1);
    model.set_named_only(true);
    assert_eq!(model.count(), 0);
    model.set_filter(Filter::UnpairedDevices);
    assert_eq!(model.devices()[0].path, D)
}
#[test]
fn discovery_ownership_retry() {
    let f = Fx::new();
    f.prop(ADAPTER, A, "Discovering", true.into());
    pump(&f.ev, || f.m.scanning());
    assert!(!f.has("start"));
    f.fail.store(true, Ordering::Relaxed);
    f.m.set_discovery_requested(true);
    pump(&f.ev, || !f.m.discovery_requested());
    f.fail.store(false, Ordering::Relaxed);
    f.m.set_discovery_requested(true);
    pump(&f.ev, || f.m.owned.borrow().contains(A));
    f.m.set_discovery_requested(true);
    f.m.set_discovery_requested(false);
    pump(&f.ev, || f.has("stop"));
    assert_eq!(
        f.trace
            .lock()
            .unwrap()
            .iter()
            .filter(|v| *v == "start")
            .count(),
        2
    )
}
#[test]
fn pair_default_trust_connect_forget() {
    let f = Fx::new();
    let o = f.object();
    o.pair();
    pump(&f.ev, || f.has("connect") && !o.busy());
    assert_eq!(*f.trace.lock().unwrap(), ["pair", "trust:true", "connect"]);
    o.forget();
    pump(&f.ev, || f.has(&format!("remove:{D}")))
}
#[test]
fn failed_pair_does_not_trust() {
    let f = Fx::new();
    f.fail.store(true, Ordering::Relaxed);
    let reason = Rc::new(RefCell::new(String::new()));
    let r = reason.clone();
    let _s = f.m.device_failed.connect(move |(_, body)| {
        r.replace(body);
    });
    f.object().pair();
    pump(&f.ev, || !reason.borrow().is_empty());
    assert!(reason.borrow().contains("recognizes"));
    assert!(!f.has("trust:true"))
}
#[test]
fn device_information_and_removed_child() {
    let f = Fx::new();
    let p = format!("{D}/gatt");
    async_io::block_on(f.server.native().object_server().at(p.as_str(), Gatt)).unwrap();
    pump(&f.ev, || f.m.object(&p).is_some());
    f.prop(DEVICE, D, "Connected", true.into());
    let o = f.object();
    pump(&f.ev, || o.connected());
    o.read_device_information();
    pump(&f.ev, || o.model_number() == "Model X");
    async_io::block_on(
        f.server
            .native()
            .object_server()
            .remove::<Gatt, _>(p.as_str()),
    )
    .unwrap();
    pump(&f.ev, || f.m.object(&p).is_none())
}
#[test]
fn agent_rejects_foreign_sender() {
    let f = Fx::new();
    f.agent();
    let r = f.agent_call::<u32>(
        true,
        "RequestPasskey",
        (OwnedObjectPath::try_from(D).unwrap(),),
    );
    assert_eq!(
        response(&f.ev, r).unwrap_err().name,
        "org.bluez.Error.Rejected"
    );
    assert!(f.m.pairing().is_none())
}
#[test]
fn prompt_confirmation_validation_concurrent_cancel() {
    let f = Fx::new();
    f.agent();
    let d = OwnedObjectPath::try_from(D).unwrap();
    let r = f.agent_call::<u32>(false, "RequestPasskey", (d.clone(),));
    pump(&f.ev, || f.m.pairing().is_some());
    let second = f.agent_call::<String>(false, "RequestPinCode", (d.clone(),));
    assert_eq!(
        response(&f.ev, second).unwrap_err().name,
        "org.bluez.Error.Rejected"
    );
    f.m.respond_pairing(true, "oops");
    assert!(f.m.pairing().is_some());
    f.m.respond_pairing(true, "000032");
    assert_eq!(response(&f.ev, r).unwrap(), 32);
    let r = f.agent_call::<()>(false, "RequestConfirmation", (d.clone(), 123u32));
    pump(&f.ev, || f.m.pairing().is_some());
    assert_eq!(f.m.pairing().unwrap().code, "000123");
    let cancel = f.agent_call::<()>(false, "Cancel", ());
    response(&f.ev, cancel).unwrap();
    assert_eq!(
        response(&f.ev, r).unwrap_err().name,
        "org.bluez.Error.Canceled"
    );
    let r = f.agent_call::<()>(false, "DisplayPasskey", (d, 77u32, 2u16));
    response(&f.ev, r).unwrap();
    assert_eq!(f.m.pairing().unwrap().entered, 2);
    f.prop(DEVICE, D, "Paired", true.into());
    pump(&f.ev, || f.m.pairing().is_none());
}
#[test]
fn snapshot_preserves_concurrent_events() {
    let f = Fx::new();
    f.set_owner(false);
    pump(&f.ev, || !f.m.operational());
    let (hit, go) = f.alias_gate.arm();
    f.set_owner(true);
    pump(&f.ev, || hit.try_recv().is_ok());
    f.prop(
        DEVICE,
        D,
        "Alias",
        crate::delivery::string_variant("New name"),
    );
    let interfaces = Interfaces::from([(
        "org.bluez.Battery1".into(),
        VariantMap::from([("Percentage".into(), 50u8.into())]),
    )]);
    async_io::block_on(f.server.emit_signal(
        "/",
        OM,
        "InterfacesAdded",
        &(OwnedObjectPath::try_from(D).unwrap(), interfaces),
    ))
    .unwrap();
    pump(&f.ev, || f.m.queued.borrow().len() >= 2);
    go.try_send(()).unwrap();
    pump(&f.ev, || f.m.operational());
    assert_eq!(f.object().name(), "New name");
    assert_eq!(f.object().battery_percentage(), 50)
}
fn invalidate(f: &Fx) {
    async_io::block_on(f.server.emit_signal(
        D,
        PROPS,
        "PropertiesChanged",
        &(DEVICE, VariantMap::new(), vec!["Alias"]),
    ))
    .unwrap()
}
#[test]
fn invalidated_properties_do_not_overwrite_new_signals() {
    let f = Fx::new();
    let (hit, go) = f.alias_gate.arm();
    invalidate(&f);
    pump(&f.ev, || hit.try_recv().is_ok());
    f.prop(DEVICE, D, "Alias", crate::delivery::string_variant("Newer"));
    pump(&f.ev, || f.object().name() == "Newer");
    go.try_send(()).unwrap();
    pump(&f.ev, || f.m.calls.borrow().is_empty());
    assert_eq!(f.object().name(), "Newer")
}
#[test]
fn removed_object_refresh_is_quiet() {
    let f = Fx::new();
    let (hit, go) = f.alias_gate.arm();
    invalidate(&f);
    pump(&f.ev, || hit.try_recv().is_ok());
    async_io::block_on(f.server.emit_signal(
        "/",
        OM,
        "InterfacesRemoved",
        &(OwnedObjectPath::try_from(D).unwrap(), vec![DEVICE]),
    ))
    .unwrap();
    pump(&f.ev, || f.m.object(D).is_none());
    go.try_send(()).unwrap();
    pump(&f.ev, || f.m.calls.borrow().is_empty());
    assert!(f.m.error_text().is_empty());
    assert!(f.m.object(D).is_none())
}
#[test]
fn closing_page_cancels_pending_pair() {
    let f = Fx::new();
    f.agent();
    let (hit, go) = f.pair_gate.arm();
    f.object().pair();
    pump(&f.ev, || hit.try_recv().is_ok());
    f.m.set_agent_enabled(false);
    pump(&f.ev, || f.has("cancel"));
    go.try_send(()).unwrap();
    pump(&f.ev, || !f.object().busy());
    assert!(!f.has("trust:true"))
}
#[test]
fn restart_ignores_old_pair_completion() {
    let f = Fx::new();
    f.agent();
    let (hit, go) = f.pair_gate.arm();
    let old = f.object();
    old.pair();
    pump(&f.ev, || hit.try_recv().is_ok());
    f.set_owner(false);
    pump(&f.ev, || !f.m.operational());
    f.set_owner(true);
    pump(&f.ev, || f.m.agent_ready());
    go.try_send(()).unwrap();
    old.connect_to_device();
    assert_ne!(f.object().id, old.id);
    assert!(!f.has("connect"));
    assert!(!f.has("trust:true"))
}
#[test]
fn dismissed_pairing_is_quiet() {
    let f = Fx::new();
    f.cancelled.store(true, Ordering::Relaxed);
    let fired = Rc::new(Cell::new(false));
    let flag = fired.clone();
    let _sub = f.m.device_failed.connect(move |_| flag.set(true));
    f.object().pair();
    pump(&f.ev, || !f.object().busy());
    assert!(!fired.get());
    assert!(!f.has("trust:true"))
}
#[test]
fn connect_failure_explained() {
    let f = Fx::new();
    f.fail.store(true, Ordering::Relaxed);
    let out = Rc::new(RefCell::new(None));
    let r = out.clone();
    let _sub = f.m.device_failed.connect(move |msg| {
        r.replace(Some(msg));
    });
    f.object().connect_to_device();
    pump(&f.ev, || out.borrow().is_some());
    let (s, b) = out.take().unwrap();
    assert!(s.contains("Headphones"));
    assert!(b.contains("didn't respond"));
    assert!(f.m.error_text().is_empty())
}
#[test]
fn pincode_validation_and_rejected_authorization() {
    let f = Fx::new();
    f.agent();
    let d = OwnedObjectPath::try_from(D).unwrap();
    let r = f.agent_call::<String>(false, "RequestPinCode", (d.clone(),));
    pump(&f.ev, || f.m.pairing().is_some());
    f.m.respond_pairing(true, "");
    assert!(f.m.pairing().is_some());
    f.m.respond_pairing(true, "abc123");
    assert_eq!(response(&f.ev, r).unwrap(), "abc123");
    let r = f.agent_call::<()>(false, "RequestAuthorization", (d,));
    pump(&f.ev, || f.m.pairing().is_some());
    f.m.respond_pairing(false, "");
    assert_eq!(
        response(&f.ev, r).unwrap_err().name,
        "org.bluez.Error.Rejected"
    )
}
