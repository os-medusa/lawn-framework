// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Event-loop view of a NetworkManager owner. Install matches before the initial
//! read; if another signal arrives during a fetch, schedule exactly one more.
//! All signals are delivered on the caller's Lawn event loop.
use super::{
    ACTIVE, CONNECTION, Client, Connection, MANAGER, OBJECT_MANAGER, ROOT, Reply, SERVICE, Snapshot,
};
use crate::delivery::Registration;
use lawn_toolkit::base::{
    dbus::{Match, MatchRule, Message, NameWatch, Slot},
    event_loop::EventLoop,
    signal::Signal,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::{Rc, Weak},
};
struct SharedEntry {
    ev: Weak<EventLoop>,
    monitor: Weak<Monitor>,
    system: bool,
}
thread_local! {static SHARED:RefCell<Vec<SharedEntry>>=const{RefCell::new(Vec::new())};}
pub struct Monitor {
    bus: Connection,
    dispatch: Registration<Self>,
    owner: RefCell<String>,
    snapshot: RefCell<Option<Rc<Snapshot>>>,
    owner_watch: RefCell<NameWatch>,
    matches: RefCell<Vec<Match>>,
    subscribe: RefCell<Slot>,
    fetch: RefCell<Slot>,
    retry: RefCell<Slot>,
    scan_queue: RefCell<VecDeque<String>>,
    scan_running: Cell<bool>,
    scan: RefCell<Slot>,
    dirty: Cell<bool>,
    busy: Cell<bool>,
    generation: Cell<u64>,
    pub changed: Signal<()>,
    pub active_state_changed: Signal<(String, u32, u32)>,
    pub failed: Signal<String>,
    pub vpn_failed: Signal<(String, String)>,
}
impl Monitor {
    fn cached(ev: &Rc<EventLoop>, bus: Option<&Connection>) -> Option<Rc<Self>> {
        SHARED.with(|items| {
            let mut e = items.borrow_mut();
            e.retain(|v| v.ev.strong_count() > 0 && v.monitor.strong_count() > 0);
            e.iter().find_map(|i| {
                let monitor = i.monitor.upgrade()?;
                if !Rc::ptr_eq(&i.ev.upgrade()?, ev) {
                    return None;
                }
                let same = match bus {
                    None => i.system,
                    Some(b) => std::ptr::eq(b.native().executor(), monitor.bus.native().executor()),
                };
                same.then_some(monitor)
            })
        })
    }
    async fn share(ev: &Rc<EventLoop>, bus: Option<Connection>) -> Reply<Rc<Self>> {
        if let Some(m) = Self::cached(ev, bus.as_ref()) {
            return Ok(m);
        }
        let actual = match &bus {
            Some(b) => b.clone(),
            None => Connection::open(lawn_toolkit::base::dbus::Bus::System).await?,
        };
        let created = Self::new(ev, actual).await?;
        // Two local futures may yield while establishing a watch: converge on the
        // one that finished first. The temporary watch is cancelled on drop.
        if let Some(m) = Self::cached(ev, bus.as_ref()) {
            return Ok(m);
        }
        SHARED.with(|items| {
            items.borrow_mut().push(SharedEntry {
                ev: Rc::downgrade(ev),
                monitor: Rc::downgrade(&created),
                system: bus.is_none(),
            })
        });
        Ok(created)
    }
    /// Reuse a monitor for this event loop and exact injected connection.
    /// The thread-local registry holds neither alive.
    pub async fn shared(ev: &Rc<EventLoop>, bus: Connection) -> Reply<Rc<Self>> {
        Self::share(ev, Some(bus)).await
    }
    /// Thread-local default for applications using the normal NetworkManager service.
    pub async fn shared_system() -> Reply<Rc<Self>> {
        let ev = EventLoop::current().ok_or_else(|| lawn_toolkit::base::dbus::Error {
            name: "org.freedesktop.DBus.Error.Failed".into(),
            message: "A current Lawn event loop is required.".into(),
        })?;
        Self::share(&ev, None).await
    }
    pub async fn new(ev: &EventLoop, bus: Connection) -> Reply<Rc<Self>> {
        let m = Rc::new_cyclic(|weak| Self {
            bus: bus.clone(),
            dispatch: Registration::new(ev, weak.clone()),
            owner: Default::default(),
            snapshot: Default::default(),
            owner_watch: Default::default(),
            matches: Default::default(),
            subscribe: Default::default(),
            fetch: Default::default(),
            retry: Default::default(),
            scan_queue: Default::default(),
            scan_running: Default::default(),
            scan: Default::default(),
            dirty: Default::default(),
            busy: Default::default(),
            generation: Default::default(),
            changed: Default::default(),
            active_state_changed: Default::default(),
            failed: Default::default(),
            vpn_failed: Default::default(),
        });
        let to = m.dispatch.address();
        let w = bus
            .watch_name(SERVICE, move |owner| {
                let s = owner.to_owned();
                to.post(move |m| m.reset(s));
            })
            .await?;
        drop(m.owner_watch.replace(w));
        Ok(m)
    }
    pub fn snapshot(&self) -> Option<Rc<Snapshot>> {
        self.snapshot.borrow().clone()
    }
    pub fn client(&self) -> Option<Client> {
        let owner = self.owner.borrow().clone();
        (!owner.is_empty()).then(|| Client {
            bus: self.bus.clone(),
            owner,
        })
    }
    fn reset(&self, owner: String) {
        let g = self.generation.get().wrapping_add(1);
        self.generation.set(g);
        self.owner.replace(owner.clone());
        self.busy.set(false);
        self.dirty.set(false);
        self.matches.borrow_mut().clear();
        self.fetch.borrow_mut().reset();
        self.retry.borrow_mut().reset();
        self.scan.borrow_mut().reset();
        self.scan_running.set(false);
        self.subscribe.borrow_mut().reset();
        let had = self.snapshot.take().is_some();
        if had {
            self.changed.emit(())
        }
        if owner.is_empty() {
            return;
        }
        let bus = self.bus.clone();
        let to = self.dispatch.address();
        let _ = self.subscribe.replace(self.bus.spawn(async move {
            let mut subs = Vec::new();
            for (path, iface, member) in [
                (ROOT, OBJECT_MANAGER, "InterfacesAdded"),
                (ROOT, OBJECT_MANAGER, "InterfacesRemoved"),
                ("", "org.freedesktop.DBus.Properties", "PropertiesChanged"),
                ("", CONNECTION, "Updated"),
                ("", ACTIVE, "StateChanged"),
                (MANAGER, SERVICE, "CheckPermissions"),
            ] {
                let rule = MatchRule {
                    sender: owner.clone(),
                    path: path.into(),
                    path_namespace: if path.is_empty() {
                        MANAGER.into()
                    } else {
                        String::new()
                    },
                    interface: iface.into(),
                    member: member.into(),
                    ..Default::default()
                };
                let post = to.clone();
                match bus
                    .on_signal(&rule, move |msg: Message| {
                        if member == "PropertiesChanged"
                            && msg
                                .body()
                                .deserialize::<(String, super::VariantMap, Vec<String>)>()
                                .is_ok_and(|(iface, _, _)| {
                                    iface == "org.freedesktop.NetworkManager.Device.Statistics"
                                })
                        {
                            return;
                        }
                        let state = if member == "StateChanged" {
                            msg.body()
                                .deserialize::<(u32, u32)>()
                                .ok()
                                .and_then(|(s, r)| {
                                    msg.header().path().map(|p| (p.to_string(), s, r))
                                })
                        } else {
                            None
                        };
                        post.post(move |m| {
                            if m.generation.get() != g {
                                return;
                            }
                            if let Some(s) = state {
                                if s.1 == 4
                                    && s.2 != 3
                                    && let Some(snapshot) = m.snapshot()
                                    && super::get::<bool>(snapshot.property(&s.0, ACTIVE, "Vpn"))
                                        .unwrap_or(false)
                                    && let Some(reason) = super::vpn::failure_message(s.2)
                                {
                                    let name =
                                        super::get::<String>(snapshot.property(&s.0, ACTIVE, "Id"))
                                            .unwrap_or_default();
                                    m.vpn_failed.emit((name, reason));
                                }
                                m.active_state_changed.emit(s)
                            }
                            if m.matches.borrow().is_empty() {
                                m.dirty.set(true)
                            } else {
                                m.refresh()
                            }
                        });
                    })
                    .await
                {
                    Ok(s) => subs.push(s),
                    Err(e) => {
                        to.post(move |m| {
                            if m.generation.get() == g {
                                m.failed.emit(e.to_string())
                            }
                        });
                        return;
                    }
                }
            }
            to.post(move |m| {
                if m.generation.get() == g {
                    m.matches.replace(subs);
                    m.refresh()
                }
            });
        }));
    }
    /// A missing VPN plugin may reject activation before creating an active object.
    /// Invalidate the model even without a profile mutation so consumers can rescan plugins.
    pub async fn activate_profile(
        &self,
        profile: &super::OwnedObjectPath,
        device: &super::OwnedObjectPath,
        specific: &super::OwnedObjectPath,
    ) -> Reply<super::OwnedObjectPath> {
        let Some(c) = self.client() else {
            return Err(lawn_toolkit::base::dbus::Error {
                name: "org.freedesktop.DBus.Error.NameHasNoOwner".into(),
                message: "NetworkManager has no owner.".into(),
            });
        };
        let result = c.activate(profile, device, specific).await;
        if result.is_err()
            && self.client().is_some_and(|now| now.owner() == c.owner())
            && self
                .snapshot()
                .and_then(|s| {
                    s.profiles
                        .get(profile)
                        .and_then(|p| p.get("connection"))
                        .and_then(|g| super::get::<String>(g.get("type")))
                })
                .is_some_and(|t| t == "vpn" || t == "wireguard")
        {
            self.refresh();
        }
        result
    }
    /// Like the original handler, keep the latest requested interface if the initial
    /// snapshot has not arrived. Ready-time requests run sequentially, without
    /// cancelling one another; a radio-off or hotspot device is never scanned.
    pub fn request_scan(&self, interface: Option<&str>) {
        let mut q = self.scan_queue.borrow_mut();
        if self.snapshot.borrow().is_none() {
            q.clear();
        }
        q.push_back(interface.unwrap_or("").to_owned());
        drop(q);
        self.flush_scan();
    }
    fn flush_scan(&self) {
        if self.scan_running.get() {
            return;
        }
        let Some(s) = self.snapshot() else {
            return;
        };
        let Some(c) = self.client() else {
            return;
        };
        let Some(interface) = self.scan_queue.borrow_mut().pop_front() else {
            return;
        };
        let devices = s.scan_devices(Some(&interface));
        let g = self.generation.get();
        let to = self.dispatch.address();
        self.scan_running.set(true);
        drop(self.scan.replace(self.bus.spawn(async move {
            let mut errors = Vec::new();
            for d in devices {
                let result: Reply<()> = c
                    .proxy(d.as_str(), super::WIRELESS, false)
                    .call("RequestScan", &(super::VariantMap::new(),))
                    .await;
                if let Err(e) = result {
                    errors.push(e.to_string());
                }
            }
            to.post(move |m| {
                if m.generation.get() != g {
                    return;
                }
                m.scan_running.set(false);
                for e in errors {
                    m.failed.emit(e);
                }
                m.flush_scan();
            });
        })));
    }
    pub fn refresh(&self) {
        if self.matches.borrow().is_empty() {
            return;
        }
        if self.busy.replace(true) {
            self.dirty.set(true);
            return;
        }
        self.dirty.set(false);
        let Some(client) = self.client() else {
            self.busy.set(false);
            return;
        };
        let g = self.generation.get();
        let to = self.dispatch.address();
        let _ = self.fetch.replace(self.bus.spawn(async move {
            let r = client.snapshot().await;
            to.post(move |m| {
                if m.generation.get() != g {
                    return;
                }
                m.busy.set(false);
                match r {
                    Ok(s) => {
                        m.retry.borrow_mut().reset();
                        m.snapshot.replace(Some(Rc::new(s)));
                        m.flush_scan();
                        m.changed.emit(())
                    }
                    Err(e) => {
                        m.failed.emit(e.to_string());
                        let to = m.dispatch.address();
                        drop(m.retry.replace(m.bus.spawn(async move {
                            async_io::Timer::after(std::time::Duration::from_secs(2)).await;
                            to.post(move |m| {
                                if m.generation.get() == g {
                                    m.refresh()
                                }
                            });
                        })));
                    }
                }
                if m.dirty.get() {
                    m.refresh()
                }
            });
        }));
    }
}
