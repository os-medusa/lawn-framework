// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! BlueZ ObjectManager client. Changes and public signals are delivered on the constructing Lawn loop.
use crate::delivery::Registration;
use futures_lite::StreamExt;
use lawn_framework_common::tr;
use lawn_toolkit::base::{
    dbus::{Connection, MatchRule, Proxy, Reply, Slot},
    dbus_types::{OwnedObjectPath, Variant, VariantMap},
    event_loop::EventLoop,
    signal::Signal,
    timer::Timer,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    future::Future,
    rc::{Rc, Weak},
    time::Duration,
};
mod object;
mod rfkill;
thread_local! {static SHARED:RefCell<Weak<Manager>>=const{RefCell::new(Weak::new())};}
pub use object::{BluetoothObject, DevicesModel, Filter, Interfaces};
mod agent;
pub use agent::Prompt;
pub const SERVICE: &str = "org.bluez";
pub const ADAPTER: &str = "org.bluez.Adapter1";
pub const DEVICE: &str = "org.bluez.Device1";
pub const AGENT_PATH: &str = "/org/cutefish/BluetoothAgent";
const OM: &str = "org.freedesktop.DBus.ObjectManager";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const GATT: &str = "org.bluez.GattCharacteristic1";
type Snapshot = std::collections::HashMap<OwnedObjectPath, Interfaces>;
enum Event {
    Added(String, Interfaces),
    Removed(String, Vec<String>),
    Changed(String, String, VariantMap, Vec<String>),
}
pub struct Manager {
    weak: Weak<Self>,
    rfkill: RefCell<Option<Rc<rfkill::Rfkill>>>,
    notify: RefCell<Option<lawn_toolkit::base::signal::Subscription>>,
    bus: Option<Connection>,
    dispatch: Registration<Self>,
    watch: RefCell<Slot>,
    signals: RefCell<Slot>,
    calls: RefCell<BTreeMap<u64, Slot>>,
    serial: Cell<u64>,
    generation: Cell<u64>,
    owner: RefCell<String>,
    loading: Cell<bool>,
    ready: Cell<bool>,
    operational: Cell<bool>,
    queued: RefCell<Vec<Event>>,
    objects: RefCell<BTreeMap<String, Rc<BluetoothObject>>>,
    requested: Cell<bool>,
    owned: RefCell<BTreeSet<String>>,
    pending: RefCell<BTreeSet<String>>,
    failed: RefCell<BTreeSet<String>>,
    retries: RefCell<BTreeMap<String, u32>>,
    retry: Rc<Timer>,
    stop_retry: Rc<Timer>,
    last_enabled: Cell<bool>,
    last_available: Cell<bool>,
    error: RefCell<String>,
    agent: agent::State,
    pairs: RefCell<BTreeSet<String>>,
    pub changed: Signal<()>,
    pub ready_changed: Signal<()>,
    pub available_changed: Signal<()>,
    pub enabled_changed: Signal<()>,
    pub adapters_changed: Signal<()>,
    pub devices_changed: Signal<()>,
    pub error_changed: Signal<()>,
    pub pairing_changed: Signal<()>,
    pub device_failed: Signal<(String, String)>,
}
impl Manager {
    pub fn share(m: &Rc<Self>) {
        SHARED.with(|s| {
            s.replace(Rc::downgrade(m));
        });
    }
    pub fn shared(ev: &Rc<EventLoop>) -> Rc<Self> {
        if let Some(m) = SHARED.with(|s| s.borrow().upgrade()) {
            return m;
        }
        let m = Self::system(ev);
        m.rfkill
            .replace(rfkill::Rfkill::open(ev, m.weak.clone()).ok());
        let w = m.weak.clone();
        m.notify
            .replace(Some(m.device_failed.connect(move |(summary, body)| {
                if let Some(m) = w.upgrade() {
                    m.run(
                        async move {
                            let bus =
                                Connection::open(lawn_toolkit::base::dbus::Bus::Session).await?;
                            let p = bus.proxy(
                                "org.freedesktop.Notifications",
                                "/org/freedesktop/Notifications",
                                "org.freedesktop.Notifications",
                            );
                            p.call::<_, u32>(
                                "Notify",
                                &(
                                    "Bluetooth",
                                    0u32,
                                    "bluetooth",
                                    summary,
                                    body,
                                    Vec::<String>::new(),
                                    VariantMap::from([("urgency".into(), 1u8.into())]),
                                    -1i32,
                                ),
                            )
                            .await
                        },
                        |_, _| {},
                    )
                }
            })));
        Self::share(&m);
        m
    }
    pub fn hardware_blocked(&self) -> bool {
        self.rfkill.borrow().as_ref().is_some_and(|r| r.hardware())
    }
    pub fn system(ev: &Rc<EventLoop>) -> Rc<Self> {
        Self::new(ev, Connection::system().ok())
    }
    pub fn new(ev: &Rc<EventLoop>, bus: Option<Connection>) -> Rc<Self> {
        let m = Rc::new_cyclic(|weak| Self {
            weak: weak.clone(),
            rfkill: Default::default(),
            notify: Default::default(),
            bus,
            dispatch: Registration::new(ev, weak.clone()),
            watch: Default::default(),
            signals: Default::default(),
            calls: Default::default(),
            serial: Default::default(),
            generation: Default::default(),
            owner: Default::default(),
            loading: Default::default(),
            ready: Default::default(),
            operational: Default::default(),
            queued: Default::default(),
            objects: Default::default(),
            requested: Default::default(),
            owned: Default::default(),
            pending: Default::default(),
            failed: Default::default(),
            retries: Default::default(),
            retry: Timer::new(ev),
            stop_retry: Timer::new(ev),
            last_enabled: Default::default(),
            last_available: Default::default(),
            error: Default::default(),
            agent: agent::State::new(ev),
            pairs: Default::default(),
            changed: Default::default(),
            ready_changed: Default::default(),
            available_changed: Default::default(),
            enabled_changed: Default::default(),
            adapters_changed: Default::default(),
            devices_changed: Default::default(),
            error_changed: Default::default(),
            pairing_changed: Default::default(),
            device_failed: Default::default(),
        });
        m.agent_init();
        let w = m.weak.clone();
        m.retry.set_single_shot(true);
        m.retry.on_timeout(move |_| {
            if let Some(m) = w.upgrade() {
                m.refresh()
            }
        });
        let w = m.weak.clone();
        m.stop_retry.set_single_shot(true);
        m.stop_retry.on_timeout(move |_| {
            if let Some(m) = w.upgrade() {
                m.sync_discovery()
            }
        });
        if let Some(b) = &m.bus {
            let to = m.dispatch.address();
            match async_io::block_on(b.watch_name(SERVICE, move |o| {
                let o = o.to_owned();
                to.post(move |m| m.owner_changed(o))
            })) {
                Ok(w) => {
                    drop(m.watch.replace(w));
                }
                Err(e) => {
                    m.fail(e.message);
                    m.set_ready()
                }
            }
        } else {
            m.fail(tr("The system D-Bus connection is unavailable."));
            m.set_ready()
        }
        m
    }
    fn id(&self) -> u64 {
        let id = self.serial.get() + 1;
        self.serial.set(id);
        id
    }
    fn set_ready(&self) {
        if !self.ready.replace(true) {
            self.ready_changed.emit(())
        }
    }
    pub fn operational(&self) -> bool {
        self.operational.get()
    }
    pub fn ready(&self) -> bool {
        self.ready.get()
    }
    pub fn available(&self) -> bool {
        self.operational() && !self.adapters().is_empty()
    }
    pub fn enabled(&self) -> bool {
        self.adapters().iter().any(|o| o.powered())
    }
    pub fn scanning(&self) -> bool {
        self.adapters().iter().any(|o| o.discovering())
    }
    pub fn adapters(&self) -> Vec<Rc<BluetoothObject>> {
        self.objects
            .borrow()
            .values()
            .filter(|o| o.is_adapter())
            .cloned()
            .collect()
    }
    pub fn devices(&self) -> Vec<Rc<BluetoothObject>> {
        let objs = self.objects.borrow();
        objs.values()
            .filter(|o| o.is_device() && objs.contains_key(&o.adapter_path()))
            .cloned()
            .collect()
    }
    pub fn object(&self, p: &str) -> Option<Rc<BluetoothObject>> {
        self.objects.borrow().get(p).cloned()
    }
    fn current(&self, p: &str, id: u64) -> bool {
        self.object(p).is_some_and(|o| o.id == id)
    }
    pub fn error_text(&self) -> String {
        self.error.borrow().clone()
    }
    pub fn clear_error(&self) {
        if !self.error.borrow().is_empty() {
            self.fail(String::new())
        }
    }
    fn fail(&self, e: String) {
        self.error.replace(e);
        self.error_changed.emit(());
        self.changed.emit(())
    }
    fn changed(&self) {
        let e = self.enabled();
        let a = self.available();
        if self.last_enabled.replace(e) != e {
            self.enabled_changed.emit(())
        }
        if self.last_available.replace(a) != a {
            self.available_changed.emit(())
        }
        self.changed.emit(())
    }
    fn run<T: Send + 'static>(
        &self,
        work: impl Future<Output = Reply<T>> + Send + 'static,
        done: impl FnOnce(&Self, Reply<T>) + Send + 'static,
    ) {
        let Some(b) = &self.bus else { return };
        let to = self.dispatch.address();
        let id = self.id();
        let generation = self.generation.get();
        let call = b.spawn(async move {
            let r = work.await;
            to.post(move |m| {
                m.calls.borrow_mut().remove(&id);
                if m.generation.get() == generation {
                    done(m, r)
                }
            })
        });
        self.calls.borrow_mut().insert(id, call);
    }
    fn proxy(&self, p: &str, i: &str) -> Proxy {
        Proxy::new(self.bus.clone(), &self.owner.borrow(), p, i)
    }
    pub fn refresh(&self) {
        let Some(b) = self.bus.clone() else {
            self.set_ready();
            return;
        };
        self.run(
            async move {
                b.proxy(
                    "org.freedesktop.DBus",
                    "/org/freedesktop/DBus",
                    "org.freedesktop.DBus",
                )
                .call::<_, String>("GetNameOwner", &(SERVICE,))
                .await
            },
            |m, r| m.owner_changed(r.unwrap_or_default()),
        )
    }
    fn reset(&self) {
        self.generation.set(self.generation.get() + 1);
        self.retry.stop();
        self.stop_retry.stop();
        self.signals.borrow_mut().reset();
        self.calls.borrow_mut().clear();
        self.objects.borrow_mut().clear();
        self.queued.borrow_mut().clear();
        self.owned.borrow_mut().clear();
        self.pending.borrow_mut().clear();
        self.failed.borrow_mut().clear();
        self.retries.borrow_mut().clear();
        self.pairs.borrow_mut().clear();
        self.loading.set(false);
        self.operational.set(false);
        self.owner.borrow_mut().clear();
        self.reset_agent();
        self.adapters_changed.emit(());
        self.devices_changed.emit(());
        self.changed()
    }
    fn owner_changed(&self, o: String) {
        if *self.owner.borrow() == o && (self.loading.get() || self.operational()) {
            return;
        }
        self.reset();
        if o.is_empty() {
            self.set_ready();
            return;
        }
        self.owner.replace(o.clone());
        self.loading.set(true);
        let b = self.bus.as_ref().unwrap().clone();
        let epoch = self.generation.get();
        let to = self.dispatch.address();
        // Install the match before the snapshot. A single stream retains the bus ordering
        // of interface and property changes; replay captured deltas after the snapshot.
        let rule = MatchRule {
            sender: o.clone(),
            ..Default::default()
        };
        let mut stream = match async_io::block_on(b.subscribe(&rule)) {
            Ok(s) => s,
            Err(e) => {
                self.load_failed(e.message);
                return;
            }
        };
        let _previous_match = self.signals.replace(b.spawn(async move {
            while let Some(Ok(msg)) = stream.next().await {
                let h = msg.header();
                let iface = h.interface().map(|i| i.as_str()).unwrap_or("");
                let member = h.member().map(|i| i.as_str()).unwrap_or("");
                let path = h.path().map(|p| p.to_string()).unwrap_or_default();
                let evt = match (iface, member) {
                    (OM, "InterfacesAdded") if path == "/" => msg
                        .body()
                        .deserialize::<(OwnedObjectPath, Interfaces)>()
                        .ok()
                        .map(|(p, i)| Event::Added(p.to_string(), i)),
                    (OM, "InterfacesRemoved") if path == "/" => msg
                        .body()
                        .deserialize::<(OwnedObjectPath, Vec<String>)>()
                        .ok()
                        .map(|(p, i)| Event::Removed(p.to_string(), i)),
                    (PROPS, "PropertiesChanged") => msg
                        .body()
                        .deserialize::<(String, VariantMap, Vec<String>)>()
                        .ok()
                        .map(|(i, p, inv)| Event::Changed(path, i, p, inv)),
                    _ => None,
                };
                if let Some(evt) = evt {
                    to.post(move |m| {
                        if m.generation.get() == epoch {
                            if m.loading.get() {
                                m.queued.borrow_mut().push(evt)
                            } else {
                                m.apply(evt)
                            }
                        }
                    })
                }
            }
        }));
        let p = self.proxy("/", OM);
        self.run(
            async move { p.call::<_, Snapshot>("GetManagedObjects", &()).await },
            |m, r| match r {
                Ok(s) => {
                    m.loading.set(false);
                    for (path, ifaces) in s {
                        m.apply(Event::Added(path.to_string(), ifaces))
                    }
                    for e in m.queued.take() {
                        m.apply(e)
                    }
                    m.operational.set(true);
                    m.changed();
                    m.set_ready();
                    m.register_agent();
                    m.sync_discovery()
                }
                Err(e) => m.load_failed(e.message),
            },
        )
    }
    fn load_failed(&self, e: String) {
        self.reset();
        self.fail(e);
        self.set_ready();
        let _ = self.retry.start_with(Duration::from_secs(2));
    }
    fn apply(&self, e: Event) {
        let mut adapters = false;
        match e {
            Event::Added(path, map) => {
                let o = self.object(&path).unwrap_or_else(|| {
                    let o = Rc::new(BluetoothObject::new(self, path.clone(), self.id()));
                    self.objects.borrow_mut().insert(path, o.clone());
                    o
                });
                let old = o.is_adapter();
                for (i, v) in map {
                    o.update(i, v, &[])
                }
                adapters = old != o.is_adapter();
            }
            Event::Removed(p, ifaces) => {
                let Some(o) = self.object(&p) else { return };
                adapters = o.is_adapter() && ifaces.iter().any(|i| i == ADAPTER);
                let drop = ifaces.iter().any(|i| i == ADAPTER || i == DEVICE);
                for i in ifaces {
                    o.remove(&i)
                }
                if drop || !o.has_bluez_interface() {
                    self.objects.borrow_mut().remove(&p);
                    self.owned.borrow_mut().remove(&p);
                    self.pending.borrow_mut().remove(&p);
                    self.failed.borrow_mut().remove(&p);
                    self.retries.borrow_mut().remove(&p);
                    self.pairs.borrow_mut().remove(&p);
                    self.end_prompt_for(&p);
                }
            }
            Event::Changed(p, i, props, invalid) => {
                let Some(o) = self.object(&p) else { return };
                let paired =
                    i == DEVICE && crate::delivery::value::<bool>(&props, "Paired") == Some(true);
                o.update(i.clone(), props, &invalid);
                if paired {
                    self.end_display_for(&p)
                }
                if i == ADAPTER && !o.powered() {
                    self.owned.borrow_mut().remove(&p);
                    self.failed.borrow_mut().remove(&p);
                    self.retries.borrow_mut().remove(&p);
                }
                if !invalid.is_empty() {
                    let id = o.id;
                    let rev: Vec<_> = invalid
                        .into_iter()
                        .map(|k| {
                            let r = o.revision(&i, &k);
                            (k, r)
                        })
                        .collect();
                    let proxy = self.proxy(&p, &i);
                    self.run(async move { proxy.get_all().await }, move |m, r| {
                        if let (Some(o), Ok(mut values)) = (m.object(&p), r)
                            && o.id == id
                            && o.has_interface(&i)
                        {
                            let fresh: VariantMap = rev
                                .into_iter()
                                .filter(|(k, r)| o.revision(&i, k) == *r)
                                .filter_map(|(k, _)| values.remove(&k).map(|v| (k, v)))
                                .collect();
                            if !fresh.is_empty() {
                                o.update(i, fresh, &[]);
                                m.devices_changed.emit(());
                                m.changed()
                            }
                        }
                    });
                }
            }
        }
        if adapters {
            self.adapters_changed.emit(())
        }
        self.devices_changed.emit(());
        self.changed();
        self.sync_discovery();
    }
    fn set_property(&self, o: &BluetoothObject, k: &'static str, v: Variant) {
        let p = self.proxy(&o.path, if o.is_adapter() { ADAPTER } else { DEVICE });
        self.run(async move { p.set_property(k, &v).await }, |m, r| {
            if let Err(e) = r {
                m.fail(e.message)
            }
        })
    }
    pub fn set_enabled(&self, v: bool) {
        self.clear_error();
        if v && let Some(r) = self.rfkill.borrow().as_ref() {
            if let Err(e) = r.unblock() {
                self.fail(
                    tr("Cannot unblock Bluetooth: {error}").replace("{error}", &e.to_string()),
                );
                return;
            }
            if r.hardware() {
                self.fail(tr("Bluetooth is blocked by a hardware switch."));
            }
        }
        if !v {
            self.set_discovery_requested(false)
        }
        if !self.operational() {
            self.fail(tr("The Bluetooth service is unavailable."));
            return;
        }
        for o in self.adapters() {
            o.set_powered(v)
        }
    }
    pub fn discovery_requested(&self) -> bool {
        self.requested.get()
    }
    pub fn set_discovery_requested(&self, v: bool) {
        self.failed.borrow_mut().clear();
        self.retries.borrow_mut().clear();
        self.requested.set(v);
        self.changed();
        self.sync_discovery()
    }
    fn sync_discovery(&self) {
        if self.operational() {
            for o in self.adapters() {
                self.discover(&o, self.requested.get() && o.powered())
            }
        }
    }
    fn discover(&self, o: &BluetoothObject, start: bool) {
        if !self.operational()
            || !o.is_adapter()
            || self.pending.borrow().contains(&o.path)
            || self.owned.borrow().contains(&o.path) == start
            || start && self.failed.borrow().contains(&o.path)
            || !start && self.retries.borrow().get(&o.path).copied().unwrap_or(0) >= 3
        {
            return;
        }
        let path = o.path.clone();
        let id = o.id;
        self.pending.borrow_mut().insert(path.clone());
        let p = self.proxy(&path, ADAPTER);
        self.run(
            async move {
                p.call::<_, ()>(
                    if start {
                        "StartDiscovery"
                    } else {
                        "StopDiscovery"
                    },
                    &(),
                )
                .await
            },
            move |m, r| {
                if !m.current(&path, id) {
                    return;
                }
                m.pending.borrow_mut().remove(&path);
                match r {
                    Ok(()) => {
                        if start {
                            m.owned.borrow_mut().insert(path.clone());
                        } else {
                            m.owned.borrow_mut().remove(&path);
                        }
                        m.retries.borrow_mut().remove(&path);
                        m.sync_discovery()
                    }
                    Err(e) => {
                        if start {
                            m.failed.borrow_mut().insert(path);
                            if m.owned.borrow().is_empty() && m.pending.borrow().is_empty() {
                                m.requested.set(false)
                            }
                        } else {
                            *m.retries.borrow_mut().entry(path).or_default() += 1;
                            let _ = m.stop_retry.start_with(Duration::from_secs(1));
                        }
                        let reason = describe(&e.name, &e.message);
                        m.fail(if reason.is_empty() {
                            tr("Bluetooth couldn't complete the request.")
                        } else {
                            reason
                        })
                    }
                }
            },
        )
    }
    fn operate(&self, o: &BluetoothObject, method: &'static str, arg: Option<String>) {
        if !o.is_device() {
            return;
        }
        let cancel = method == "CancelPairing";
        let pair = method == "Pair";
        let (name, path, id) = (o.name(), o.path.clone(), o.id);
        if !cancel && o.busy() {
            self.device_error(
                method,
                &name,
                &tr("The device is busy. Try again in a moment."),
            );
            return;
        }
        if pair && self.agent_enabled() && !self.agent_ready() {
            self.device_error(
                method,
                &name,
                &tr("Bluetooth isn't ready yet. Try again in a moment."),
            );
            return;
        }
        self.clear_error();
        if !cancel {
            o.busy.set(true);
            o.changed.emit(());
            self.devices_changed.emit(())
        }
        if pair {
            self.pairs.borrow_mut().insert(path.clone());
        }
        let remove = method == "RemoveDevice";
        let mut p = if remove {
            self.proxy(&o.adapter_path(), ADAPTER)
        } else {
            self.proxy(&path, DEVICE)
        };
        p.set_timeout(Duration::from_secs(if pair { 180 } else { 60 }));
        let opath = OwnedObjectPath::try_from(path.clone()).unwrap();
        self.run(
            async move {
                if remove {
                    p.call(method, &(opath,)).await
                } else if let Some(s) = arg {
                    p.call(method, &(s,)).await
                } else {
                    p.call::<_, ()>(method, &()).await
                }
            },
            move |m, r| {
                if pair {
                    m.pairs.borrow_mut().remove(&path);
                }
                if cancel || pair {
                    m.end_prompt_for(&path)
                }
                if let Some(o) = m.object(&path)
                    && o.id == id
                {
                    if !cancel {
                        o.busy.set(false);
                        o.changed.emit(());
                        m.devices_changed.emit(())
                    }
                    if pair && r.is_ok() {
                        o.busy.set(true);
                        let p = m.proxy(&path, DEVICE);
                        let path = path.clone();
                        m.run(
                            async move { p.set_property("Trusted", &true.into()).await },
                            move |m, r| {
                                if let Some(o) = m.object(&path)
                                    && o.id == id
                                {
                                    o.busy.set(false);
                                    o.changed.emit(());
                                    match r {
                                        Ok(()) => o.connect_to_device(),
                                        Err(e) => m.fail(e.message),
                                    }
                                }
                            },
                        );
                    }
                }
                if let Err(e) = r
                    && !cancel
                    && ![
                        "org.bluez.Error.AuthenticationCanceled",
                        "org.bluez.Error.AuthenticationRejected",
                        "org.bluez.Error.AlreadyConnected",
                        "org.bluez.Error.AlreadyExists",
                        "org.bluez.Error.NotConnected",
                    ]
                    .contains(&e.name.as_str())
                    && !e.message.ends_with("-already-connected")
                {
                    m.device_error(method, &name, &describe(&e.name, &e.message))
                }
            },
        )
    }
    fn device_error(&self, m: &str, n: &str, reason: &str) {
        let s = match m {
            "Connect" | "ConnectProfile" => "Couldn't connect to {device}",
            "Disconnect" | "DisconnectProfile" => "Couldn't disconnect {device}",
            "Pair" => "Couldn't pair with {device}",
            "RemoveDevice" => "Couldn't forget {device}",
            _ => return,
        };
        self.device_failed.emit((
            tr(s).replace("{device}", n),
            if reason.is_empty() {
                tr("Try again. If it keeps failing, turn the device off and on again.")
            } else {
                reason.into()
            },
        ))
    }
    fn media(&self, o: &BluetoothObject, cmd: &str) {
        if ![
            "Play",
            "Pause",
            "Stop",
            "Next",
            "Previous",
            "FastForward",
            "Rewind",
        ]
        .contains(&cmd)
        {
            return;
        }
        let prefix = format!("{}/", o.path);
        let path = self
            .objects
            .borrow()
            .iter()
            .find(|(p, x)| p.starts_with(&prefix) && x.has_interface("org.bluez.MediaPlayer1"))
            .map(|(p, _)| p.clone());
        if let Some(path) = path {
            let p = self.proxy(&path, "org.bluez.MediaPlayer1");
            let cmd = cmd.to_owned();
            self.run(async move { p.call::<_, ()>(&cmd, &()).await }, |m, r| {
                if let Err(e) = r {
                    m.fail(e.message)
                }
            })
        } else {
            self.fail(tr("This device has no media player."))
        }
    }
    fn read_information(&self, o: &BluetoothObject) {
        if !o.connected() {
            return;
        }
        let prefix = format!("{}/", o.path);
        for (path, x) in self.objects.borrow().iter() {
            if !path.starts_with(&prefix) {
                continue;
            }
            let uuid = x
                .value::<String>(GATT, "UUID")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let model = uuid == "00002a24-0000-1000-8000-00805f9b34fb";
            if !model && uuid != "00002a26-0000-1000-8000-00805f9b34fb" {
                continue;
            }
            let p = self.proxy(path, GATT);
            let path = o.path.clone();
            let id = o.id;
            self.run(
                async move {
                    p.call::<_, Vec<u8>>("ReadValue", &(VariantMap::new(),))
                        .await
                },
                move |m, r| {
                    if let (Some(o), Ok(b)) = (m.object(&path), r)
                        && o.id == id
                    {
                        let t = String::from_utf8_lossy(
                            b.split(|c| *c == 0).next().unwrap_or_default(),
                        )
                        .trim()
                        .to_owned();
                        if model {
                            o.model.replace(t);
                        } else {
                            o.firmware.replace(t);
                        }
                        o.changed.emit(());
                        m.devices_changed.emit(())
                    }
                },
            )
        }
    }
}
fn describe(name: &str, message: &str) -> String {
    let reason = message
        .strip_prefix("br-connection-")
        .or_else(|| message.strip_prefix("le-connection-"))
        .unwrap_or(message);
    let text = match (name.rsplit('.').next().unwrap_or(""), reason) {
        ("NoReply" | "AuthenticationTimeout", _) | (_, "timeout" | "Connection timed out") => {
            "The device didn't respond in time. Make sure it is turned on and nearby."
        }
        ("ConnectionAttemptFailed", _) | (_, "page-timeout" | "Host is down") => {
            "The device didn't respond. Make sure it is turned on, nearby, and not connected to another device."
        }
        (_, "key-missing") => {
            "The device no longer recognizes this computer. Forget the device and pair it again."
        }
        ("AuthenticationFailed", _) => {
            "Pairing failed. Make sure the code matches on both devices and try again."
        }
        ("AuthenticationRejected", _) => "The device declined the request.",
        (_, "refused" | "Connection refused") => "The device refused the connection.",
        ("NotSupported", _)
        | (_, "profile-unavailable" | "not-supported" | "sdp-search" | "Protocol not available") => {
            "The device has no features this computer can use."
        }
        (_, "adapter-not-powered") => "Bluetooth is turned off.",
        ("NotReady", _) => "Bluetooth isn't ready yet. Try again in a moment.",
        ("InProgress", _) | (_, "busy" | "Operation already in progress") => {
            "The device is busy. Try again in a moment."
        }
        (_, "concurrent-connection-limit") => {
            "Too many devices are connected. Disconnect one and try again."
        }
        (_, "aborted-by-remote") => "The device ended the connection.",
        (_, "aborted-by-local" | "canceled") => "The connection was interrupted. Try again.",
        ("DoesNotExist" | "UnknownObject", _) => "This device is no longer available.",
        _ => "",
    };
    tr(text)
}

#[cfg(test)]
mod tests;
impl Drop for Manager {
    fn drop(&mut self) {
        // On a shared connection bluetoothd does not see a disconnect when the
        // manager goes away. Release only sessions this instance acquired.
        let Some(bus) = self.bus.as_ref() else { return };
        let agent_ready = self.agent_ready();
        let owner = self.owner.get_mut();
        if owner.is_empty() {
            return;
        }
        async_io::block_on(async {
            for path in self.pairs.get_mut().iter() {
                let _ = bus
                    .proxy(owner, path, DEVICE)
                    .send("CancelPairing", &())
                    .await;
            }
            if agent_ready {
                let _ = bus
                    .proxy(owner, "/org/bluez", "org.bluez.AgentManager1")
                    .send(
                        "UnregisterAgent",
                        &(OwnedObjectPath::try_from(AGENT_PATH).unwrap(),),
                    )
                    .await;
            }
            for path in self.owned.get_mut().iter() {
                let _ = bus
                    .proxy(owner, path, ADAPTER)
                    .send("StopDiscovery", &())
                    .await;
            }
        });
    }
}
