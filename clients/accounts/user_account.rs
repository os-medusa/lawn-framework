// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use super::{PREFIX, SERVICE, USER_INTERFACE};
use crate::delivery::{Registration, string_variant, value};
use lawn_toolkit::base::{
    dbus::{Connection, Proxy, Reply, Slot},
    dbus_types::{DynamicType, Variant, VariantMap},
    event_loop::EventLoop,
    signal::Signal,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountType {
    Standard = 0,
    Administrator = 1,
}
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordMode {
    RegularPassword = 0,
    SetAtLogin = 1,
    NoPassword = 2,
}
pub struct UserAccount {
    proxy: Proxy,
    dispatch: Registration<Self>,
    props: RefCell<VariantMap>,
    pending: RefCell<HashMap<String, (Variant, u64)>>,
    seq: Cell<u64>,
    refresh_seq: Cell<u64>,
    watch: RefCell<Slot>,
    load: RefCell<Slot>,
    calls: RefCell<HashMap<u64, Slot>>,
    pub changed: Signal<()>,
}
impl UserAccount {
    pub fn current(ev: &EventLoop, bus: Option<Connection>) -> Rc<Self> {
        // SAFETY: getuid has no arguments or preconditions.
        Self::from_uid(ev, unsafe { libc::getuid() } as i64, bus)
    }
    pub fn from_uid(ev: &EventLoop, uid: i64, bus: Option<Connection>) -> Rc<Self> {
        Self::new(ev, &format!("{PREFIX}{uid}"), bus)
    }
    pub fn new(ev: &EventLoop, path: &str, bus: Option<Connection>) -> Rc<Self> {
        let mut props = VariantMap::new();
        if let Some(uid) = path
            .strip_prefix(PREFIX)
            .and_then(|s| s.parse::<u64>().ok())
        {
            props.insert("Uid".into(), uid.into());
        }
        let m = Rc::new_cyclic(|w| Self {
            proxy: Proxy::new(bus, SERVICE, path, USER_INTERFACE),
            dispatch: Registration::new(ev, w.clone()),
            props: RefCell::new(props),
            pending: Default::default(),
            seq: Default::default(),
            refresh_seq: Default::default(),
            watch: Default::default(),
            load: Default::default(),
            calls: Default::default(),
            changed: Default::default(),
        });
        if m.proxy.is_valid() {
            let to = m.dispatch.address();
            *m.watch.borrow_mut() = async_io::block_on(
                m.proxy
                    .on_signal("Changed", move |_| to.post(|m| m.refresh())),
            )
            .unwrap_or_default();
            m.refresh()
        }
        m
    }
    fn refresh(&self) {
        let seq = self.refresh_seq.get().wrapping_add(1);
        self.refresh_seq.set(seq);
        let to = self.dispatch.address();
        *self.load.borrow_mut() = self.proxy.get_all_async(move |r| {
            to.post(move |m| {
                if m.refresh_seq.get() != seq {
                    return;
                }
                if let Ok(mut p) = r {
                    for (k, (v, _)) in m.pending.borrow().iter() {
                        if let Ok(c) = v.try_clone() {
                            p.insert(k.clone(), c);
                        }
                    }
                    if p != *m.props.borrow() {
                        m.props.replace(p);
                        m.changed.emit(())
                    }
                }
            })
        });
    }
    fn call<B: serde::Serialize + DynamicType + Send + Sync + 'static>(
        &self,
        key: &'static str,
        method: &str,
        body: B,
    ) {
        if !self.proxy.is_valid() {
            return;
        }
        let mut p = self.proxy.clone();
        p.set_interactive_authorization_allowed(true);
        p.set_timeout(Duration::from_secs(120));
        let to = self.dispatch.address();
        let id = self.seq.get().wrapping_add(1);
        self.seq.set(id);
        let call = p.call_async(method, body, move |_: Reply<()>| {
            to.post(move |m| {
                {
                    let mut pending = m.pending.borrow_mut();
                    if let Some((_, count)) = pending.get_mut(key) {
                        *count -= 1;
                        if *count == 0 {
                            pending.remove(key);
                        }
                    }
                }
                m.refresh();
                m.calls.borrow_mut().remove(&id);
            })
        });
        self.calls.borrow_mut().insert(id, call);
    }
    fn update<B: serde::Serialize + DynamicType + Send + Sync + 'static>(
        &self,
        key: &'static str,
        method: &str,
        body: B,
        v: Variant,
    ) {
        if !self.proxy.is_valid() {
            return;
        }
        let Ok(copy) = v.try_clone() else { return };
        let count = self.pending.borrow().get(key).map_or(1, |(_, n)| n + 1);
        self.pending.borrow_mut().insert(key.into(), (copy, count));
        self.props.borrow_mut().insert(key.into(), v);
        self.call(key, method, body);
        self.changed.emit(());
    }
    pub fn object_path(&self) -> &str {
        self.proxy.path()
    }
    pub fn user_id(&self) -> i64 {
        value::<u64>(&self.props.borrow(), "Uid").unwrap_or(0) as i64
    }
    pub fn group_id(&self) -> i64 {
        let mut buf = vec![0u8; 16_384];
        loop {
            let mut data = std::mem::MaybeUninit::<libc::passwd>::uninit();
            let mut result = std::ptr::null_mut();
            // SAFETY: data, result and buf are valid writable storage for this call.
            let n = unsafe {
                libc::getpwuid_r(
                    self.user_id() as libc::uid_t,
                    data.as_mut_ptr(),
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    &mut result,
                )
            };
            if n == 0 {
                return if result.is_null() {
                    0
                } else {
                    // SAFETY: getpwuid_r returned a record in data.
                    unsafe { (*result).pw_gid as i64 }
                };
            }
            if n != libc::ERANGE || buf.len() >= 1024 * 1024 {
                return 0;
            }
            buf.resize(buf.len() * 2, 0)
        }
    }
    pub fn account_type(&self) -> AccountType {
        match value::<i32>(&self.props.borrow(), "AccountType") {
            Some(1) => AccountType::Administrator,
            _ => AccountType::Standard,
        }
    }
    pub fn set_account_type(&self, t: AccountType) {
        if t != self.account_type() {
            self.update(
                "AccountType",
                "SetAccountType",
                (t as i32,),
                (t as i32).into(),
            )
        }
    }
    pub fn password_mode(&self) -> PasswordMode {
        match value::<i32>(&self.props.borrow(), "PasswordMode") {
            Some(1) => PasswordMode::SetAtLogin,
            Some(2) => PasswordMode::NoPassword,
            _ => PasswordMode::RegularPassword,
        }
    }
    pub fn set_password_mode(&self, t: PasswordMode) {
        if t != self.password_mode() {
            self.update(
                "PasswordMode",
                "SetPasswordMode",
                (t as i32,),
                (t as i32).into(),
            )
        }
    }
    pub fn login_frequency(&self) -> i64 {
        value::<u64>(&self.props.borrow(), "LoginFrequency").unwrap_or(0) as i64
    }
    pub fn login_time(&self) -> i64 {
        value(&self.props.borrow(), "LoginTime").unwrap_or(0)
    }
    pub fn display_name(&self) -> String {
        let real = self.real_name();
        if real.is_empty() {
            self.user_name()
        } else {
            real
        }
    }
    pub fn icon_file_name(&self) -> String {
        let path = value::<String>(&self.props.borrow(), "IconFile").unwrap_or_default();
        if std::fs::metadata(&path).is_ok() {
            path
        } else {
            String::new()
        }
    }
    pub fn set_icon_file_name(&self, v: &str) {
        if v != self.icon_file_name() {
            self.update(
                "IconFile",
                "SetIconFile",
                (v.to_owned(),),
                string_variant(v),
            )
        }
    }
    pub fn password_hint(&self) -> String {
        value(&self.props.borrow(), "PasswordHint").unwrap_or_default()
    }
    pub fn set_password(&self, hashed: &str, hint: &str) {
        self.call("", "SetPassword", (hashed.to_owned(), hint.to_owned()))
    }
    pub fn set_password_hint(&self, hint: &str) {
        if hint != self.password_hint() {
            self.call("", "SetPasswordHint", (hint.to_owned(),))
        }
    }
    pub fn user_name(&self) -> String {
        value(&self.props.borrow(), "UserName").unwrap_or_default()
    }
    pub fn set_user_name(&self, v: &str) {
        if v != self.user_name() {
            self.update(
                "UserName",
                "SetUserName",
                (v.to_owned(),),
                string_variant(v),
            )
        }
    }
    pub fn real_name(&self) -> String {
        value(&self.props.borrow(), "RealName").unwrap_or_default()
    }
    pub fn set_real_name(&self, v: &str) {
        if v != self.real_name() {
            self.update(
                "RealName",
                "SetRealName",
                (v.to_owned(),),
                string_variant(v),
            )
        }
    }
    pub fn home_directory(&self) -> String {
        value(&self.props.borrow(), "HomeDirectory").unwrap_or_default()
    }
    pub fn set_home_directory(&self, v: &str) {
        if v != self.home_directory() {
            self.update(
                "HomeDirectory",
                "SetHomeDirectory",
                (v.to_owned(),),
                string_variant(v),
            )
        }
    }
    pub fn shell(&self) -> String {
        value(&self.props.borrow(), "Shell").unwrap_or_default()
    }
    pub fn set_shell(&self, v: &str) {
        if v != self.shell() {
            self.update("Shell", "SetShell", (v.to_owned(),), string_variant(v))
        }
    }
    pub fn email(&self) -> String {
        value(&self.props.borrow(), "Email").unwrap_or_default()
    }
    pub fn set_email(&self, v: &str) {
        if v != self.email() {
            self.update("Email", "SetEmail", (v.to_owned(),), string_variant(v))
        }
    }
    pub fn language(&self) -> String {
        value(&self.props.borrow(), "Language").unwrap_or_default()
    }
    pub fn set_language(&self, v: &str) {
        if v != self.language() {
            self.update(
                "Language",
                "SetLanguage",
                (v.to_owned(),),
                string_variant(v),
            )
        }
    }
    pub fn location(&self) -> String {
        value(&self.props.borrow(), "Location").unwrap_or_default()
    }
    pub fn set_location(&self, v: &str) {
        if v != self.location() {
            self.update(
                "Location",
                "SetLocation",
                (v.to_owned(),),
                string_variant(v),
            )
        }
    }
    pub fn xsession(&self) -> String {
        value(&self.props.borrow(), "XSession").unwrap_or_default()
    }
    pub fn set_xsession(&self, v: &str) {
        if v != self.xsession() {
            self.update(
                "XSession",
                "SetXSession",
                (v.to_owned(),),
                string_variant(v),
            )
        }
    }
    pub fn is_locked(&self) -> bool {
        value(&self.props.borrow(), "Locked").unwrap_or(false)
    }
    pub fn set_locked(&self, v: bool) {
        if v != self.is_locked() {
            self.update("Locked", "SetLocked", (v,), v.into())
        }
    }
    pub fn automatic_login(&self) -> bool {
        value(&self.props.borrow(), "AutomaticLogin").unwrap_or(false)
    }
    pub fn set_automatic_login(&self, v: bool) {
        if v != self.automatic_login() {
            self.update("AutomaticLogin", "SetAutomaticLogin", (v,), v.into())
        }
    }
    pub fn is_local_account(&self) -> bool {
        value(&self.props.borrow(), "LocalAccount").unwrap_or(false)
    }
    pub fn is_system_account(&self) -> bool {
        value(&self.props.borrow(), "SystemAccount").unwrap_or(false)
    }
}
