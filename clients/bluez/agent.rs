// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Every Agent1 request, including Cancel and Release, must come from the
//! current unique BlueZ owner. Replies are deferred until the application answers.
use super::*;
use crate::delivery::Address;
use async_channel::Sender;
use lawn_toolkit::base::dbus::Object;
#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.bluez.Error")]
enum AgentError {
    Rejected(String),
    Canceled(String),
    #[zbus(error)]
    ZBus(zbus::Error),
}
enum Answer {
    Pin(String),
    Passkey(u32),
    Unit,
}
type Response = Result<Answer, AgentError>;
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Prompt {
    pub kind: String,
    pub path: String,
    pub device: String,
    pub code: String,
    pub entered: u16,
}
struct Export {
    address: Address<Manager>,
}
pub(super) struct State {
    enabled: Cell<bool>,
    ready: Cell<bool>,
    registering: Cell<bool>,
    export: RefCell<Option<Object<Export>>>,
    request: RefCell<Option<Sender<Response>>>,
    prompt: RefCell<Option<Prompt>>,
    timer: Rc<Timer>,
}
impl State {
    pub(super) fn new(e: &Rc<EventLoop>) -> Self {
        Self {
            enabled: Default::default(),
            ready: Default::default(),
            registering: Default::default(),
            export: Default::default(),
            request: Default::default(),
            prompt: Default::default(),
            timer: Timer::new(e),
        }
    }
}
impl Export {
    async fn invoke(
        &self,
        sender: &str,
        kind: &'static str,
        path: &str,
        code: String,
        entered: u16,
    ) -> Response {
        let (tx, rx) = async_channel::bounded(1);
        let (sender, path) = (sender.to_string(), path.to_string());
        self.address.post(move |m| {
            if !m.agent.enabled.get() || sender.is_empty() || *m.owner.borrow() != sender {
                let _ = tx.try_send(Err(AgentError::Rejected("Agent unavailable".into())));
                return;
            }
            if matches!(kind, "Release" | "Cancel") {
                m.finish_prompt(false);
                if kind == "Release" {
                    m.agent.ready.set(false);
                    m.changed()
                }
                let _ = tx.try_send(Ok(Answer::Unit));
                return;
            }
            if m.agent.request.borrow().is_some()
                || m.agent
                    .prompt
                    .borrow()
                    .as_ref()
                    .is_some_and(|p| p.path != path)
            {
                let _ = tx.try_send(Err(AgentError::Rejected(
                    "Another pairing request is active.".into(),
                )));
                return;
            }
            let device = m
                .object(&path)
                .map(|o| o.name())
                .unwrap_or_else(|| path.clone());
            m.agent.prompt.replace(Some(Prompt {
                kind: kind.into(),
                path,
                device,
                code,
                entered,
            }));
            if kind.starts_with("Display") {
                let _ = tx.try_send(Ok(Answer::Unit));
            } else {
                m.agent.request.replace(Some(tx));
            }
            let _ = m.agent.timer.start_with(Duration::from_secs(120));
            m.pairing_changed.emit(());
            m.changed();
        });
        rx.recv()
            .await
            .unwrap_or_else(|_| Err(AgentError::Canceled("Pairing request dismissed.".into())))
    }
}
#[zbus::interface(name = "org.bluez.Agent1")]
impl Export {
    #[zbus(name = "Release")]
    async fn release(
        &self,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> Result<(), AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "Release",
                "",
                String::new(),
                0,
            )
            .await?;
        match r {
            Answer::Unit => Ok(()),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
    #[zbus(name = "Cancel")]
    async fn cancel(&self, #[zbus(header)] h: zbus::message::Header<'_>) -> Result<(), AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "Cancel",
                "",
                String::new(),
                0,
            )
            .await?;
        match r {
            Answer::Unit => Ok(()),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
    #[zbus(name = "RequestPinCode")]
    async fn request_pin_code(
        &self,
        path: OwnedObjectPath,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> Result<String, AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "RequestPinCode",
                path.as_str(),
                String::new(),
                0,
            )
            .await?;
        match r {
            Answer::Pin(v) => Ok(v),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
    #[zbus(name = "RequestPasskey")]
    async fn request_passkey(
        &self,
        path: OwnedObjectPath,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> Result<u32, AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "RequestPasskey",
                path.as_str(),
                String::new(),
                0,
            )
            .await?;
        match r {
            Answer::Passkey(v) => Ok(v),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
    #[zbus(name = "DisplayPinCode")]
    async fn display_pin_code(
        &self,
        path: OwnedObjectPath,
        code: &str,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> Result<(), AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "DisplayPinCode",
                path.as_str(),
                code.to_owned(),
                0,
            )
            .await?;
        match r {
            Answer::Unit => Ok(()),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
    #[zbus(name = "DisplayPasskey")]
    async fn display_passkey(
        &self,
        path: OwnedObjectPath,
        passkey: u32,
        entered: u16,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> Result<(), AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "DisplayPasskey",
                path.as_str(),
                format!("{passkey:06}"),
                entered,
            )
            .await?;
        match r {
            Answer::Unit => Ok(()),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
    #[zbus(name = "RequestConfirmation")]
    async fn request_confirmation(
        &self,
        path: OwnedObjectPath,
        passkey: u32,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> Result<(), AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "RequestConfirmation",
                path.as_str(),
                format!("{passkey:06}"),
                0,
            )
            .await?;
        match r {
            Answer::Unit => Ok(()),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
    #[zbus(name = "RequestAuthorization")]
    async fn request_authorization(
        &self,
        path: OwnedObjectPath,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> Result<(), AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "RequestAuthorization",
                path.as_str(),
                String::new(),
                0,
            )
            .await?;
        match r {
            Answer::Unit => Ok(()),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
    #[zbus(name = "AuthorizeService")]
    async fn authorize_service(
        &self,
        path: OwnedObjectPath,
        uuid: &str,
        #[zbus(header)] h: zbus::message::Header<'_>,
    ) -> Result<(), AgentError> {
        let r = self
            .invoke(
                h.sender().map(|s| s.as_str()).unwrap_or_default(),
                "AuthorizeService",
                path.as_str(),
                uuid.to_owned(),
                0,
            )
            .await?;
        match r {
            Answer::Unit => Ok(()),
            _ => Err(AgentError::Canceled("Invalid response".into())),
        }
    }
}
impl Manager {
    pub(super) fn agent_init(&self) {
        let w = self.weak.clone();
        self.agent.timer.set_single_shot(true);
        self.agent.timer.on_timeout(move |_| {
            if let Some(m) = w.upgrade() {
                let device = m.pairing().map(|p| p.device).unwrap_or_default();
                m.cancel_pairing();
                m.device_error(
                    "Pair",
                    &device,
                    &tr("The device didn't finish pairing in time. Try again."),
                )
            }
        });
    }
    pub(super) fn reset_agent(&self) {
        self.finish_prompt(false);
        self.agent.ready.set(false);
        self.agent.registering.set(false)
    }
    pub fn agent_ready(&self) -> bool {
        self.agent.ready.get()
    }
    pub fn agent_enabled(&self) -> bool {
        self.agent.enabled.get()
    }
    pub fn pairing(&self) -> Option<Prompt> {
        self.agent.prompt.borrow().clone()
    }
    pub fn set_agent_enabled(&self, v: bool) {
        if self.agent.enabled.get() == v {
            return;
        }
        if v {
            let Some(bus) = &self.bus else {
                self.fail(tr(
                    "Cannot export the Bluetooth pairing agent: no system bus.",
                ));
                return;
            };
            match async_io::block_on(Object::publish(
                bus,
                AGENT_PATH,
                Export {
                    address: self.dispatch.address(),
                },
            )) {
                Ok(export) => {
                    self.agent.export.replace(Some(export));
                }
                Err(e) => {
                    self.fail(e.message);
                    return;
                }
            }
            self.agent.enabled.set(true);
            self.register_agent()
        } else {
            self.agent.enabled.set(false);
            let prompt = self.pairing().map(|p| p.path);
            self.cancel_pairing();
            let pairs = self.pairs.borrow().clone();
            for p in pairs {
                if Some(&p) != prompt.as_ref()
                    && let Some(o) = self.object(&p)
                {
                    o.cancel_pairing()
                }
            }
            if self.agent.ready.replace(false) {
                self.unregister_agent()
            }
            if let Some(e) = self.agent.export.take() {
                let _ = async_io::block_on(e.unpublish());
            }
        }
        self.changed()
    }
    fn unregister_agent(&self) {
        let p = self.proxy("/org/bluez", "org.bluez.AgentManager1");
        self.run(
            async move {
                p.call::<_, ()>(
                    "UnregisterAgent",
                    &(OwnedObjectPath::try_from(AGENT_PATH).unwrap(),),
                )
                .await
            },
            |_, _| {},
        )
    }
    pub(super) fn register_agent(&self) {
        if !self.agent.enabled.get()
            || !self.operational()
            || self.agent.ready.get()
            || self.agent.registering.replace(true)
        {
            return;
        }
        let p = self.proxy("/org/bluez", "org.bluez.AgentManager1");
        self.run(
            async move {
                p.call::<_, ()>(
                    "RegisterAgent",
                    &(
                        OwnedObjectPath::try_from(AGENT_PATH).unwrap(),
                        "KeyboardDisplay",
                    ),
                )
                .await
            },
            |m, r| {
                m.agent.registering.set(false);
                if let Err(e) = r {
                    m.fail(e.message);
                    return;
                }
                if !m.agent.enabled.get() {
                    m.unregister_agent();
                    return;
                }
                m.agent.ready.set(true);
                m.changed();
                let p = m.proxy("/org/bluez", "org.bluez.AgentManager1");
                m.run(
                    async move {
                        p.call::<_, ()>(
                            "RequestDefaultAgent",
                            &(OwnedObjectPath::try_from(AGENT_PATH).unwrap(),),
                        )
                        .await
                    },
                    |m, r| {
                        if let Err(e) = r {
                            m.fail(e.message)
                        }
                    },
                )
            },
        )
    }
    fn finish_prompt(&self, rejected: bool) {
        if let Some(tx) = self.agent.request.take() {
            let e = if rejected {
                AgentError::Rejected("Pairing request dismissed.".into())
            } else {
                AgentError::Canceled("Pairing request dismissed.".into())
            };
            let _ = tx.try_send(Err(e));
        }
        self.agent.timer.stop();
        if self.agent.prompt.take().is_some() {
            self.pairing_changed.emit(());
            self.changed()
        }
    }
    pub(super) fn end_prompt_for(&self, p: &str) {
        let same = self
            .agent
            .prompt
            .borrow()
            .as_ref()
            .is_some_and(|v| v.path == p);
        if same {
            self.finish_prompt(false)
        }
    }
    pub(super) fn end_display_for(&self, p: &str) {
        if self.agent.request.borrow().is_none() {
            self.end_prompt_for(p)
        }
    }
    pub fn respond_pairing(&self, accept: bool, code: &str) {
        if self.agent.request.borrow().is_none() {
            return;
        }
        if !accept {
            self.finish_prompt(true);
            return;
        }
        let Some(p) = self.pairing() else { return };
        let answer = match p.kind.as_str() {
            "RequestPinCode" => {
                if code.is_empty() || code.len() > 16 {
                    self.fail(tr("Enter a PIN containing 1–16 bytes."));
                    return;
                }
                Answer::Pin(code.to_owned())
            }
            "RequestPasskey" => {
                if code.is_empty() || code.len() > 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
                    self.fail(tr("Enter a passkey containing 1–6 digits."));
                    return;
                }
                Answer::Passkey(code.parse().unwrap())
            }
            _ => Answer::Unit,
        };
        if let Some(tx) = self.agent.request.take() {
            let _ = tx.try_send(Ok(answer));
        }
        self.finish_prompt(false)
    }
    pub fn cancel_pairing(&self) {
        let p = self.pairing();
        self.finish_prompt(false);
        if let Some(p) = p
            && let Some(o) = self.object(&p.path)
        {
            o.cancel_pairing()
        }
    }
}
impl Drop for State {
    fn drop(&mut self) {
        // Unpublish can wait for an in-flight Agent1 method. Release its
        // deferred reply before asking the object server to remove the vtable.
        if let Some(tx) = self.request.take() {
            let _ = tx.try_send(Err(AgentError::Canceled(
                "Pairing request dismissed.".into(),
            )));
        }

        if let Some(o) = self.export.take() {
            let _ = async_io::block_on(o.unpublish());
        }
    }
}

#[cfg(test)]
impl Manager {
    pub(super) fn export_test_peer(&self, c: &Connection) {
        let ok = async_io::block_on(c.native().object_server().at(
            AGENT_PATH,
            Export {
                address: self.dispatch.address(),
            },
        ))
        .unwrap();
        assert!(ok);
    }
}
