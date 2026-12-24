// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Port of the upstream PackageKit scenarios. The bus has no activation
//! directories or system bridge: every package operation is a mock message.
mod support;
use lawn_clients::packagekit::*;
use lawn_toolkit::base::{dbus::Connection, dbus_types::VariantMap, event_loop::EventLoop};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard},
};
use support::{Bus, pump};
use zbus::{Connection as Native, interface, message::Header, zvariant::OwnedObjectPath};
type Row = (u32, String, String);
type Shared = Arc<Mutex<Config>>;
fn lock(c: &Shared) -> MutexGuard<'_, Config> {
    c.lock().unwrap()
}
fn row(info: u32, id: &str) -> Row {
    (info, id.into(), format!("summary: {id}"))
}
const ZSH: &str = "zsh;5.9;all;stable";
#[derive(Default)]
struct Config {
    next: u32,
    calls: Vec<String>,
    hints: Vec<Vec<String>>,
    headers: Vec<bool>,
    updates: Vec<Row>,
    known: Vec<Row>,
    after: Vec<Row>,
    error: Option<String>,
    refuse: bool,
    hold: bool,
    auth: bool,
    held: String,
    foreign: Vec<OwnedObjectPath>,
    props: HashMap<String, (u32, u32, bool)>,
    vanish: bool,
    legacy: bool,
    absent: bool,
    owner_replaced: bool,
    created: bool,
}
struct Daemon(Shared);
#[interface(name = "org.freedesktop.PackageKit")]
impl Daemon {
    async fn create_transaction(&self, #[zbus(connection)] c: &Native) -> OwnedObjectPath {
        let id = {
            let mut st = lock(&self.0);
            st.next += 1;
            st.next
        };
        let path = format!("/org/freedesktop/PackageKit/transactions/t{id}");
        c.object_server()
            .at(
                path.clone(),
                Tx {
                    c: self.0.clone(),
                    path: path.clone(),
                    role: 0,
                },
            )
            .await
            .unwrap();
        lock(&self.0).created = true;
        path.try_into().unwrap()
    }
    fn get_transaction_list(&self) -> Vec<OwnedObjectPath> {
        lock(&self.0).foreign.clone()
    }
}
struct Tx {
    c: Shared,
    path: String,
    role: u32,
}
async fn sig<B: serde::Serialize + zvariant::DynamicType>(
    c: &Native,
    path: &str,
    member: &str,
    body: &B,
) {
    c.emit_signal(None::<&str>, path, INTERFACE, member, body)
        .await
        .unwrap();
}
async fn finish(c: &Native, path: &str, exit: u32) {
    sig(c, path, "Finished", &(exit, 10u32)).await;
}
async fn props(c: &Native, shared: &Shared, path: &str, status: u32, pct: u32, allow: bool) {
    lock(shared).props.insert(path.into(), (status, pct, allow));
    let mut props = VariantMap::new();
    props.insert("Status".into(), status.into());
    props.insert("Percentage".into(), pct.into());
    props.insert("AllowCancel".into(), allow.into());
    c.emit_signal(
        None::<&str>,
        path,
        "org.freedesktop.DBus.Properties",
        "PropertiesChanged",
        &(INTERFACE, props, Vec::<String>::new()),
    )
    .await
    .unwrap();
}
impl Tx {
    fn capture(&self, call: String, h: Header<'_>) {
        let mut c = lock(&self.c);
        c.calls.push(call);
        c.headers.push(
            h.primary()
                .flags()
                .contains(zbus::message::Flags::AllowInteractiveAuth),
        );
    }
    async fn mutate(&self, c: &Native) {
        let (refuse, auth, hold) = {
            let mut st = lock(&self.c);
            st.held = self.path.clone();
            (st.refuse, st.auth, st.hold)
        };
        if refuse {
            sig(c, &self.path, "ErrorCode", &(48u32, "not authorized")).await;
            finish(c, &self.path, 2).await;
            return;
        }
        if auth {
            props(c, &self.c, &self.path, 28, 101, true).await;
            return;
        }
        props(c, &self.c, &self.path, 8, 0, true).await;
        if !hold {
            props(c, &self.c, &self.path, 9, 50, false).await;
            finish(c, &self.path, 1).await;
        }
    }
    async fn rows(&self, c: &Native, v: Vec<Row>) {
        let legacy = lock(&self.c).legacy;
        if legacy {
            for row in v {
                sig(c, &self.path, "Package", &row).await;
            }
        } else {
            sig(c, &self.path, "Packages", &(v,)).await;
        }
        finish(c, &self.path, 1).await;
    }
}
#[interface(name = "org.freedesktop.PackageKit.Transaction")]
impl Tx {
    fn set_hints(&self, hints: Vec<String>) {
        lock(&self.c).hints.push(hints);
    }
    async fn resolve(
        &self,
        flags: u64,
        names: Vec<String>,
        #[zbus(connection)] c: &Native,
        #[zbus(header)] h: Header<'_>,
    ) {
        self.capture(format!("Resolve {flags} {}", names.join(" ")), h);
        let list = lock(&self.c)
            .known
            .iter()
            .filter(|p| names.iter().any(|n| p.1.split(';').next() == Some(n)))
            .cloned()
            .collect();
        self.rows(c, list).await;
    }
    async fn refresh_cache(
        &self,
        force: bool,
        #[zbus(connection)] c: &Native,
        #[zbus(header)] h: Header<'_>,
    ) {
        self.capture(format!("RefreshCache {force}"), h);
        let err = {
            let mut st = lock(&self.c);
            let after = std::mem::take(&mut st.after);
            if st.error.is_none() {
                st.known.extend(after);
            }
            st.error.clone()
        };
        if let Some(msg) = err {
            sig(c, &self.path, "ErrorCode", &(2u32, msg)).await;
            finish(c, &self.path, 2).await;
        } else {
            finish(c, &self.path, 1).await;
        }
    }
    async fn get_updates(
        &self,
        filter: u64,
        #[zbus(connection)] c: &Native,
        #[zbus(header)] h: Header<'_>,
    ) {
        self.capture(format!("GetUpdates {filter}"), h);
        let list = lock(&self.c).updates.clone();
        self.rows(c, list).await;
    }
    async fn install_packages(
        &self,
        flags: u64,
        ids: Vec<String>,
        #[zbus(connection)] c: &Native,
        #[zbus(header)] h: Header<'_>,
    ) {
        self.capture(format!("InstallPackages {flags} {}", ids.join(" ")), h);
        self.mutate(c).await;
    }
    async fn update_packages(
        &self,
        flags: u64,
        ids: Vec<String>,
        #[zbus(connection)] c: &Native,
        #[zbus(header)] h: Header<'_>,
    ) {
        self.capture(format!("UpdatePackages {flags} {}", ids.join(" ")), h);
        self.mutate(c).await;
    }
    async fn cancel(&self, #[zbus(connection)] c: &Native) {
        lock(&self.c).calls.push("Cancel".into());
        finish(c, &self.path, 3).await;
    }
    #[zbus(property)]
    fn role(&self, #[zbus(connection)] c: &Native) -> u32 {
        if self.role == 22 && std::mem::take(&mut lock(&self.c).vanish) {
            let b = c.clone();
            let path = self.path.clone();
            c.executor()
                .spawn(
                    async move {
                        let _ = b.object_server().remove::<Tx, _>(path).await;
                    },
                    "vanish",
                )
                .detach();
        }
        self.role
    }
    #[zbus(property)]
    fn transaction_flags(&self) -> u64 {
        2
    }
    #[zbus(property)]
    fn status(&self) -> u32 {
        lock(&self.c).props.get(&self.path).map_or(0, |p| p.0)
    }
    #[zbus(property)]
    fn percentage(&self) -> u32 {
        lock(&self.c).props.get(&self.path).map_or(101, |p| p.1)
    }
    #[zbus(property)]
    fn allow_cancel(&self) -> bool {
        lock(&self.c).props.get(&self.path).is_none_or(|p| p.2)
    }
}
// Linux seccomp may deny even private socket(2). A zbus peer transport still
// traverses a serialized D-Bus wire with independent endpoints. Its tiny name
// directory exists only for this single service, never for system activation.
struct Names(Shared);
#[interface(name = "org.freedesktop.DBus")]
impl Names {
    fn get_name_owner(&self, _name: &str) -> &str {
        if lock(&self.0).owner_replaced {
            ":1.88"
        } else {
            "org.freedesktop.DBus"
        }
    }
    fn name_has_owner(&self, name: &str) -> bool {
        name == SERVICE && !lock(&self.0).absent
    }
    fn list_activatable_names(&self) -> Vec<String> {
        vec![]
    }
}
struct F {
    _bus: Option<Bus>,
    client: Connection,
    c: Connection,
    s: Shared,
    ev: Rc<EventLoop>,
}
impl F {
    fn new() -> Self {
        let s = Shared::default();
        lock(&s).updates = vec![
            row(5, "tzdata;2026;all;stable"),
            row((6 << 16) | 8, "openssl;3.5;amd64;security"),
            row((3 << 16) | 9, "blocked;1;all;x"),
        ];
        let (bus, c, client) = if std::env::var("LAWN_TEST_PEER").as_deref() == Ok("1") {
            async_io::block_on(async {
                use zbus::connection::{Builder, socket::Channel};
                let (a, b) = Channel::pair();
                let g = zbus::Guid::generate();
                let c = Builder::authenticated_socket(a, g.clone())
                    .unwrap()
                    .p2p()
                    .unique_name("org.freedesktop.DBus")
                    .unwrap()
                    .serve_at("/org/freedesktop/DBus", Names(s.clone()))
                    .unwrap()
                    .serve_at(PATH, Daemon(s.clone()))
                    .unwrap()
                    .build()
                    .await
                    .unwrap();
                let client = Builder::authenticated_socket(b, g)
                    .unwrap()
                    .p2p()
                    .unique_name(":1.11")
                    .unwrap()
                    .build()
                    .await
                    .unwrap();
                (
                    None,
                    Connection::from_native(c),
                    Connection::from_native(client),
                )
            })
        } else {
            let bus = Bus::new();
            let c = bus.serve(PATH, SERVICE, Daemon(s.clone()));
            let client = bus.connect();
            (Some(bus), c, client)
        };
        Self {
            _bus: bus,
            client,
            c,
            s,
            ev: EventLoop::new().unwrap(),
        }
    }
    fn updates(&self) -> Rc<Updates> {
        Updates::new(&self.ev, Some(self.client.clone()))
    }
    fn installed(&self) -> Rc<Installer> {
        Installer::new(&self.ev, Some(self.client.clone()))
    }
    fn ready(&self, u: &Updates) {
        u.load();
        self.wait(|| u.state() == UpdatesState::Available);
    }
    fn wait(&self, f: impl FnMut() -> bool) {
        pump(&self.ev, f);
    }
    fn status(&self, v: u32, p: u32, a: bool) {
        let path = lock(&self.s).held.clone();
        async_io::block_on(props(self.c.native(), &self.s, &path, v, p, a));
    }
    fn finish(&self) {
        let path = lock(&self.s).held.clone();
        async_io::block_on(finish(self.c.native(), &path, 1));
    }
    fn foreign(&self, vanish: bool) {
        let path = "/org/freedesktop/PackageKit/transactions/foreign";
        {
            let mut st = lock(&self.s);
            st.foreign.push(path.try_into().unwrap());
            st.held = path.into();
            st.props.insert(path.into(), (8, 10, true));
            st.vanish = vanish;
        }
        async_io::block_on(self.c.native().object_server().at(
            path,
            Tx {
                c: self.s.clone(),
                path: path.into(),
                role: 22,
            },
        ))
        .unwrap();
    }
}
#[test]
fn loads_without_fetching_lists() {
    let f = F::new();
    let u = f.updates();
    f.ready(&u);
    assert_eq!(lock(&f.s).calls, ["GetUpdates 2"]);
    let l = u.packages();
    assert_eq!(l.len(), 2);
    assert_eq!((l[0].name(), l[0].version()), ("openssl", "3.5"));
    assert_eq!(l[1].name(), "tzdata");
    assert!(l[0].summary.contains("openssl"));
}
#[test]
fn checks_after_fetching_lists() {
    let f = F::new();
    let u = f.updates();
    u.check(false);
    f.wait(|| u.state() == UpdatesState::Available);
    {
        let c = lock(&f.s);
        assert_eq!(c.calls, ["RefreshCache false", "GetUpdates 2"]);
        assert_eq!(c.hints[0], ["interactive=false", "background=true"]);
        assert_eq!(c.headers, [false, false]);
    }
    {
        let mut s = lock(&f.s);
        s.updates.clear();
        s.hints.clear();
        s.headers.clear();
    }
    u.check(true);
    f.wait(|| u.state() == UpdatesState::UpToDate);
    assert!(u.packages().is_empty());
    assert_eq!(lock(&f.s).headers, [true, true]);
    assert_eq!(lock(&f.s).hints[0], ["interactive=true"]);
}
#[test]
fn failed_refresh_is_error() {
    let f = F::new();
    lock(&f.s).error = Some("offline".into());
    let u = f.updates();
    u.check(true);
    f.wait(|| u.state() == UpdatesState::Error);
    assert_eq!(u.error(), "offline");
    assert_eq!(lock(&f.s).calls, ["RefreshCache false"]);
    lock(&f.s).error = None;
    u.check(true);
    f.wait(|| u.state() == UpdatesState::Available);
    assert!(u.error().is_empty());
}
#[test]
fn installs_downloading_then_installing() {
    let f = F::new();
    lock(&f.s).hold = true;
    let u = f.updates();
    f.ready(&u);
    let n = Rc::new(Cell::new(0));
    let x = n.clone();
    let _sub = u.installed.connect(move |_| x.set(x.get() + 1));
    u.update(true);
    assert_eq!(u.state(), UpdatesState::Updating);
    assert_eq!(u.phase(), Phase::Downloading);
    f.wait(|| u.progress() == 0);
    assert_eq!(
        lock(&f.s).calls[1],
        "UpdatePackages 2 openssl;3.5;amd64;security tzdata;2026;all;stable"
    );
    f.status(8, 42, true);
    f.wait(|| u.progress() == 42);
    assert!(u.can_cancel());
    f.status(9, 80, false);
    f.wait(|| u.progress() == 80);
    assert_eq!(u.phase(), Phase::Installing);
    assert!(!u.can_cancel());
    assert_eq!(n.get(), 0);
    lock(&f.s).updates.clear();
    f.finish();
    f.wait(|| u.state() == UpdatesState::UpToDate);
    assert_eq!(n.get(), 1);
}
#[test]
fn dismissed_prompt_preserves_updates() {
    let f = F::new();
    lock(&f.s).refuse = true;
    let u = f.updates();
    f.ready(&u);
    u.update(true);
    f.wait(|| u.state() == UpdatesState::Available);
    assert!(u.error().is_empty());
    assert_eq!(u.packages().len(), 2);
}
#[test]
fn stopped_update_available_again() {
    let f = F::new();
    lock(&f.s).hold = true;
    let u = f.updates();
    f.ready(&u);
    u.update(true);
    f.wait(|| u.progress() == 0 && u.can_cancel());
    u.cancel();
    f.wait(|| u.state() == UpdatesState::Available);
    assert_eq!(lock(&f.s).calls.last().unwrap(), "Cancel");
    lock(&f.s).calls.clear();
    u.update(true);
    u.cancel();
    f.wait(|| u.state() == UpdatesState::Available);
    assert!(lock(&f.s).calls.is_empty());
}
#[test]
fn follows_active_update() {
    let f = F::new();
    f.foreign(false);
    let u = f.updates();
    u.load();
    f.wait(|| u.progress() == 10);
    assert_eq!(u.state(), UpdatesState::Updating);
    assert!(u.can_cancel());
    assert!(lock(&f.s).calls.is_empty());
    f.status(9, 70, false);
    f.wait(|| u.phase() == Phase::Installing);
    lock(&f.s).updates.clear();
    f.finish();
    f.wait(|| u.state() == UpdatesState::UpToDate);
}
#[test]
fn vanished_update_not_installed() {
    let f = F::new();
    f.foreign(true);
    let u = f.updates();
    let seen = Rc::new(RefCell::new(vec![]));
    let out = seen.clone();
    let w = Rc::downgrade(&u);
    let _s = u
        .changed
        .connect(move |_| out.borrow_mut().push(w.upgrade().unwrap().state()));
    let _i = u
        .installed
        .connect(|_| panic!("missing transaction cannot count as installed"));
    u.load();
    f.wait(|| u.state() == UpdatesState::Available);
    assert!(seen.borrow().contains(&UpdatesState::Updating));
}
#[test]
fn failed_background_check_changes_nothing() {
    let f = F::new();
    let u = f.updates();
    f.ready(&u);
    let before = u.packages();
    let result = Rc::new(RefCell::new(vec![]));
    let r = result.clone();
    let _s = u.check_finished.connect(move |ok| r.borrow_mut().push(ok));
    let changes = Rc::new(Cell::new(0));
    let x = changes.clone();
    let _c = u.changed.connect(move |_| x.set(x.get() + 1));
    lock(&f.s).error = Some("offline".into());
    u.check_in_background();
    assert!(u.is_checking_in_background());
    f.wait(|| !u.is_checking_in_background());
    assert_eq!(u.packages(), before);
    assert_eq!(changes.get(), 0);
    assert!(u.error().is_empty());
    lock(&f.s).error = None;
    lock(&f.s).updates.push(row(5, ZSH));
    u.check_in_background();
    f.wait(|| result.borrow().len() == 2);
    assert_eq!(*result.borrow(), [false, true]);
    assert_eq!(changes.get(), 1);
    assert_eq!(u.packages().len(), 3);
}
#[test]
fn check_takes_over_background() {
    let f = F::new();
    let u = f.updates();
    f.ready(&u);
    lock(&f.s).error = Some("offline".into());
    u.check_in_background();
    u.check(true);
    assert!(!u.is_checking_in_background());
    f.wait(|| u.state() == UpdatesState::Error);
    assert_eq!(u.error(), "offline");
}
#[test]
fn installs_known_package() {
    let f = F::new();
    {
        let mut s = lock(&f.s);
        s.hold = true;
        s.known.push(row(2, ZSH));
    }
    let i = f.installed();
    i.install("zsh");
    assert_eq!(i.state(), InstallerState::Looking);
    f.wait(|| i.state() == InstallerState::Downloading);
    assert_eq!(
        lock(&f.s).calls,
        ["Resolve 2 zsh", &format!("InstallPackages 2 {ZSH}")]
    );
    f.status(8, 42, true);
    f.wait(|| i.progress() == 21);
    f.status(3, 5, true);
    f.status(9, 20, false);
    f.wait(|| i.progress() == 60);
    assert_eq!(i.state(), InstallerState::Installing);
    assert!(!i.can_cancel());
    f.status(8, 10, false);
    f.status(9, 80, false);
    f.wait(|| i.progress() == 90);
    f.finish();
    f.wait(|| i.state() == InstallerState::Installed);
}
#[test]
fn native_arch_only() {
    let f = F::new();
    let (native, other) = match std::env::consts::ARCH {
        "x86_64" => ("amd64", "arm64"),
        "aarch64" => ("arm64", "amd64"),
        _ => return,
    };
    let id = format!("zsh;1;{native};stable");
    lock(&f.s).known = vec![row(2, &format!("zsh;1;{other};stable")), row(2, &id)];
    let i = f.installed();
    i.install("zsh");
    f.wait(|| i.state() == InstallerState::Installed);
    assert_eq!(
        lock(&f.s).calls.last().unwrap(),
        &format!("InstallPackages 2 {id}")
    );
}
#[test]
fn already_installed() {
    let f = F::new();
    lock(&f.s).known = vec![row((7 << 16) | 1, ZSH)];
    let i = f.installed();
    i.install("zsh");
    f.wait(|| i.state() == InstallerState::Installed);
    assert_eq!(lock(&f.s).calls, ["Resolve 2 zsh"]);
}
#[test]
fn fetches_once_for_unknown_name() {
    let f = F::new();
    lock(&f.s).after = vec![row(2, ZSH)];
    let i = f.installed();
    i.install("zsh");
    f.wait(|| i.state() == InstallerState::Installed);
    assert_eq!(
        lock(&f.s).calls,
        [
            "Resolve 2 zsh",
            "RefreshCache false",
            "Resolve 2 zsh",
            &format!("InstallPackages 2 {ZSH}")
        ]
    );
}
#[test]
fn unavailable_then_retried() {
    let f = F::new();
    let i = f.installed();
    i.install("zsh");
    f.wait(|| i.state() == InstallerState::Unavailable);
    assert_eq!(
        lock(&f.s).calls,
        ["Resolve 2 zsh", "RefreshCache false", "Resolve 2 zsh"]
    );
    lock(&f.s).known = vec![row(2, ZSH)];
    i.install("zsh");
    f.wait(|| i.state() == InstallerState::Installed);
}
#[test]
fn failed_package_fetch_is_error() {
    let f = F::new();
    lock(&f.s).error = Some("offline".into());
    let i = f.installed();
    i.install("zsh");
    f.wait(|| i.state() == InstallerState::Error);
    assert_eq!(i.error(), "offline");
}
#[test]
fn dismissed_or_stopped_install_returns_idle() {
    let f = F::new();
    {
        let mut s = lock(&f.s);
        s.known = vec![row(2, ZSH)];
        s.refuse = true;
    }
    let i = f.installed();
    i.install("zsh");
    f.wait(|| i.state() == InstallerState::Idle);
    assert!(i.error().is_empty());
    {
        let mut s = lock(&f.s);
        s.refuse = false;
        s.hold = true;
    }
    i.install("zsh");
    f.wait(|| i.state() == InstallerState::Downloading && i.can_cancel());
    i.cancel();
    f.wait(|| i.state() == InstallerState::Idle);
    assert_eq!(lock(&f.s).calls.last().unwrap(), "Cancel");
}
#[test]
fn cannot_cancel_password_prompt() {
    let f = F::new();
    {
        let mut s = lock(&f.s);
        s.known = vec![row(2, ZSH)];
        s.auth = true;
        s.hold = true;
    }
    let i = f.installed();
    i.install("zsh");
    f.wait(|| lock(&f.s).calls.len() == 2 && !i.can_cancel());
    i.cancel();
    assert_ne!(lock(&f.s).calls.last().unwrap(), "Cancel");
    f.status(8, 0, true);
    f.wait(|| i.can_cancel());
    i.cancel();
    f.wait(|| i.state() == InstallerState::Idle);
    assert_eq!(lock(&f.s).calls.last().unwrap(), "Cancel");
}
#[test]
fn availability_follows_daemon() {
    let f = F::new();
    for expected in [true, false] {
        if !expected {
            if f._bus.is_some() {
                async_io::block_on(f.c.release_name(SERVICE)).unwrap();
            } else {
                lock(&f.s).absent = true;
            }
        }
        let a = Rc::new(Cell::new(None));
        let write = a.clone();
        let _probe = Availability::new(&f.ev, Some(f.client.clone()), move |v| write.set(Some(v)));
        f.wait(|| a.get().is_some());
        assert_eq!(a.get(), Some(expected));
    }
}
#[test]
fn legacy_package_signal() {
    let f = F::new();
    lock(&f.s).legacy = true;
    let u = f.updates();
    f.ready(&u);
    assert_eq!(u.packages().len(), 2);
}

// The default fixture uses two distinct PackageKit service connections. The
// peer fixture simulates the same broker notifications and distinct owner IDs
// at the authenticated broker endpoint; no machine service is contacted.
fn replace_owner(f: &F) -> Option<Connection> {
    if let Some(bus) = &f._bus {
        let second = bus.connect();
        async_io::block_on(async {
            f.c.release_name(SERVICE).await.unwrap();
            let path = "/org/freedesktop/PackageKit/transactions/t1";
            second
                .native()
                .object_server()
                .at(
                    path,
                    Tx {
                        c: f.s.clone(),
                        path: path.into(),
                        role: 0,
                    },
                )
                .await
                .unwrap();
            assert!(second.request_name(SERVICE).await.unwrap());
        });
        Some(second)
    } else {
        lock(&f.s).owner_replaced = true;
        async_io::block_on(f.c.emit_signal(
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "NameOwnerChanged",
            &(SERVICE, "org.freedesktop.DBus", ":1.88"),
        ))
        .unwrap();
        None
    }
}
#[test]
fn creation_reply_stays_pinned_across_owner_replacement() {
    let f = F::new();
    let tx = Transaction::new(&f.ev, Some(f.client.clone()), true);
    let out = Rc::new(RefCell::new(Vec::new()));
    let seen = out.clone();
    let _s = tx.completed.connect(move |r| seen.borrow_mut().push(r));
    tx.run(
        "InstallPackages",
        (2u64, vec!["example;1;all;test".to_owned()]),
    );
    // Do not dispatch the model's UI callbacks until another daemon owns the
    // well-known name. Its transaction path can be identical to the first's.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while !lock(&f.s).created {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let _second = replace_owner(&f);
    f.wait(|| !out.borrow().is_empty());
    let r = out.borrow();
    assert_eq!(r.len(), 1);
    assert!(!r[0].success);
    assert!(r[0].error.contains("owner"));
    let st = lock(&f.s);
    assert!(st.calls.is_empty());
    assert!(st.hints.is_empty());
}
#[test]
fn owner_loss_after_method_acceptance_finishes_once() {
    let f = F::new();
    lock(&f.s).hold = true;
    let tx = Transaction::new(&f.ev, Some(f.client.clone()), true);
    let result = Rc::new(RefCell::new(Vec::new()));
    let seen = result.clone();
    let _s = tx.completed.connect(move |r| seen.borrow_mut().push(r));
    tx.run("InstallPackages", (2u64, vec![ZSH.to_owned()]));
    f.wait(|| tx.status() == 8);
    let _second = replace_owner(&f);
    f.wait(|| result.borrow().len() == 1);
    assert!(!result.borrow()[0].success);
    assert!(result.borrow()[0].error.contains("owner"));
    f.finish();
    for _ in 0..8 {
        f.ev.dispatch().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(result.borrow().len(), 1);
    assert_eq!(lock(&f.s).calls, [format!("InstallPackages 2 {ZSH}")]);
}
