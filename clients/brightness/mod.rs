// SPDX-License-Identifier: BSD-3-Clause
//! Native Linux system backlight, using the existing caller-owned system bus.
//! Linux backlight ABI and org.freedesktop.login1.Session.SetBrightness:
//! https://docs.kernel.org/gpu/backlight.html
//! https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html
//! No direct writes, DDC discovery, daemon or elevated operation.
//! Logind may resolve the caller's uniquely elected graphical session when
//! a normal user-service activation has no direct session membership.
/// Hardware brightness on an explicitly selected external display.
pub mod ddc;
use futures_lite::future;
use std::{
    collections::HashMap,
    fmt,
    fs::{self, File},
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Duration,
};
use zbus::{Connection, Message, names::UniqueName};
use zvariant::{DynamicDeserialize, OwnedObjectPath, OwnedValue};

const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const SERVICE: &str = "org.freedesktop.login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const SESSION: &str = "org.freedesktop.login1.Session";
const USER: &str = "org.freedesktop.login1.User";
const SEAT: &str = "org.freedesktop.login1.Seat";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const BACKLIGHT: &str = "/sys/class/backlight";
const LEGACY_SERVICE: &str = "org.cutefish.Services";
const LEGACY_PATH: &str = "/org/cutefish/Services/Brightness";
const LEGACY_INTERFACE: &str = "org.cutefish.Services.Brightness";
const DEADLINE: Duration = Duration::from_secs(2);
const MAX_REPLY_BYTES: usize = 32 * 1024;
const MAX_PROPERTIES: usize = 128;
const MAX_USER_SESSIONS: usize = 32;

/// Read-only observations may be 0. Requests always have a nonzero floor.
pub const MIN_PERCENT: u8 = 1;
pub const MAX_PERCENT: u8 = 100;
/// A caller may refresh its one shared observation on a bounded idle wake.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrightnessError {
    Unavailable,
    Ambiguous,
    InactiveSession,
    LegacyConflict,
    Malformed,
    InvalidValue,
    Stale,
    Cancelled,
    Deadline,
    Rejected,
    Unconfirmed,
    ReadbackUnavailable,
}
impl fmt::Display for BrightnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "System backlight unavailable.",
            Self::Ambiguous => "System backlight target is ambiguous.",
            Self::InactiveSession => "No active local unlocked user session.",
            Self::LegacyConflict => {
                "Another brightness provider is active or its status is unknown."
            }
            Self::Malformed => "System backlight observation is invalid.",
            Self::InvalidValue => "Backlight level must be between 1 and 100 percent.",
            Self::Stale => "System backlight state changed; refresh before applying.",
            Self::Cancelled => "Backlight request was not submitted.",
            Self::Deadline => "System backlight observation timed out.",
            Self::Rejected => "The system service rejected the backlight request.",
            Self::Unconfirmed => "Backlight request result is unconfirmed; refresh actual state.",
            Self::ReadbackUnavailable => {
                "The system service replied, but current backlight state is unavailable."
            }
        })
    }
}
impl std::error::Error for BrightnessError {}

type Result<T> = std::result::Result<T, BrightnessError>;

#[derive(Clone, PartialEq, Eq)]
struct SessionStamp {
    owner: String,
    path: OwnedObjectPath,
    id: String,
    seat: String,
    seat_path: OwnedObjectPath,
    uid: u32,
    incarnation: u64,
    route: SessionRoute,
}
#[derive(Clone, PartialEq, Eq)]
enum SessionRoute {
    Caller,
    Elected {
        user_path: OwnedObjectPath,
        user_incarnation: u64,
    },
}
type SessionEntry = (String, OwnedObjectPath);
#[derive(PartialEq, Eq)]
struct UserElection {
    user_path: OwnedObjectPath,
    incarnation: u64,
    display: SessionEntry,
    sessions: Vec<SessionEntry>,
}
#[derive(PartialEq, Eq)]
struct NongraphicalSession {
    entry: SessionEntry,
    kind: String,
    incarnation: u64,
}
#[derive(PartialEq, Eq)]
struct ElectedSession {
    election: UserElection,
    others: Vec<NongraphicalSession>,
    selected: SessionStamp,
}

#[derive(Clone, PartialEq, Eq)]
struct InternalLink {
    path: PathBuf,
    dev: u64,
    ino: u64,
}
#[derive(Clone, PartialEq, Eq)]
struct DeviceStamp {
    name: String,
    path: PathBuf,
    dev: u64,
    ino: u64,
    maximum: u32,
    kind: String,
    link: InternalLink,
}
#[derive(Clone, PartialEq, Eq)]
struct DeviceReading {
    target: DeviceStamp,
    actual: u32,
}

/// The kernel-reported actual brightness, not a stored/requested driver value.
/// The private target cannot be supplied by a control label or arbitrary path.
/// It identifies a single system backlight; no monitor/connector association is
/// inferred by this API.
#[derive(Clone, PartialEq, Eq)]
pub struct BacklightObservation {
    session: SessionStamp,
    device: DeviceReading,
}
impl BacklightObservation {
    pub fn percent(&self) -> u8 {
        let raw = u64::from(self.device.actual);
        let max = u64::from(self.device.target.maximum);
        ((raw * 100 + max / 2) / max) as u8
    }
    pub fn same_target(&self, other: &Self) -> bool {
        self.session == other.session && self.device.target == other.device.target
    }
}
impl fmt::Debug for BacklightObservation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BacklightObservation")
            .field("percent", &self.percent())
            .finish_non_exhaustive()
    }
}

/// Borrow the application's existing authenticated system-bus connection.
/// No connection, subscription, timer task or second writer is created here.
pub struct BacklightClient<'a> {
    bus: &'a Connection,
}
impl<'a> BacklightClient<'a> {
    pub fn new(bus: &'a Connection) -> Self {
        Self { bus }
    }

    /// Read only. Requires one actual, unambiguous local system backlight and
    /// a current active ordinary user session from logind. This is not a
    /// guarantee that logind will authorize a later request. Call from the
    /// existing service/worker owner: small synchronous sysfs reads are not
    /// preempted by the asynchronous D-Bus deadline.
    pub async fn observe(&self) -> Result<BacklightObservation> {
        bounded(self.observe_inner(), BrightnessError::Deadline).await
    }

    async fn observe_inner(&self) -> Result<BacklightObservation> {
        let session = self.session().await?;
        let device = read_backlight()?;
        // Do not publish a snapshot spanning session/device replacement.
        if self.session().await? != session || read_backlight()? != device {
            return Err(BrightnessError::Stale);
        }
        Ok(BacklightObservation { session, device })
    }

    async fn session(&self) -> Result<SessionStamp> {
        let uid = ordinary_uid()?;
        let owner = current_owner(self.bus, SERVICE).await?;
        let bus_uid: u32 = dbus_call(self.bus, "GetConnectionUnixUser", &(owner.as_str(),)).await?;
        if bus_uid != 0 {
            return Err(BrightnessError::Unavailable);
        }
        let own_name = self.bus.unique_name().ok_or(BrightnessError::Unavailable)?;
        let caller_uid: u32 =
            dbus_call(self.bus, "GetConnectionUnixUser", &(own_name.as_str(),)).await?;
        if caller_uid != uid {
            return Err(BrightnessError::InactiveSession);
        }
        // Prefer the caller's real session. Only an authenticated, specific
        // no-session response admits the documented user-service lookup.
        let stamp = match caller_session(self.bus, &owner).await? {
            Some(path) => self.active_session(&owner, uid, &path, None).await?,
            None => {
                // Repeat the complete selected and competing session
                // evidence, not just the (id,path) roster. An existing
                // session's type/lock/active state can change without its
                // list entry changing. The caller must still actually be
                // outside a session. These bounded observations do not
                // constitute an atomic snapshot of logind.
                let first = self.elected_session(&owner, uid).await?;
                let second = self.elected_session(&owner, uid).await?;
                if first != second || caller_session(self.bus, &owner).await?.is_some() {
                    return Err(BrightnessError::Stale);
                }
                second.selected
            }
        };
        if current_owner(self.bus, SERVICE).await? != owner {
            return Err(BrightnessError::Stale);
        }
        Ok(stamp)
    }

    async fn active_session(
        &self,
        owner: &str,
        uid: u32,
        path: &OwnedObjectPath,
        election: Option<&UserElection>,
    ) -> Result<SessionStamp> {
        let mut props = properties(self.bus, owner, path.as_str(), SESSION).await?;
        let id: String = property(&mut props, "Id")?;
        let user: (u32, OwnedObjectPath) = property(&mut props, "User")?;
        let (seat, seat_path): (String, OwnedObjectPath) = property(&mut props, "Seat")?;
        let incarnation: u64 = property(&mut props, "TimestampMonotonic")?;
        let active: bool = property(&mut props, "Active")?;
        let remote: bool = property(&mut props, "Remote")?;
        let locked: bool = property(&mut props, "LockedHint")?;
        let class: String = property(&mut props, "Class")?;
        let kind: String = property(&mut props, "Type")?;
        if id.is_empty()
            || user.0 != uid
            || !active || remote || locked
            || class != "user"
            || !matches!(kind.as_str(), "wayland" | "tty")
            || election.is_some_and(|elected| {
                kind != "wayland"
                    || user.1 != elected.user_path
                    || id != elected.display.0
                    || path != &elected.display.1
                    || incarnation == 0
            })
            // The built-in backlight has no multi-seat association in this
            // client. Do not offer it on a different seat.
            || seat != "seat0"
            || !seat_path.as_str().starts_with("/org/freedesktop/login1/seat/")
        {
            return Err(BrightnessError::InactiveSession);
        }
        let mut seat_props = properties(self.bus, owner, seat_path.as_str(), SEAT).await?;
        let seat_id: String = property(&mut seat_props, "Id")?;
        let active_session: (String, OwnedObjectPath) = property(&mut seat_props, "ActiveSession")?;
        if seat_id != seat || active_session != (id.clone(), path.clone()) {
            return Err(BrightnessError::Stale);
        }
        let route = match election {
            Some(election) => SessionRoute::Elected {
                user_path: election.user_path.clone(),
                user_incarnation: election.incarnation,
            },
            None => SessionRoute::Caller,
        };
        Ok(SessionStamp {
            owner: owner.to_owned(),
            path: path.clone(),
            id,
            seat,
            seat_path,
            uid,
            incarnation,
            route,
        })
    }

    /// These are ordinary read-only logind lookups, not a session selector
    /// supplied by UI/environment. GetUserByPID(0) binds the sender's actual
    /// owning user (which logind uses for "auto") to the current ordinary UID.
    async fn elected_user(&self, owner: &str, uid: u32) -> Result<OwnedObjectPath> {
        let by_uid: OwnedObjectPath =
            call(self.bus, owner, MANAGER_PATH, MANAGER, "GetUser", &(uid,)).await?;
        let by_pid: OwnedObjectPath = call(
            self.bus,
            owner,
            MANAGER_PATH,
            MANAGER,
            "GetUserByPID",
            &(0u32,),
        )
        .await?;
        if by_uid != by_pid || by_uid.as_str() != format!("/org/freedesktop/login1/user/_{uid}") {
            return Err(BrightnessError::InactiveSession);
        }
        Ok(by_uid)
    }

    async fn auto_session(&self, owner: &str) -> Result<OwnedObjectPath> {
        let path: OwnedObjectPath = call(
            self.bus,
            owner,
            MANAGER_PATH,
            MANAGER,
            "GetSession",
            &("auto",),
        )
        .await?;
        if !concrete_session_path(&path) {
            return Err(BrightnessError::Malformed);
        }
        Ok(path)
    }

    async fn read_user_election(
        &self,
        owner: &str,
        uid: u32,
        user_path: &OwnedObjectPath,
    ) -> Result<UserElection> {
        let mut props = properties(self.bus, owner, user_path.as_str(), USER).await?;
        let user_uid: u32 = property(&mut props, "UID")?;
        let incarnation: u64 = property(&mut props, "TimestampMonotonic")?;
        let display: SessionEntry = property(&mut props, "Display")?;
        let mut sessions: Vec<SessionEntry> = property(&mut props, "Sessions")?;
        if user_uid != uid || incarnation == 0 {
            return Err(BrightnessError::InactiveSession);
        }
        // The empty Display tuple describes absence, not a usable target.
        if display.0.is_empty() || !concrete_session_path(&display.1) {
            return Err(BrightnessError::InactiveSession);
        }
        if sessions.is_empty() || sessions.len() > MAX_USER_SESSIONS {
            return Err(BrightnessError::Ambiguous);
        }
        for (i, (id, path)) in sessions.iter().enumerate() {
            if id.is_empty()
                || !concrete_session_path(path)
                || sessions[..i]
                    .iter()
                    .any(|entry| &entry.0 == id || &entry.1 == path)
            {
                return Err(BrightnessError::Malformed);
            }
        }
        if !sessions.contains(&display) {
            return Err(BrightnessError::Stale);
        }
        // User.Sessions ordering is not an identity.
        sessions.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(UserElection {
            user_path: user_path.clone(),
            incarnation,
            display,
            sessions,
        })
    }

    async fn elected_session(&self, owner: &str, uid: u32) -> Result<ElectedSession> {
        let user_path = self.elected_user(owner, uid).await?;
        let election = self.read_user_election(owner, uid, &user_path).await?;
        if self.auto_session(owner).await? != election.display.1 {
            return Err(BrightnessError::Stale);
        }
        // Do not choose among graphical sessions: any other graphical
        // session of this UID, even inactive/remote/on another seat, makes
        // user-service activation ambiguous. Known nongraphical sessions
        // (including the user manager) may coexist. Unreadable or unknown
        // types are not evidence of absence.
        let mut others = Vec::with_capacity(election.sessions.len() - 1);
        for (id, path) in &election.sessions {
            if path == &election.display.1 {
                continue;
            }
            let mut props = properties(self.bus, owner, path.as_str(), SESSION).await?;
            let actual_id: String = property(&mut props, "Id")?;
            let user: (u32, OwnedObjectPath) = property(&mut props, "User")?;
            let kind: String = property(&mut props, "Type")?;
            let incarnation: u64 = property(&mut props, "TimestampMonotonic")?;
            if &actual_id != id || user.0 != uid || user.1 != user_path || incarnation == 0 {
                return Err(BrightnessError::Stale);
            }
            match kind.as_str() {
                "wayland" | "x11" | "mir" => return Err(BrightnessError::Ambiguous),
                "tty" | "web" | "unspecified" => {}
                _ => return Err(BrightnessError::Unavailable),
            }
            others.push(NongraphicalSession {
                entry: (id.clone(), path.clone()),
                kind,
                incarnation,
            });
        }
        let selected = self
            .active_session(owner, uid, &election.display.1, Some(&election))
            .await?;
        // The actual eligibility reads above may have crossed an election
        // or roster replacement. Verify the exact current endpoint again.
        if self.read_user_election(owner, uid, &user_path).await? != election
            || self.auto_session(owner).await? != selected.path
        {
            return Err(BrightnessError::Stale);
        }
        Ok(ElectedSession {
            election,
            others,
            selected,
        })
    }

    /// Submit one exact current level request through logind. The caller's
    /// guard runs after all awaited preflight and immediately before dispatch.
    /// The supplied existing session bus must show no current legacy writer.
    /// This is conservative observation, not atomic exclusion across buses.
    /// A successful reply acknowledges the method, not hardware readback.
    /// Never retry an ambiguous error or switch to another writer.
    pub async fn submit_percent(
        &self,
        expected: &BacklightObservation,
        session_bus: &Connection,
        percent: u8,
        before_send: impl FnOnce() -> bool,
    ) -> Result<()> {
        if !(MIN_PERCENT..=MAX_PERCENT).contains(&percent) {
            return Err(BrightnessError::InvalidValue);
        }
        let actual = self.observe().await?;
        if &actual != expected || self.bus.is_closed() {
            return Err(BrightnessError::Stale);
        }
        // Check the current login session and competing writer together
        // at the final preflight boundary. These are independent buses,
        // never an atomic claim of exclusive ownership.
        let (current_session, legacy) = future::zip(
            bounded(self.session(), BrightnessError::Deadline),
            legacy_presence(session_bus),
        )
        .await;
        if current_session? != actual.session {
            return Err(BrightnessError::Stale);
        }
        if legacy != LegacyPresence::Inactive {
            return Err(BrightnessError::LegacyConflict);
        }
        let target = &actual.device.target;
        let raw = ((u64::from(percent) * u64::from(target.maximum) + 50) / 100).max(1) as u32;
        // Last read-only synchronous guard against device removal or a
        // firmware brightness change between asynchronous preflight and send.
        if read_backlight()? != actual.device || ordinary_uid()? != actual.session.uid {
            return Err(BrightnessError::Stale);
        }
        // Either independent final preflight can finish before the other.
        // A known closed connection invalidates its earlier observation.
        if self.bus.is_closed() {
            return Err(BrightnessError::Stale);
        }
        if session_bus.is_closed() {
            return Err(BrightnessError::LegacyConflict);
        }
        if !before_send() {
            return Err(BrightnessError::Cancelled);
        }
        bounded(
            async {
                let reply = self
                    .bus
                    .call_method(
                        Some(actual.session.owner.as_str()),
                        actual.session.path.as_str(),
                        Some(SESSION),
                        "SetBrightness",
                        &("backlight", target.name.as_str(), raw),
                    )
                    .await
                    .map_err(|e| match e {
                        zbus::Error::MethodError(ref name, _, ref reply)
                            if matches!(
                                name.as_str(),
                                "org.freedesktop.DBus.Error.AccessDenied"
                                    | "org.freedesktop.DBus.Error.InvalidArgs"
                                    | "org.freedesktop.DBus.Error.UnknownMethod"
                                    | "org.freedesktop.DBus.Error.UnknownObject"
                                    | "org.freedesktop.DBus.Error.NotSupported"
                                    | "org.freedesktop.login1.NoSuchSession"
                                    | "org.freedesktop.login1.SessionNotOnSeat"
                                    | "org.freedesktop.login1.SessionNotActive"
                            ) && reply
                                .header()
                                .sender()
                                .is_some_and(|s| s.as_str() == actual.session.owner) =>
                        {
                            BrightnessError::Rejected
                        }
                        _ => BrightnessError::Unconfirmed,
                    })?;
                if !reply.body().is_empty()
                    || reply
                        .header()
                        .sender()
                        .is_none_or(|s| s.as_str() != actual.session.owner)
                {
                    return Err(BrightnessError::Unconfirmed);
                }
                Ok(())
            },
            BrightnessError::Unconfirmed,
        )
        .await
    }

    /// Convenience for Settings: submit once, then freshly observe the same
    /// target. Hardware can quantize the request; display the returned actual
    /// value even when it differs. No retry or optimistic value.
    pub async fn set_percent(
        &self,
        expected: &BacklightObservation,
        session_bus: &Connection,
        percent: u8,
        before_send: impl FnOnce() -> bool,
    ) -> Result<BacklightObservation> {
        self.submit_percent(expected, session_bus, percent, before_send)
            .await?;
        let current = self
            .observe()
            .await
            .map_err(|_| BrightnessError::ReadbackUnavailable)?;
        if !current.same_target(expected) {
            return Err(BrightnessError::ReadbackUnavailable);
        }
        Ok(current)
    }
}

fn ordinary_uid() -> Result<u32> {
    // These libc calls query the caller's own immutable process credentials.
    let (uid, euid, gid, egid) = unsafe {
        (
            libc::getuid(),
            libc::geteuid(),
            libc::getgid(),
            libc::getegid(),
        )
    };
    if uid == 0 || uid != euid || gid != egid {
        return Err(BrightnessError::InactiveSession);
    }
    Ok(uid)
}
async fn bounded<T>(
    operation: impl std::future::Future<Output = Result<T>>,
    timeout: BrightnessError,
) -> Result<T> {
    future::or(operation, async {
        async_io::Timer::after(DEADLINE).await;
        Err(timeout)
    })
    .await
}

fn concrete_session_path(path: &OwnedObjectPath) -> bool {
    path.as_str()
        .strip_prefix("/org/freedesktop/login1/session/")
        .is_some_and(|name| {
            !name.is_empty() && !name.contains('/') && !matches!(name, "auto" | "self")
        })
}

/// PID zero resolves the sender, not an environment-selected session. Only
/// logind's authenticated NoSessionForPID means user-service activation may
/// need the separate elected-display lookup. Generic failure/denial is not
/// absence and cannot select another route.
async fn caller_session(bus: &Connection, owner: &str) -> Result<Option<OwnedObjectPath>> {
    if bus.is_closed() {
        return Err(BrightnessError::Unavailable);
    }
    match bus
        .call_method(
            Some(owner),
            MANAGER_PATH,
            Some(MANAGER),
            "GetSessionByPID",
            &(0u32,),
        )
        .await
    {
        Ok(reply) => {
            if reply
                .header()
                .sender()
                .is_none_or(|sender| sender.as_str() != owner)
            {
                return Err(BrightnessError::Stale);
            }
            let path = decode(&reply)?;
            if !concrete_session_path(&path) {
                return Err(BrightnessError::Malformed);
            }
            Ok(Some(path))
        }
        Err(zbus::Error::MethodError(name, _, ref reply))
            if name.as_str() == "org.freedesktop.login1.NoSessionForPID"
                && reply
                    .header()
                    .sender()
                    .is_some_and(|sender| sender.as_str() == owner)
                && !bus.is_closed() =>
        {
            Ok(None)
        }
        Err(_) => Err(BrightnessError::Unavailable),
    }
}

async fn current_owner(bus: &Connection, service: &str) -> Result<String> {
    let name: String = dbus_call(bus, "GetNameOwner", &(service,)).await?;
    if bus.is_closed() || !name.starts_with(':') || UniqueName::try_from(name.as_str()).is_err() {
        return Err(BrightnessError::Unavailable);
    }
    Ok(name)
}
async fn dbus_call<B, T>(bus: &Connection, method: &str, body: &B) -> Result<T>
where
    B: serde::Serialize + zvariant::DynamicType,
    T: for<'d> DynamicDeserialize<'d>,
{
    call(bus, BUS, BUS_PATH, BUS, method, body).await
}
async fn call<B, T>(
    bus: &Connection,
    owner: &str,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> Result<T>
where
    B: serde::Serialize + zvariant::DynamicType,
    T: for<'d> DynamicDeserialize<'d>,
{
    if bus.is_closed() {
        return Err(BrightnessError::Unavailable);
    }
    let reply = bus
        .call_method(Some(owner), path, Some(interface), method, body)
        .await
        .map_err(|_| BrightnessError::Unavailable)?;
    if reply.header().sender().is_none_or(|s| s.as_str() != owner) {
        return Err(BrightnessError::Stale);
    }
    decode(&reply)
}
fn decode<T>(reply: &Message) -> Result<T>
where
    T: for<'d> DynamicDeserialize<'d>,
{
    let body = reply.body();
    // Bound deserialization/retained data; the transport has already received
    // the wire message. Do not accept trailing bytes as part of a valid body.
    if body.len() > MAX_REPLY_BYTES {
        return Err(BrightnessError::Malformed);
    }
    let (value, consumed) = body
        .data()
        .deserialize_for_dynamic_signature(body.signature())
        .map_err(|_| BrightnessError::Malformed)?;
    if consumed != body.len() {
        return Err(BrightnessError::Malformed);
    }
    Ok(value)
}
async fn properties(
    bus: &Connection,
    owner: &str,
    path: &str,
    interface: &str,
) -> Result<HashMap<String, OwnedValue>> {
    let values: HashMap<String, OwnedValue> =
        call(bus, owner, path, PROPERTIES, "GetAll", &(interface,)).await?;
    if values.len() > MAX_PROPERTIES {
        return Err(BrightnessError::Malformed);
    }
    Ok(values)
}
fn property<T: TryFrom<OwnedValue>>(
    props: &mut HashMap<String, OwnedValue>,
    key: &str,
) -> Result<T> {
    props
        .remove(key)
        .and_then(|value| T::try_from(value).ok())
        .ok_or(BrightnessError::Malformed)
}

fn read_backlight() -> Result<DeviceReading> {
    // The UI never supplies a path. Multiple devices, malformed attributes
    // or ambiguous hardware always fail closed, not first-device fallback.
    let mut entries = fs::read_dir(BACKLIGHT).map_err(|_| BrightnessError::Unavailable)?;
    let entry = entries
        .next()
        .ok_or(BrightnessError::Unavailable)?
        .map_err(|_| BrightnessError::Unavailable)?;
    if entries.next().is_some() {
        return Err(BrightnessError::Ambiguous);
    }
    let name = entry
        .file_name()
        .into_string()
        .map_err(|_| BrightnessError::Malformed)?;
    if name.is_empty()
        || name.len() > 255
        || name == "."
        || name == ".."
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
    {
        return Err(BrightnessError::Malformed);
    }
    let path = fs::canonicalize(entry.path()).map_err(|_| BrightnessError::Unavailable)?;
    if !path.starts_with("/sys/devices") {
        return Err(BrightnessError::Malformed);
    }
    let metadata = fs::metadata(&path).map_err(|_| BrightnessError::Unavailable)?;
    if !metadata.is_dir() {
        return Err(BrightnessError::Malformed);
    }
    // A Linux backlight type describes its control mechanism, not its
    // physical panel. Require real sysfs class and connected internal DRM
    // ancestry for *all* types. No platform first-panel guess or external DDC.
    let subsystem =
        fs::canonicalize(path.join("subsystem")).map_err(|_| BrightnessError::Malformed)?;
    let class = fs::canonicalize(BACKLIGHT).map_err(|_| BrightnessError::Unavailable)?;
    if subsystem != class {
        return Err(BrightnessError::Malformed);
    }
    let kind = read_attr(&path, "type")?;
    if !matches!(kind.as_str(), "firmware" | "platform" | "raw") {
        return Err(BrightnessError::Unavailable);
    }
    let link = internal_link(&path)?;
    let maximum = read_number(&path, "max_brightness")?;
    let actual = read_number(&path, "actual_brightness")?;
    if maximum == 0 || actual > maximum {
        return Err(BrightnessError::Malformed);
    }
    let after = fs::metadata(&path).map_err(|_| BrightnessError::Unavailable)?;
    if after.dev() != metadata.dev()
        || after.ino() != metadata.ino()
        || fs::canonicalize(entry.path()).ok().as_ref() != Some(&path)
        || read_number(&path, "max_brightness")? != maximum
        || read_attr(&path, "type")? != kind
        || internal_link(&path)? != link
    {
        return Err(BrightnessError::Stale);
    }
    // Detect a second device installed during the read. An error is not
    // equivalent to an empty directory.
    let mut current = fs::read_dir(BACKLIGHT).map_err(|_| BrightnessError::Unavailable)?;
    let same = current
        .next()
        .transpose()
        .map_err(|_| BrightnessError::Unavailable)?
        .is_some_and(|entry| entry.file_name() == name.as_str());
    if !same || current.next().is_some() {
        return Err(BrightnessError::Stale);
    }
    Ok(DeviceReading {
        target: DeviceStamp {
            name,
            path,
            dev: metadata.dev(),
            ino: metadata.ino(),
            maximum,
            kind,
            link,
        },
        actual,
    })
}
#[derive(PartialEq, Eq)]
struct ConnectorEvidence {
    link: InternalLink,
    internal_connected: bool,
}
fn internal_link(path: &Path) -> Result<InternalLink> {
    // Preserve explicit connector evidence even when it is external or
    // disconnected. It cannot vanish into "no relation" and be overruled
    // by a conflicting internal device symlink.
    let direct = drm_ancestor(path)?;
    let attached = match fs::canonicalize(path.join("device")) {
        Ok(device) if device.starts_with("/sys/devices") => drm_ancestor(&device)?,
        Ok(_) => return Err(BrightnessError::Malformed),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(BrightnessError::Unavailable),
    };
    let evidence = match (direct, attached) {
        (Some(a), Some(b)) if a != b => return Err(BrightnessError::Ambiguous),
        (Some(evidence), _) | (None, Some(evidence)) => evidence,
        (None, None) => return Err(BrightnessError::Unavailable),
    };
    if !evidence.internal_connected {
        return Err(BrightnessError::Unavailable);
    }
    Ok(evidence.link)
}
fn drm_ancestor(path: &Path) -> Result<Option<ConnectorEvidence>> {
    for ancestor in path.ancestors() {
        let Some(name) = ancestor.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some((card, connector)) = name.split_once('-') else {
            continue;
        };
        let Some(index) = card.strip_prefix("card") else {
            continue;
        };
        if index.is_empty() || connector.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let canonical = match fs::canonicalize(Path::new("/sys/class/drm").join(name)) {
            Ok(canonical) => canonical,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(BrightnessError::Unavailable),
        };
        if canonical != ancestor {
            continue;
        }
        let internal = ["eDP-", "LVDS-", "DSI-"]
            .iter()
            .any(|prefix| connector.starts_with(prefix));
        let connected = read_attr(ancestor, "status")? == "connected";
        let metadata = fs::metadata(ancestor).map_err(|_| BrightnessError::Unavailable)?;
        return Ok(Some(ConnectorEvidence {
            link: InternalLink {
                path: ancestor.to_path_buf(),
                dev: metadata.dev(),
                ino: metadata.ino(),
            },
            internal_connected: internal && connected,
        }));
    }
    Ok(None)
}
fn read_attr(path: &Path, name: &str) -> Result<String> {
    let mut bytes = Vec::new();
    File::open(path.join(name))
        .map_err(|_| BrightnessError::Unavailable)?
        .take(65)
        .read_to_end(&mut bytes)
        .map_err(|_| BrightnessError::Unavailable)?;
    if bytes.is_empty() || bytes.len() > 64 {
        return Err(BrightnessError::Malformed);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| BrightnessError::Malformed)?;
    Ok(text.strip_suffix('\n').unwrap_or(text).to_owned())
}
fn read_number(path: &Path, name: &str) -> Result<u32> {
    let number = read_attr(path, name)?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BrightnessError::Malformed);
    }
    number.parse().map_err(|_| BrightnessError::Malformed)
}

/// Read-only check for the optional legacy service on the *existing* session
/// bus. Active or unknown conflicts must suppress the native writable route;
/// no service activation, write or fallback is performed by this check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyPresence {
    Inactive,
    Active,
    Unknown,
}
pub async fn legacy_presence(bus: &Connection) -> LegacyPresence {
    bounded(
        async {
            let owner = match bus
                .call_method(
                    Some(BUS),
                    BUS_PATH,
                    Some(BUS),
                    "GetNameOwner",
                    &(LEGACY_SERVICE,),
                )
                .await
            {
                Ok(reply) => {
                    if reply.header().sender().is_none_or(|s| s.as_str() != BUS) {
                        return Err(BrightnessError::Stale);
                    }
                    let value: String = decode(&reply)?;
                    if !value.starts_with(':') || UniqueName::try_from(value.as_str()).is_err() {
                        return Err(BrightnessError::Malformed);
                    }
                    value
                }
                Err(zbus::Error::MethodError(name, _, ref reply))
                    if name.as_str() == "org.freedesktop.DBus.Error.NameHasNoOwner"
                        && reply.header().sender().is_some_and(|s| s.as_str() == BUS)
                        && !bus.is_closed() =>
                {
                    return Ok(LegacyPresence::Inactive);
                }
                Err(_) => return Err(BrightnessError::Unavailable),
            };
            let reply = bus
                .call_method(
                    Some(owner.as_str()),
                    LEGACY_PATH,
                    Some(PROPERTIES),
                    "Get",
                    &(LEGACY_INTERFACE, "brightnessEnabled"),
                )
                .await;
            let presence = match reply {
                Ok(message) => {
                    if message
                        .header()
                        .sender()
                        .is_none_or(|s| s.as_str() != owner)
                    {
                        return Err(BrightnessError::Stale);
                    }
                    let value: OwnedValue = decode(&message)?;
                    if bool::try_from(value).map_err(|_| BrightnessError::Malformed)? {
                        LegacyPresence::Active
                    } else {
                        // An incumbent can still be probing or retain other
                        // brightness writers. Only verified name absence
                        // permits the native writer.
                        LegacyPresence::Unknown
                    }
                }
                Err(_) => return Err(BrightnessError::Unavailable),
            };
            if current_owner(bus, LEGACY_SERVICE).await? != owner {
                return Err(BrightnessError::Stale);
            }
            Ok(presence)
        },
        BrightnessError::Deadline,
    )
    .await
    .unwrap_or(LegacyPresence::Unknown)
}
