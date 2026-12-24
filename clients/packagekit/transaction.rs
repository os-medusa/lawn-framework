// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::*;
use crate::delivery::{Address, Registration, value};
use futures_lite::StreamExt;
use lawn_toolkit::base::{
    dbus::{MatchRule, Reply, Slot},
    dbus_types::{OwnedObjectPath, VariantMap},
    signal::Signal,
};
use std::cell::Cell;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Package {
    pub id: String,
    pub summary: String,
    pub info: u32,
}
impl Package {
    pub fn name(&self) -> &str {
        self.id.split(';').next().unwrap_or_default()
    }
    pub fn version(&self) -> &str {
        self.id.split(';').nth(1).unwrap_or_default()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransactionResult {
    pub success: bool,
    pub cancelled: bool,
    pub error: String,
    pub error_code: u32,
}
type Run = Box<dyn FnOnce(Proxy, Address<Transaction>) -> Slot>;
pub const ERROR_NOT_AUTHORIZED: u32 = 48;

pub struct Transaction {
    bus: Option<Connection>,
    dispatch: Registration<Self>,
    interactive: bool,
    op: RefCell<Option<Run>>,
    proxy: RefCell<Proxy>,
    create: RefCell<Slot>,
    listen: RefCell<Slot>,
    hints: RefCell<Slot>,
    running: RefCell<Slot>,
    cancel_call: RefCell<Slot>,
    started: Cell<bool>,
    attached: Cell<bool>,
    finished: Cell<bool>,
    cancelled: Cell<bool>,
    status: Cell<u32>,
    pct: Cell<i32>,
    allow: Cell<bool>,
    err: RefCell<(u32, String)>,
    pub packages: Signal<Vec<Package>>,
    pub changed: Signal<()>,
    pub completed: Signal<TransactionResult>,
}
impl Transaction {
    pub fn new(ev: &Rc<EventLoop>, bus: Option<Connection>, interactive: bool) -> Rc<Self> {
        Rc::new_cyclic(|w| Self {
            dispatch: Registration::new(ev, w.clone()),
            bus,
            interactive,
            op: Default::default(),
            proxy: Default::default(),
            create: Default::default(),
            listen: Default::default(),
            hints: Default::default(),
            running: Default::default(),
            cancel_call: Default::default(),
            started: Default::default(),
            finished: Default::default(),
            attached: Default::default(),
            cancelled: Default::default(),
            status: Default::default(),
            pct: Cell::new(-1),
            allow: Cell::new(true),
            err: Default::default(),
            packages: Default::default(),
            changed: Default::default(),
            completed: Default::default(),
        })
    }
    pub fn run<B: serde::Serialize + zvariant::DynamicType + Send + Sync + 'static>(
        &self,
        method: &str,
        args: B,
    ) {
        if self.started.replace(true) {
            return;
        }
        if self.bus.is_none() {
            self.finish(Default::default());
            return;
        }
        let method = method.to_owned();
        self.op.replace(Some(Box::new(move |p, to| {
            p.call_async(&method, args, move |r: Reply<()>| {
                if let Err(e) = r {
                    to.post(move |m| m.fail(e.message))
                }
            })
        })));
        let b = self.bus.clone().unwrap();
        let c = b.clone();
        let to = self.dispatch.address();
        let _ = self.create.replace(b.spawn(async move {
            let r = owned_reply::<OwnedObjectPath>(&c, "CreateTransaction").await;
            to.post(move |m| match r {
                Ok((owner, path)) => m.start(path.to_string(), Some(owner)),
                Err(e) => m.fail(e),
            });
        }));
    }
    pub fn attach(&self, path: &str) {
        self.attach_pinned(path, None);
    }
    pub(super) fn attach_pinned(&self, path: &str, owner: Option<String>) {
        if self.started.replace(true) {
            return;
        }
        self.attached.set(true);
        self.start(path.into(), owner);
    }
    fn start(&self, path: String, expected: Option<String>) {
        let Some(bus) = self.bus.clone() else {
            self.finish(Default::default());
            return;
        };

        let to = self.dispatch.address();
        let b = bus.clone();
        let _ = self.listen.replace(bus.spawn(async move {
            // Resolve to the daemon's unique owner before subscribing. A broad path
            // rule would accept forged progress signals from other clients on the bus.
            let db = b.proxy(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
            );
            // Subscribe before checking current ownership: loss in either gap
            // (after CreateTransaction, or during match installation) is detected.
            let owner_rule = MatchRule {
                sender: "org.freedesktop.DBus".into(),
                path: "/org/freedesktop/DBus".into(),
                interface: "org.freedesktop.DBus".into(),
                member: "NameOwnerChanged".into(),
                arg0: SERVICE.into(),
                ..Default::default()
            };
            let mut owners = match b.subscribe(&owner_rule).await {
                Ok(s) => s,
                Err(e) => {
                    to.post(move |m| m.fail(e.message));
                    return;
                }
            };
            let owner = match db.call::<_, String>("GetNameOwner", &(SERVICE,)).await {
                Ok(o) if expected.as_ref().is_none_or(|e| *e == o) => o,
                _ => {
                    to.post(|m| m.owner_lost());
                    return;
                }
            };
            let rule = MatchRule {
                sender: owner.clone(),
                path,
                ..Default::default()
            };
            let mut stream = match b.subscribe(&rule).await {
                Ok(s) => s,
                Err(e) => {
                    to.post(move |m| m.fail(e.message));
                    return;
                }
            };
            let stable_proxy = b.proxy(&owner, &rule.path, INTERFACE);
            to.post(move |m| {
                m.proxy.replace(stable_proxy);
                m.ready();
            });
            loop {
                enum Next {
                    Signal(Option<zbus::Result<zbus::Message>>),
                    Owner(Option<zbus::Result<zbus::Message>>),
                }
                let msg = match futures_lite::future::or(
                    async { Next::Signal(stream.next().await) },
                    async { Next::Owner(owners.next().await) },
                )
                .await
                {
                    Next::Signal(Some(Ok(m))) => m,
                    Next::Owner(Some(Ok(m))) => {
                        if let Ok((name, old, new)) =
                            m.body().deserialize::<(String, String, String)>()
                            && name == SERVICE
                            && old == owner
                            && new != owner
                        {
                            to.post(|m| m.owner_lost());
                            return;
                        }
                        continue;
                    }
                    _ => break,
                };
                let h = msg.header();
                if h.sender().map(|n| n.as_str()) != Some(owner.as_str()) {
                    continue;
                }
                let body = msg.body();
                match (
                    h.interface().map(|i| i.as_str()),
                    h.member().map(|m| m.as_str()),
                ) {
                    (Some(INTERFACE), Some("Finished")) => {
                        if let Ok((exit, _)) = body.deserialize::<(u32, u32)>() {
                            to.post(move |m| {
                                let (error_code, error) = m.err.take();
                                m.finish(if matches!(exit, 1 | 3) {
                                    TransactionResult {
                                        success: exit == 1,
                                        cancelled: exit == 3,
                                        ..Default::default()
                                    }
                                } else {
                                    TransactionResult {
                                        error_code,
                                        error,
                                        ..Default::default()
                                    }
                                })
                            });
                            return;
                        }
                    }
                    (Some(INTERFACE), Some("Packages")) => {
                        if let Ok(entries) = body.deserialize::<Vec<(u32, String, String)>>() {
                            let out = entries
                                .into_iter()
                                .map(|(info, id, summary)| Package { info, id, summary })
                                .collect();
                            to.post(move |m| {
                                if !m.finished.get() {
                                    m.packages.emit(out)
                                }
                            });
                        }
                    }
                    (Some(INTERFACE), Some("Package")) => {
                        if let Ok((info, id, summary)) = body.deserialize::<(u32, String, String)>()
                        {
                            to.post(move |m| {
                                if !m.finished.get() {
                                    m.packages.emit(vec![Package { info, id, summary }])
                                }
                            });
                        }
                    }
                    (Some(INTERFACE), Some("ErrorCode")) => {
                        if let Ok(e) = body.deserialize::<(u32, String)>() {
                            to.post(move |m| {
                                m.err.replace(e);
                            });
                        }
                    }
                    (Some("org.freedesktop.DBus.Properties"), Some("PropertiesChanged")) => {
                        if let Ok((iface, p, _)) =
                            body.deserialize::<(String, VariantMap, Vec<String>)>()
                            && iface == INTERFACE
                        {
                            to.post(move |m| m.props(p));
                        }
                    }
                    _ => {}
                }
            }
            to.post(|m| m.fail("PackageKit bus disconnected".into()));
        }));
    }
    fn ready(&self) {
        if self.finished.get() {
            return;
        }
        let p = self.proxy.borrow().clone();
        let to = self.dispatch.address();
        if self.attached.get() {
            let _ = self.hints.replace(p.get_all_async(move |r| {
                to.post(move |m| {
                    if let Ok(props) = r {
                        m.props(props)
                    } else {
                        m.finish(TransactionResult {
                            cancelled: true,
                            ..Default::default()
                        })
                    }
                })
            }));
            return;
        }
        let hints = if self.interactive {
            vec!["interactive=true"]
        } else {
            vec!["interactive=false", "background=true"]
        };
        let _ = self
            .hints
            .replace(p.call_async("SetHints", (hints,), move |_: Reply<()>| {
                to.post(|m| {
                    if m.finished.get() {
                        return;
                    }
                    if m.cancelled.get() {
                        m.finish(TransactionResult {
                            cancelled: true,
                            ..Default::default()
                        });
                        return;
                    }
                    let mut p = m.proxy.borrow().clone();
                    p.set_interactive_authorization_allowed(m.interactive);
                    if let Some(run) = m.op.take() {
                        let _ = m.running.replace(run(p, m.dispatch.address()));
                    }
                })
            }));
    }
    fn props(&self, p: VariantMap) {
        if self.finished.get() {
            return;
        }
        let old = (self.status(), self.percentage(), self.allow.get());
        if let Some(v) = value::<u32>(&p, "Percentage") {
            self.pct.set(if v > 100 { -1 } else { v as i32 });
        }
        if let Some(v) = value(&p, "Status") {
            self.status.set(v);
        }
        if let Some(v) = value(&p, "AllowCancel") {
            self.allow.set(v);
        }
        if old != (self.status(), self.percentage(), self.allow.get()) {
            self.changed.emit(());
        }
    }
    pub fn percentage(&self) -> i32 {
        self.pct.get()
    }
    pub fn status(&self) -> u32 {
        self.status.get()
    }
    pub fn changes_the_system(&self) -> bool {
        matches!(self.status(), 6 | 9 | 10 | 11 | 12 | 15 | 16)
    }
    pub fn can_cancel(&self) -> bool {
        self.allow.get()
            && self.status() != 28
            && (self.status() != 0 || self.running.borrow().is_null())
    }
    pub fn cancel(&self) {
        if self.finished.get() || self.cancelled.get() {
            return;
        }
        if !self.attached.get() && self.running.borrow().is_null() {
            self.cancelled.set(true);
            return;
        }
        if !self.can_cancel() || !self.proxy.borrow().is_valid() {
            return;
        }
        self.cancelled.set(true);
        let to = self.dispatch.address();
        let _ = self.cancel_call.replace(self.proxy.borrow().call_async(
            "Cancel",
            (),
            move |r: Reply<()>| {
                if r.is_err() {
                    to.post(|m| m.cancelled.set(false));
                }
            },
        ));
    }
    fn owner_lost(&self) {
        if self.attached.get() {
            self.finish(TransactionResult {
                cancelled: true,
                ..Default::default()
            })
        } else {
            self.fail("PackageKit owner changed or exited".into())
        }
    }
    fn fail(&self, error: String) {
        self.finish(TransactionResult {
            error,
            ..Default::default()
        });
    }
    fn finish(&self, r: TransactionResult) {
        if !self.finished.replace(true) {
            let _ = self.listen.take();
            self.completed.emit(r);
        }
    }
}

/// Creation/listing can auto-activate the daemon. Capture identity from the
/// *same* authenticated D-Bus method reply as its path(s), never a later lookup.
pub(super) async fn owned_reply<T: for<'a> zvariant::DynamicDeserialize<'a>>(
    c: &Connection,
    method: &str,
) -> Result<(String, T), String> {
    futures_lite::future::or(
        async {
            let msg = c
                .native()
                .call_method(Some(SERVICE), PATH, Some(SERVICE), method, &())
                .await
                .map_err(|e| e.to_string())?;
            let owner = msg
                .header()
                .sender()
                .ok_or("PackageKit reply has no sender")?
                .to_string();
            let body = msg.body().deserialize::<T>().map_err(|e| e.to_string())?;
            Ok((owner, body))
        },
        async {
            async_io::Timer::after(std::time::Duration::from_secs(25)).await;
            Err("PackageKit call timed out".into())
        },
    )
    .await
}
