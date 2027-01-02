// SPDX-License-Identifier: BSD-3-Clause
//! On-demand hardware luminance of the selected external DRM display.
//! The application supplies its existing two bus connections and selected
//! DisplayConfig snapshot, never a command, bus number, file or control code.
use super::{
    BacklightClient, BrightnessError as E, LegacyPresence, MAX_PERCENT, MIN_PERCENT, Result,
    SessionStamp, bounded, call, current_owner, legacy_presence, ordinary_uid,
};
use crate::display::{self, PhysicalDisplay, State};
use std::fmt;
use zbus::Connection;

mod provider;
mod route;

/// DisplayConfig1's native external connection type.
pub const EXTERNAL: u32 = 2;

#[derive(Clone, PartialEq, Eq)]
struct Scope {
    owner: String,
    instance: String,
    generation: u64,
    revision: u64,
    id: String,
    session: SessionStamp,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DdcObservation {
    scope: Scope,
    route: route::Target,
    helper: provider::Provider,
    value: (u16, u16),
}
impl DdcObservation {
    pub fn current(&self) -> u16 {
        self.value.0
    }
    pub fn maximum(&self) -> u16 {
        self.value.1
    }
    pub fn percent(&self) -> u8 {
        let maximum = u32::from(self.maximum());
        ((u32::from(self.current()) * 100 + maximum / 2) / maximum) as u8
    }
    pub fn same_target(&self, other: &Self) -> bool {
        self.scope == other.scope
            && self.route == other.route
            && self.helper == other.helper
            && self.maximum() == other.maximum()
    }
}
// EDID, serials, device paths and bus owner are not diagnostic output.
impl fmt::Debug for DdcObservation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DdcObservation")
            .field("percent", &self.percent())
            .finish_non_exhaustive()
    }
}

pub struct DdcClient<'a> {
    system: &'a Connection,
    session: &'a Connection,
}

impl<'a> DdcClient<'a> {
    pub fn new(system_bus: &'a Connection, session_bus: &'a Connection) -> Self {
        Self {
            system: system_bus,
            session: session_bus,
        }
    }
    async fn state(&self, owner: &str) -> Result<State> {
        call(
            self.session,
            owner,
            display::PATH,
            display::INTERFACE,
            "GetState",
            &(),
        )
        .await
    }
    async fn scope(
        &self,
        owner: &str,
        expected: &State,
        physical: &PhysicalDisplay,
    ) -> Result<Scope> {
        bounded(
            async {
                if current_owner(self.session, display::SERVICE).await? != owner {
                    return Err(E::Stale);
                }
                let state = self.state(owner).await?;
                if &state != expected
                    || !state.available()
                    || !state.preview_token.is_empty()
                    || physical.session_id.is_empty()
                    || physical.connection_type != EXTERNAL
                    || state
                        .physical
                        .iter()
                        .filter(|p| p.session_id == physical.session_id)
                        .count()
                        != 1
                    || !state.physical.contains(physical)
                    || state
                        .physical
                        .iter()
                        .filter(|p| p.port_key == physical.port_key)
                        .count()
                        != 1
                    || state
                        .logical
                        .iter()
                        .flat_map(|l| &l.destinations)
                        .filter(|id| *id == &physical.session_id)
                        .count()
                        != 1
                {
                    return Err(E::Stale);
                }
                let (session, legacy) = futures_lite::future::zip(
                    BacklightClient::new(self.system).session(),
                    legacy_presence(self.session),
                )
                .await;
                let session = session?;
                if state.seat_id != session.seat {
                    return Err(E::InactiveSession);
                }
                if legacy != LegacyPresence::Inactive {
                    return Err(E::LegacyConflict);
                }
                // An owner can change its topology/preview while logind or the
                // legacy lookup is awaiting a reply. Re-read on the held name,
                // then verify it still owns DisplayConfig. No cross-service
                // snapshot or exclusion against physical hotplug is implied.
                if self.state(owner).await? != state {
                    return Err(E::Stale);
                }
                if self.system.is_closed()
                    || current_owner(self.session, display::SERVICE).await? != owner
                {
                    return Err(E::Stale);
                }
                Ok(Scope {
                    owner: owner.into(),
                    instance: state.instance_id,
                    generation: state.topology_generation,
                    revision: state.applied_revision,
                    id: physical.session_id.clone(),
                    session,
                })
            },
            E::Deadline,
        )
        .await
    }

    /// Query VCP 0x10 on demand, outside the UI/event-dispatch thread.
    pub async fn observe(
        &self,
        owner: &str,
        state: &State,
        physical: &PhysicalDisplay,
    ) -> Result<DdcObservation> {
        let scope = self.scope(owner, state, physical).await?;
        let route = route::target(physical)?;
        let helper = provider::Provider::resolve().await?;
        if route != route::target(physical)? {
            return Err(E::Stale);
        }
        let value = helper.read(&route).await?;
        if self.scope(owner, state, physical).await? != scope
            || route::target(physical)? != route
            || !helper.current()
        {
            return Err(E::Stale);
        }
        Ok(DdcObservation {
            scope,
            route,
            helper,
            value,
        })
    }

    /// Send one absolute request against fresh evidence. Completion is reported
    /// only with a separately observed current level from the same target.
    /// Cancellation/timeouts/errors after a possible write do not trigger a
    /// fallback or retry. No two-process transaction can freeze physical hotplug.
    pub async fn set_percent(
        &self,
        owner: &str,
        state: &State,
        physical: &PhysicalDisplay,
        expected: &DdcObservation,
        percent: u8,
        before_send: impl FnOnce() -> bool,
    ) -> Result<DdcObservation> {
        if !(MIN_PERCENT..=MAX_PERCENT).contains(&percent) {
            return Err(E::InvalidValue);
        }
        let actual = self.observe(owner, state, physical).await?;
        if &actual != expected
            || ordinary_uid()? != expected.scope.session.uid
            || self.session.is_closed()
            || self.system.is_closed()
        {
            return Err(E::Stale);
        }
        let raw = ((u32::from(expected.maximum()) * u32::from(percent) + 50) / 100).max(1) as u16;
        if !before_send() {
            return Err(E::Cancelled);
        }
        actual.helper.write(&actual.route, raw).await?;
        let actual = self
            .observe(owner, state, physical)
            .await
            .map_err(|_| E::ReadbackUnavailable)?;
        if !actual.same_target(expected) {
            return Err(E::ReadbackUnavailable);
        }
        if actual.current() != raw {
            return Err(E::Unconfirmed);
        }
        Ok(actual)
    }
}
