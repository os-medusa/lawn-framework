// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
// Upstream: chromium/src/ash/display/cros_display_config.cc
// Revision: 7acd40ddefff49c9d36144999aafdbb674dbd07a
// SPDX-License-Identifier: BSD-3-Clause
//! Native DisplayConfig1 client. Awaiting a configuration returns only after its
//! completion and corresponding state revision, never just the acceptance token.
mod types;
pub mod night_light;
pub use types::*;
mod screen;
pub use screen::Screen;
mod output;
use futures_lite::{StreamExt, future};
use lawn_toolkit::base::dbus::{Connection, Error, MatchRule, Proxy, Reply, SignalStream};
pub use output::*;
use serde::Serialize;
use std::time::Duration;
use zvariant::DynamicType;

pub const SERVICE: &str = "ru.medusium.lawn.DisplayConfig";
pub const PATH: &str = "/ru/medusium/lawn/DisplayConfig";
pub const INTERFACE: &str = "ru.medusium.lawn.DisplayConfig1";
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
fn error(name: &str, message: &str) -> Error {
    Error {
        name: name.into(),
        message: message.into(),
    }
}
pub struct DisplayClient {
    bus: Connection,
    service: String,
    timeout: Duration,
}
impl DisplayClient {
    pub fn session() -> Reply<Self> {
        Ok(Self::new(Connection::session()?, SERVICE))
    }
    pub fn new(bus: Connection, service: impl Into<String>) -> Self {
        Self {
            bus,
            service: service.into(),
            timeout: Duration::from_secs(15),
        }
    }
    fn proxy(&self) -> Proxy {
        self.bus.proxy(&self.service, PATH, INTERFACE)
    }
    pub async fn state(&self) -> Reply<State> {
        self.proxy().call("GetState", &()).await
    }
    /// Includes StateChanged, PreviewChanged and OperationFinished; loss of a
    /// compositor name is observable separately via Connection::watch_name.
    pub async fn changes(&self) -> Reply<SignalStream<'static>> {
        self.proxy().signals(None).await
    }
    pub async fn apply(
        &mut self,
        s: &State,
        displays: &[DisplayRequest],
        primary: &str,
        placements: &[Placement],
        groups: &MirrorGroups,
        preview: bool,
    ) -> Reply<Operation> {
        self.request(
            if preview {
                "ApplyConfiguration"
            } else {
                "SetConfiguration"
            },
            &(
                s.instance_id.as_str(),
                s.topology_generation,
                s.applied_revision,
                displays,
                primary,
                placements,
                groups,
            ),
            true,
        )
        .await
    }
    /// Confirm the owned preview and wait for the compositor's persistence
    /// verdict. The preview token and the returned operation token differ.
    pub async fn confirm_with_result(&self, token: &str) -> Reply<Operation> {
        self.request("ConfirmConfigurationWithResult", &(token,), true)
            .await
    }
    /// Restore the owned preview and wait for the resulting state revision.
    /// A successful explicit revert can carry the Cancelled error code.
    pub async fn revert_with_result(&self, token: &str) -> Reply<Operation> {
        self.request("RevertConfigurationWithResult", &(token,), true)
            .await
    }
    pub async fn confirm(&self, token: &str) -> Reply<()> {
        Self::require_success(self.confirm_with_result(token).await?)
    }
    pub async fn revert(&self, token: &str) -> Reply<()> {
        Self::require_success(self.revert_with_result(token).await?)
    }
    fn require_success(op: Operation) -> Reply<()> {
        if op.succeeded && !op.degraded {
            Ok(())
        } else {
            Err(error(
                "ru.medusium.lawn.DisplayConfig1.Error.OperationFailed",
                &op.message,
            ))
        }
    }
    pub async fn set_display_power(&self, on: bool) -> Reply<Operation> {
        self.request(
            "SetDisplayPower",
            &(Vec::<String>::new(), u32::from(!on)),
            false,
        )
        .await
    }
    pub async fn set_docked_lid_closed(&self, closed: bool) -> Reply<Operation> {
        self.request("SetDockedLidClosed", &(closed,), false).await
    }
    pub async fn set_night_light(&self, strength: f64, duration_ms: u32) -> Reply<()> {
        let owner = self.owner().await?;
        self.bus
            .proxy(&owner, PATH, INTERFACE)
            .send("SetNightLight", &(strength, duration_ms))
            .await
    }
    async fn owner(&self) -> Reply<String> {
        if self.service.starts_with(':') {
            Ok(self.service.clone())
        } else {
            self.bus
                .proxy(BUS, BUS_PATH, BUS)
                .call("GetNameOwner", &(self.service.as_str(),))
                .await
        }
    }
    async fn request<B: Serialize + DynamicType>(
        &self,
        name: &str,
        args: &B,
        await_state: bool,
    ) -> Reply<Operation> {
        let execute = async {
            let mut ownership = self
                .bus
                .subscribe(&MatchRule {
                    sender: BUS.into(),
                    path: BUS_PATH.into(),
                    interface: BUS.into(),
                    member: "NameOwnerChanged".into(),
                    arg0: self.service.clone(),
                    ..Default::default()
                })
                .await?;
            let owner = self.owner().await?;
            let proxy = self.bus.proxy(&owner, PATH, INTERFACE);
            // Install the signal match *before* the request: a rejection may precede its reply.
            let mut events = proxy.signals(None).await?;
            let changed = async {
                while let Some(Ok(m)) = ownership.next().await {
                    if let Ok((_, old, _)) = m.body().deserialize::<(String, String, String)>()
                        && old == owner
                    {
                        break;
                    }
                }
                Err(error(
                    "org.freedesktop.DBus.Error.Disconnected",
                    "The display service restarted.",
                ))
            };
            let operation = async {
                let token: String = proxy.call(name, args).await?;
                let mut result: Option<Operation> = None;
                while let Some(m) = events.next().await {
                    let header = m.header();
                    let member = header.member().map(|n| n.as_str());
                    if member == Some("OperationFinished") {
                        let Ok(op) = m.body().deserialize::<Operation>() else {
                            continue;
                        };
                        if op.token != token {
                            continue;
                        }
                        if !await_state {
                            return Ok(op);
                        }
                        result = Some(op);
                    } else if !matches!(member, Some("StateChanged" | "PreviewChanged")) {
                        continue;
                    }
                    if let Some(op) = result.as_ref()
                        && op.visible_in(&proxy.call::<_, State>("GetState", &()).await?)
                    {
                        return Ok(result.take().unwrap());
                    }
                }
                Err(error(
                    "org.freedesktop.DBus.Error.Disconnected",
                    "Display signal stream ended.",
                ))
            };
            future::or(changed, operation).await
        };
        future::or(execute, async {
            async_io::Timer::after(self.timeout).await;
            Err(error(
                "org.freedesktop.DBus.Error.Timeout",
                "The display operation timed out.",
            ))
        })
        .await
    }
}
/// Preferences of the services daemon, separate from the compositor tint command.
pub struct NightLight {
    proxy: Proxy,
}
pub const NIGHT_LIGHT_PATH: &str = "/org/cutefish/Services/NightLight";
pub const NIGHT_LIGHT_INTERFACE: &str = "org.cutefish.Services.NightLight";
impl NightLight {
    pub fn new(bus: Connection) -> Self {
        Self {
            proxy: bus.proxy(
                "org.cutefish.Services",
                NIGHT_LIGHT_PATH,
                NIGHT_LIGHT_INTERFACE,
            ),
        }
    }
    pub async fn properties(&self) -> Reply<lawn_toolkit::base::dbus_types::VariantMap> {
        self.proxy.get_all().await
    }
    pub async fn changes(&self) -> Reply<SignalStream<'static>> {
        self.proxy.signals(None).await
    }
    pub async fn set_enabled(&self, v: bool) -> Reply<()> {
        self.proxy.send("setEnabled", &(v,)).await
    }
    pub async fn set_temperature(&self, v: f64) -> Reply<()> {
        self.proxy.send("setTemperature", &(v,)).await
    }
    pub async fn set_schedule(&self, v: i32) -> Reply<()> {
        self.proxy.send("setSchedule", &(v,)).await
    }
    pub async fn set_custom_start(&self, v: i32) -> Reply<()> {
        self.proxy.send("setCustomStart", &(v,)).await
    }
    pub async fn set_custom_end(&self, v: i32) -> Reply<()> {
        self.proxy.send("setCustomEnd", &(v,)).await
    }
    pub async fn set_preview(&self, v: bool) -> Reply<()> {
        self.proxy.send("setPreview", &(v,)).await
    }
}
#[cfg(test)]
mod tests;
