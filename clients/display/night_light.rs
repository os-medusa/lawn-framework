// SPDX-License-Identifier: BSD-3-Clause
//! Native compositor-owned Night Light configuration. No session creation,
//! color computation, local persistence, scheduling or legacy-service fallback.
//! Configuration acceptance/readback is not proof that a display has presented
//! a frame with the requested transform.

use super::{BUS, BUS_PATH, INTERFACE, PATH, SERVICE, error};
use futures_lite::future;
use lawn_toolkit::base::dbus::{Connection, Error, Reply, SignalStream};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use zvariant::{DynamicDeserialize, DynamicType, Type};

pub const MIN_KELVIN: u32 = 2500;
pub const MAX_KELVIN: u32 = 6500;
pub const KELVIN_STEP: u32 = 100;
pub const MAX_MINUTE: u32 = 24 * 60 - 1;

const PREFIX: &str = "ru.medusium.lawn.DisplayConfig1.Error.";
const DEADLINE: Duration = Duration::from_secs(5);
const MAX_REPLY: usize = 4096;

fn err(kind: &str, message: &str) -> Error {
    error(&format!("{PREFIX}{kind}"), message)
}
fn malformed() -> Error {
    err(
        "MalformedNightLight",
        "The compositor returned an invalid Night Light state.",
    )
}
fn stale() -> Error {
    err(
        "StaleNightLight",
        "Night Light changed; refresh before applying.",
    )
}
fn unconfirmed() -> Error {
    err(
        "UnconfirmedNightLight",
        "Night Light configuration could not be confirmed; refresh its state.",
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum NightLightMode {
    Manual = 0,
    Custom = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum NightLightStatus {
    Unavailable = 0,
    Neutral = 1,
    Warming = 2,
    Deferred = 3,
    LegacyOverride = 4,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NightLightConfiguration {
    pub enabled: bool,
    pub mode: NightLightMode,
    pub kelvin: u32,
    pub start_minute: u32,
    pub end_minute: u32,
}
impl NightLightConfiguration {
    /// Minute offsets are wall clock times, not elapsed durations. An interval
    /// spanning midnight is meaningful. Store a usable interval in both modes.
    pub fn is_valid(&self) -> bool {
        (MIN_KELVIN..=MAX_KELVIN).contains(&self.kelvin)
            && (self.kelvin - MIN_KELVIN).is_multiple_of(KELVIN_STEP)
            && self.start_minute <= MAX_MINUTE
            && self.end_minute <= MAX_MINUTE
            && self.start_minute != self.end_minute
    }
}

/// A single exact native owner observation. Configuration describes persisted
/// policy; active, target and counts describe the compositor's current intent.
/// In particular requested_outputs is not scanout confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NightLightObservation {
    pub owner: String,
    pub instance_id: String,
    pub seat_id: String,
    pub revision: u64,
    pub available: bool,
    pub can_configure: bool,
    pub configuration: NightLightConfiguration,
    pub active: bool,
    pub target_kelvin: u32,
    pub status: NightLightStatus,
    pub supported_outputs: u32,
    pub requested_outputs: u32,
}
impl NightLightObservation {
    fn same_incarnation(&self, other: &Self) -> bool {
        self.owner == other.owner
            && self.instance_id == other.instance_id
            && self.seat_id == other.seat_id
    }
}

/// GetNightLightState replies with multiple top-level fields in this order.
/// Keep the wire values private, reject unknown enum variants instead of
/// inventing default availability or schedule behaviour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
struct WireState {
    instance: String,
    seat: String,
    revision: u64,
    available: bool,
    can_configure: bool,
    enabled: bool,
    mode: u32,
    kelvin: u32,
    start_minute: u32,
    end_minute: u32,
    active: bool,
    target_kelvin: u32,
    status: u32,
    supported_outputs: u32,
    requested_outputs: u32,
}
impl WireState {
    fn observe(self, owner: String) -> Reply<NightLightObservation> {
        let mode = match self.mode {
            0 => NightLightMode::Manual,
            1 => NightLightMode::Custom,
            _ => return Err(malformed()),
        };
        let status = match self.status {
            0 => NightLightStatus::Unavailable,
            1 => NightLightStatus::Neutral,
            2 => NightLightStatus::Warming,
            3 => NightLightStatus::Deferred,
            4 => NightLightStatus::LegacyOverride,
            _ => return Err(malformed()),
        };
        let configuration = NightLightConfiguration {
            enabled: self.enabled,
            mode,
            kelvin: self.kelvin,
            start_minute: self.start_minute,
            end_minute: self.end_minute,
        };
        if !configuration.is_valid()
            || !(MIN_KELVIN..=MAX_KELVIN).contains(&self.target_kelvin)
            || (self.can_configure && (!self.available || self.supported_outputs == 0))
            || (self.available
                && (self.instance.is_empty() || self.seat.is_empty() || self.revision == 0))
            || (self.requested_outputs > self.supported_outputs)
            || (status == NightLightStatus::Unavailable
                && (self.requested_outputs != 0 || self.can_configure))
            || (!self.available
                && (status != NightLightStatus::Unavailable || self.revision != 0 || self.active))
        {
            return Err(malformed());
        }
        Ok(NightLightObservation {
            owner,
            instance_id: self.instance,
            seat_id: self.seat,
            revision: self.revision,
            available: self.available,
            can_configure: self.can_configure,
            configuration,
            active: self.active,
            target_kelvin: self.target_kelvin,
            status,
            supported_outputs: self.supported_outputs,
            requested_outputs: self.requested_outputs,
        })
    }
}

/// Use the caller's existing Lawn Toolkit connection. Supplying a unique owner
/// pins operations to that owner, and additionally requires that it continues
/// owning the normal Lawn service. Only the canonical Lawn well-known name
/// can resolve a fresh owner; no alternate named service or Cutefish fallback.
pub struct NightLightClient {
    bus: Connection,
    service: String,
}
impl NightLightClient {
    pub fn new(bus: Connection, service: impl Into<String>) -> Self {
        Self {
            bus,
            service: service.into(),
        }
    }
    pub async fn observe(&self) -> Reply<NightLightObservation> {
        bounded(self.observe_inner()).await
    }
    async fn observe_inner(&self) -> Reply<NightLightObservation> {
        let owner = self.owner().await?;
        let state: WireState = self
            .call(&owner, PATH, INTERFACE, "GetNightLightState", &())
            .await?;
        if self.owner().await? != owner || self.bus.native().is_closed() {
            return Err(stale());
        }
        state.observe(owner)
    }
    async fn owner(&self) -> Reply<String> {
        if self.service != SERVICE && !self.service.starts_with(':') {
            return Err(stale());
        }
        let owner: String = self
            .call(BUS, BUS_PATH, BUS, "GetNameOwner", &(SERVICE,))
            .await?;
        if !owner.starts_with(':') || (self.service.starts_with(':') && self.service != owner) {
            return Err(stale());
        }
        Ok(owner)
    }
    async fn call<B, T>(
        &self,
        owner: &str,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> Reply<T>
    where
        B: Serialize + DynamicType,
        T: for<'d> DynamicDeserialize<'d>,
    {
        if self.bus.native().is_closed() {
            return Err(stale());
        }
        let reply = self
            .bus
            .native()
            .call_method(Some(owner), path, Some(interface), method, body)
            .await?;
        if reply.header().sender().is_none_or(|s| s.as_str() != owner) {
            return Err(stale());
        }
        let body = reply.body();
        if body.len() > MAX_REPLY {
            return Err(malformed());
        }
        let (v, consumed) = body
            .data()
            .deserialize_for_dynamic_signature(body.signature())
            .map_err(|_| malformed())?;
        if consumed != body.len() {
            return Err(malformed());
        }
        Ok(v)
    }

    /// Revalidate the observed configuration before submitting a complete
    /// atomic policy update. The compositor authorizes the actual user and
    /// owns scheduling, lock/preview admission and persistence. A scheduled
    /// activation may change without changing the config revision; this alone
    /// does not stale an otherwise current edit. The guard runs immediately
    /// before dispatch. Ambiguous outcomes are never replayed automatically.
    pub async fn set_configuration(
        &self,
        expected: &NightLightObservation,
        config: &NightLightConfiguration,
        before_send: impl FnOnce() -> bool,
    ) -> Reply<NightLightObservation> {
        if !config.is_valid() {
            return Err(err(
                "InvalidNightLight",
                "Use a valid temperature and distinct local start and end times.",
            ));
        }
        let actual = self.observe().await?;
        if !expected.same_incarnation(&actual)
            || expected.revision != actual.revision
            || expected.configuration != actual.configuration
        {
            return Err(stale());
        }
        if !expected.available
            || !actual.available
            || !expected.can_configure
            || !actual.can_configure
        {
            return Err(err(
                "UnavailableNightLight",
                "The current compositor session cannot change Night Light.",
            ));
        }
        if !before_send() {
            return Err(err(
                "CancelledNightLight",
                "Night Light request was not submitted.",
            ));
        }
        let args = (
            actual.instance_id.as_str(),
            actual.revision,
            config.enabled,
            config.mode as u32,
            config.kelvin,
            config.start_minute,
            config.end_minute,
        );
        let ack: u64 = bounded(self.call(
            &actual.owner,
            PATH,
            INTERFACE,
            "SetNightLightConfiguration",
            &args,
        ))
        .await
        .map_err(|_| unconfirmed())?;
        // Accept an idempotent reply at the same revision or exactly the next
        // configuration revision, never claim a skipped/older mutation.
        if !(ack == actual.revision && config == &actual.configuration
            || actual.revision.checked_add(1) == Some(ack))
        {
            return Err(unconfirmed());
        }
        let current = self.observe().await.map_err(|_| unconfirmed())?;
        if !current.same_incarnation(&actual)
            || current.revision != ack
            || &current.configuration != config
        {
            return Err(unconfirmed());
        }
        Ok(current)
    }

    /// Invalidation only. A consumer should establish its subscription before
    /// observing state and re-read after each signal, including a scheduling
    /// transition carrying the same config revision. Watch owner changes using
    /// the existing remote service lifetime machinery.
    pub async fn changes(&self) -> Reply<SignalStream<'static>> {
        bounded(async {
            let owner = self.owner().await?;
            let stream = self
                .bus
                .proxy(&owner, PATH, INTERFACE)
                .signals(Some("NightLightChanged"))
                .await?;
            if self.owner().await? != owner || self.bus.native().is_closed() {
                return Err(stale());
            }
            Ok(stream)
        })
        .await
    }
}
async fn bounded<T>(operation: impl Future<Output = Reply<T>>) -> Reply<T> {
    future::or(operation, async {
        async_io::Timer::after(DEADLINE).await;
        Err(err(
            "NightLightDeadline",
            "Night Light service did not respond in time.",
        ))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wire() -> WireState {
        WireState {
            instance: "instance".into(),
            seat: "seat0".into(),
            revision: 1,
            available: true,
            can_configure: true,
            enabled: true,
            mode: 1,
            kelvin: 4000,
            start_minute: 22 * 60,
            end_minute: 6 * 60,
            active: true,
            target_kelvin: 4000,
            status: 2,
            supported_outputs: 2,
            requested_outputs: 1,
        }
    }
    #[test]
    fn exact_native_reply_signature_and_schedule() {
        assert_eq!(WireState::SIGNATURE.to_string(), "(sstbbbuuuubuuuu)");
        let data = wire().observe(":1.10".into()).unwrap();
        assert_eq!(data.configuration.mode, NightLightMode::Custom);
        assert!(data.configuration.is_valid()); // 22:00 to 06:00 crosses midnight
        assert_eq!(data.status, NightLightStatus::Warming);
        assert_eq!(data.requested_outputs, 1);
    }
    #[test]
    fn state_multiple_top_level_arguments() {
        let state = wire();
        let msg = zbus::Message::signal(PATH, INTERFACE, "Fixture")
            .unwrap()
            .build(&(
                state.instance.clone(),
                state.seat.clone(),
                state.revision,
                state.available,
                state.can_configure,
                state.enabled,
                state.mode,
                state.kelvin,
                state.start_minute,
                state.end_minute,
                state.active,
                state.target_kelvin,
                state.status,
                state.supported_outputs,
                state.requested_outputs,
            ))
            .unwrap();
        assert_eq!(msg.body().deserialize::<WireState>().unwrap(), state);
    }
    #[test]
    fn invalid_config_and_malformed_enums_never_offer_actions() {
        for mode in [2, u32::MAX] {
            let mut s = wire();
            s.mode = mode;
            assert!(s.observe(":1.10".into()).is_err());
        }
        for k in [2499, 6501, 2501, 0] {
            let mut s = wire();
            s.kelvin = k;
            assert!(s.observe(":1.10".into()).is_err());
        }
        let mut s = wire();
        s.end_minute = s.start_minute;
        assert!(s.observe(":1.10".into()).is_err());
        let mut s = wire();
        s.end_minute = 1440;
        assert!(s.observe(":1.10".into()).is_err());
        let mut s = wire();
        s.available = false;
        assert!(s.observe(":1.10".into()).is_err());
        let mut s = wire();
        s.requested_outputs = 3;
        assert!(s.observe(":1.10".into()).is_err());
        let mut s = wire();
        s.status = 6;
        assert!(s.observe(":1.10".into()).is_err());
    }

    #[test]
    fn availability_status_distinguishes_missing_controller_from_native_no_output() {
        let mut state = wire();
        state.supported_outputs = 0;
        state.requested_outputs = 0;
        state.can_configure = false;
        state.status = 0;
        assert!(state.clone().observe(":1.10".into()).is_ok());
        state.available = false;
        state.revision = 0;
        state.active = false;
        assert!(state.clone().observe(":1.10".into()).is_ok());
        state.active = true;
        assert!(state.clone().observe(":1.10".into()).is_err());
        state.active = false;
        state.status = 2;
        assert!(state.observe(":1.10".into()).is_err());
    }

    use crate::test_support::Bus;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct Service {
        state: Arc<Mutex<WireState>>,
        writes: Arc<Mutex<usize>>,
        acknowledge_only: bool,
    }
    #[zbus::interface(name = "ru.medusium.lawn.DisplayConfig1")]
    impl Service {
        fn get_night_light_state(&self) -> WireState {
            self.state.lock().unwrap().clone()
        }
        #[allow(clippy::too_many_arguments)]
        fn set_night_light_configuration(
            &self,
            instance: String,
            revision: u64,
            enabled: bool,
            mode: u32,
            kelvin: u32,
            start_minute: u32,
            end_minute: u32,
        ) -> zbus::fdo::Result<u64> {
            let mut s = self.state.lock().unwrap();
            if s.instance != instance || s.revision != revision || !s.can_configure {
                return Err(zbus::fdo::Error::Failed("stale".into()));
            }
            *self.writes.lock().unwrap() += 1;
            if self.acknowledge_only {
                return Ok(revision + 1);
            }
            s.revision += 1;
            s.enabled = enabled;
            s.mode = mode;
            s.kelvin = kelvin;
            s.start_minute = start_minute;
            s.end_minute = end_minute;
            Ok(s.revision)
        }
    }

    #[test]
    fn private_night_light_bus_requires_current_revision_and_readback() {
        // Actual bus routing, not an in-memory peer that assigns arbitrary
        // sender labels. This isolated daemon cannot activate applications.
        for acknowledge_only in [false, true] {
            let bus = Bus::new();
            let service = Service {
                state: Arc::new(Mutex::new(wire())),
                writes: Arc::new(Mutex::new(0)),
                acknowledge_only,
            };
            let server = bus.serve(PATH, SERVICE, service.clone());
            let client = NightLightClient::new(bus.connect(), server.unique_name());
            async_io::block_on(async {
                let expected = client.observe().await.unwrap();
                let mut config = expected.configuration.clone();
                config.kelvin = 3500;
                assert!(
                    client
                        .set_configuration(&expected, &config, || false)
                        .await
                        .is_err()
                );
                assert_eq!(*service.writes.lock().unwrap(), 0);

                service.state.lock().unwrap().revision += 1;
                assert!(
                    client
                        .set_configuration(&expected, &config, || true)
                        .await
                        .is_err()
                );
                assert_eq!(*service.writes.lock().unwrap(), 0);
                let fresh = client.observe().await.unwrap();
                let result = client.set_configuration(&fresh, &config, || true).await;
                assert_eq!(*service.writes.lock().unwrap(), 1);
                if acknowledge_only {
                    assert_eq!(
                        result.unwrap_err().name,
                        format!("{PREFIX}UnconfirmedNightLight")
                    );
                } else {
                    let result = result.unwrap();
                    assert_eq!(result.revision, fresh.revision + 1);
                    assert_eq!(result.configuration, config);
                }
            });
        }
    }
}
