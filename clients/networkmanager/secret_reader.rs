// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! User-initiated lookup for one NetworkManager profile/setting through the desktop
//! Secret Service. Cannot search an entire keyring. Lock prompts belong to the
//! keyring; a dismissal never yields a formerly locked item. No secret is logged.
use super::{Connection, OwnedObjectPath, Reply, Variant, ip::string};
use futures_lite::{StreamExt, future};
use lawn_toolkit::base::dbus::Error;
use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};
const SERVICE: &str = "org.freedesktop.secrets";
const ROOT: &str = "/org/freedesktop/secrets";
const IFACE: &str = "org.freedesktop.Secret.Service";
const ITEM: &str = "org.freedesktop.Secret.Item";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
const SESSION: &str = "org.freedesktop.Secret.Session";
type Paths = Vec<OwnedObjectPath>;
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);
struct Cleanup {
    bus: Connection,
    pending: Option<lawn_toolkit::base::dbus::Proxy>,
}
impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Some(proxy) = self.pending.take() {
            self.bus
                .native()
                .executor()
                .spawn(
                    async move {
                        let _: Reply<()> = proxy.call("Close", &()).await;
                    },
                    "close-network-secret-session",
                )
                .detach();
        }
    }
}
#[derive(Clone, Copy)]
pub enum Setting {
    Vpn,
    WireGuard,
    Wireless,
    Enterprise,
}
impl Setting {
    fn name(self) -> &'static str {
        match self {
            Self::Vpn => "vpn",
            Self::WireGuard => "wireguard",
            Self::Wireless => "802-11-wireless-security",
            Self::Enterprise => "802-1x",
        }
    }
}
/// Inject the user's local session bus. Never invoked by discovery, monitor or model refresh.
pub async fn load(
    bus: &Connection,
    uuid: &str,
    setting: Setting,
) -> Reply<BTreeMap<String, Vec<u8>>> {
    if uuid.is_empty() {
        return Err(Error {
            name: "org.freedesktop.DBus.Error.InvalidArgs".into(),
            message: "A connection UUID is required.".into(),
        });
    }
    // OpenSession itself must be allowed to auto-start an installed, idle
    // provider. GetNameOwner before this returns NameHasNoOwner, and looking
    // it up after the reply races another owner taking the name. Use the
    // actual reply header; only this initial call uses the well-known name.
    let args = ("plain", string(""));
    let reply = future::or(
        async {
            bus.native()
                .call_method(Some(SERVICE), ROOT, Some(IFACE), "OpenSession", &args)
                .await
                .map_err(Error::from)
        },
        async {
            async_io::Timer::after(Duration::from_secs(25)).await;
            Err(Error {
                name: "org.freedesktop.DBus.Error.Timeout".into(),
                message: "Secret Service did not open a session.".into(),
            })
        },
    )
    .await?;
    let owner = reply
        .header()
        .sender()
        .ok_or_else(|| Error {
            name: "org.freedesktop.DBus.Error.InvalidArgs".into(),
            message: "Missing Secret Service reply sender.".into(),
        })?
        .to_string();
    let (_, session): (Variant, OwnedObjectPath) =
        reply.body().deserialize().map_err(Error::from)?;
    let service = bus.proxy(&owner, ROOT, IFACE);
    let close = bus.proxy(&owner, session.as_str(), SESSION);
    let mut cleanup = Cleanup {
        bus: bus.clone(),
        pending: Some(close.clone()),
    };
    let result = async {
        let attrs = BTreeMap::from([("connection-uuid", uuid), ("setting-name", setting.name())]);
        let (mut allowed, locked): (Paths, Paths) = service.call("SearchItems", &(attrs,)).await?;
        if !locked.is_empty()
            && let Ok((unlocked, prompt)) = service
                .call::<_, (Paths, OwnedObjectPath)>("Unlock", &(&locked,))
                .await
        {
            allowed.extend(unlocked.into_iter().filter(|p| locked.contains(p)));
            if prompt.as_str() != "/" {
                let prompt = bus.proxy(&owner, prompt.as_str(), PROMPT);

                // Install signal match before asking. A dismissed/expired prompt is not authorization.
                if let Ok(mut stream) = prompt.signals(Some("Completed")).await
                    && prompt.call::<_, ()>("Prompt", &("",)).await.is_ok()
                {
                    let completion = future::or(async { stream.next().await }, async {
                        async_io::Timer::after(Duration::from_secs(600)).await;
                        None
                    })
                    .await;
                    if let Some((false, result)) =
                        completion.and_then(|m| m.body().deserialize::<(bool, Variant)>().ok())
                        && let Ok(more) = Paths::try_from(result)
                    {
                        allowed.extend(more.into_iter().filter(|p| locked.contains(p)));
                    }
                }
            }
        }
        let mut secrets = BTreeMap::new();
        for path in allowed {
            let p = bus.proxy(&owner, path.as_str(), ITEM);
            let Some(a) = p
                .get_property("Attributes")
                .await
                .ok()
                .and_then(|v| HashMap::<String, String>::try_from(v).ok())
            else {
                continue;
            };
            // Re-check the exact selector before retrieving any secret from the item.
            if a.get("connection-uuid").map(String::as_str) != Some(uuid)
                || a.get("setting-name").map(String::as_str) != Some(setting.name())
            {
                continue;
            }
            let Some(k) = a.get("setting-key").filter(|s| !s.is_empty()) else {
                continue;
            };
            if let Ok((id, _, value, _)) = p.call::<_, Secret>("GetSecret", &(&session,)).await
                && id == session
            {
                secrets.insert(k.clone(), value);
            }
        }
        Ok(secrets)
    }
    .await;
    let _: Reply<()> = close.call("Close", &()).await;
    cleanup.pending = None;
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::networkmanager::{ip::array, support::peer::ServiceBus};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use zbus::{interface, object_server::SignalEmitter};
    fn p(s: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(s).unwrap()
    }
    struct Service;
    #[interface(name = "org.freedesktop.Secret.Service")]
    impl Service {
        fn open_session(&self, algorithm: &str, _input: Variant) -> (Variant, OwnedObjectPath) {
            assert_eq!(algorithm, "plain");
            (string(""), p("/session/1"))
        }
        fn search_items(&self, attrs: BTreeMap<String, String>) -> (Paths, Paths) {
            assert_eq!(attrs.len(), 2);
            assert_eq!(attrs["connection-uuid"], "fixture-uuid");
            assert_eq!(attrs["setting-name"], "vpn");
            (Vec::new(), vec![p("/item/1")])
        }
        fn unlock(&self, items: Paths) -> (Paths, OwnedObjectPath) {
            assert_eq!(items, vec![p("/item/1")]);
            (Vec::new(), p("/prompt/1"))
        }
    }
    struct Dialog(Arc<AtomicUsize>);
    #[interface(name = "org.freedesktop.Secret.Prompt")]
    impl Dialog {
        async fn prompt(
            &self,
            _window: &str,
            #[zbus(signal_emitter)] e: SignalEmitter<'_>,
        ) -> zbus::fdo::Result<()> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Self::completed(&e, true, array(Vec::<OwnedObjectPath>::new())).await?;
            Ok(())
        }
        #[zbus(signal)]
        async fn completed(
            e: &SignalEmitter<'_>,
            dismissed: bool,
            result: Variant,
        ) -> zbus::Result<()>;
    }
    struct Mixed;
    #[interface(name = "org.freedesktop.Secret.Service")]
    impl Mixed {
        fn open_session(&self, _alg: &str, _v: Variant) -> (Variant, OwnedObjectPath) {
            (string(""), p("/s"))
        }
        fn search_items(&self, _attrs: BTreeMap<String, String>) -> (Paths, Paths) {
            (vec![p("/item/allowed")], vec![p("/item/locked")])
        }
        fn unlock(&self, _locked: Paths) -> zbus::fdo::Result<(Paths, OwnedObjectPath)> {
            Err(zbus::fdo::Error::AccessDenied("test lock".into()))
        }
    }
    struct Item(bool);
    #[interface(name = "org.freedesktop.Secret.Item")]
    impl Item {
        #[zbus(property)]
        fn attributes(&self) -> HashMap<String, String> {
            assert!(self.0, "locked item was queried");
            [
                ("connection-uuid".to_owned(), "fixture-uuid".to_owned()),
                ("setting-name".into(), "vpn".into()),
                ("setting-key".into(), "field".into()),
            ]
            .into()
        }
        fn get_secret(&self, session: OwnedObjectPath) -> Secret {
            assert!(self.0);
            (
                session,
                vec![],
                b"fixture-only".to_vec(),
                "text/plain".into(),
            )
        }
    }
    #[test]
    fn unlock_denied_preserves_already_allowed_items() {
        let b = ServiceBus::new();
        let s = b.serve(ROOT, SERVICE, Mixed);
        let c = b.connect();
        async_io::block_on(async {
            s.native()
                .object_server()
                .at("/item/allowed", Item(true))
                .await
                .unwrap();
            s.native()
                .object_server()
                .at("/item/locked", Item(false))
                .await
                .unwrap();
            s.native()
                .object_server()
                .at("/s", Handle(Arc::new(AtomicUsize::new(0))))
                .await
                .unwrap();
            assert_eq!(
                load(&c, "fixture-uuid", Setting::Vpn).await.unwrap()["field"],
                b"fixture-only"
            );
        });
    }
    struct Handle(Arc<AtomicUsize>);
    #[interface(name = "org.freedesktop.Secret.Session")]
    impl Handle {
        fn close(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    #[test]
    fn dismissed_prompt_returns_nothing_and_closes_session() {
        let b = ServiceBus::new();
        let s = b.serve(ROOT, SERVICE, Service);
        let count = Arc::new(AtomicUsize::new(0));
        let closed = Arc::new(AtomicUsize::new(0));
        let c = b.connect();
        async_io::block_on(async {
            s.native()
                .object_server()
                .at("/prompt/1", Dialog(count.clone()))
                .await
                .unwrap();
            s.native()
                .object_server()
                .at("/session/1", Handle(closed.clone()))
                .await
                .unwrap();
            assert!(
                load(&c, "fixture-uuid", Setting::Vpn)
                    .await
                    .unwrap()
                    .is_empty()
            );
        });
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert_eq!(closed.load(Ordering::SeqCst), 1);
    }
}

#[cfg(test)]
mod activation_fixture {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use zbus::{
        connection::{Builder, socket::Channel},
        interface,
        message::{Flags, Header},
    };
    struct Directory(Arc<AtomicBool>);
    #[interface(name = "org.freedesktop.DBus")]
    impl Directory {
        fn get_name_owner(&self, name: &str) -> zbus::fdo::Result<&str> {
            if name == SERVICE && !self.0.load(Ordering::SeqCst) {
                Err(zbus::fdo::Error::NameHasNoOwner("Fixture idle".into()))
            } else {
                Ok("org.freedesktop.DBus")
            }
        }
    }
    struct Idle(Arc<AtomicBool>);
    #[interface(name = "org.freedesktop.Secret.Service")]
    impl Idle {
        fn open_session(
            &self,
            _algorithm: &str,
            _v: Variant,
            #[zbus(header)] h: Header<'_>,
        ) -> (Variant, OwnedObjectPath) {
            assert_eq!(h.destination().unwrap().as_str(), SERVICE);
            assert!(!h.primary().flags().contains(Flags::NoAutoStart));
            self.0.store(true, Ordering::SeqCst);
            (string(""), OwnedObjectPath::try_from("/s").unwrap())
        }
        fn search_items(
            &self,
            _attrs: BTreeMap<String, String>,
            #[zbus(header)] h: Header<'_>,
        ) -> (Paths, Paths) {
            assert!(self.0.load(Ordering::SeqCst));
            assert_eq!(h.destination().unwrap().as_str(), "org.freedesktop.DBus");
            (vec![], vec![])
        }
    }
    struct S;
    #[interface(name = "org.freedesktop.Secret.Session")]
    impl S {
        fn close(&self) {}
    }
    #[test]
    fn idle_service_is_activated_by_open_then_pinned() {
        async_io::block_on(async {
            let on = Arc::new(AtomicBool::new(false));
            let (a, b) = Channel::pair();
            let g = zbus::Guid::generate();
            let server = Builder::authenticated_socket(a, g.clone())
                .unwrap()
                .p2p()
                .unique_name("org.freedesktop.DBus")
                .unwrap()
                .serve_at("/org/freedesktop/DBus", Directory(on.clone()))
                .unwrap()
                .serve_at(ROOT, Idle(on.clone()))
                .unwrap()
                .serve_at("/s", S)
                .unwrap()
                .build()
                .await
                .unwrap();
            let c = Connection::from_native(
                Builder::authenticated_socket(b, g)
                    .unwrap()
                    .p2p()
                    .unique_name(":1.11")
                    .unwrap()
                    .build()
                    .await
                    .unwrap(),
            );
            let absent = c
                .proxy(
                    "org.freedesktop.DBus",
                    "/org/freedesktop/DBus",
                    "org.freedesktop.DBus",
                )
                .call::<_, String>("GetNameOwner", &(SERVICE,))
                .await
                .unwrap_err();
            assert_eq!(absent.name, "org.freedesktop.DBus.Error.NameHasNoOwner");
            assert!(
                load(&c, "test-uuid", Setting::Vpn)
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert!(on.load(Ordering::SeqCst));
            drop(server);
        })
    }
}
