// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

mod support;
use lawn_clients::accounts::*;
use lawn_toolkit::base::{dbus_types::OwnedObjectPath, event_loop::EventLoop};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};
use support::{peer::ServiceBus as Bus, pump};
use zbus::{interface, message::Header, object_server::SignalEmitter};
const A: &str = "/org/freedesktop/Accounts/User1001";
const B: &str = "/org/freedesktop/Accounts/User1002";
const C: &str = "/org/freedesktop/Accounts/User1003";
struct Manager(Arc<Mutex<bool>>);
#[interface(name = "org.freedesktop.Accounts")]
impl Manager {
    fn list_cached_users(&self) -> Vec<OwnedObjectPath> {
        vec![A.try_into().unwrap(), B.try_into().unwrap()]
    }
    fn find_user_by_id(&self, uid: i64) -> zbus::fdo::Result<OwnedObjectPath> {
        let p = match uid {
            1001 => A,
            1002 => B,
            _ => return Err(zbus::fdo::Error::Failed("No such user".into())),
        };
        Ok(p.try_into().unwrap())
    }
    fn find_user_by_name(&self, name: &str) -> OwnedObjectPath {
        if name == "u1" { A } else { B }.try_into().unwrap()
    }
    async fn create_user(
        &self,
        name: &str,
        _full: &str,
        _kind: i32,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(signal_emitter)] em: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        *self.0.lock().unwrap() = hdr
            .primary()
            .flags()
            .contains(zbus::message::Flags::AllowInteractiveAuth);
        if name == "denied" {
            return Err(zbus::fdo::Error::AccessDenied("Cannot create".into()));
        }
        let p: OwnedObjectPath = C.try_into().unwrap();
        Self::user_added(&em, &p).await?;
        Ok(p)
    }
    async fn delete_user(
        &self,
        uid: i64,
        remove_files: bool,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(signal_emitter)] em: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        assert_eq!(uid, 1003);
        assert!(!remove_files);
        *self.0.lock().unwrap() = hdr
            .primary()
            .flags()
            .contains(zbus::message::Flags::AllowInteractiveAuth);
        Self::user_deleted(&em, &C.try_into().unwrap()).await?;
        Ok(())
    }
    #[zbus(signal)]
    async fn user_added(em: &SignalEmitter<'_>, p: &OwnedObjectPath) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn user_deleted(em: &SignalEmitter<'_>, p: &OwnedObjectPath) -> zbus::Result<()>;
}
struct User {
    uid: u64,
    name: String,
    real: String,
    password: String,
}
#[interface(name = "org.freedesktop.Accounts.User")]
impl User {
    #[zbus(property)]
    fn uid(&self) -> u64 {
        self.uid
    }
    #[zbus(property)]
    fn user_name(&self) -> &str {
        &self.name
    }
    #[zbus(property)]
    fn real_name(&self) -> &str {
        &self.real
    }
    #[zbus(property)]
    fn account_type(&self) -> i32 {
        1
    }
    #[zbus(property)]
    fn password_mode(&self) -> i32 {
        0
    }
    fn set_password(&mut self, value: &str, hint: &str, #[zbus(header)] hdr: Header<'_>) {
        assert!(
            hdr.primary()
                .flags()
                .contains(zbus::message::Flags::AllowInteractiveAuth)
        );
        assert!(hint.is_empty());
        self.password = value.into();
    }
    #[zbus(property)]
    fn icon_file(&self) -> &str {
        "/lawn-test-fixture/no-such-avatar"
    }
    #[zbus(name = "SetRealName")]
    async fn change_real_name(
        &mut self,
        v: &str,
        #[zbus(header)] hdr: Header<'_>,
        #[zbus(signal_emitter)] em: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        assert!(
            hdr.primary()
                .flags()
                .contains(zbus::message::Flags::AllowInteractiveAuth)
        );
        if v == "denied" {
            return Err(zbus::fdo::Error::AccessDenied("denied".into()));
        }
        self.real = v.into();
        Self::changed(&em).await?;
        Ok(())
    }
    #[zbus(signal)]
    async fn changed(em: &SignalEmitter<'_>) -> zbus::Result<()>;
}
#[test]
fn accounts_list_reuse_update_and_rollback() {
    let b = Bus::new();
    let auth = Arc::new(Mutex::new(false));
    let server = b.serve(PATH, SERVICE, Manager(auth.clone()));
    async_io::block_on(async {
        for (p, uid, name, real) in [
            (A, 1001, "u1", "First User"),
            (B, 1002, "u2", ""),
            (C, 1003, "new", ""),
        ] {
            server
                .native()
                .object_server()
                .at(
                    p,
                    User {
                        uid,
                        name: name.into(),
                        real: real.into(),
                        password: String::new(),
                    },
                )
                .await
                .unwrap();
        }
    });
    let ev = EventLoop::new().unwrap();
    let m = AccountsManager::new(&ev, Some(b.connect()));
    pump(&ev, || {
        m.is_loaded() && m.accounts().iter().all(|u| !u.user_name().is_empty())
    });
    let us = m.accounts();
    assert_eq!(us.len(), 2);
    let u = &us[0];
    assert_eq!(u.user_id(), 1001);
    assert_eq!(u.display_name(), "First User");
    assert_eq!(us[1].display_name(), "u2");
    assert_eq!(u.account_type(), AccountType::Administrator);
    assert!(Rc::ptr_eq(u, &m.find_user_by_id(1001).unwrap()));
    assert!(Rc::ptr_eq(u, &m.find_user_by_name("u1").unwrap()));
    assert!(m.find_user_by_id(4242).is_none());
    assert_eq!(us[1].icon_file_name(), "");
    let count = Rc::new(std::cell::Cell::new(0));
    let counter = count.clone();
    let _sub = u.changed.connect(move |()| counter.set(counter.get() + 1));
    u.set_real_name("New");
    assert_eq!(count.get(), 1);
    assert_eq!(u.real_name(), "New");
    let service =
        async_io::block_on(server.native().object_server().interface::<_, User>(A)).unwrap();
    pump(&ev, || async_io::block_on(service.get()).real == "New");
    u.set_real_name("denied");
    assert_eq!(u.real_name(), "denied");
    pump(&ev, || u.real_name() == "New");
    let res = Rc::new(RefCell::new(None));
    let cb = || {
        let r = res.clone();
        Some(Box::new(move |u: Option<Rc<UserAccount>>, s: String| {
            r.replace(Some((u, s)));
        }) as Created)
    };
    m.create_user("new", "New User", AccountType::Standard, cb());
    pump(&ev, || m.accounts().len() == 3 && res.borrow().is_some());
    let (created, e) = res.take().unwrap();
    assert_eq!(e, "");
    let created = created.unwrap();
    assert_eq!(created.user_id(), 1003);
    assert!(Rc::ptr_eq(&created, m.accounts().last().unwrap()));
    pump(&ev, || created.user_name() == "new");
    created.set_password("fake-test-hash", "");
    let record =
        async_io::block_on(server.native().object_server().interface::<_, User>(C)).unwrap();
    pump(&ev, || {
        async_io::block_on(record.get()).password == "fake-test-hash"
    });
    assert!(*auth.lock().unwrap());
    *auth.lock().unwrap() = false;
    let deleted = Rc::new(std::cell::Cell::new(-1i64));
    let d = deleted.clone();
    let _deleted = m.user_deleted.connect(move |uid| d.set(uid));
    let sent = Rc::new(RefCell::new(None));
    let c = sent.clone();
    m.delete_user(
        1003,
        false,
        Some(Box::new(move |e| {
            c.replace(Some(e));
        })),
    );
    pump(&ev, || m.accounts().len() == 2 && sent.borrow().is_some());
    assert_eq!(sent.take().as_deref(), Some(""));
    assert_eq!(deleted.get(), 1003);
    assert!(*auth.lock().unwrap());
    m.create_user("denied", "", AccountType::Standard, cb());
    pump(&ev, || res.borrow().is_some());
    let (u, e) = res.take().unwrap();
    assert!(u.is_none());
    assert_eq!(e, "Cannot create");
}
